//! Les Sparks : les demandes signées que le téléphone envoie au registre, et les
//! preuves qu'il vérifie. Ce qu'on en fait se décide dans l'application, comme
//! `gui/sparks.rs` sur Windows.

use crate::hub::Host;
use anyhow::{Context, Result};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;
use zogmate_client::follow::Follow;
use zogmate_client::{net, rescue};
use zogmate_proto::skin::{self, SLOTS};
use zogmate_proto::sparks::Proof;
use zogmate_proto::{pokes, voices};
use zogmate_registre::http::Answer;
use zogmate_registre::offers::Seen;
use zogmate_registre::rescue::{Found, Seek};
use zogmate_registre::rules::{self, Catalogue};
use zogmate_registre::signed::{Action, Receipt, Request, Unlocked};

/// Adresse du registre. En développement, `ZOGMATE_SPARKS_URL` la remplace.
fn url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ZOGMATE_SPARKS_URL") {
        return url;
    }
    "https://api.zogmate.com/sparks/v1".into()
}

/// Ce qui est à vendre, ce qui se gagne, et combien.
pub fn catalogue() -> Value {
    let seasonal = (0..SLOTS.len()).flat_map(|slot| {
        let items = (1..=skin::count(slot)).filter(move |n| skin::seasonal(slot, *n));
        items.map(move |n| (slot, n))
    });
    let names = (0..SLOTS.len()).map(|slot| {
        let items = 1..=skin::count(slot);
        items.map(move |n| skin::name(slot, n)).collect::<Vec<_>>()
    });
    let speakers = zogmate_server::voices::VOICES.iter().map(|v| {
        let number = voices::number(v.id);
        let level = number.and_then(voices::sold).map(|sold| sold.2);
        json!({ "id": v.id, "name": v.name, "english": v.english, "number": number, "level": level })
    });
    json!({
        "live": zogmate_proto::sparks::key().is_some(),
        "prices": Catalogue::builtin().prices(),
        "names": names.collect::<Vec<_>>(),
        "seasonal": seasonal.collect::<Vec<_>>(),
        "packs": skin::packs(),
        "speakers": speakers.collect::<Vec<_>>(),
        "voice_family": voices::FAMILY,
        "pokes": pokes::STYLES,
        "poke_family": pokes::FAMILY,
        "levels": (0..=5).map(rules::price).collect::<Vec<_>>(),
    })
}

/// Contenu d'une preuve, si elle vient bien du registre et parle de `identity`.
pub fn check(proof: Proof) -> Option<Unlocked> {
    let receipt = Receipt {
        body: proof.body,
        signature: proof.signature,
    };
    receipt.check(&zogmate_proto::sparks::key()?, &proof.identity)
}

/// La dernière demande du téléphone attend la précédente : une seule à la fois.
pub struct Purse {
    home: PathBuf,
    host: Arc<dyn Host>,
    line: Mutex<Option<mpsc::Sender<Action>>>,
    follow: Mutex<Option<Follow>>,
}

/// Au-delà, en octets, une demande a plus de temps pour partir.
const HEAVY: usize = 16 * 1024;

fn post(agent: &ureq::Agent, at: &str, request: &Request) -> Option<Value> {
    let body = serde_json::to_string(request).ok()?;
    let mut post = agent.post(at).header("Content-Type", "application/json");
    if body.len() > HEAVY {
        // Une capture met du temps à partir sur une petite connexion.
        let config = post.config().timeout_global(Some(Duration::from_secs(60)));
        post = config.build();
    }
    let sent = post.send(body);
    let text = sent.ok()?.body_mut().read_to_string().ok()?;
    serde_json::from_str(&text).ok()
}

/// La réponse, ou le code du refus. `network` : on ne sait pas.
fn ask<T: DeserializeOwned>(
    agent: &ureq::Agent,
    home: &Path,
    ahead: &mut i64,
    action: &Action,
) -> Result<T, String> {
    let lost = || "network".to_string();
    let (cert, key) = net::load_or_create_identity(home).map_err(|_| lost())?;
    let mut at = url();
    if let Action::Feedback {
        picture: Some(_), ..
    } = action
    {
        // Seule cette adresse accepte une demande aussi lourde.
        at = at.replace("/sparks/v1", "/sparks/feedback");
    }
    if let Action::KeepRescue { .. } = action {
        at = at.replace("/sparks/v1", "/sparks/secours");
    }
    let mut again = true;
    loop {
        let now = zogmate_registre::now();
        let time = now.saturating_add_signed(*ahead);
        let request = Request::sign(cert.as_ref(), key.secret_der(), time, action.clone());
        let reply = post(agent, &at, &request.map_err(|_| lost())?).ok_or_else(lost)?;
        let Some(error) = reply["error"].as_str() else {
            return serde_json::from_value(reply).map_err(|_| lost());
        };
        // L'horloge du téléphone n'est pas à l'heure : on prend celle du registre.
        if let (true, "clock", Some(theirs)) = (again, error, reply["time"].as_u64()) {
            *ahead = theirs as i64 - now as i64;
            again = false;
            continue;
        }
        return Err(error.to_string());
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(concat!("Zogmate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn worker(home: PathBuf, host: Arc<dyn Host>) -> mpsc::Sender<Action> {
    let (tx, todo) = mpsc::channel::<Action>();
    std::thread::spawn(move || {
        let agent = agent();
        let mut ahead = 0;
        for action in todo {
            let told = if about_offer(&action) {
                match ask::<Seen>(&agent, &home, &mut ahead, &action) {
                    Ok(seen) => json!({ "on": "offer", "action": action, "seen": seen }),
                    Err(code) => json!({ "on": "offer", "action": action, "error": code }),
                }
            } else {
                let answer = ask(&agent, &home, &mut ahead, &action);
                told(&home, unloaded(action), answer)
            };
            host.event(told.to_string());
        }
    });
    tx
}

/// Range la copie chiffrée de mon compte que ce code ouvrira. `fresh` : il remplace
/// celui d'avant. L'erreur est le code du refus.
pub fn keep_rescue(home: &Path, code: &str, sealed: &[u8], fresh: bool) -> Result<(), String> {
    let action = Action::KeepRescue {
        place: rescue::place(code),
        sealed: zogmate_registre::rescue::pack(sealed),
        fresh,
    };
    ask::<Value>(&agent(), home, &mut 0, &action).map(drop)
}

pub fn drop_rescue(home: &Path) -> Result<(), String> {
    ask::<Value>(&agent(), home, &mut 0, &Action::DropRescue).map(drop)
}

/// La copie chiffrée qu'un code de secours ouvre. Rien ne dit qui la demande.
pub fn seek_rescue(code: &str) -> Result<Vec<u8>, String> {
    let lost = || "network".to_string();
    let at = url().replace("/sparks/v1", "/sparks/secours/ouvrir");
    let place = rescue::place(code);
    let body = serde_json::to_string(&Seek { place }).map_err(|_| lost())?;
    let sent = (agent().post(&at))
        .header("Content-Type", "application/json")
        .send(body);
    let text = sent.map_err(|_| lost())?.body_mut().read_to_string();
    let reply: Value = serde_json::from_str(&text.map_err(|_| lost())?).map_err(|_| lost())?;
    if let Some(error) = reply["error"].as_str() {
        return Err(error.to_string());
    }
    let found = serde_json::from_value::<Found>(reply).ok();
    (found.and_then(|f| zogmate_registre::rescue::unpack(&f.sealed))).ok_or_else(lost)
}

/// Un serveur hébergé par Zogmate : le registre répond où en est l'offre, pas mon
/// solde.
fn about_offer(action: &Action) -> bool {
    use Action::*;
    matches!(action, Offer | AskServer(_) | CancelServer | TookServer)
}

/// La demande que je rappelle avec sa réponse, sans la capture qu'elle portait.
fn unloaded(mut action: Action) -> Action {
    if let Action::Feedback { picture, .. } = &mut action {
        *picture = None;
    }
    action
}

/// Ce que l'application apprend d'une réponse. Un reçu qui n'est pas le mien, ou
/// pas du registre, vaut un silence.
fn told(home: &Path, action: Action, answer: Result<Answer, String>) -> Value {
    let owned = |a: &Answer| {
        let (cert, _) = net::load_or_create_identity(home).ok()?;
        let me = zogmate_proto::identity_of(&cert);
        a.receipt.check(&zogmate_proto::sparks::key()?, &me)
    };
    match answer {
        Ok(a) => match owned(&a) {
            Some(owned) => json!({ "on": "sparks", "action": action, "answer": a, "owned": owned }),
            None => json!({ "on": "sparks", "action": action, "error": "network" }),
        },
        Err(code) => json!({ "on": "sparks", "action": action, "error": code }),
    }
}

impl Purse {
    pub fn new(home: PathBuf, host: Arc<dyn Host>) -> Self {
        Self {
            home,
            host,
            line: Mutex::default(),
            follow: Mutex::default(),
        }
    }

    pub fn ask(&self, action: Action) -> Result<()> {
        let mut line = self.line.lock().unwrap_or_else(|e| e.into_inner());
        let line = line.get_or_insert_with(|| worker(self.home.clone(), self.host.clone()));
        line.send(action).context("registre")
    }

    /// Reste à l'écoute du registre, ou raccroche.
    pub fn follow(&self, on: bool) {
        let mut follow = self.follow.lock().unwrap_or_else(|e| e.into_inner());
        if !on {
            *follow = None;
        } else if follow.is_none() {
            let host = self.host.clone();
            *follow = Some(Follow::start(&url(), self.home.clone(), move || {
                host.event(json!({ "on": "sparks_changed" }).to_string());
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_has_prices_and_no_seasonal_one() {
        let c = catalogue();
        let prices = c["prices"].as_array().unwrap();
        assert!(prices.len() > 100);
        for item in c["seasonal"].as_array().unwrap() {
            assert!(prices.iter().all(|p| p[0] != *item), "{item}");
        }
    }

    /// L'application Android s'essaie avec une copie de ce catalogue.
    #[test]
    #[ignore = "écrit la copie qui sert aux essais Android"]
    fn write_the_copy() {
        let copy = "../../android/app/src/test/resources/boutique.json";
        std::fs::write(copy, catalogue().to_string()).unwrap();
    }

    #[test]
    fn a_made_up_proof_proves_nothing() {
        let body = json!({ "identity": "ab", "all": true, "items": [] }).to_string();
        let signature = "00".repeat(64);
        let identity = "ab".into();
        assert!(
            check(Proof {
                identity,
                body,
                signature
            })
            .is_none()
        );
    }
}

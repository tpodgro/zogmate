//! Un ami appelle, l'autre décroche : chacun a son salon, aucun serveur.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::device::relay::{self, Phone};
use zogmate_mobile::{Host, Hub};

struct Silent;

impl Phone for Silent {
    fn open(&self, _: bool, _: u64) -> anyhow::Result<u32> {
        Ok(48_000)
    }
    fn close(&self, _: bool, _: u64) {}
}

#[derive(Default)]
struct Diary(Mutex<Vec<Value>>);

impl Host for Diary {
    fn event(&self, json: String) {
        let v = serde_json::from_str(&json).unwrap();
        self.0.lock().unwrap().push(v);
    }
}

impl Diary {
    /// Attend un évènement, et oublie tout ce qui l'a précédé.
    fn wait<T>(&self, what: &str, find: impl Fn(&Value) -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            {
                let mut all = self.0.lock().unwrap();
                if let Some((i, t)) =
                    (all.iter().enumerate()).find_map(|(i, e)| Some((i, find(e)?)))
                {
                    all.drain(..=i);
                    return t;
                }
                assert!(
                    started.elapsed() < Duration::from_secs(15),
                    "rien reçu : {what} dans {all:?}"
                );
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

struct Person {
    dir: PathBuf,
    sees: Arc<Diary>,
    hub: Arc<Hub>,
    identity: String,
    name: &'static str,
}

impl Person {
    fn new(name: &'static str) -> Self {
        let dir = std::env::temp_dir().join(format!("zog-appel-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sees = Arc::new(Diary::default());
        let hub = Hub::new(dir.clone(), sees.clone());
        let me = hub.call("identity", json!({})).unwrap();
        let identity = me["identity"].as_str().unwrap().to_string();
        Self {
            dir,
            sees,
            hub,
            identity,
            name,
        }
    }

    fn open(&self, friend: &Person, pending: bool) {
        let desk = json!({
            "on": true, "identity": self.identity, "name": self.name, "rendezvous": "a".repeat(40),
            "friends": [{ "identity": friend.identity, "name": friend.name,
                "rendezvous": "b".repeat(40), "pending": pending }],
        });
        self.hub.call("lounge", desk).unwrap();
    }

    fn enter(&self, address: &str) {
        self.hub
            .call(
                "connect",
                json!({ "server": address, "nickname": self.name }),
            )
            .unwrap();
        self.sees
            .wait("accueil", |e| e["msg"]["Welcome"]["your_id"].as_u64());
    }
}

impl Drop for Person {
    fn drop(&mut self) {
        let off =
            json!({ "on": false, "identity": "", "name": "", "rendezvous": "", "friends": [] });
        let _ = self.hub.call("lounge", off);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn a_friend_calls_and_the_other_answers() {
    relay::set_phone(Box::new(Silent));
    let (lea, max) = (Person::new("Léa"), Person::new("Max"));
    let ready = |e: &Value| {
        (e["on"] == "lounge").then(|| e["address"].as_str().expect("salon ouvert").to_string())
    };
    lea.open(&max, false);
    let lounge = lea.sees.wait("salon de Léa", ready);
    max.open(&lea, false);
    let maxs = max.sees.wait("salon de Max", ready);
    // Le salon apprend qui sont mes amis.
    std::thread::sleep(Duration::from_millis(700));

    // Max sonne au salon de Léa, comme le fait `call` une fois son adresse trouvée.
    let ring = |from: &Person, to: &Person, at: &str, ticket: &str| {
        let target = format!("appel:{}@{at}", to.identity);
        zogmate_client::session::ring_blocking(&target, &from.dir, from.name, ticket).unwrap();
    };
    max.enter(&maxs);
    ring(
        &max,
        &lea,
        &lounge,
        &format!("appel:{}@{maxs}", max.identity),
    );
    lea.sees.wait("on m'appelle", |e| {
        (e["on"] == "call_in" && e["name"] == "Max").then_some(())
    });

    // Il raccroche avant qu'elle réponde : appel manqué.
    ring(&max, &lea, &lounge, zogmate_proto::HANGUP_TICKET);
    lea.sees.wait("manqué", |e| {
        (e["on"] == "call_over" && e["missed"] == true).then_some(())
    });
    assert!(lea.hub.call("answer", json!({})).unwrap().is_null());

    // Il rappelle, elle décroche et arrive chez lui.
    ring(
        &max,
        &lea,
        &lounge,
        &format!("appel:{}@{maxs}", max.identity),
    );
    lea.sees
        .wait("il rappelle", |e| (e["on"] == "call_in").then_some(()));
    let place = lea.hub.call("answer", json!({})).unwrap();
    lea.enter(place.as_str().unwrap());
    max.sees.wait("Léa décroche", |e| {
        (e["msg"]["ClientJoined"]["identity"] == lea.identity.as_str()).then_some(())
    });
    // Déjà ensemble : l'appeler ne fait rien.
    let again = max.hub.call("call", json!({ "identity": lea.identity }));
    assert_eq!(again.unwrap(), json!({}));
    lea.hub.call("disconnect", json!({})).unwrap();
    max.hub.call("disconnect", json!({})).unwrap();

    // Une demande d'ami arrive par le même chemin.
    let ask = format!("{}{}", zogmate_proto::FRIEND_TICKET, "c".repeat(40));
    ring(&max, &lea, &lounge, &ask);
    lea.sees.wait("demande d'ami", |e| {
        (e["on"] == "friend_letter" && e["rendezvous"] == "c".repeat(40)).then_some(())
    });

    // Max appelle, puis part sans attendre : sa sonnerie est abandonnée.
    let started = max
        .hub
        .call("call", json!({ "identity": lea.identity }))
        .unwrap();
    assert_eq!(started["join"], maxs.as_str());
    max.hub.call("disconnect", json!({})).unwrap();

    let tone = lea.dir.join("sonnerie.wav");
    lea.hub
        .call("ringtone", json!({ "path": tone.to_str().unwrap() }))
        .unwrap();
    assert!(std::fs::metadata(tone).unwrap().len() > 10_000);
}

//! Le facteur : dépose ma carte, remet mes demandes d'ami et relève les
//! réponses, par l'annuaire décentralisé (voir `zogmate_server::mailbox`).
//!
//! Il tourne dans son propre fil. L'interface lui dit quoi faire par [`Desk`]
//! et lit ce qui s'est passé avec [`Courier::events`].

use anyhow::Result;
use futures_util::{StreamExt, stream};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_server::mailbox::{self, Card, Letter, Me};
use zogmate_server::names::{self, Directory};

/// Une entrée de l'annuaire vit deux heures environ : on redépose bien avant.
const REFRESH: Duration = Duration::from_secs(20 * 60);
/// Une demande sans réponse est redéposée de moins en moins souvent, mais assez
/// pour être encore là quand l'ami ouvre son application.
const REFRESH_MAX: Duration = Duration::from_secs(60 * 60);
/// Pause entre deux relèves, quand une demande est attendue et sinon.
const EAGER: Duration = Duration::from_secs(15);
const CALM: Duration = Duration::from_secs(150);
/// Quelqu'un d'introuvable est cherché de moins en moins souvent, jusque-là. Sa
/// carte lui survit deux heures : on ne le manque pas.
const LOOK_MAX: Duration = Duration::from_secs(15 * 60);
/// Durée pendant laquelle on relève souvent après un geste de la personne, ou au
/// lancement si on attend quelqu'un.
const EAGER_FOR: Duration = Duration::from_secs(10 * 60);
/// Après un échec (réseau coupé…).
const RETRY: Duration = Duration::from_secs(30);
/// Recherches menées de front.
const AT_ONCE: usize = 4;

/// Attente avant de recommencer, après `tries` essais de plus : elle double à
/// chaque fois, sans dépasser `most`.
pub fn spaced(first: Duration, tries: u32, most: Duration) -> Duration {
    first.saturating_mul(1 << tries.min(16)).min(most)
}

/// Ce que l'interface demande au facteur.
#[derive(Clone, Default)]
pub struct Desk {
    pub on: bool,
    pub name: String,
    pub rendezvous: String,
    /// Codes ami à retrouver.
    pub wanted: Vec<String>,
    /// Identités à qui redire ma demande tant qu'elles n'ont pas répondu.
    pub pending: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Le code ami désigne cette personne.
    Found {
        code: String,
        identity: String,
        name: String,
    },
    /// Ma demande est dans la boîte de cette personne.
    Sent(String),
    Got(Letter),
}

#[derive(Default)]
struct Shared {
    desk: Desk,
    replies: Vec<String>,
    eager: Option<Instant>,
    opened: Option<Instant>,
    closed: bool,
}

pub struct Courier {
    shared: Arc<Mutex<Shared>>,
    events: Receiver<Event>,
}

type OpenDirectory = Box<dyn Fn() -> Result<Arc<Directory>> + Send>;

impl Courier {
    /// `home` : dossier de l'identité. `wake` : appelé à chaque nouvelle.
    pub fn start(home: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        Self::start_on(home, Box::new(names::directory), wake)
    }

    fn start_on(home: PathBuf, open: OpenDirectory, wake: impl Fn() + Send + 'static) -> Self {
        let shared = Arc::new(Mutex::new(Shared {
            opened: Some(Instant::now()),
            ..Default::default()
        }));
        let (tx, events) = channel();
        let theirs = shared.clone();
        std::thread::spawn(move || {
            let tell = move |e: Event| {
                let _ = tx.send(e);
                wake();
            };
            if let Err(e) = work(home, open, theirs, tell) {
                tracing::warn!("demandes d'ami à distance indisponibles : {e:#}");
            }
        });
        Self { shared, events }
    }

    pub fn set(&self, desk: Desk) {
        if let Ok(mut s) = self.shared.lock() {
            s.desk = desk;
        }
    }

    /// Répond à la demande de cette personne, en lui donnant ma clé.
    pub fn reply(&self, identity: &str) {
        if let Ok(mut s) = self.shared.lock()
            && !s.replies.iter().any(|r| r == identity)
        {
            s.replies.push(identity.to_string());
        }
    }

    /// Une demande est attendue : relève plus souvent pendant quelques minutes.
    pub fn hurry(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.eager = Some(Instant::now());
        }
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

impl Drop for Courier {
    fn drop(&mut self) {
        if let Ok(mut s) = self.shared.lock() {
            s.closed = true;
        }
    }
}

fn work(
    home: PathBuf,
    open: OpenDirectory,
    shared: Arc<Mutex<Shared>>,
    tell: impl Fn(Event),
) -> Result<()> {
    let (cert, key) = crate::net::load_or_create_identity(&home)?;
    let me = Me::new(&cert, key.secret_der())?;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let mut round = Round::default();
        loop {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let (desk, eager) = {
                let Ok(mut s) = shared.lock() else { return };
                if s.closed {
                    return;
                }
                round.replies.extend(s.replies.drain(..));
                let recent = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() < EAGER_FOR);
                let awaited = !s.desk.wanted.is_empty() || !s.desk.pending.is_empty();
                let eager = recent(s.eager) || awaited && recent(s.opened);
                (s.desk.clone(), eager)
            };
            if !desk.on || desk.name.is_empty() || !round.due() {
                continue;
            }
            let done = match open() {
                Ok(dir) => round.run(&dir, &me, &desk, eager, &tell).await,
                Err(e) => Err(e),
            };
            if let Err(e) = done {
                tracing::debug!("courrier : {e:#}");
                round.wait_until = Some(Instant::now() + RETRY);
            }
        }
    });
    Ok(())
}

/// Ce que le facteur retient d'une tournée à l'autre.
#[derive(Default)]
struct Round {
    wait_until: Option<Instant>,
    /// Ma carte : date du dépôt et pseudo inscrit.
    card: Option<(Instant, String)>,
    collected: Option<Instant>,
    /// Dernière recherche de chaque code, et combien au rythme calme.
    looked: HashMap<String, (Instant, u32)>,
    cards: HashMap<String, Card>,
    /// Dernier dépôt de ma demande à chaque identité, et combien avant lui.
    sent: HashMap<String, (Instant, u32)>,
    replies: HashSet<String>,
    /// Date de la dernière lettre lue de chaque auteur.
    read: HashMap<String, u64>,
}

fn older(at: Option<&Instant>, than: Duration) -> bool {
    at.is_none_or(|t| t.elapsed() >= than)
}

/// Faut-il redéposer cette demande ?
fn resend(last: Option<&(Instant, u32)>) -> bool {
    last.is_none_or(|(at, tries)| at.elapsed() >= spaced(REFRESH, *tries, REFRESH_MAX))
}

/// Faut-il chercher de nouveau cette personne ?
fn look_again(last: Option<&(Instant, u32)>, eager: bool) -> bool {
    last.is_none_or(|(at, tries)| {
        let pause = if eager {
            EAGER
        } else {
            spaced(CALM, tries.saturating_sub(1), LOOK_MAX)
        };
        at.elapsed() >= pause
    })
}

impl Round {
    fn due(&self) -> bool {
        self.wait_until.is_none_or(|t| Instant::now() >= t)
    }

    async fn run(
        &mut self,
        dir: &Directory,
        me: &Me,
        desk: &Desk,
        eager: bool,
        tell: &impl Fn(Event),
    ) -> Result<()> {
        let pause = if eager { EAGER } else { CALM };
        if self
            .card
            .as_ref()
            .is_none_or(|(at, name)| at.elapsed() >= REFRESH || *name != desk.name)
        {
            me.publish_card(dir, &desk.name).await?;
            self.card = Some((Instant::now(), desk.name.clone()));
        }
        if older(self.collected.as_ref(), pause) {
            let letters = me.collect(dir).await?;
            self.collected = Some(Instant::now());
            for letter in letters {
                let last = self.read.entry(letter.from.clone()).or_default();
                if letter.time > *last {
                    *last = letter.time;
                    tell(Event::Got(letter));
                }
            }
        }

        // À qui écrire : les réponses d'abord, puis mes demandes sans réponse.
        self.sent.retain(|id, _| desk.pending.contains(id));
        let mut mail: Vec<(String, bool)> =
            self.replies.iter().map(|id| (id.clone(), true)).collect();
        mail.extend(
            desk.pending
                .iter()
                .filter(|id| !self.replies.contains(*id) && resend(self.sent.get(*id)))
                .map(|id| (id.clone(), false)),
        );

        // Cartes à retrouver : codes saisis, et destinataires pas encore connus.
        let mut codes: Vec<String> = desk.wanted.clone();
        codes.extend(mail.iter().map(|(id, _)| names::code_of(id)));
        codes.retain(|c| !self.cards.contains_key(c) && look_again(self.looked.get(c), eager));
        codes.sort();
        codes.dedup();
        let found: Vec<(String, Result<Option<Card>>)> = stream::iter(codes)
            .map(|code| async move {
                let card = mailbox::find(dir, &code).await;
                (code, card)
            })
            .buffer_unordered(AT_ONCE)
            .collect()
            .await;
        for (code, card) in found {
            let tries = match self.looked.get(&code) {
                Some((_, tries)) if !eager => tries + 1,
                _ => u32::from(!eager),
            };
            self.looked.insert(code.clone(), (Instant::now(), tries));
            match card {
                Ok(Some(card)) => {
                    self.cards.insert(code, card);
                }
                Ok(None) => {}
                Err(e) => tracing::debug!("carte de {code} : {e:#}"),
            }
        }
        for code in &desk.wanted {
            if let Some(card) = self.cards.get(code) {
                tell(Event::Found {
                    code: code.clone(),
                    identity: card.identity.clone(),
                    name: card.name.clone(),
                });
            }
        }

        for (identity, answer) in mail {
            let Some(card) = self
                .cards
                .get(&names::code_of(&identity))
                .filter(|c| c.identity == identity)
            else {
                continue;
            };
            me.send(dir, card, &desk.name, &desk.rendezvous, answer)
                .await?;
            // Une réponse porte aussi ma clé : inutile de redemander aussitôt.
            let tries = self.sent.get(&identity).map_or(0, |(_, tries)| tries + 1);
            self.sent.insert(identity.clone(), (Instant::now(), tries));
            self.replies.remove(&identity);
            if !answer {
                tell(Event::Sent(identity));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unanswered_request_is_repeated_less_and_less() {
        let ago = |minutes: u64, tries: u32| {
            let at = Instant::now().checked_sub(Duration::from_secs(minutes * 60));
            Some((at.unwrap(), tries))
        };
        assert!(resend(None));
        assert!(!resend(ago(19, 0).as_ref()) && resend(ago(20, 0).as_ref()));
        assert!(!resend(ago(39, 1).as_ref()) && resend(ago(40, 1).as_ref()));
        // Jamais plus d'une heure : l'annuaire oublie au bout de deux.
        assert!(!resend(ago(59, 50).as_ref()) && resend(ago(60, 50).as_ref()));

        assert!(look_again(None, false));
        assert!(!look_again(ago(2, 1).as_ref(), false) && look_again(ago(3, 1).as_ref(), false));
        assert!(!look_again(ago(4, 2).as_ref(), false) && look_again(ago(5, 2).as_ref(), false));
        assert!(!look_again(ago(14, 50).as_ref(), false));
        assert!(look_again(ago(15, 50).as_ref(), false));
        // Un geste de la personne relance aussitôt la recherche.
        assert!(look_again(ago(1, 50).as_ref(), true));
    }

    /// Attend un évènement précis d'un des facteurs.
    fn wait<T>(courier: &Courier, pick: impl Fn(&Event) -> Option<T>) -> T {
        let limit = Instant::now() + Duration::from_secs(90);
        while Instant::now() < limit {
            if let Some(found) = courier.events().iter().find_map(&pick) {
                return found;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("rien reçu à temps");
    }

    /// Léa n'a que le code de Max. Ils finissent avec la clé l'un de l'autre,
    /// sans serveur ni connexion directe.
    #[test]
    fn a_code_is_enough_to_become_friends() {
        let testnet = mainline::Testnet::new(8).unwrap();
        let bootstrap: Vec<String> = testnet
            .bootstrap
            .iter()
            .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
            .collect();
        let person = |name: &str| {
            let home = std::env::temp_dir().join(format!(
                "zogmate-facteur-{name}-{}",
                crate::net::random_hex(6)
            ));
            let (cert, _) = crate::net::load_or_create_identity(&home).unwrap();
            let dir = Arc::new(Directory::start(Some(&bootstrap)).unwrap());
            let courier = Courier::start_on(home.clone(), Box::new(move || Ok(dir.clone())), || {});
            (courier, zogmate_proto::identity_of(&cert), home)
        };
        let (lea, lea_id, lea_home) = person("lea");
        let (max, max_id, max_home) = person("max");
        let desk = |name: &str, key: &str| Desk {
            on: true,
            name: name.into(),
            rendezvous: key.repeat(40),
            ..Default::default()
        };
        let code = names::code_of(&max_id);
        lea.set(Desk {
            wanted: vec![code.clone()],
            ..desk("Léa", "a")
        });
        max.set(desk("Max", "b"));
        max.hurry();

        let (identity, name) = wait(&lea, |e| match e {
            Event::Found {
                code: c,
                identity,
                name,
            } if *c == code => Some((identity.clone(), name.clone())),
            _ => None,
        });
        assert_eq!((identity.as_str(), name.as_str()), (&*max_id, "Max"));
        lea.set(Desk {
            pending: vec![max_id.clone()],
            ..desk("Léa", "a")
        });
        let letter = |e: &Event| match e {
            Event::Got(l) => Some(l.clone()),
            _ => None,
        };
        let asked = wait(&max, letter);
        assert_eq!((&asked.from, asked.answer), (&lea_id, false));
        assert_eq!(asked.rendezvous, "a".repeat(40));
        // Max accepte.
        max.reply(&lea_id);
        let answered = wait(&lea, letter);
        assert_eq!((&answered.from, answered.answer), (&max_id, true));
        assert_eq!(answered.rendezvous, "b".repeat(40));
        drop((lea, max));
        for home in [lea_home, max_home] {
            let _ = std::fs::remove_dir_all(home);
        }
    }
}

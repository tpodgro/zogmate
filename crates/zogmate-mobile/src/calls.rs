//! Appels directs entre amis, sans serveur : le salon privé du téléphone, ses
//! sonneries, et les appels qu'il passe. Mêmes règles que l'application Windows
//! (`gui/calls.rs`), sans son écran : tout ce qui se passe est raconté à Kotlin.

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use zogmate_client::courier::spaced;
use zogmate_client::session::{ring_blocking, ring_if};
use zogmate_proto::{ClientId, FRIEND_TICKET, HANGUP_TICKET, REFUSAL_TICKET, ServerMsg};
use zogmate_server::config::{ChannelConfig, Config};
use zogmate_server::direct::{self, Direct};
use zogmate_server::state::{Ring, Server};

const LOUNGE_PORT: u16 = 9986;
/// Au-delà, on explique pourquoi l'appel n'a pas encore sonné.
const SLOW: Duration = Duration::from_secs(6);
/// Temps laissé à l'ami que j'appelle et qui m'appelle pour me rejoindre.
const CROSSING: Duration = Duration::from_secs(4);
const RING_TIME: Duration = Duration::from_secs(40);
const TICK: Duration = Duration::from_millis(300);
/// Entre deux essais, quand le salon n'a pas pu s'ouvrir.
const AGAIN: Duration = Duration::from_secs(30);
const DELIVERY: Duration = Duration::from_secs(90);
const DELIVERY_MAX: Duration = Duration::from_secs(60 * 60);

type Tell = Arc<dyn Fn(Value) + Send + Sync>;

/// Où en est une sonnerie que j'envoie, partagé avec le fil qui la porte.
#[derive(Clone, Default)]
struct Phase(Arc<AtomicU8>);

impl Phase {
    fn go(&self, to: u8) -> bool {
        (self.0)
            .compare_exchange(0, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }
    /// Juste avant de sonner. Faux si l'appel a été abandonné.
    fn send(&self) -> bool {
        self.go(1)
    }
    /// Abandonne. Faux si ça sonne déjà : il faut alors raccrocher.
    fn drop_it(&self) -> bool {
        self.go(2)
    }
}

#[derive(Clone, Deserialize)]
struct Pal {
    identity: String,
    name: String,
    #[serde(default)]
    rendezvous: String,
    #[serde(default)]
    pending: bool,
}

/// Ce que l'application dit d'elle : qui je suis et qui peut m'appeler.
#[derive(Clone, Deserialize)]
pub struct Desk {
    on: bool,
    identity: String,
    name: String,
    rendezvous: String,
    friends: Vec<Pal>,
}

struct Dial {
    id: u64,
    identity: String,
    name: String,
    /// L'appel où j'attends l'ami.
    place: String,
    at: Instant,
    told: bool,
    rung: Option<Instant>,
    /// Il m'appelle aussi : son invitation sert s'il ne vient pas.
    theirs: Option<(String, Instant)>,
    phase: Phase,
}

struct Incoming {
    identity: String,
    ticket: String,
    at: Instant,
}

#[derive(Default)]
struct Shared {
    desk: Option<Desk>,
    run: Option<Arc<Direct>>,
    incoming: Option<Incoming>,
    dials: Vec<Dial>,
    dialed: u64,
    /// Appels reçus d'un ami qui attend peut-être encore.
    heard: Vec<(String, String, Instant)>,
    /// Raccrochages en route : rappeler aussitôt les annule.
    farewells: Vec<(String, Phase)>,
    tried: HashMap<String, (Instant, u32)>,
    delivering: usize,
    /// Où je suis connecté, et les identités présentes.
    place: Option<String>,
    people: HashMap<ClientId, String>,
}

struct Running {
    stop: tokio::sync::oneshot::Sender<()>,
    thread: std::thread::JoinHandle<()>,
    identity: String,
    began: Instant,
}

pub struct Lounge {
    home: PathBuf,
    tell: Tell,
    shared: Arc<Mutex<Shared>>,
    running: Mutex<Option<Running>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Personne à qui mène une invitation, sans le chemin pour y aller.
fn host(ticket: &str) -> &str {
    ticket.split_once('@').map_or(ticket, |(h, _)| h)
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Deux amis s'appellent en même temps : est-ce moi qui le rejoins ? `dropped` : ma
/// sonnerie n'était pas partie. Sinon la plus petite identité garde l'appel.
fn i_go(dropped: bool, me: &str, them: &str) -> bool {
    dropped || me.to_ascii_lowercase() > them.to_ascii_lowercase()
}

impl Shared {
    fn local(&self) -> Option<String> {
        let run = self.run.as_ref()?;
        Some(format!("127.0.0.1:{}", run.port()))
    }

    /// L'appel où je suis : mon salon, ou la personne qui l'héberge.
    fn call(&self) -> Option<&str> {
        let place = self.place.as_deref()?;
        let mine = Some(place) == self.local().as_deref();
        (mine || place.starts_with("appel:")).then(|| host(place))
    }

    fn with(&self, identity: &str) -> bool {
        self.call().is_some_and(|place| {
            same(place, &format!("appel:{identity}"))
                || self.people.values().any(|p| same(p, identity))
        })
    }

    fn alone(&self) -> bool {
        self.call().is_some() && self.call() == self.local().as_deref() && self.people.len() < 2
    }

    fn pal(&self, identity: &str) -> Option<Pal> {
        let friends = &self.desk.as_ref()?.friends;
        friends
            .iter()
            .find(|f| same(&f.identity, identity))
            .cloned()
    }

    /// Il rappelle, ou je l'appelle : le raccrochage d'avant n'a plus lieu d'être.
    fn forget_farewell(&mut self, identity: &str) {
        self.farewells.retain(|(who, phase)| {
            let him = same(who, identity);
            if him {
                phase.drop_it();
            }
            !him
        });
    }
}

impl Lounge {
    pub fn new(home: PathBuf, tell: Tell) -> Self {
        Self {
            home,
            tell,
            shared: Arc::default(),
            running: Mutex::default(),
        }
    }

    /// Ouvre, ferme ou met à jour le salon.
    pub fn set(&self, desk: Desk) {
        let wanted = desk.on && !desk.name.is_empty() && !desk.identity.is_empty();
        let identity = desk.identity.clone();
        lock(&self.shared).desk = Some(desk);
        let mut running = lock(&self.running);
        let ended = |r: &Running| r.thread.is_finished() && r.began.elapsed() > AGAIN;
        if (running.as_ref()).is_some_and(|r| !wanted || r.identity != identity || ended(r)) {
            close(running.take());
        }
        if wanted && running.is_none() {
            let (stop, stopped) = tokio::sync::oneshot::channel();
            let (home, shared, tell) = (self.home.clone(), self.shared.clone(), self.tell.clone());
            let thread = std::thread::spawn(move || {
                let end = |shared: &Mutex<Shared>| lock(shared).run = None;
                if let Err(e) = open(&home, &shared, &tell, stopped) {
                    tracing::warn!("salon d'appel : {e:#}");
                    tell(json!({ "on": "lounge", "ready": false, "error": format!("{e:#}") }));
                }
                end(&shared);
            });
            *running = Some(Running {
                stop,
                thread,
                identity,
                began: Instant::now(),
            });
        }
    }

    pub fn close(&self) {
        close(lock(&self.running).take());
    }

    pub fn place(&self, address: Option<&str>) {
        let mut s = lock(&self.shared);
        s.place = address.map(Into::into);
        s.people.clear();
    }

    /// Suit qui est avec moi : c'est ainsi qu'un appel aboutit.
    pub fn heard_from_server(&self, m: &ServerMsg) {
        match m {
            ServerMsg::Welcome { clients, .. } => {
                let all = clients.iter().map(|c| (c.id, c.identity.clone()));
                lock(&self.shared).people = all.collect();
            }
            ServerMsg::ClientJoined(c) => {
                lock(&self.shared).people.insert(c.id, c.identity.clone());
            }
            ServerMsg::ClientLeft { id, .. } => {
                lock(&self.shared).people.remove(id);
            }
            _ => {}
        }
    }

    /// Appelle un ami, ou l'invite dans l'appel en cours. Rend l'adresse où aller,
    /// s'il y en a une, et si le salon de quelqu'un d'autre doit le laisser entrer.
    pub fn call(&self, identity: &str) -> Result<Value> {
        let mut s = lock(&self.shared);
        let friend = s.pal(identity).context("ami inconnu")?;
        if friend.rendezvous.is_empty() {
            bail!("il faut d'abord que son application réponde à ta demande d'ami");
        }
        if (s.incoming.as_ref()).is_some_and(|i| same(&i.identity, identity)) {
            drop(s);
            return Ok(json!({ "join": self.answer() }));
        }
        if s.with(identity) || s.dials.iter().any(|d| same(&d.identity, identity)) {
            return Ok(json!({}));
        }
        s.heard.retain(|(.., at)| at.elapsed() < RING_TIME);
        let waiting = s.heard.iter().position(|(who, ..)| same(who, identity));
        // Appel refusé ou pas entendu, mais il attend encore : je le rejoins.
        if s.call().is_none()
            && let Some(i) = waiting
        {
            return Ok(json!({ "join": s.heard.remove(i).1 }));
        }
        let run = (s.run.clone()).context("les appels se préparent encore, réessaie")?;
        let local = s.local().unwrap_or_default();
        let address = s.place.clone().filter(|_| s.call().is_some());
        let foreign = address.clone().filter(|a| a.starts_with("appel:"));
        let place = host(address.as_deref().unwrap_or(&local)).to_string();
        s.forget_farewell(identity);
        s.dialed += 1;
        let (id, phase) = (s.dialed, Phase::default());
        s.dials.push(Dial {
            id,
            identity: friend.identity.clone(),
            name: friend.name.clone(),
            place,
            at: Instant::now(),
            told: false,
            rung: None,
            theirs: None,
            phase: phase.clone(),
        });
        let desk = s.desk.clone().context("ami inconnu")?;
        let allow = foreign.is_some();
        // J'arrive dans mon salon : mes appels ne doivent pas me croire parti.
        if address.is_none() {
            s.place = Some(local.clone());
            s.people.clear();
        }
        drop(s);
        let (home, shared, tell) = (self.home.clone(), self.shared.clone(), self.tell.clone());
        std::thread::spawn(move || {
            let ticket = foreign.unwrap_or_else(|| {
                let list: Vec<_> = run.addresses().iter().map(|a| a.to_string()).collect();
                format!("appel:{}@{}", desk.identity, list.join(","))
            });
            let target = format!("ami:{}:{}", friend.rendezvous, friend.identity);
            let done = ring_if(&target, &home, &desk.name, &ticket, || phase.send());
            rung(&shared, &tell, id, done.err());
        });
        Ok(json!({ "join": address.is_none().then_some(local), "allow": allow }))
    }

    /// Décroche : rend l'adresse où aller.
    pub fn answer(&self) -> Option<String> {
        let mut s = lock(&self.shared);
        let inc = s.incoming.take()?;
        s.heard.retain(|(who, ..)| !same(who, &inc.identity));
        // Lui aussi, je l'appelais peut-être : je viens, plus la peine.
        s.dials.retain(|d| {
            let him = same(&d.identity, &inc.identity);
            if him {
                d.phase.drop_it();
            }
            !him
        });
        Some(inc.ticket)
    }

    pub fn refuse(&self) {
        let mut s = lock(&self.shared);
        let Some(inc) = s.incoming.take() else { return };
        s.heard.retain(|(who, ..)| !same(who, &inc.identity));
        send_word(&self.home, &mut s, &inc.identity, REFUSAL_TICKET);
    }
}

impl Drop for Lounge {
    fn drop(&mut self) {
        self.close();
    }
}

fn close(running: Option<Running>) {
    if let Some(r) = running {
        let _ = r.stop.send(());
        let _ = r.thread.join();
    }
}

/// Porte à un ami la fin d'un appel : raccroché, ou refusé.
fn send_word(home: &Path, s: &mut Shared, identity: &str, ticket: &'static str) {
    let (Some(friend), Some(desk)) = (s.pal(identity), s.desk.clone()) else {
        return;
    };
    let phase = Phase::default();
    s.farewells.retain(|(who, _)| !same(who, identity));
    s.farewells.push((identity.into(), phase.clone()));
    let home = home.to_path_buf();
    std::thread::spawn(move || {
        let target = format!("ami:{}:{}", friend.rendezvous, friend.identity);
        let _ = ring_if(&target, &home, &desk.name, ticket, || phase.send());
    });
}

/// Ma sonnerie est arrivée, ou n'a pas pu.
fn rung(shared: &Mutex<Shared>, tell: &Tell, id: u64, error: Option<anyhow::Error>) {
    let mut s = lock(shared);
    // Un appel abandonné n'a plus rien à dire.
    let Some(i) = s.dials.iter().position(|d| d.id == id) else {
        return;
    };
    let Some(e) = error else {
        s.dials[i].rung = Some(Instant::now());
        let (who, name) = (s.dials[i].identity.clone(), s.dials[i].name.clone());
        drop(s);
        tell(json!({ "on": "call_news", "what": "rings", "identity": who, "name": name }));
        return;
    };
    tracing::info!("appel non abouti : {e:#}");
    let dial = s.dials.remove(i);
    let alone = s.alone();
    drop(s);
    match dial.theirs {
        Some((ticket, _)) if alone => tell(json!({ "on": "call_join", "address": ticket })),
        _ => tell(json!({
            "on": "call_news", "what": "failed", "identity": dial.identity, "name": dial.name, "error": format!("{e:#}")
        })),
    }
}

fn open(
    home: &Path,
    shared: &Arc<Mutex<Shared>>,
    tell: &Tell,
    stopped: tokio::sync::oneshot::Receiver<()>,
) -> Result<()> {
    let desk = lock(shared).desk.clone().context("identité introuvable")?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let done = rt.block_on(async {
        // Le salon présente le certificat d'identité de son propriétaire : c'est ce
        // que vérifient les amis qui appellent.
        let data = home.join("salon");
        std::fs::create_dir_all(&data)?;
        for (mine, its) in [
            ("identity-cert.der", "server-cert.der"),
            ("identity-key.der", "server-key.der"),
        ] {
            std::fs::copy(home.join(mine), data.join(its)).context("identité introuvable")?;
        }
        let cfg = Config {
            name: format!("Appel de {}", desk.name),
            motd: String::new(),
            web: false,
            announce: false,
            history_size: 0,
            backups: 0,
            channels: vec![ChannelConfig {
                name: "Appel".into(),
                topic: String::new(),
                parent: None,
                password: None,
                max_clients: None,
                open_listen: false,
                text_only: false,
            }],
            ..Config::default()
        };
        let (running, run) = direct::bind(LOUNGE_PORT)
            .or_else(|_| direct::bind(0))
            .and_then(|socket| direct::start(&cfg, &data, socket, &desk.rendezvous))?;
        let mut settings = running.server.settings();
        if settings.name != cfg.name {
            settings.name = cfg.name.clone();
            running.server.apply_settings(settings);
        }
        running.server.set_owner(&desk.identity, &desk.name);
        running.server.set_lounge(HashSet::new());
        direct::set_current(Some(run.clone()));
        lock(shared).run = Some(run.clone());
        tell(json!({ "on": "lounge", "ready": true, "address": format!("127.0.0.1:{}", run.port()) }));
        let watcher = tokio::spawn(watch(
            home.to_path_buf(),
            running.server.clone(),
            run.clone(),
            shared.clone(),
            tell.clone(),
        ));
        let stun = [cfg.stun_server.as_str(), direct::OTHER_STUN];
        tokio::select! {
            _ = stopped => {}
            () = run.serve(&stun, true) => {}
        }
        watcher.abort();
        direct::set_current(None);
        run.close(&running).await;
        Ok(())
    });
    rt.shutdown_timeout(Duration::from_millis(500));
    done
}

async fn watch(
    home: PathBuf,
    server: Arc<Server>,
    run: Arc<Direct>,
    shared: Arc<Mutex<Shared>>,
    tell: Tell,
) {
    let mut admitted = HashSet::new();
    loop {
        tokio::time::sleep(TICK).await;
        let rings = server.take_rings();
        let mut news = Vec::new();
        {
            let mut s = lock(&shared);
            let Some(desk) = s.desk.clone() else { continue };
            // Mes amis, et moi-même : j'entre dans mon propre salon pour appeler.
            let friends = desk.friends.iter().map(|f| f.identity.to_ascii_lowercase());
            let now: HashSet<_> = friends
                .chain([desk.identity.to_ascii_lowercase()])
                .collect();
            if now != admitted {
                admitted = now;
                server.set_lounge(admitted.clone());
            }
            let keys = desk.friends.iter();
            run.set_friends(
                keys.map(|f| (f.identity.to_ascii_lowercase(), f.rendezvous.clone()))
                    .collect(),
            );
            for ring in rings {
                heard(&mut s, &desk, ring, &mut news);
            }
            follow(&home, &mut s, &mut news);
            deliver(&home, &mut s, &desk, &shared, &tell);
        }
        // Hors du verrou : l'application peut répondre aussitôt.
        for n in news {
            tell(n);
        }
    }
}

/// Quelqu'un sonne à mon salon.
fn heard(s: &mut Shared, desk: &Desk, ring: Ring, news: &mut Vec<Value>) {
    let Ring {
        identity,
        nickname,
        ticket,
        ..
    } = ring;
    if let Some(key) = ticket.strip_prefix(FRIEND_TICKET) {
        if key.len() == 40 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            news.push(json!({
                "on": "friend_letter", "identity": identity, "name": nickname,
                "rendezvous": key, "answer": false,
            }));
        }
    } else if ticket == HANGUP_TICKET {
        s.heard.retain(|(who, ..)| !same(who, &identity));
        if (s.incoming.as_ref()).is_some_and(|i| same(&i.identity, &identity)) {
            s.incoming = None;
            news.push(json!({ "on": "call_over", "identity": identity, "missed": true }));
        }
    } else if ticket == REFUSAL_TICKET {
        if let Some(i) = s.dials.iter().position(|d| same(&d.identity, &identity)) {
            let dial = s.dials.remove(i);
            news.push(
                json!({ "on": "call_news", "what": "refused", "identity": dial.identity, "name": dial.name }),
            );
        }
    } else if ticket.starts_with("appel:") {
        called(s, desk, identity, ticket, news);
    }
}

/// Un ami appelle.
fn called(s: &mut Shared, desk: &Desk, identity: String, ticket: String, news: &mut Vec<Value>) {
    let Some(friend) = s.pal(&identity) else {
        return;
    };
    s.forget_farewell(&identity);
    // Le même appel, quel que soit le chemin pour y aller.
    if s.with(&identity) || s.call() == Some(host(&ticket)) {
        return;
    }
    s.heard.retain(|(who, ..)| !same(who, &identity));
    s.heard
        .push((identity.clone(), ticket.clone(), Instant::now()));
    // Il m'appelle pendant que je l'appelle : un seul des deux appels reste.
    let his_own = same(host(&ticket), &format!("appel:{identity}"));
    let mine = s.dials.iter().position(|d| same(&d.identity, &identity));
    if his_own
        && s.alone()
        && let Some(i) = mine
    {
        if i_go(s.dials[i].phase.drop_it(), &desk.identity, &identity) {
            s.dials.remove(i);
            news.push(json!({ "on": "call_join", "address": ticket }));
        } else {
            s.dials[i].theirs = Some((ticket, Instant::now()));
        }
        return;
    }
    s.incoming = Some(Incoming {
        identity: identity.clone(),
        ticket,
        at: Instant::now(),
    });
    news.push(json!({ "on": "call_in", "identity": identity, "name": friend.name }));
}

/// Suit les appels en cours : réponse, attente trop longue, abandon.
fn follow(home: &Path, s: &mut Shared, news: &mut Vec<Value>) {
    if let Some(inc) = &s.incoming {
        let (late, there) = (inc.at.elapsed() > RING_TIME, s.with(&inc.identity));
        if late || there {
            news.push(
                json!({ "on": "call_over", "identity": inc.identity, "missed": late && !there }),
            );
            s.incoming = None;
        }
    }
    // Il devait venir, et ne vient pas : j'y vais.
    let late = |d: &Dial| (d.theirs.as_ref()).is_some_and(|(_, at)| at.elapsed() > CROSSING);
    if s.alone()
        && let Some(i) = s.dials.iter().position(late)
        && let Some((ticket, _)) = s.dials.remove(i).theirs
    {
        news.push(json!({ "on": "call_join", "address": ticket }));
    }
    for mut dial in std::mem::take(&mut s.dials) {
        if s.with(&dial.identity) {
            dial.phase.drop_it();
        } else if s.call() != Some(&dial.place) {
            // Je suis parti sans attendre.
            if !dial.phase.drop_it() {
                send_word(home, s, &dial.identity, HANGUP_TICKET);
            }
        } else if dial.rung.is_some_and(|t| t.elapsed() > RING_TIME) {
            news.push(json!({ "on": "call_news", "what": "silent", "identity": dial.identity, "name": dial.name }));
        } else {
            if !dial.told && dial.rung.is_none() && dial.at.elapsed() > SLOW {
                dial.told = true;
                news.push(json!({ "on": "call_news", "what": "slow", "identity": dial.identity, "name": dial.name }));
            }
            s.dials.push(dial);
        }
    }
}

/// Remet les demandes d'ami en attente à ceux qui sont joignables.
fn deliver(home: &Path, s: &mut Shared, desk: &Desk, shared: &Arc<Mutex<Shared>>, tell: &Tell) {
    if s.delivering > 0 {
        return;
    }
    let due = |identity: &String| {
        let past = s.tried.get(identity);
        past.is_none_or(|(at, n)| at.elapsed() >= spaced(DELIVERY, *n, DELIVERY_MAX))
    };
    let friends = desk.friends.iter();
    let waiting: Vec<Pal> = friends
        .filter(|f| f.pending && f.rendezvous.len() == 40 && due(&f.identity))
        .take(8)
        .cloned()
        .collect();
    s.delivering = waiting.len();
    for f in waiting {
        let tries = s.tried.get(&f.identity).map_or(0, |(_, n)| n + 1);
        s.tried.insert(f.identity.clone(), (Instant::now(), tries));
        let (home, name) = (home.to_path_buf(), desk.name.clone());
        let ticket = format!("{FRIEND_TICKET}{}", desk.rendezvous);
        let (shared, tell) = (shared.clone(), tell.clone());
        std::thread::spawn(move || {
            let target = format!("ami:{}:{}", f.rendezvous, f.identity);
            let ok = ring_blocking(&target, &home, &name, &ticket).is_ok();
            let mut s = lock(&shared);
            s.delivering = s.delivering.saturating_sub(1);
            drop(s);
            if ok {
                tell(json!({ "on": "friend_delivered", "identity": f.identity }));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quel que soit l'ordre des évènements, l'un vient et l'autre attend.
    #[test]
    fn two_friends_calling_each_other_meet_once() {
        for (a, b) in [("0a", "F1"), ("f1", "0A")] {
            assert_ne!(i_go(false, a, b), i_go(false, b, a));
            assert!(i_go(true, a, b));
        }
    }

    #[test]
    fn an_abandoned_call_never_rings() {
        let mine = Phase::default();
        assert!(mine.drop_it() && !mine.send());
        let mine = Phase::default();
        assert!(mine.send() && !mine.drop_it());
    }
}

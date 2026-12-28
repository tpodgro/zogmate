//! Appels directs entre amis, sans serveur.
//!
//! Chaque application tient un petit « salon » privé : un serveur Zogmate
//! embarqué qui présente le certificat d'identité de son propriétaire et
//! n'admet que ses amis. Son adresse est déposée, chiffrée avec la clé de
//! rendez-vous que deux amis se sont échangée, dans l'annuaire décentralisé
//! (voir `zogmate_server::names`). Appeler quelqu'un, c'est ouvrir son propre
//! salon puis faire sonner celui de l'ami en lui indiquant où nous rejoindre :
//! la conversation passe directement d'une machine à l'autre, chiffrée de
//! bout en bout (TLS 1.3, identités vérifiées des deux côtés).
//! `zogmate_server::direct` ouvre le passage à travers les box.

use super::App;
use super::alerts::Alert;
use super::i18n::tr;
use super::icons;
use super::theme::{self, bold, pal};
use eframe::egui::{self, RichText};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::courier::{self, Courier};
use zogmate_client::net;
use zogmate_client::sounds::{Notice, Sound};
use zogmate_proto::ClientMsg;
use zogmate_server::config::{ChannelConfig, Config};
use zogmate_server::direct::{self, Direct};
use zogmate_server::names::{self, Published};
use zogmate_server::state::Server;

/// Port préféré du salon (un autre est pris s'il est occupé).
const LOUNGE_PORT: u16 = 9986;
/// Au-delà, on explique pourquoi l'appel n'a pas encore sonné.
const SLOW_CALL: Duration = Duration::from_secs(6);
/// Durée pendant laquelle un appel entrant sonne.
const RING_TIME: Duration = Duration::from_secs(40);

#[derive(Clone, Default)]
enum LoungeState {
    #[default]
    Off,
    Starting,
    On(Arc<Direct>),
    Failed(String),
}

struct Incoming {
    name: String,
    ticket: String,
    at: Instant,
}

/// Ce que le salon doit savoir sans attendre l'interface : il tourne dans son
/// propre fil, pour sonner même quand la fenêtre est réduite.
#[derive(Default)]
struct Watch {
    /// Identités admises : mes amis et moi.
    admitted: HashSet<String>,
    /// Sortie audio et volume de la sonnerie (`None` : sons coupés).
    sound: Option<(Arc<[f32]>, Option<String>, f32)>,
    /// Appels reçus, pas encore montrés par l'interface.
    rings: Vec<zogmate_server::state::Ring>,
    /// Une sonnerie est en cours : (début, dernier son joué).
    ringing: Option<(Instant, Option<Instant>)>,
}

/// Issue d'une sonnerie envoyée : nom de l'ami, erreur éventuelle.
type RingResult = (String, Option<String>);

#[derive(Default)]
pub struct Calls {
    state: Arc<Mutex<LoungeState>>,
    watch: Arc<Mutex<Watch>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    polled: Option<Instant>,
    incoming: Option<Incoming>,
    /// Résultats des sonneries envoyées : (nom de l'ami, erreur éventuelle).
    results: Option<(
        std::sync::mpsc::Sender<RingResult>,
        std::sync::mpsc::Receiver<RingResult>,
    )>,
    /// Demandes d'ami reçues sans serveur commun, en attente de réponse.
    pub asks: Vec<FriendAsk>,
    /// Demandes d'ami que j'envoie : identité de l'ami, remise ou non.
    deliveries: Option<(
        std::sync::mpsc::Sender<Delivery>,
        std::sync::mpsc::Receiver<Delivery>,
    )>,
    /// Dernière tentative de remise, et tentative en cours.
    delivered_at: Option<Instant>,
    delivering: usize,
    /// Amis qu'on essaie de joindre : nom, début, et si on a prévenu que
    /// c'était long.
    dialing: Vec<(String, Instant, bool)>,
    /// Porte les demandes d'ami quand on n'a aucun serveur en commun.
    courier: Option<Courier>,
    /// Amis à qui l'envoi de ma demande a déjà été annoncé à l'écran.
    told: HashSet<String>,
}

/// Issue de la remise d'une demande d'ami : identité de l'ami, remise ou non.
type Delivery = (String, bool);

/// Quelqu'un qui possède mon code ami demande à m'ajouter.
pub struct FriendAsk {
    pub identity: String,
    pub name: String,
    pub rendezvous: String,
}

/// Demandes refusées retenues, les plus récentes.
const REFUSED_KEPT: usize = 200;

/// Délai entre deux tentatives de remise des demandes d'ami en attente.
const DELIVERY_PAUSE: Duration = Duration::from_secs(90);

impl Calls {
    /// Quelqu'un m'appelle en ce moment.
    pub fn ringing(&self) -> bool {
        self.incoming.is_some()
    }

    fn state(&self) -> LoungeState {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn running(&self) -> Option<Arc<Direct>> {
        match self.state() {
            LoungeState::On(r) => Some(r),
            _ => None,
        }
    }

    /// Texte d'état pour les réglages.
    pub fn status(&self) -> (bool, String) {
        match self.state() {
            LoungeState::Off => (false, tr("Désactivés.").into()),
            LoungeState::Starting => (false, tr("Démarrage…").into()),
            LoungeState::Failed(e) => (
                false,
                tf!("Impossible de les activer : {}", super::i18n::te(e)),
            ),
            LoungeState::On(run) => {
                match run.published() {
                    Published::Ok if run.strict() => (
                        true,
                        tr(
                            "Prêt, mais ta connexion est stricte : un appel peut échouer avec un ami dans le même cas.",
                        )
                        .into(),
                    ),
                    Published::Ok => (true, tr("Prêt : tes amis peuvent t'appeler.").into()),
                    Published::Pending => (false, tr("Annonce à tes amis en cours…").into()),
                    Published::Failed(e) => (
                        false,
                        tf!(
                            "Pas encore joignable ({}) : nouvel essai automatique.",
                            super::i18n::te(e)
                        ),
                    ),
                }
            }
        }
    }

    /// Adresse du salon vue de ce PC.
    pub fn local_address(&self) -> Option<String> {
        self.running().map(|r| format!("127.0.0.1:{}", r.port()))
    }

    fn start(&mut self, me: (String, String), rendezvous: String, repaint: egui::Context) {
        if !matches!(self.state(), LoungeState::Off | LoungeState::Failed(_)) {
            return;
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        let state = self.state.clone();
        let watch = self.watch.clone();
        let set = |state: &Arc<Mutex<LoungeState>>, s: LoungeState| {
            if let Ok(mut g) = state.lock() {
                *g = s;
            }
        };
        set(&state, LoungeState::Starting);
        let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
        self.stop = Some(stop_tx);
        self.thread = Some(std::thread::spawn(move || {
            let fail = |e: String| {
                set(&state, LoungeState::Failed(e));
            };
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => return fail(e.to_string()),
            };
            rt.block_on(async {
                // Le salon présente le certificat d'identité de son
                // propriétaire : c'est ce que vérifient les amis qui appellent.
                let home = net::config_dir();
                let data = home.join("salon");
                let copied = std::fs::create_dir_all(&data).is_ok()
                    && std::fs::copy(home.join("identity-cert.der"), data.join("server-cert.der"))
                        .is_ok()
                    && std::fs::copy(home.join("identity-key.der"), data.join("server-key.der"))
                        .is_ok();
                if !copied {
                    return fail(tr("identité introuvable").into());
                }
                let cfg = Config {
                    name: tf!("Appel de {}", me.1),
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
                let started = direct::bind(LOUNGE_PORT)
                    .or_else(|_| direct::bind(0))
                    .and_then(|socket| direct::start(&cfg, &data, socket, &rendezvous));
                let (running, run) = match started {
                    Ok(r) => r,
                    Err(e) => return fail(format!("{e:#}")),
                };
                let mut s = running.server.settings();
                if s.name != cfg.name {
                    s.name = cfg.name.clone();
                    running.server.apply_settings(s);
                }
                running.server.set_owner(&me.0, &me.1);
                let admitted = watch.lock().map(|w| w.admitted.clone()).unwrap_or_default();
                running.server.set_lounge(admitted);
                direct::set_current(Some(run.clone()));
                set(&state, LoungeState::On(run.clone()));
                repaint.request_repaint();
                let watcher = tokio::spawn(watch_lounge(running.server.clone(), watch, repaint));
                let stun = [cfg.stun_server.as_str(), direct::OTHER_STUN];
                tokio::select! {
                    _ = stop_rx => {}
                    () = run.serve(&stun, true) => {}
                }
                watcher.abort();
                direct::set_current(None);
                run.close(&running).await;
                set(&state, LoungeState::Off);
            });
            rt.shutdown_timeout(Duration::from_millis(500));
        }));
    }

    /// Arrête la sonnerie.
    fn quiet(&self) {
        if let Ok(mut w) = self.watch.lock() {
            w.ringing = None;
        }
    }

    fn stop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Ok(mut g) = self.state.lock()
            && matches!(*g, LoungeState::Failed(_))
        {
            *g = LoungeState::Off;
        }
    }
}

/// Surveille le salon : tient la liste des admis à jour, reçoit les appels
/// et fait sonner, que la fenêtre soit visible ou non.
async fn watch_lounge(server: Arc<Server>, watch: Arc<Mutex<Watch>>, repaint: egui::Context) {
    let mut admitted = HashSet::new();
    loop {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let rings = server.take_rings();
        let Ok(mut w) = watch.lock() else { return };
        if w.admitted != admitted {
            admitted = w.admitted.clone();
            server.set_lounge(admitted.clone());
        }
        // Une demande d'ami ne fait pas sonner : elle attend dans la liste d'amis.
        let call = rings
            .iter()
            .any(|r| !r.ticket.starts_with(zogmate_proto::FRIEND_TICKET));
        if !rings.is_empty() {
            w.rings.extend(rings);
            w.rings.truncate(20);
            repaint.request_repaint();
        }
        if call {
            w.ringing = Some((Instant::now(), None));
            repaint.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Critical,
            ));
            repaint.request_repaint();
        }
        if let Some((since, last)) = w.ringing {
            if since.elapsed() > RING_TIME {
                w.ringing = None;
                repaint.request_repaint();
            } else if last.is_none_or(|t| t.elapsed() > Duration::from_millis(2600)) {
                w.ringing = Some((since, Some(Instant::now())));
                if let Some((data, device, volume)) = w.sound.clone() {
                    zogmate_client::audio::play_standalone(device, data, volume);
                }
            }
        }
    }
}

impl Drop for Calls {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Invitation à rejoindre un appel : identité de l'hôte et ses adresses.
fn ticket(identity: &str, addrs: &[SocketAddr]) -> String {
    let list: Vec<String> = addrs.iter().map(|a| a.to_string()).collect();
    format!("appel:{identity}@{}", list.join(","))
}

impl App {
    /// Un appel ou un poke attend une réponse à l'écran.
    pub(super) fn wants_me(&self) -> bool {
        self.calls.incoming.is_some() || self.extras.poked()
    }

    /// Suis-je dans un appel direct (et non sur un serveur) ?
    pub(super) fn in_call(&self) -> bool {
        self.view.as_ref().is_some_and(|v| {
            v.address.starts_with("appel:")
                || Some(&v.address) == self.calls.local_address().as_ref()
        })
    }

    pub(super) fn calls_tick(&mut self, ctx: &egui::Context) {
        // Appel entrant : la sonnerie est jouée par le fil du salon.
        if let Some(inc) = &self.calls.incoming {
            if inc.at.elapsed() > RING_TIME {
                let name = inc.name.clone();
                self.calls.incoming = None;
                self.controls.play(Sound::Missed);
                let text = tf!("Appel manqué de {}.", name);
                self.alert(Alert::new(Sound::Missed, 0u64, text));
            }
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        if self
            .calls
            .polled
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.calls.polled = Some(Instant::now());
        ctx.request_repaint_after(Duration::from_millis(600));

        // Mes amis, et moi-même : j'entre dans mon propre salon pour appeler.
        let admitted: HashSet<String> = self
            .settings
            .friends
            .iter()
            .map(|f| f.identity.to_ascii_lowercase())
            .chain([self.my_identity.to_ascii_lowercase()])
            .collect();
        let ring = self.settings.sounds && self.settings.notice(Sound::Ring) != Notice::Off;
        let sound = ring.then(|| {
            (
                self.controls.ringtone(Sound::Ring),
                self.settings.output_device.clone(),
                self.settings.sound_volume,
            )
        });
        let rings = match self.calls.watch.lock() {
            Ok(mut w) => {
                w.admitted = admitted;
                w.sound = sound;
                std::mem::take(&mut w.rings)
            }
            Err(_) => Vec::new(),
        };

        if let Some(run) = self.calls.running() {
            let keys = self.settings.friends.iter();
            let keys = keys.map(|f| (f.identity.to_ascii_lowercase(), f.rendezvous.clone()));
            run.set_friends(keys.collect::<HashMap<_, _>>());
        }
        self.deliver_friend_requests(ctx);
        self.courier_tick(ctx);
        let nick = self.settings.nickname.trim().to_string();
        if self.settings.direct_calls && !nick.is_empty() && !self.my_identity.is_empty() {
            self.calls.start(
                (self.my_identity.clone(), nick),
                self.settings.rendezvous.clone(),
                ctx.clone(),
            );
        } else if !self.settings.direct_calls {
            self.calls.stop();
        }
        for ring in rings {
            if let Some(key) = ring.ticket.strip_prefix(zogmate_proto::FRIEND_TICKET) {
                let key = key.to_string();
                self.friend_asked(ring.identity, ring.nickname, key, false);
                continue;
            }
            let friend = self
                .settings
                .friends
                .iter()
                .find(|f| f.identity.eq_ignore_ascii_case(&ring.identity));
            // Le même appel, quel que soit le chemin pour y aller.
            let host = |a: &str| a.split_once('@').map(|(h, _)| h.to_string());
            let already = self
                .view
                .as_ref()
                .is_some_and(|v| host(&v.address).is_some_and(|h| Some(h) == host(&ring.ticket)));
            match friend {
                Some(friend) if ring.ticket.starts_with("appel:") && !already => {
                    let name = friend.name.clone();
                    let text = tf!("{} t'appelle", name);
                    self.calls.incoming = Some(Incoming {
                        name,
                        ticket: ring.ticket,
                        at: Instant::now(),
                    });
                    // La carte, dans la fenêtre, permet de décrocher.
                    if self.alerts_go_out() {
                        self.alert(Alert::new(Sound::Ring, 0u64, text));
                    }
                }
                _ => self.calls.quiet(),
            }
        }
        if self.calls.incoming.is_none() {
            self.calls.quiet();
        }
        let results: Vec<(String, Option<String>)> = match &self.calls.results {
            Some((_, rx)) => rx.try_iter().collect(),
            None => Vec::new(),
        };
        self.calls
            .dialing
            .retain(|(name, ..)| !results.iter().any(|(n, _)| n == name));
        let slow: Vec<String> = self
            .calls
            .dialing
            .iter_mut()
            .filter(|(_, since, told)| !told && since.elapsed() > SLOW_CALL)
            .map(|(name, _, told)| {
                *told = true;
                name.clone()
            })
            .collect();
        for name in slow {
            self.toast(
                tf!(
                    "Une box bloque l'appel avec {}. Zogmate ouvre un passage, cela peut prendre 45 secondes…",
                    name
                ),
                false,
            );
        }
        for (name, error) in results {
            match error {
                None => self.toast(tf!("Ça sonne chez {}…", name), false),
                Some(e) => {
                    self.controls.play(Sound::Error);
                    self.toast(tf!("{} : {}", name, super::i18n::te(e)), true)
                }
            }
        }
    }

    /// Une demande d'ami arrive, par mon salon privé ou par l'annuaire.
    /// `answer` : c'est la réponse à la mienne.
    fn friend_asked(&mut self, identity: String, name: String, key: String, answer: bool) {
        let valid = key.len() == 40 && key.bytes().all(|b| b.is_ascii_hexdigit());
        if !valid || identity.eq_ignore_ascii_case(&self.my_identity) {
            return;
        }
        if let Some(f) = self
            .settings
            .friends
            .iter_mut()
            .find(|f| f.identity.eq_ignore_ascii_case(&identity))
        {
            // Déjà dans mes amis : elle vaut accord, et donne sa clé.
            let accepted = f.rendezvous.is_empty();
            if f.rendezvous != key || f.pending {
                f.rendezvous = key;
                f.pending = false;
                self.settings.save();
            }
            if !answer && let Some(courier) = &self.calls.courier {
                courier.reply(&identity);
            }
            if accepted {
                self.controls.play(Sound::Accepted);
                self.toast(tf!("{} a accepté ta demande d'ami.", name), false);
            }
            return;
        }
        if answer
            || self
                .settings
                .refused
                .iter()
                .any(|r| r.eq_ignore_ascii_case(&identity))
        {
            return;
        }
        if self.calls.asks.iter().any(|a| a.identity == identity) || self.calls.asks.len() >= 20 {
            return;
        }
        self.controls.play(Sound::Request);
        let text = tf!("{} veut t'ajouter en ami.", name);
        self.alert(Alert::new(Sound::Request, 0u64, text));
        self.calls.asks.push(FriendAsk {
            identity,
            name,
            rendezvous: key,
        });
    }

    /// Réponse à une demande d'ami reçue sans serveur commun.
    pub(super) fn answer_ask(&mut self, identity: &str, accept: bool) {
        let Some(i) = self.calls.asks.iter().position(|a| a.identity == identity) else {
            return;
        };
        let ask = self.calls.asks.remove(i);
        if !accept {
            // Sa demande se répète tant qu'elle est sans réponse : on ne la
            // montre plus.
            self.settings.refused.push(ask.identity);
            let extra = self.settings.refused.len().saturating_sub(REFUSED_KEPT);
            self.settings.refused.drain(..extra);
            self.settings.save();
            return;
        }
        self.toast(
            tf!("{} fait maintenant partie de tes amis.", ask.name),
            false,
        );
        // C'est moi qui accepte : rien à annoncer quand la réponse part.
        self.calls.told.insert(ask.identity.clone());
        self.settings.friends.push(super::settings::Friend {
            identity: ask.identity,
            name: ask.name,
            last_server: String::new(),
            last_server_name: String::new(),
            last_seen: 0,
            rendezvous: ask.rendezvous,
            // Il m'a peut-être ajouté depuis un autre appareil : ma demande
            // lui confirme que c'est réciproque.
            pending: true,
        });
        self.settings.save();
        self.calls.delivered_at = None;
    }

    /// Ajoute un ami à partir de son code, même s'il est hors ligne. La
    /// demande lui est remise dès qu'il est joignable.
    pub(super) fn add_friend_by_code(&mut self, code: zogmate_client::friendcode::FriendCode) {
        if code.identity.eq_ignore_ascii_case(&self.my_identity) {
            self.toast(tr("C'est ton propre code ami."), true);
            return;
        }
        self.settings.refused.retain(|r| *r != code.identity);
        match self
            .settings
            .friends
            .iter_mut()
            .find(|f| f.identity.eq_ignore_ascii_case(&code.identity))
        {
            Some(f) => {
                f.rendezvous = code.rendezvous;
                f.pending = true;
                let name = f.name.clone();
                self.toast(tf!("{} est déjà dans tes amis.", name), false);
            }
            None => {
                self.toast(
                    tf!(
                        "{} est ajouté. Sa demande lui sera remise dès qu'il sera en ligne.",
                        code.name
                    ),
                    false,
                );
                self.calls.asks.retain(|a| a.identity != code.identity);
                self.settings.friends.push(super::settings::Friend {
                    identity: code.identity,
                    name: code.name,
                    last_server: String::new(),
                    last_server_name: String::new(),
                    last_seen: 0,
                    rendezvous: code.rendezvous,
                    pending: true,
                });
            }
        }
        self.settings.save();
        self.calls.delivered_at = None;
    }

    /// Ajoute un ami avec son code court (`Pseudo#CODE`), qu'on se soit déjà
    /// croisés ou non. On le cherche, puis on lui écrit.
    pub(super) fn invite_by_code(&mut self, name: String, code: String) {
        if code == names::code_of(&self.my_identity) {
            self.toast(tr("C'est ton propre code ami."), true);
            return;
        }
        self.settings.refused.retain(|r| names::code_of(r) != code);
        let same = |identity: &str| names::code_of(identity) == code;
        // Il m'a déjà demandé : c'est oui.
        let asked = self.calls.asks.iter().find(|a| same(&a.identity));
        if let Some(identity) = asked.map(|a| a.identity.clone()) {
            self.answer_ask(&identity, true);
            return;
        }
        if let Some(f) = self.settings.friends.iter_mut().find(|f| same(&f.identity)) {
            f.pending |= f.rendezvous.is_empty();
            let name = f.name.clone();
            self.toast(tf!("{} est déjà dans tes amis.", name), false);
        } else {
            let invite = super::settings::Invite { code, name };
            self.toast(
                tf!(
                    "On cherche {}. Ta demande part dès que son application est ouverte.",
                    invite.label()
                ),
                false,
            );
            if !self.settings.invites.iter().any(|i| i.code == invite.code) {
                self.settings.invites.push(invite);
            }
        }
        self.settings.save();
        self.await_friends();
    }

    /// Quelqu'un va sans doute répondre ou m'ajouter : on relève plus souvent.
    pub(super) fn await_friends(&self) {
        if let Some(courier) = &self.calls.courier {
            courier.hurry();
        }
    }

    /// Donne ses consignes au facteur et traite ce qu'il rapporte.
    fn courier_tick(&mut self, ctx: &egui::Context) {
        if self.my_identity.is_empty() {
            return;
        }
        let courier = match &self.calls.courier {
            Some(c) => c,
            None if !self.settings.direct_calls => return,
            None => {
                let ctx = ctx.clone();
                let wake = move || ctx.request_repaint();
                self.calls
                    .courier
                    .insert(Courier::start(net::config_dir(), wake))
            }
        };
        let events = courier.events();
        for event in events {
            match event {
                courier::Event::Found {
                    code,
                    identity,
                    name,
                } => {
                    let waiting = self.settings.invites.len();
                    self.settings.invites.retain(|i| i.code != code);
                    if self.settings.invites.len() == waiting {
                        continue;
                    }
                    // Entre-temps, il a pu m'ajouter de son côté.
                    if self.calls.asks.iter().any(|a| a.identity == identity) {
                        self.answer_ask(&identity, true);
                    } else if !self.settings.friends.iter().any(|f| f.identity == identity) {
                        self.settings.friends.push(super::settings::Friend {
                            identity,
                            name,
                            last_server: String::new(),
                            last_server_name: String::new(),
                            last_seen: 0,
                            rendezvous: String::new(),
                            pending: true,
                        });
                    }
                    self.settings.save();
                }
                courier::Event::Sent(identity) => {
                    let friend = self
                        .settings
                        .friends
                        .iter()
                        .find(|f| f.identity == identity && f.rendezvous.is_empty());
                    if let Some(name) = friend.map(|f| f.name.clone())
                        && self.calls.told.insert(identity)
                    {
                        self.toast(tf!("Demande d'ami envoyée à {}.", name), false);
                    }
                }
                courier::Event::Got(l) => {
                    self.friend_asked(l.from, l.name, l.rendezvous, l.answer);
                }
            }
        }
        let desk = courier::Desk {
            on: self.settings.direct_calls,
            name: self.settings.nickname.trim().to_string(),
            rendezvous: self.settings.rendezvous.clone(),
            wanted: self
                .settings
                .invites
                .iter()
                .map(|i| i.code.clone())
                .collect(),
            pending: self
                .settings
                .friends
                .iter()
                .filter(|f| f.pending)
                .map(|f| f.identity.clone())
                .collect(),
        };
        if let Some(courier) = &self.calls.courier {
            courier.set(desk);
        }
    }

    /// Mon code ami, à donner à quelqu'un pour qu'il m'ajoute.
    pub(super) fn my_friend_code(&self) -> Option<String> {
        let nick = self.settings.nickname.trim();
        (!nick.is_empty() && !self.my_identity.is_empty())
            .then(|| format!("{nick}#{}", names::code_of(&self.my_identity)))
    }

    /// Remet les demandes d'ami en attente à ceux qui sont joignables.
    fn deliver_friend_requests(&mut self, ctx: &egui::Context) {
        let results: Vec<(String, bool)> = match &self.calls.deliveries {
            Some((_, rx)) => rx.try_iter().collect(),
            None => Vec::new(),
        };
        for (identity, delivered) in results {
            self.calls.delivering = self.calls.delivering.saturating_sub(1);
            if !delivered {
                continue;
            }
            if let Some(f) = self
                .settings
                .friends
                .iter_mut()
                .find(|f| f.identity == identity && f.pending)
            {
                f.pending = false;
                let name = f.name.clone();
                self.settings.save();
                if self.calls.told.insert(identity) {
                    self.toast(tf!("Ta demande d'ami est arrivée chez {}.", name), false);
                }
            }
        }
        let nick = self.settings.nickname.trim().to_string();
        if self.calls.delivering > 0
            || nick.is_empty()
            || self.my_identity.is_empty()
            || self
                .calls
                .delivered_at
                .is_some_and(|t| t.elapsed() < DELIVERY_PAUSE)
        {
            return;
        }
        let waiting: Vec<(String, String)> = self
            .settings
            .friends
            .iter()
            .filter(|f| f.pending && f.rendezvous.len() == 40)
            .map(|f| (f.identity.clone(), f.rendezvous.clone()))
            .take(8)
            .collect();
        self.calls.delivered_at = Some(Instant::now());
        if waiting.is_empty() {
            return;
        }
        let tx = self
            .calls
            .deliveries
            .get_or_insert_with(std::sync::mpsc::channel)
            .0
            .clone();
        let ticket = format!(
            "{}{}",
            zogmate_proto::FRIEND_TICKET,
            self.settings.rendezvous
        );
        self.calls.delivering = waiting.len();
        for (identity, rendezvous) in waiting {
            let (tx, ctx, nick, ticket) = (tx.clone(), ctx.clone(), nick.clone(), ticket.clone());
            std::thread::spawn(move || {
                let target = format!("ami:{rendezvous}:{identity}");
                let delivered = zogmate_client::session::ring_blocking(
                    &target,
                    &net::config_dir(),
                    &nick,
                    &ticket,
                )
                .is_ok();
                let _ = tx.send((identity, delivered));
                ctx.request_repaint();
            });
        }
    }

    /// Fait sonner un ami pour qu'il rejoigne l'appel `ticket` (le mien si `None`).
    fn ring_friend(
        &mut self,
        ctx: &egui::Context,
        identity: &str,
        ticket_override: Option<String>,
    ) {
        let Some(friend) = self
            .settings
            .friends
            .iter()
            .find(|f| f.identity == identity)
            .cloned()
        else {
            return;
        };
        let Some(run) = self.calls.running() else {
            return;
        };
        let tx = self
            .calls
            .results
            .get_or_insert_with(std::sync::mpsc::channel)
            .0
            .clone();
        let target = format!("ami:{}:{}", friend.rendezvous, friend.identity);
        let (me, nick) = (
            self.my_identity.clone(),
            self.settings.nickname.trim().to_string(),
        );
        let ctx = ctx.clone();
        self.calls.dialing.retain(|(name, ..)| *name != friend.name);
        self.calls
            .dialing
            .push((friend.name.clone(), Instant::now(), false));
        std::thread::spawn(move || {
            let ticket = ticket_override.unwrap_or_else(|| ticket(&me, &run.addresses()));
            let result =
                zogmate_client::session::ring_blocking(&target, &net::config_dir(), &nick, &ticket);
            let _ = tx.send((friend.name, result.err().map(|e| format!("{e:#}"))));
            ctx.request_repaint();
        });
    }

    /// Appelle un ami, ou l'invite dans l'appel en cours.
    pub(super) fn call_friend(&mut self, ctx: &egui::Context, identity: &str) {
        let Some(friend) = self
            .settings
            .friends
            .iter()
            .find(|f| f.identity == identity)
            .cloned()
        else {
            return;
        };
        if friend.rendezvous.is_empty() {
            // Demande en attente, ou ami d'une ancienne version : on (re)demande.
            if let Some(f) = self
                .settings
                .friends
                .iter_mut()
                .find(|f| f.identity == identity)
                .filter(|f| !f.pending)
            {
                f.pending = true;
                self.settings.save();
            }
            self.await_friends();
            self.toast(
                tf!(
                    "Tu pourras appeler {} dès que son application aura répondu à ta demande \
                     d'ami.",
                    friend.name
                ),
                false,
            );
            return;
        }
        let Some(local) = self.calls.local_address() else {
            let (_, status) = self.calls.status();
            self.toast(tf!("Appels directs indisponibles. {}", status), true);
            return;
        };
        if self.in_call() {
            // Invitation dans l'appel en cours. Si je n'en suis pas l'hôte,
            // je demande d'abord au salon de laisser entrer mon ami.
            let address = self
                .view
                .as_ref()
                .map(|v| v.address.clone())
                .unwrap_or_default();
            let foreign = address.starts_with("appel:");
            if foreign {
                self.send(ClientMsg::Allow {
                    identity: friend.identity.clone(),
                });
            }
            self.toast(tf!("Invitation envoyée à {}…", friend.name), false);
            self.ring_friend(ctx, identity, foreign.then_some(address));
            return;
        }
        if self.view.is_some() {
            self.disconnect();
        }
        self.form_server = local;
        self.form_password.clear();
        self.connect(ctx);
        self.toast(tf!("Appel de {}…", friend.name), false);
        self.ring_friend(ctx, identity, None);
    }

    fn answer_call(&mut self, ctx: &egui::Context) {
        let Some(inc) = self.calls.incoming.take() else {
            return;
        };
        if self.view.is_some() {
            self.disconnect();
        }
        self.form_server = inc.ticket;
        self.form_password.clear();
        self.connect(ctx);
    }

    pub(super) fn ui_call_banner(&mut self, ctx: &egui::Context) {
        let Some(inc) = &self.calls.incoming else {
            return;
        };
        let p = pal();
        let busy = self.view.is_some();
        let (mut answer, mut refuse) = (false, false);
        let friend = self.settings.friends.iter().find(|f| f.name == inc.name);
        let identity = friend.map_or("", |f| f.identity.as_str());
        let face = super::look::Face {
            key: identity,
            ..Default::default()
        };
        let frame = egui::Frame::new()
            .fill(p.chat)
            .corner_radius(26)
            .inner_margin(28)
            .shadow(theme::shadow());
        egui::Modal::new(egui::Id::new("appel"))
            .frame(frame)
            .backdrop_color(theme::veil())
            .show(ctx, |ui| {
                ui.set_width(300.0);
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let size = egui::Vec2::splat(140.0);
                    let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    // Deux ondes qui s'éloignent : ça sonne.
                    let t = ui.input(|i| i.time) as f32;
                    for k in [0.0, 0.5] {
                        let a = if self.settings.calm {
                            k
                        } else {
                            (t * 0.6 + k).fract()
                        };
                        let ring = p.accent.gamma_multiply((1.0 - a) * 0.5);
                        let line = egui::Stroke::new(3.0_f32, ring);
                        ui.painter()
                            .circle_stroke(at.center(), 44.0 + a * 26.0, line);
                    }
                    super::paint_avatar(ui, at.center(), 40.0, &inc.name, face);
                    ui.label(bold(&inc.name, 21.0));
                    ui.label(RichText::new(tr("t'appelle")).size(16.0).color(p.text));
                    let hint = if busy {
                        tr("Répondre te fait quitter le serveur actuel.")
                    } else {
                        tr("Appel direct, chiffré de bout en bout.")
                    };
                    ui.label(RichText::new(hint).color(p.dim).size(14.0));
                    ui.add_space(12.0);
                });
                ui.columns(2, |sides| {
                    refuse = big_round(&mut sides[0], icons::CALL_END, tr("Refuser"), p.red);
                    let label = tr("Répondre");
                    answer = big_round(&mut sides[1], icons::CALL, label, theme::ORANGE);
                });
            });
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
        if answer {
            self.answer_call(ctx);
        }
        if refuse {
            self.calls.incoming = None;
        }
    }
}

/// Un grand bouton rond et son nom dessous.
fn big_round(ui: &mut egui::Ui, icon: &str, label: &str, fill: egui::Color32) -> bool {
    ui.vertical_centered(|ui| {
        let size = egui::Vec2::splat(60.0);
        let (at, r) = ui.allocate_exact_size(size, egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let grow = ui.ctx().animate_bool(r.id, r.hovered());
        ui.painter()
            .circle_filled(at.center(), 28.0 + 2.0 * grow, fill);
        if r.has_focus() {
            let ring = egui::Stroke::new(2.0_f32, pal().strong);
            ui.painter().circle_stroke(at.center(), 33.0, ring);
        }
        icons::paint(ui.painter(), icon, at.center(), 28.0, theme::INK);
        ui.label(bold(label, 14.0));
        r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    })
    .inner
}

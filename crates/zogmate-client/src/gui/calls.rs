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
use super::alerts::{Alert, Go};
use super::dial::{self, Crossing, Dial};
use super::i18n::tr;
use super::icons;
use super::pace;
use super::theme::{self, bold, pal};
use eframe::egui::{self, RichText};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::courier::{self, Courier};
use zogmate_client::net;
use zogmate_client::sounds::{Notice, Sound, ringback};
use zogmate_proto::ClientMsg;
use zogmate_server::config::{ChannelConfig, Config};
use zogmate_server::direct::{self, Direct};
use zogmate_server::names::{self, Published};
use zogmate_server::state::Server;

/// Port préféré du salon (un autre est pris s'il est occupé).
const LOUNGE_PORT: u16 = 9986;
/// Au-delà, on explique pourquoi l'appel n'a pas encore sonné.
const SLOW_CALL: Duration = Duration::from_secs(6);
/// Temps laissé à l'ami que j'appelle et qui m'appelle pour me rejoindre.
const CROSSING_TIME: Duration = Duration::from_secs(4);
/// Les appels reçus et passés sont suivis à ce rythme.
const POLL: Duration = Duration::from_millis(500);
/// D'une tonalité à la suivante, pour celui qui appelle.
const RINGBACK_PAUSE: Duration = Duration::from_secs(3);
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
    identity: String,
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
    /// Ça sonne chez un ami que j'appelle : la tonalité, sa sortie et son
    /// volume, et quand elle s'est fait entendre.
    ringback: Option<(Arc<[f32]>, Option<String>, f32)>,
    toned: Option<Instant>,
}

/// Issue d'une sonnerie envoyée : numéro de l'appel, erreur éventuelle.
type RingResult = (u64, Option<String>);

#[derive(Default)]
pub struct Calls {
    state: Arc<Mutex<LoungeState>>,
    watch: Arc<Mutex<Watch>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    polled: Option<Instant>,
    incoming: Option<Incoming>,
    /// Résultats des sonneries envoyées.
    results: Option<(
        std::sync::mpsc::Sender<RingResult>,
        std::sync::mpsc::Receiver<RingResult>,
    )>,
    /// Demandes d'ami que j'envoie : identité de l'ami, remise ou non.
    deliveries: Option<(
        std::sync::mpsc::Sender<Delivery>,
        std::sync::mpsc::Receiver<Delivery>,
    )>,
    /// Dernière tentative de remise à chaque ami, et combien avant elle.
    tried: HashMap<String, (Instant, u32)>,
    /// Tentatives en cours.
    delivering: usize,
    /// Appels que je passe, jusqu'à la réponse.
    dials: Vec<Dial>,
    /// Numéro du dernier appel passé.
    dialed: u64,
    /// Appels reçus d'un ami qui attend peut-être encore : identité,
    /// invitation, date.
    heard: Vec<(String, String, Instant)>,
    /// Raccrochages en route : rappeler aussitôt les annule.
    farewells: Vec<(String, dial::Phase)>,
    /// La tonalité, calculée au premier appel.
    tone: Option<Arc<[f32]>>,
    /// Porte les demandes d'ami quand on n'a aucun serveur en commun.
    courier: Option<Courier>,
    /// Personnes que je viens d'ajouter : le départ de ma demande sera annoncé.
    fresh: HashSet<String>,
}

/// Issue de la remise d'une demande d'ami : identité de l'ami, remise ou non.
type Delivery = (String, bool);

/// Demandes refusées retenues, les plus récentes.
const REFUSED_KEPT: usize = 200;

/// Attente entre deux tentatives de remise directe d'une demande d'ami : elle
/// double à chaque échec. Le facteur, lui, l'a déposée dans l'annuaire.
const DELIVERY_PAUSE: Duration = Duration::from_secs(90);
const DELIVERY_PAUSE_MAX: Duration = Duration::from_secs(60 * 60);

fn in_waiting(name: &str) -> String {
    tf!(
        "Ta demande d'ami à {} est en attente. Elle arrivera dès que possible.",
        name
    )
}

/// Ce qu'on dit quand j'ajoute quelqu'un qui est déjà dans ma liste.
fn already(f: &super::settings::Friend) -> String {
    if f.awaited() {
        in_waiting(&f.name)
    } else {
        tf!("{} est déjà dans tes amis.", f.name)
    }
}

impl Calls {
    /// Quelqu'un m'appelle en ce moment.
    pub fn ringing(&self) -> bool {
        self.incoming.is_some()
    }

    /// J'attends que quelqu'un réponde.
    pub fn dialing(&self) -> bool {
        !self.dials.is_empty()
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
        let call = rings.iter().any(|r| r.ticket.starts_with("appel:"));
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
        if let Some((data, device, volume)) = w.ringback.clone() {
            if w.toned.is_none_or(|t| t.elapsed() > RINGBACK_PAUSE) {
                w.toned = Some(Instant::now());
                zogmate_client::audio::play_standalone(device, data, volume);
            }
        } else {
            w.toned = None;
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

    /// L'appel où je suis, ou que je suis en train de rejoindre : mon salon,
    /// ou la personne qui l'héberge.
    pub(super) fn call_place(&self) -> Option<String> {
        let address = match &self.view {
            Some(v) => &v.address,
            None if self.connecting => &self.form_server,
            None => return None,
        };
        let mine = Some(address) == self.calls.local_address().as_ref();
        (mine || address.starts_with("appel:")).then(|| dial::host(address).to_string())
    }

    /// Cet ami est-il déjà dans le même appel que moi ?
    fn on_call_with(&self, identity: &str) -> bool {
        let Some(place) = self.call_place() else {
            return false;
        };
        place.eq_ignore_ascii_case(&format!("appel:{identity}"))
            || self.view.as_ref().is_some_and(|v| {
                let mut there = v.clients.values();
                there.any(|c| c.identity.eq_ignore_ascii_case(identity))
            })
    }

    /// Suis-je seul dans mon salon ? Sinon, je ne laisse pas les autres.
    fn waiting_alone(&self) -> bool {
        self.call_place() == self.calls.local_address()
            && self.view.as_ref().is_none_or(|v| v.clients.len() < 2)
    }

    /// Raccroche chez un ami que j'ai fait sonner et que je n'attends plus.
    fn stop_ringing(&mut self, identity: &str) {
        self.tell(identity, zogmate_proto::HANGUP_TICKET);
    }

    /// Refuse l'appel qui sonne, et le dit à celui qui appelle.
    fn refuse_call(&mut self) {
        let Some(inc) = self.calls.incoming.take() else {
            return;
        };
        self.calls.heard.retain(|(who, ..)| *who != inc.identity);
        self.tell(&inc.identity, zogmate_proto::REFUSAL_TICKET);
    }

    /// L'ami que j'appelais refuse. S'il n'y a personne d'autre, l'appel est
    /// fini.
    fn refused(&mut self, identity: &str) {
        let mut dials = self.calls.dials.iter();
        let Some(i) = dials.position(|d| d.identity.eq_ignore_ascii_case(identity)) else {
            return;
        };
        let dial = self.calls.dials.remove(i);
        if self.waiting_alone() && self.calls.dials.is_empty() {
            self.leave_server();
        }
        self.toast_to(tf!("{} a refusé l'appel.", dial.name), false, Go::Friends);
    }

    /// Porte à un ami la fin d'un appel : raccroché, ou refusé.
    fn tell(&mut self, identity: &str, ticket: &'static str) {
        let mut friends = self.settings.friends.iter();
        let Some(friend) = friends.find(|f| f.identity.eq_ignore_ascii_case(identity)) else {
            return;
        };
        let target = format!("ami:{}:{}", friend.rendezvous, friend.identity);
        let nick = self.settings.nickname.trim().to_string();
        let phase = dial::Phase::default();
        self.calls.farewells.retain(|(who, _)| who != identity);
        self.calls
            .farewells
            .push((identity.to_string(), phase.clone()));
        std::thread::spawn(move || {
            let home = net::config_dir();
            let _ =
                zogmate_client::session::ring_if(&target, &home, &nick, ticket, || phase.send());
        });
    }

    /// Suit mes appels : réponse, attente trop longue, abandon.
    fn dials_tick(&mut self, ctx: &egui::Context) {
        let results: Vec<RingResult> = match &self.calls.results {
            Some((_, rx)) => rx.try_iter().collect(),
            None => Vec::new(),
        };
        for (id, error) in results {
            // Un appel abandonné n'a plus rien à dire.
            let Some(i) = self.calls.dials.iter().position(|d| d.id == id) else {
                continue;
            };
            let Some(e) = error else {
                self.calls.dials[i].rung = Some(Instant::now());
                let name = self.calls.dials[i].name.clone();
                self.toast_to(tf!("Ça sonne chez {}…", name), false, Go::Friends);
                continue;
            };
            tracing::info!("appel non abouti : {e}");
            let dial = self.calls.dials.remove(i);
            match dial.theirs {
                Some((ticket, _)) if self.waiting_alone() => self.join_call(ctx, ticket),
                _ => {
                    self.controls.play(Sound::Error);
                    self.toast(tf!("{} : {}", dial.name, super::i18n::te(e)), true);
                }
            }
        }
        // Il devait venir, et ne vient pas : j'y vais.
        let late = |d: &Dial| {
            d.theirs
                .as_ref()
                .is_some_and(|(_, at)| at.elapsed() > CROSSING_TIME)
        };
        if self.waiting_alone()
            && let Some(i) = self.calls.dials.iter().position(late)
            && !self.on_call_with(&self.calls.dials[i].identity)
            && let Some((ticket, _)) = self.calls.dials.remove(i).theirs
        {
            self.join_call(ctx, ticket);
        }
        let place = self.call_place();
        for dial in std::mem::take(&mut self.calls.dials) {
            if self.on_call_with(&dial.identity) {
                dial.phase.drop_it();
            } else if place.as_ref() != Some(&dial.place) {
                // Je suis parti sans attendre.
                if !dial.phase.drop_it() {
                    self.stop_ringing(&dial.identity);
                }
            } else if dial.rung.is_some_and(|t| t.elapsed() > RING_TIME) {
                self.toast_to(tf!("{} ne répond pas.", dial.name), false, Go::Friends);
            } else {
                self.calls.dials.push(dial);
            }
        }
        let mut slow = Vec::new();
        for d in &mut self.calls.dials {
            if !d.told && d.rung.is_none() && d.at.elapsed() > SLOW_CALL {
                d.told = true;
                slow.push(d.name.clone());
            }
        }
        for name in slow {
            self.toast_to(
                tf!(
                    "Une box bloque l'appel avec {}. Zogmate ouvre un passage, cela peut prendre 45 secondes…",
                    name
                ),
                false, Go::Friends);
        }
    }

    /// L'appel entrant s'arrête sans réponse.
    fn missed_call(&mut self) {
        let Some(inc) = self.calls.incoming.take() else {
            return;
        };
        self.controls.play(Sound::Missed);
        let text = tf!("Appel manqué de {}.", inc.name);
        self.alert(Alert::new(Sound::Missed, 0u64, text).to(Go::Friends));
    }

    /// Un ami appelle.
    fn called(&mut self, ctx: &egui::Context, identity: String, ticket: String) {
        let friend = self
            .settings
            .friends
            .iter()
            .find(|f| f.identity.eq_ignore_ascii_case(&identity));
        let Some(name) = friend.map(|f| f.name.clone()) else {
            return;
        };
        // Il rappelle : mon refus de l'appel d'avant ne doit pas couper celui-ci.
        self.calls.farewells.retain(|(who, farewell)| {
            let same = who.eq_ignore_ascii_case(&identity);
            if same {
                farewell.drop_it();
            }
            !same
        });
        let host = dial::host(&ticket).to_string();
        // Le même appel, quel que soit le chemin pour y aller.
        if self.on_call_with(&identity) || self.call_place().as_ref() == Some(&host) {
            return;
        }
        self.calls.heard.retain(|(who, ..)| *who != identity);
        self.calls
            .heard
            .push((identity.clone(), ticket.clone(), Instant::now()));
        // Il m'appelle pendant que je l'appelle : un seul des deux appels reste.
        let his_own = host.eq_ignore_ascii_case(&format!("appel:{identity}"));
        if his_own
            && self.waiting_alone()
            && let Some(i) = self
                .calls
                .dials
                .iter()
                .position(|d| d.identity.eq_ignore_ascii_case(&identity))
        {
            let dropped = self.calls.dials[i].phase.drop_it();
            match dial::crossing(dropped, &self.my_identity, &identity) {
                Crossing::Join => {
                    self.calls.dials.remove(i);
                    self.join_call(ctx, ticket);
                }
                Crossing::Stay => self.calls.dials[i].theirs = Some((ticket, Instant::now())),
            }
            return;
        }
        let text = tf!("{} t'appelle", name);
        self.calls.incoming = Some(Incoming {
            identity,
            name,
            ticket,
            at: Instant::now(),
        });
        // La carte, dans la fenêtre, permet de décrocher.
        if self.alerts_go_out() {
            self.alert(Alert::new(Sound::Ring, 0u64, text));
        }
    }

    pub(super) fn calls_tick(&mut self, ctx: &egui::Context) {
        // Appel entrant : la sonnerie est jouée par le fil du salon.
        if let Some(inc) = &self.calls.incoming {
            if inc.at.elapsed() > RING_TIME {
                self.missed_call();
            }
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        // Trop tôt : on repasse à l'heure. Une image oublie ce que la précédente
        // avait demandé, et l'accueil immobile n'entendrait plus l'appel.
        let polled = self.calls.polled.map_or(POLL, |t| t.elapsed());
        if polled < POLL {
            ctx.request_repaint_after(POLL - polled);
            return;
        }
        self.calls.polled = Some(Instant::now());
        ctx.request_repaint_after(POLL);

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
            if ring.ticket.starts_with("appel:") {
                self.called(ctx, ring.identity, ring.ticket);
            } else if ring.ticket == zogmate_proto::HANGUP_TICKET {
                self.calls.heard.retain(|(who, ..)| *who != ring.identity);
                let incoming = self.calls.incoming.as_ref();
                if incoming.is_some_and(|i| i.identity.eq_ignore_ascii_case(&ring.identity)) {
                    self.missed_call();
                }
            } else if ring.ticket == zogmate_proto::REFUSAL_TICKET {
                self.refused(&ring.identity);
            }
        }
        self.dials_tick(ctx);
        // Retrouvés autrement : son appel n'a plus lieu d'être.
        if let Some(inc) = &self.calls.incoming
            && self.on_call_with(&inc.identity)
        {
            self.calls.incoming = None;
        }
        if self.calls.incoming.is_none() {
            self.calls.quiet();
        }
        // Seul à attendre une réponse : j'entends que ça sonne.
        let waiting = self.waiting_alone() && self.calls.dials.iter().any(|d| d.phase.sent());
        let tone = (waiting && self.settings.sounds).then(|| {
            (
                self.calls.tone.get_or_insert_with(ringback).clone(),
                self.settings.output_device.clone(),
                self.settings.sound_volume,
            )
        });
        if let Ok(mut w) = self.calls.watch.lock() {
            w.ringback = tone;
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
            let accepted = f.rendezvous.is_empty() || f.waiting;
            if f.rendezvous != key || f.pending || f.waiting {
                f.accept(key);
                self.settings.save();
            }
            if !answer && let Some(courier) = &self.calls.courier {
                courier.reply(&identity);
            }
            if accepted {
                self.controls.play(Sound::Accepted);
                self.toast_to(
                    tf!("{} a accepté ta demande d'ami.", name),
                    false,
                    Go::Friends,
                );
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
        if let Some(ask) = (self.settings.asks.iter_mut()).find(|a| a.identity == identity) {
            // La même demande, redéposée : seule sa clé peut avoir changé.
            if ask.rendezvous != key {
                ask.rendezvous = key;
                self.settings.save();
            }
            return;
        }
        if self.settings.asks.len() >= 20 {
            return;
        }
        self.controls.play(Sound::Request);
        let text = tf!("{} veut t'ajouter en ami.", name);
        self.alert(Alert::new(Sound::Request, 0u64, text).to(Go::Friends));
        self.settings.asks.push(super::settings::FriendAsk {
            identity,
            name,
            rendezvous: key,
        });
        self.settings.save();
    }

    /// Réponse à une demande d'ami reçue sans serveur commun.
    pub(super) fn answer_ask(&mut self, identity: &str, accept: bool) {
        let Some(i) = self
            .settings
            .asks
            .iter()
            .position(|a| a.identity == identity)
        else {
            return;
        };
        let ask = self.settings.asks.remove(i);
        if !accept {
            // Sa demande se répète tant qu'elle est sans réponse : on ne la
            // montre plus.
            self.settings.refused.push(ask.identity);
            let extra = self.settings.refused.len().saturating_sub(REFUSED_KEPT);
            self.settings.refused.drain(..extra);
            self.settings.save();
            return;
        }
        self.toast_to(
            tf!("{} fait maintenant partie de tes amis.", ask.name),
            false,
            Go::Friends,
        );
        self.calls.tried.remove(&ask.identity);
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
            waiting: false,
        });
        self.settings.save();
    }

    /// Ajoute un ami à partir de son code, même s'il est hors ligne. La
    /// demande lui est remise dès qu'il est joignable.
    pub(super) fn add_friend_by_code(&mut self, code: zogmate_client::friendcode::FriendCode) {
        if code.identity.eq_ignore_ascii_case(&self.my_identity) {
            self.toast(tr("C'est ton propre code ami."), true);
            return;
        }
        self.settings.refused.retain(|r| *r != code.identity);
        self.calls.tried.remove(&code.identity);
        match self
            .settings
            .friends
            .iter_mut()
            .find(|f| f.identity.eq_ignore_ascii_case(&code.identity))
        {
            Some(f) => {
                f.rendezvous = code.rendezvous;
                f.pending = true;
                let text = already(f);
                self.toast(text, false);
            }
            None => {
                self.toast_to(in_waiting(&code.name), false, Go::Friends);
                self.settings.asks.retain(|a| a.identity != code.identity);
                self.settings.friends.push(super::settings::Friend {
                    identity: code.identity,
                    name: code.name,
                    last_server: String::new(),
                    last_server_name: String::new(),
                    last_seen: 0,
                    rendezvous: code.rendezvous,
                    pending: true,
                    waiting: true,
                });
            }
        }
        self.settings.save();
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
        let asked = self.settings.asks.iter().find(|a| same(&a.identity));
        if let Some(identity) = asked.map(|a| a.identity.clone()) {
            self.answer_ask(&identity, true);
            return;
        }
        if let Some(f) = self.settings.friends.iter_mut().find(|f| same(&f.identity)) {
            f.pending |= f.rendezvous.is_empty();
            let text = already(f);
            self.toast(text, false);
        } else {
            let invite = super::settings::Invite { code, name };
            self.toast_to(
                tf!(
                    "On cherche {}. Ta demande part dès que son application est ouverte.",
                    invite.label()
                ),
                false,
                Go::Friends,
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
                    if self.settings.asks.iter().any(|a| a.identity == identity) {
                        self.answer_ask(&identity, true);
                    } else if !self.settings.friends.iter().any(|f| f.identity == identity) {
                        self.calls.fresh.insert(identity.clone());
                        self.settings.friends.push(super::settings::Friend {
                            identity,
                            name,
                            last_server: String::new(),
                            last_server_name: String::new(),
                            last_seen: 0,
                            rendezvous: String::new(),
                            pending: true,
                            waiting: true,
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
                        && self.calls.fresh.remove(&identity)
                    {
                        self.toast_to(tf!("Demande d'ami envoyée à {}.", name), false, Go::Friends);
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
                let (name, waiting) = (f.name.clone(), f.waiting);
                self.settings.save();
                if waiting {
                    self.toast_to(
                        tf!("Ta demande d'ami est arrivée chez {}.", name),
                        false,
                        Go::Friends,
                    );
                }
            }
        }
        let nick = self.settings.nickname.trim().to_string();
        if self.calls.delivering > 0 || nick.is_empty() || self.my_identity.is_empty() {
            return;
        }
        let tried = &mut self.calls.tried;
        let due = |identity: &String| {
            tried.get(identity).is_none_or(|(at, tries)| {
                at.elapsed() >= courier::spaced(DELIVERY_PAUSE, *tries, DELIVERY_PAUSE_MAX)
            })
        };
        let waiting: Vec<(String, String)> = self
            .settings
            .friends
            .iter()
            .filter(|f| f.pending && f.rendezvous.len() == 40 && due(&f.identity))
            .map(|f| (f.identity.clone(), f.rendezvous.clone()))
            .take(8)
            .collect();
        if waiting.is_empty() {
            return;
        }
        for (identity, _) in &waiting {
            let tries = tried.get(identity).map_or(0, |(_, tries)| tries + 1);
            tried.insert(identity.clone(), (Instant::now(), tries));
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
        self.calls.farewells.retain(|(who, farewell)| {
            let same = who.eq_ignore_ascii_case(&friend.identity);
            if same {
                farewell.drop_it();
            }
            !same
        });
        self.calls.dialed += 1;
        let id = self.calls.dialed;
        let phase = dial::Phase::default();
        self.calls.dials.push(Dial {
            id,
            identity: friend.identity.clone(),
            name: friend.name.clone(),
            place: self.call_place().unwrap_or_default(),
            at: Instant::now(),
            told: false,
            rung: None,
            theirs: None,
            phase: phase.clone(),
        });
        std::thread::spawn(move || {
            let ticket = ticket_override.unwrap_or_else(|| ticket(&me, &run.addresses()));
            let home = net::config_dir();
            let result =
                zogmate_client::session::ring_if(&target, &home, &nick, &ticket, || phase.send());
            let _ = tx.send((id, result.err().map(|e| format!("{e:#}"))));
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
            self.toast_to(
                tf!(
                    "Tu pourras appeler {} dès que son application aura répondu à ta demande \
                     d'ami.",
                    friend.name
                ),
                false,
                Go::Friends,
            );
            return;
        }
        // Il m'appelle déjà : appeler, c'est décrocher.
        let incoming = self.calls.incoming.as_ref();
        if incoming.is_some_and(|i| i.identity.eq_ignore_ascii_case(identity)) {
            self.answer_call(ctx);
            return;
        }
        if self.on_call_with(identity) {
            return;
        }
        // Appel refusé ou pas entendu, mais il attend encore : je le rejoins.
        self.calls.heard.retain(|(.., at)| at.elapsed() < RING_TIME);
        let mut heard = self.calls.heard.iter();
        let waiting = heard.position(|(who, ..)| who.eq_ignore_ascii_case(identity));
        if !self.in_call()
            && let Some(i) = waiting
        {
            let (_, ticket, _) = self.calls.heard.remove(i);
            self.join_call(ctx, ticket);
            return;
        }
        if self.calls.dials.iter().any(|d| d.identity == identity) {
            self.toast_to(tf!("Appel de {}…", friend.name), false, Go::Friends);
            return;
        }
        let Some(local) = self.calls.local_address() else {
            let (_, status) = self.calls.status();
            self.toast_to(
                tf!("Appels directs indisponibles. {}", status),
                true,
                Go::Settings(super::prefs::CONTACTS),
            );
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
            self.toast_to(
                tf!("Invitation envoyée à {}…", friend.name),
                false,
                Go::Friends,
            );
            self.ring_friend(ctx, identity, foreign.then_some(address));
            return;
        }
        self.make_way();
        self.form_server = local;
        self.form_password.clear();
        self.connect(ctx);
        self.toast_to(tf!("Appel de {}…", friend.name), false, Go::Friends);
        self.ring_friend(ctx, identity, None);
    }

    fn answer_call(&mut self, ctx: &egui::Context) {
        let Some(inc) = self.calls.incoming.take() else {
            return;
        };
        self.calls.heard.retain(|(who, ..)| *who != inc.identity);
        // Lui aussi, je l'appelais peut-être : je viens, plus la peine.
        self.calls.dials.retain(|d| {
            let same = d.identity.eq_ignore_ascii_case(&inc.identity);
            if same {
                d.phase.drop_it();
            }
            !same
        });
        self.join_call(ctx, inc.ticket);
    }

    fn join_call(&mut self, ctx: &egui::Context, ticket: String) {
        self.make_way();
        self.form_server = ticket;
        self.form_password.clear();
        self.connect(ctx);
    }

    pub(super) fn ui_call_banner(&mut self, ctx: &egui::Context) {
        let Some(inc) = &self.calls.incoming else {
            return;
        };
        let p = pal();
        let (call, busy) = (self.in_call(), self.view.is_some());
        let (mut answer, mut refuse) = (false, false);
        let identity = inc.identity.as_str();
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
                    let t = pace::clock(ui.ctx());
                    for k in [0.0, 0.5] {
                        let a = if self.settings.still() {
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
                    let hint = if call {
                        tr("Répondre raccroche l'appel en cours.")
                    } else if busy {
                        tr("Tu restes sur le serveur, micro et son coupés.")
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
        pace::animate(ctx, pace::REST);
        if answer {
            self.answer_call(ctx);
        }
        if refuse {
            self.refuse_call();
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

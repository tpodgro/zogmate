//! Le serveur mis de côté le temps d'un appel direct.
//!
//! La connexion reste ouverte : on garde sa place dans son canal, où les
//! autres nous voient micro et son coupés. L'appel prend le micro, la sortie
//! et l'écran ; en raccrochant, on retrouve le serveur, et ce qui s'y est
//! passé entre-temps.

use super::alerts::Alert;
use super::i18n::te;
use super::{App, Page, ServerView, Transfer};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use zogmate_client::session::{Command, Event, Session};
use zogmate_client::sounds::Sound;
use zogmate_proto::{ChannelId, ChatTarget, ClientMsg, ServerMsg};

/// Un signe de vie avant que le serveur nous croie endormi, et nous déplace
/// ou nous renvoie : on est en appel, pas absent.
const AWAKE: Duration = Duration::from_secs(4 * 60);
/// Seul dans l'appel depuis ce temps, c'est qu'il est fini.
const OVER: Duration = Duration::from_secs(2);

const HUSHED: ClientMsg = ClientMsg::SetState {
    muted: true,
    deafened: true,
};

pub(super) struct Aside {
    session: Session,
    view: ServerView,
    password: String,
    channel_passwords: HashMap<ChannelId, String>,
    rules_due: Option<(String, String)>,
    keep: super::keep::Book,
    play: super::games::Play,
    transfers: BTreeMap<u64, Transfer>,
    downloads: HashMap<PathBuf, super::Purpose>,
    /// Le micro coupé pour lui-même (voir `Controls::mic_cut`).
    muted: bool,
    deafened: bool,
    /// Partages que je regardais, par identité.
    watched: Vec<String>,
    /// Ce qui s'est passé depuis, à rattraper en revenant.
    missed: Vec<Event>,
    awake: Instant,
    /// Seul dans l'appel depuis.
    alone: Option<Instant>,
    flag: Arc<AtomicBool>,
}

impl Aside {
    pub fn address(&self) -> &str {
        &self.view.address
    }

    pub fn name(&self) -> &str {
        &self.view.name
    }

    /// À dire pendant l'appel : le son et le texte. Le reste attend.
    fn news(&self, msg: &ServerMsg) -> Option<Alert> {
        let v = &self.view;
        match msg {
            ServerMsg::Chat(m) if m.from != v.me => match &m.target {
                ChatTarget::Client(_) => {
                    let text = tf!("{} t'a écrit en privé sur {}.", m.from_name, v.name);
                    Some(Alert::new(Sound::Private, m.id, text))
                }
                _ if v.mentions_me(&m.text) => {
                    let text = tf!("{} t'a tagué sur {}.", m.from_name, v.name);
                    Some(Alert::new(Sound::Mention, m.id, text))
                }
                _ => None,
            },
            ServerMsg::Mentioned { id, from_name, .. } => {
                let text = tf!("{} t'a tagué sur {}.", from_name, v.name);
                Some(Alert::new(Sound::Mention, *id, text))
            }
            _ => None,
        }
    }
}

impl App {
    /// Un appel commence : libère la place. Le serveur où je suis passe de
    /// côté ; tout le reste (un autre appel, une connexion en cours) s'arrête.
    pub(super) fn make_way(&mut self) {
        let here = self.trial.is_none() && self.resume.is_none() && !self.in_call();
        if here && self.session.is_some() && self.view.is_some() {
            self.step_aside();
        } else if self.view.is_some() || self.connecting {
            self.disconnect();
        }
    }

    fn step_aside(&mut self) {
        let (Some(session), Some(mut view)) = (self.session.take(), self.view.take()) else {
            return;
        };
        self.keys.attach(None);
        let mut watched = Vec::new();
        for id in view.watching.drain() {
            session.send(Command::Unwatch(id));
            watched.extend(view.clients.get(&id).map(|c| c.identity.clone()));
        }
        if std::mem::take(&mut view.sharing) {
            session.send(Command::StopShare);
        }
        self.controls.live.store(false, Ordering::Relaxed);
        session.msg(HUSHED);
        session.step_aside();
        for set in [&self.controls.speaking, &self.controls.share_sound] {
            if let Ok(mut set) = set.lock() {
                set.clear();
            }
        }
        if let Ok(mut whispers) = self.controls.whispers_in.lock() {
            whispers.clear();
        }
        let flag: Arc<AtomicBool> = std::mem::take(&mut self.beside);
        self.overlay.swap(&flag, true);
        let text = tf!(
            "Tu restes sur {}, micro et son coupés le temps de l'appel.",
            view.name
        );
        self.aside = Some(Box::new(Aside {
            session,
            view,
            password: self.form_password.clone(),
            channel_passwords: std::mem::take(&mut self.channel_passwords),
            rules_due: self.rules_due.take(),
            keep: std::mem::take(&mut self.keep),
            play: self.play.put_aside(),
            transfers: std::mem::take(&mut self.transfers),
            downloads: std::mem::take(&mut self.downloads),
            muted: self.controls.mic_cut(),
            deafened: self.controls.deafened.load(Ordering::Relaxed),
            watched,
            missed: Vec::new(),
            awake: Instant::now(),
            alone: None,
            flag,
        }));
        self.desk = None;
        self.room = None;
        // Efface de l'écran ce qui venait de ce serveur.
        self.disconnect();
        self.toast(text, false);
    }

    /// Retrouve le serveur mis de côté.
    pub(super) fn step_back(&mut self) {
        let Some(a) = self.aside.take() else { return };
        let a = *a;
        let (controls, v) = (self.controls.clone(), &a.view);
        // Coupé d'un côté ou de l'autre : le micro ne se rouvre pas tout seul.
        let deafened = controls.deafened.load(Ordering::Relaxed);
        controls.set_cut(controls.mic_cut() || a.muted, deafened || a.deafened);
        controls.no_on_air.store(v.protocol < 22, Ordering::Relaxed);
        controls
            .held
            .store(a.rules_due.is_some(), Ordering::Relaxed);
        for c in v.clients.values() {
            self.restore_volume(c.id, &c.identity);
        }
        self.form_server = v.address.clone();
        self.form_password = a.password;
        self.channel_passwords = a.channel_passwords;
        self.rules_due = a.rules_due;
        self.keep = a.keep;
        self.play.take_back(a.play);
        self.transfers = a.transfers;
        self.downloads = a.downloads;
        self.overlay.swap(&a.flag, false);
        self.beside = a.flag;
        a.session.step_back();
        self.keys.attach(Some(&a.session));
        self.session = Some(a.session);
        self.view = Some(a.view);
        self.page = Page::Server;
        // Ce qu'on a manqué s'affiche sans rien faire sonner.
        controls.catching_up.store(true, Ordering::Relaxed);
        for event in a.missed {
            self.handle_event(event);
        }
        controls.catching_up.store(false, Ordering::Relaxed);
        self.stage
            .missed
            .extend(a.watched.into_iter().map(|who| (who, Instant::now())));
        if self.session.is_some() {
            self.sync_state();
        }
    }

    /// À chaque image : écoute le serveur mis de côté, raccroche quand l'autre
    /// est parti, et revient quand l'appel est fini.
    pub(super) fn aside_tick(&mut self) {
        let Some(a) = &mut self.aside else { return };
        if a.awake.elapsed() > AWAKE {
            a.awake = Instant::now();
            a.session.msg(HUSHED);
        }
        let (mut alerts, mut pokes) = (Vec::new(), Vec::new());
        let mut lost = None;
        for event in a.session.events.try_iter() {
            match &event {
                Event::Server(ServerMsg::Poke {
                    from,
                    message,
                    voice,
                }) => {
                    // Il n'attend pas la fin de l'appel.
                    let blocked = &self.settings.blocked;
                    if let Some(c) = a.view.clients.get(from)
                        && blocked.get(&c.identity).is_none_or(|b| !b.pokes)
                    {
                        pokes.push((c.nickname.clone(), message.clone(), *voice));
                    }
                    continue;
                }
                Event::Server(msg) => alerts.extend(a.news(msg)),
                Event::Disconnected { reason, .. } => lost = Some(reason.clone()),
                _ => {}
            }
            a.missed.push(event);
        }
        let name = a.view.name.clone();
        for alert in alerts {
            self.controls.play(alert.key.0);
            self.alert(alert);
        }
        for (who, message, voice) in pokes {
            self.receive_poke(None, who, message, voice, 0);
        }
        if let Some(reason) = lost {
            let text = tf!(
                "Connexion à {} perdue pendant l'appel : {}",
                name,
                te(&reason)
            );
            self.toast(text, true);
        }
        let there = self.view.as_ref().map_or(0, |v| v.clients.len());
        let alone = self.view.is_some() && there < 2 && !self.calls.dialing();
        if let Some(a) = &mut self.aside {
            if !alone {
                a.alone = None;
            } else if a.alone.get_or_insert_with(Instant::now).elapsed() > OVER {
                self.leave_server();
            } else {
                self.ctx.request_repaint_after(OVER);
            }
        }
        // Plus d'appel, et on ne va nulle part ailleurs.
        if self.view.is_none() && self.session.is_none() && !self.connecting {
            // L'appel n'a pas abouti : l'accueil, qui le dirait, ne s'affiche pas.
            if let Some(problem) = self.connect_error.take() {
                self.toast(problem.text, true);
            }
            self.step_back();
        }
    }
}

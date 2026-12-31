//! Touches pour parler, chuchoter et agir (couper le micro, le son…) : surveillance (même fenêtre en
//! arrière-plan sous Windows), choix d'une touche, une touche par personne.
use super::alerts::Go;
use crate::form;
use crate::i18n::tr;
use crate::overlay::Overlay;
use crate::settings::WhisperKey;
use crate::theme::pal;
use crate::{App, Dialog, emoji, icons, ptt};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use zogmate_client::audio::{self, Controls, TransmitMode};
use zogmate_client::session::{self, Command, Session};
use zogmate_client::sounds::Sound;
use zogmate_proto::{ClientId, ClientMsg};

/// Hauteur d'une ligne de réglage : celle de ses boutons, pour centrer le texte.
const KEY: f32 = 330.0;

/// Ce qu'un raccourci peut faire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Mute,
    Deafen,
    Share,
    Louder,
    Quieter,
    Window,
    Overlay,
}

impl Act {
    pub const ALL: [Act; 7] = [
        Act::Mute,
        Act::Deafen,
        Act::Share,
        Act::Louder,
        Act::Quieter,
        Act::Window,
        Act::Overlay,
    ];

    /// Nom dans le fichier de réglages.
    pub fn id(self) -> &'static str {
        match self {
            Act::Mute => "micro",
            Act::Deafen => "son",
            Act::Share => "partage",
            Act::Louder => "volume-plus",
            Act::Quieter => "volume-moins",
            Act::Window => "fenetre",
            Act::Overlay => "overlay",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Act::Mute => icons::MIC,
            Act::Deafen => icons::HEADSET,
            Act::Share => icons::SCREEN,
            Act::Louder | Act::Quieter => icons::VOLUME,
            Act::Window => icons::OPEN,
            Act::Overlay => icons::EYE,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Act::Mute => tr("Couper ou réactiver le micro"),
            Act::Deafen => tr("Couper ou réactiver le son"),
            Act::Share => tr("Partager l'écran, ou arrêter"),
            Act::Louder => tr("Monter le volume général"),
            Act::Quieter => tr("Baisser le volume général"),
            Act::Window => tr("Afficher ou réduire Zogmate"),
            Act::Overlay => tr("Afficher ou masquer l'overlay"),
        }
    }
}

/// Ce que l'interface dit au fil qui surveille les touches.
#[derive(Default)]
struct Shared {
    ptt: AtomicU32,
    reply: AtomicU32,
    /// Touches pour chuchoter, et à qui. Les premières l'emportent.
    whisper: Mutex<Vec<(u32, ClientId)>>,
    /// Ceux qui n'entendraient pas mon chuchotement en ce moment. Rien hors d'un
    /// serveur, ou pendant qu'on choisit une touche.
    deaf: Mutex<Option<HashSet<ClientId>>>,
    /// Raccourcis des fonctions, et leur rang dans [`Act::ALL`] plus un.
    acts: Mutex<Vec<(u32, u32)>>,
    /// Fonctions demandées, que l'interface doit encore exécuter.
    asked: Mutex<Vec<Act>>,
    link: Mutex<Option<UnboundedSender<Command>>>,
    /// Le serveur veut savoir si l'on se sert de l'ordinateur.
    report: AtomicBool,
}

impl Shared {
    /// Aucune touche ni aucun raccourci n'est choisi.
    fn idle(&self) -> bool {
        let none = |key: &AtomicU32| key.load(Ordering::Relaxed) == 0;
        none(&self.ptt)
            && none(&self.reply)
            && self.whisper.lock().is_ok_and(|w| w.is_empty())
            && self.acts.lock().is_ok_and(|a| a.is_empty())
    }

    /// Chuchoter à cette personne ne servirait à rien. Quand on ne la voit pas, le
    /// serveur ne dit pas si elle est là : on n'en sait rien, et on se tait.
    fn fails(&self, want: ClientId) -> bool {
        let deaf = self.deaf.lock();
        deaf.is_ok_and(|d| {
            d.as_ref()
                .is_some_and(|d| want == audio::NOBODY || d.contains(&want))
        })
    }
}

/// À quoi servira la touche qu'on est en train de choisir.
#[derive(Clone, PartialEq)]
pub enum Purpose {
    Talk,
    Act(Act),
    /// Chuchoter à la dernière personne qui m'a chuchoté.
    Reply,
    Person {
        identity: String,
        name: String,
    },
}

struct Capture {
    purpose: Purpose,
    /// Touches déjà enfoncées quand on a commencé : elles ne comptent pas tant
    /// qu'elles n'ont pas été relâchées. Windows en croit parfois une tenue
    /// alors qu'elle ne l'est plus, et elle serait choisie d'office.
    held: Vec<u32>,
    /// Touches déjà retenues : le choix est fait quand on en relâche une.
    taken: Vec<u32>,
}

enum Caught {
    Key(u32),
    Cancel,
}

impl Capture {
    fn catch(&mut self, down: &[u32]) -> Option<Caught> {
        self.held.retain(|k| down.contains(k));
        let mut fresh = down.to_vec();
        fresh.retain(|k| !self.held.contains(k));
        // Alt Gr enfonce aussi Ctrl gauche.
        if fresh.contains(&0xA5) {
            fresh.retain(|k| *k != 0xA2);
            self.taken.retain(|k| *k != 0xA2);
        }
        if fresh.contains(&0x1B) {
            return Some(Caught::Cancel);
        }
        if self.taken.iter().any(|k| !fresh.contains(k)) {
            return Some(Caught::Key(ptt::combo(&self.taken)));
        }
        for k in fresh {
            if self.taken.len() < ptt::MOST && !self.taken.contains(&k) {
                self.taken.push(k);
            }
        }
        None
    }
}

pub struct Keys {
    shared: Arc<Shared>,
    capture: Option<Capture>,
}

impl Keys {
    pub fn start(controls: Arc<Controls>, overlay: Overlay, ptt: u32, ctx: egui::Context) -> Self {
        let shared = Arc::new(Shared::default());
        shared.ptt.store(ptt, Ordering::Relaxed);
        let watched = shared.clone();
        std::thread::spawn(move || watch(&controls, &overlay, &watched, &ctx));
        Self {
            shared,
            capture: None,
        }
    }

    pub fn set_ptt(&self, key: u32) {
        self.shared.ptt.store(key, Ordering::Relaxed);
    }

    pub fn attach(&self, session: Option<&Session>) {
        if let Ok(mut link) = self.shared.link.lock() {
            *link = session.map(Session::sender);
        }
        self.shared.report.store(false, Ordering::Relaxed);
    }

    pub fn capturing(&self) -> bool {
        self.capture.is_some()
    }

    pub fn choose(&mut self, purpose: Purpose) {
        self.capture = Some(Capture {
            purpose,
            held: ptt::all_down(),
            taken: Vec::new(),
        });
    }

    /// Touches retenues jusqu'ici, à montrer pendant le choix.
    fn so_far(&self) -> Option<String> {
        let taken = &self.capture.as_ref()?.taken;
        (!taken.is_empty()).then(|| ptt::combo_name(ptt::combo(taken)))
    }

    pub fn cancel(&mut self) {
        self.capture = None;
    }
}

/// Quel raccourci est tenu en ce moment.
#[derive(Default)]
struct Held {
    /// Touches vues relâchées. Celle que Windows croit tenue depuis le début
    /// n'y est pas, et ne ferait que chuchoter.
    free: HashSet<u32>,
    active: Option<u32>,
}

impl Held {
    /// À qui chuchoter (0 = à personne). Le raccourci le plus long l'emporte,
    /// et relâcher une touche sur deux ne fait pas passer à une autre personne.
    fn step(&mut self, keys: &[(u32, ClientId)], down: impl Fn(u32) -> bool) -> ClientId {
        let all: HashSet<u32> = keys.iter().flat_map(|(k, _)| ptt::parts(*k)).collect();
        self.free.retain(|k| all.contains(k));
        self.free.extend(all.iter().copied().filter(|k| !down(*k)));
        if let Some(combo) = self.active
            && !ptt::parts(combo).all(&down)
        {
            for k in ptt::parts(combo).filter(|k| down(*k)) {
                self.free.remove(&k);
            }
            self.active = None;
        }
        let mut best: Option<(u32, ClientId)> = None;
        for &(combo, id) in keys {
            let len = ptt::parts(combo).count();
            let on = len > 0 && ptt::parts(combo).all(|k| down(k) && self.free.contains(&k));
            let kept = best.is_none_or(|(b, _)| len > ptt::parts(b).count());
            if on && kept {
                best = Some((combo, id));
            }
        }
        self.active = best.map(|(combo, _)| combo);
        best.map_or(0, |(_, id)| id)
    }
}

/// Coupe le micro ou le son sans attendre l'interface : la fenêtre peut être
/// réduite. Le reste lui est confié.
fn act(controls: &Controls, shared: &Shared, link: &UnboundedSender<Command>, act: Act) {
    match act {
        Act::Mute => controls.toggle_muted(),
        Act::Deafen => controls.toggle_deafened(),
        _ => {
            if let Ok(mut asked) = shared.asked.lock() {
                asked.push(act);
            }
            return;
        }
    }
    let _ = link.send(Command::Send(state_of(controls)));
}

pub fn state_of(controls: &Controls) -> ClientMsg {
    // Devant le règlement, les autres me voient micro et son coupés.
    let held = controls.held.load(Ordering::Relaxed);
    ClientMsg::SetState {
        muted: held || controls.muted.load(Ordering::Relaxed),
        deafened: held || controls.deafened.load(Ordering::Relaxed),
    }
}

/// Le raccourci n'est-il fait que de touches qui écrivent ? En pleine frappe
/// d'un message, il ne doit alors rien déclencher.
fn writes(combo: u32) -> bool {
    ptt::parts(combo).all(|k| {
        matches!(k, 0x08 | 0x0D | 0x10 | 0x20..=0x28 | 0x2E | 0x30..=0x5A | 0x60..=0x6F
            | 0xA0 | 0xA1 | 0xBA..=0xE2)
    })
}

/// À qui cette touche chuchote déjà, si ce choix la lui prenait. La touche pour
/// parler passe avant : partagée, elle ouvrirait le micro à tout le canal.
fn holder<'a>(keys: &'a [WhisperKey], purpose: &Purpose, key: u32) -> Option<&'a str> {
    let mine = |k: &WhisperKey| match purpose {
        Purpose::Talk => true,
        Purpose::Person { identity, .. } => k.identity == *identity,
        _ => false,
    };
    let other = keys.iter().find(|k| k.key == key && !mine(k))?;
    Some(&other.name)
}

fn watch(controls: &Controls, overlay: &Overlay, shared: &Shared, ctx: &egui::Context) {
    let mut last = 0;
    let mut last_act = 0;
    let mut held_acts = Held::default();
    let mut held = Held::default();
    let mut reported = Instant::now();
    let mut failed = false;
    loop {
        // Sans aucune touche choisie, il n'y a rien à guetter d'aussi près.
        let nap = if shared.idle() { 100 } else { 10 };
        std::thread::sleep(Duration::from_millis(nap));
        let ptt = shared.ptt.load(Ordering::Relaxed);
        controls.ptt_down.store(ptt::held(ptt), Ordering::Relaxed);
        let mut keys = shared.whisper.lock().map_or(Vec::new(), |k| k.clone());
        let reply = shared.reply.load(Ordering::Relaxed);
        // Personne à qui répondre : la voix ne part pas pour autant au canal.
        let last_in = Some(controls.whisper.last_in()).filter(|&id| id != 0);
        keys.push((reply, last_in.unwrap_or(audio::NOBODY)));
        // Ctrl + F5 pour une fonction ne chuchote pas à qui a F5, et l'inverse.
        let mut acts = shared.acts.lock().map_or(Vec::new(), |a| a.clone());
        let known = acts.len();
        acts.extend(keys.iter().map(|(combo, _)| (*combo, 0)));
        keys.extend(acts[..known].iter().map(|(combo, _)| (*combo, 0)));
        let now = held_acts.step(&acts, ptt::is_down);
        if now != std::mem::replace(&mut last_act, now)
            && let Some(what) = Act::ALL.get((now as usize).wrapping_sub(1))
        {
            let link = shared.link.lock().ok().and_then(|l| l.clone());
            match link {
                _ if *what == Act::Overlay => overlay.flip(),
                Some(link) => act(controls, shared, &link, *what),
                None if *what == Act::Window => {
                    if let Ok(mut asked) = shared.asked.lock() {
                        asked.push(*what);
                    }
                }
                None => {}
            }
            ctx.request_repaint();
        }
        let want = held.step(&keys, ptt::is_down);
        // Le dit une fois par appui, ou dès que la personne cesse d'entendre.
        let fails = shared.fails(want);
        if fails && (want != last || !failed) {
            controls.play(Sound::WhisperFailed);
        }
        failed = fails;
        let report = shared.report.load(Ordering::Relaxed)
            && reported.elapsed() > Duration::from_secs(45)
            && ptt::idle() < Duration::from_secs(45);
        if want == last && !report {
            continue;
        }
        let link = shared.link.lock().ok().and_then(|l| l.clone());
        if want != last {
            last = want;
            // D'abord à qui, ensuite « je chuchote » : rien ne part avant la
            // réponse du serveur.
            if let Some(link) = &link
                && want != 0
                && want != audio::NOBODY
            {
                session::whisper(controls, link, Some(want));
            }
            controls.whisper.want(want);
        }
        if report {
            reported = Instant::now();
            if let Some(link) = &link {
                let _ = link.send(Command::Send(ClientMsg::Active));
            }
        }
    }
}

impl App {
    /// À chaque image : dit au fil des touches qui est là, et attend la touche
    /// qu'on est en train de choisir.
    pub fn keys_tick(&mut self, ctx: &egui::Context) {
        ptt::feed(ctx);
        let mut keys: Vec<(u32, ClientId)> = Vec::new();
        let mut report = false;
        let mut deaf = None;
        if let Some(v) = &self.view {
            report = true;
            if !self.keys.capturing() {
                let shut = v.clients.values().filter(|c| v.no_whisper(c).is_some());
                deaf = Some(shut.map(|c| c.id).collect());
            }
            for k in &self.settings.whisper_keys {
                let there = v
                    .clients
                    .values()
                    .find(|c| c.identity == k.identity && c.id != v.me);
                // Qu'on ne voit pas : peut-être dans un canal privé, seul le
                // serveur le sait. Un serveur plus ancien ne sait pas faire : la
                // touche coupe le micro, au lieu de laisser partir au canal ce qui
                // ne lui était pas destiné.
                let id = match there {
                    Some(c) => c.id,
                    None if v.no_whispers.is_some() => self.controls.whisper.away(&k.identity),
                    None => audio::NOBODY,
                };
                keys.push((k.key, id));
            }
        }
        let shared = &self.keys.shared;
        shared.report.store(report, Ordering::Relaxed);
        shared
            .reply
            .store(self.settings.reply_key, Ordering::Relaxed);
        if let Ok(mut known) = self.keys.shared.deaf.lock()
            && *known != deaf
        {
            *known = deaf;
        }
        if let Ok(mut known) = self.keys.shared.whisper.lock()
            && *known != keys
        {
            *known = keys;
        }

        // Rien ne se déclenche pendant qu'on choisit une touche.
        let writing = self.focused && ctx.wants_keyboard_input();
        let mut acts: Vec<(u32, u32)> = Vec::new();
        if !self.keys.capturing() {
            for (i, act) in Act::ALL.iter().enumerate() {
                let key = self.settings.shortcut(*act);
                if key != 0 && !(writing && writes(key)) {
                    acts.push((key, i as u32 + 1));
                }
            }
        }
        if let Ok(mut known) = self.keys.shared.acts.lock()
            && *known != acts
        {
            *known = acts;
        }
        let asked = self.keys.shared.asked.lock();
        let asked = asked.map_or(Vec::new(), |mut a| std::mem::take(&mut *a));
        for act in asked {
            self.run_shortcut(ctx, act);
        }

        // La fenêtre qui demandait une touche a été fermée.
        if !self.settings_open && !matches!(self.dialog, Dialog::WhisperKey { .. }) {
            self.keys.cancel();
        }
        let Some(capture) = &mut self.keys.capture else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(10));
        let caught = capture.catch(&ptt::all_down());
        let Some(caught) = caught else { return };
        let Some(capture) = self.keys.capture.take() else {
            return;
        };
        if let Caught::Key(key) = caught {
            self.assign_key(capture.purpose, key);
        }
    }

    /// Fonctions que le fil des touches ne peut pas faire seul.
    fn run_shortcut(&mut self, ctx: &egui::Context, act: Act) {
        match act {
            Act::Share => {
                self.apply(crate::Action::ToggleShare);
                // Il faut choisir quoi partager : la fenêtre passe devant.
                if self.view.as_ref().is_some_and(|v| !v.sharing) {
                    self.come_forward(ctx);
                }
            }
            Act::Louder | Act::Quieter => {
                let step = if act == Act::Louder { 0.1 } else { -0.1 };
                let volume = (self.settings.volume + step).clamp(0.0, 2.0);
                self.settings.volume = (volume * 20.0).round() / 20.0;
                self.controls.set_volume(self.settings.volume);
                self.settings.save();
                let percent = (self.settings.volume * 100.0).round() as i32;
                self.toasts.retain(|t| !t.volume);
                self.toast(tf!("Volume général : {} %", percent), false);
                if let Some(t) = self.toasts.last_mut() {
                    t.go = Some(Go::Settings(super::prefs::VOICE));
                    t.volume = true;
                }
            }
            Act::Window => {
                if self.focused {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                } else {
                    self.come_forward(ctx);
                }
            }
            Act::Mute | Act::Deafen | Act::Overlay => {}
        }
    }

    /// Infobulle d'un bouton, avec son raccourci s'il en a un.
    pub fn with_shortcut(&self, tip: &str, act: Act) -> String {
        match self.settings.shortcut(act) {
            0 => tip.to_string(),
            key => format!("{tip} ({})", ptt::combo_name(key)),
        }
    }

    fn assign_key(&mut self, purpose: Purpose, key: u32) {
        let s = &mut self.settings;
        let talk = s.mode == TransmitMode::PushToTalk && ptt::includes(key, s.ptt_key);
        if purpose != Purpose::Talk && talk {
            self.toast_to(
                tr("Cette touche sert déjà à parler : choisis-en une autre."),
                true,
                Go::Settings(super::prefs::KEYS),
            );
            return;
        }
        // La touche d'une personne ne passe pas à une autre sans qu'on le veuille.
        if let Some(name) = holder(&s.whisper_keys, &purpose, key) {
            let text = tf!(
                "{} sert déjà à chuchoter à {} : choisis une autre touche, ou retire d'abord celle-ci.",
                ptt::combo_name(key),
                name
            );
            self.toast_to(text, true, Go::Settings(super::prefs::KEYS));
            return;
        }
        // Une touche ne sert qu'à une chose : elle quitte son ancien usage.
        // Un raccourci qui contient la touche pour parler ouvrirait d'abord le
        // micro à tout le canal.
        let taken = |k: u32| k == key || (purpose == Purpose::Talk && ptt::includes(k, key));
        s.whisper_keys.retain(|k| !taken(k.key));
        if taken(s.reply_key) {
            s.reply_key = 0;
        }
        s.shortcuts.retain(|_, k| !taken(*k));
        match purpose {
            Purpose::Act(act) => {
                s.shortcuts.insert(act.id().to_string(), key);
            }
            Purpose::Talk => {
                s.ptt_key = key;
                self.keys.set_ptt(key);
            }
            Purpose::Reply => s.reply_key = key,
            Purpose::Person { identity, name } => {
                s.whisper_keys.retain(|k| k.identity != identity);
                let text = tf!(
                    "Maintiens {} pour chuchoter à {}.",
                    ptt::combo_name(key),
                    name
                );
                s.whisper_keys.push(WhisperKey {
                    identity,
                    name,
                    key,
                });
                self.toast_to(text, false, Go::Settings(super::prefs::KEYS));
            }
        }
        self.settings.save();
    }

    /// Une touche, avec de quoi la changer ou la retirer, à droite d'une ligne.
    pub fn key_row(&mut self, ui: &mut egui::Ui, purpose: Purpose, key: u32) {
        let waiting = self
            .keys
            .capture
            .as_ref()
            .is_some_and(|c| c.purpose == purpose);
        if waiting {
            let text = match self.keys.so_far() {
                Some(name) => format!("{name}…"),
                None => tr("appuie sur une à trois touches…").to_string(),
            };
            if super::plain(ui, tr("Annuler")).clicked() {
                self.keys.cancel();
            }
            ui.label(RichText::new(text).color(pal().accent));
            return;
        }
        let may_remove = purpose != Purpose::Talk && key != 0;
        let remove = may_remove && icons::button(ui, icons::CLOSE, tr("Retirer")).clicked();
        let name = if key == 0 {
            RichText::new(tr("Choisir une touche")).color(pal().dim)
        } else {
            RichText::new(ptt::combo_name(key)).strong()
        };
        if ui
            .button(name)
            .on_hover_text(tr("Changer de touche"))
            .clicked()
        {
            self.keys.choose(purpose.clone());
        }
        if remove {
            match purpose {
                Purpose::Person { identity, .. } => self
                    .settings
                    .whisper_keys
                    .retain(|k| k.identity != identity),
                Purpose::Act(act) => {
                    self.settings.shortcuts.remove(act.id());
                }
                _ => self.settings.reply_key = 0,
            }
            self.settings.save();
        }
    }

    /// La touche pour parler, quand il en faut une.
    pub fn ui_talk_key(&mut self, ui: &mut egui::Ui) {
        if self.settings.mode == TransmitMode::PushToTalk {
            let icon = icons::MIC;
            form::row_from(
                ui,
                icon,
                pal().dim,
                tr("Touche pour parler"),
                "",
                KEY,
                |ui| {
                    self.key_row(ui, Purpose::Talk, self.settings.ptt_key);
                },
            );
        }
    }

    /// Réglages des touches (onglet « Raccourcis »).
    pub fn ui_keys(&mut self, ui: &mut egui::Ui) {
        form::note(
            ui,
            if ptt::GLOBAL {
                tr(
                    "Une à trois touches ensemble. Les raccourcis marchent partout, même en jeu \
                     ou quand Zogmate est réduit. Une lettre seule ne fait rien pendant que tu \
                     écris dans Zogmate.",
                )
            } else {
                tr("Une à trois touches ensemble, quand la fenêtre de Zogmate est au premier plan.")
            },
        );
        form::group(ui, "", |ui| {
            self.ui_talk_key(ui);
            for act in Act::ALL {
                form::row_from(ui, act.icon(), pal().dim, act.label(), "", KEY, |ui| {
                    self.key_row(ui, Purpose::Act(act), self.settings.shortcut(act));
                });
            }
        });
        ui.add_space(8.0);
        ui.label(super::bold(tr("Chuchoter"), 13.5));
        form::note(
            ui,
            tr(
                "Donne à autant de personnes que tu veux leur propre raccourci : une touche, ou \
                 deux ou trois à tenir ensemble (Ctrl + F par exemple). Tant que tu les tiens, \
                 seule cette personne t'entend, même dans un autre canal.",
            ),
        );
        let mut people: Vec<(String, String, u32)> = self
            .settings
            .whisper_keys
            .iter()
            .map(|k| (k.identity.clone(), k.name.clone(), k.key))
            .collect();
        // Une personne dont on est en train de choisir la première touche.
        if let Some(Purpose::Person { identity, name }) =
            self.keys.capture.as_ref().map(|c| &c.purpose)
            && !people.iter().any(|p| p.0 == *identity)
        {
            people.push((identity.clone(), name.clone(), 0));
        }
        form::group(ui, "", |ui| {
            form::row(
                ui,
                tr("Répondre à qui vient de me chuchoter"),
                "",
                KEY,
                |ui| {
                    self.key_row(ui, Purpose::Reply, self.settings.reply_key);
                },
            );
            for (identity, name, key) in people {
                let label = name.clone();
                form::row_from(ui, icons::WHISPER, pal().dim, &label, "", KEY, |ui| {
                    self.key_row(ui, Purpose::Person { identity, name }, key);
                });
            }
        });
        // Les personnes connectées et les amis qui n'ont pas encore la leur.
        let mut others: Vec<(String, String)> = Vec::new();
        if let Some(v) = &self.view {
            let here = v.clients.values().filter(|c| c.id != v.me);
            others.extend(here.map(|c| (c.identity.clone(), c.nickname.clone())));
        }
        let friends = self.settings.friends.iter();
        others.extend(friends.map(|f| (f.identity.clone(), f.name.clone())));
        others.sort_by_key(|(_, name)| name.to_lowercase());
        let mut seen: HashSet<String> = HashSet::new();
        others.retain(|(id, _)| {
            seen.insert(id.clone()) && !self.settings.whisper_keys.iter().any(|k| k.identity == *id)
        });
        super::finder::title(ui, tr("Donner une touche à quelqu'un"));
        ui.add_enabled_ui(!others.is_empty(), |ui| {
            let label = icons::text(icons::ADD, tr("Donner une touche à quelqu'un"));
            ui.menu_button(label, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for (identity, name) in others {
                            if emoji::item(ui, icons::PERSON, &name).clicked() {
                                self.keys.choose(Purpose::Person { identity, name });
                                ui.close();
                            }
                        }
                    });
            })
            .response
            .on_disabled_hover_text(tr(
                "Rejoins un serveur ou ajoute des amis pour choisir quelqu'un",
            ));
        });
    }

    /// Fenêtre « Touche pour chuchoter à… ». Renvoie faux quand c'est fini.
    pub fn ui_person_key(&mut self, ui: &mut egui::Ui, identity: &str) -> bool {
        let mut keep = true;
        let key = self.settings.whisper_keys.iter();
        let key = key.clone().find(|k| k.identity == identity).map(|k| k.key);
        if self.keys.capturing() {
            ui.label(
                RichText::new(match self.keys.so_far() {
                    Some(name) => format!("{name}…"),
                    None => tr("Appuie sur une touche, ou sur deux ou trois ensemble…").to_string(),
                })
                .size(15.0)
                .color(pal().accent),
            );
        }
        ui.label(
            RichText::new(tr(
                "Tant que tu la tiendras, seule cette personne t'entendra, même dans un autre \
                 canal. Une touche de fonction ou du pavé numérique évite les accidents.",
            ))
            .color(pal().dim),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(key) = key {
                ui.label(tf!("Touche actuelle : {}", ptt::combo_name(key)));
                if super::plain(ui, tr("Retirer")).clicked() {
                    self.settings
                        .whisper_keys
                        .retain(|k| k.identity != identity);
                    self.settings.save();
                    keep = false;
                }
            }
            if super::plain(ui, tr("Fermer")).clicked() {
                keep = false;
            }
        });
        // La touche vient d'être choisie, ou le choix annulé.
        keep && self.keys.capturing()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_known_failure_is_announced() {
        let shared = Shared::default();
        let away = Controls::new(TransmitMode::Vad, -45, 1.0).whisper.away("x");
        // Hors d'un serveur, une touche ne dit rien.
        assert!(!shared.fails(audio::NOBODY));
        *shared.deaf.lock().unwrap() = Some(HashSet::from([4]));
        assert!(shared.fails(4) && shared.fails(audio::NOBODY));
        // Ni sans touche, ni pour qui entend, ni pour qui on ne voit pas.
        assert!(!shared.fails(0) && !shared.fails(5) && !shared.fails(away));
    }

    #[test]
    fn a_key_believed_held_is_not_chosen() {
        // « J » (0x4A) passe pour enfoncée depuis le début.
        let chosen = |held: &[u32], steps: &[&[u32]]| {
            let mut c = Capture {
                purpose: Purpose::Reply,
                held: held.to_vec(),
                taken: Vec::new(),
            };
            steps.iter().find_map(|s| c.catch(s)).map(|c| match c {
                Caught::Key(k) => k,
                Caught::Cancel => 0,
            })
        };
        assert_eq!(chosen(&[0x4A], &[&[0x4A], &[0x4A]]), None);
        assert_eq!(
            chosen(&[0x4A], &[&[0x4A], &[0x4A, 0x74], &[0x4A]]),
            Some(0x74)
        );
        // Relâchée puis pressée pour de bon, elle peut être choisie.
        assert_eq!(chosen(&[0x4A], &[&[], &[0x4A], &[]]), Some(0x4A));
        // Alt Gr arrive avec Ctrl gauche ; Échap annule.
        assert_eq!(chosen(&[], &[&[0xA2], &[0xA2, 0xA5], &[]]), Some(0xA5));
        assert_eq!(chosen(&[], &[&[0x1B]]), Some(0));
        // Deux touches, dans n'importe quel ordre.
        let ctrl_f = ptt::combo(&[0xA2, 0x46]);
        assert_eq!(
            chosen(&[], &[&[0x46], &[0x46, 0xA2], &[0xA2]]),
            Some(ctrl_f)
        );
        assert_eq!(
            chosen(&[], &[&[0xA2, 0x46], &[0xA2, 0x46, 0x47], &[]]),
            Some(ptt::combo(&[0xA2, 0x46, 0x47]))
        );
        // Ctrl + Maj + F1 et Ctrl + Maj + F2 ne se confondent pas ; une
        // quatrième touche est ignorée.
        let three = |k| chosen(&[], &[&[0xA2], &[0xA0, 0xA2], &[0xA0, 0xA2, k], &[0xA2]]);
        assert_eq!(three(0x70), Some(ptt::combo(&[0xA0, 0xA2, 0x70])));
        assert_ne!(three(0x70), three(0x71));
        assert_eq!(
            chosen(&[], &[&[0xA0, 0xA2, 0x70], &[0xA0, 0xA2, 0x70, 0x71], &[]]),
            three(0x70)
        );
        assert!(ptt::includes(ctrl_f, 0x46) && !ptt::includes(0x46, ctrl_f));
    }

    #[test]
    fn combos_of_two_keep_their_code() {
        // Tel que les réglages d'avant l'ont enregistré.
        assert_eq!(ptt::combo(&[0x46, 0xA2]), 0xA2 | 0x46 << 16);
        assert_eq!(ptt::parts(0x74).collect::<Vec<_>>(), [0x74]);
        let three = ptt::combo(&[0x70, 0xA2, 0xA0]);
        assert_eq!(ptt::parts(three).collect::<Vec<_>>(), [0xA0, 0xA2, 0x70]);
    }

    #[test]
    fn a_new_whisper_key_never_takes_someone_elses() {
        let person = |i: u32| Purpose::Person {
            identity: i.to_string(),
            name: format!("P{i}"),
        };
        // Vingt personnes, chacune la sienne.
        let mut keys: Vec<WhisperKey> = Vec::new();
        for i in 0..20 {
            let key = ptt::combo(&[0xA2, 0xA0, 0x41 + i]);
            assert_eq!(holder(&keys, &person(i), key), None);
            keys.push(WhisperKey {
                identity: i.to_string(),
                name: format!("P{i}"),
                key,
            });
        }
        let third = keys[3].key;
        assert_eq!(holder(&keys, &person(20), third), Some("P3"));
        assert_eq!(holder(&keys, &Purpose::Reply, third), Some("P3"));
        assert_eq!(holder(&keys, &person(3), third), None);
        assert_eq!(holder(&keys, &Purpose::Talk, third), None);
    }

    #[test]
    fn letters_wait_while_writing() {
        assert!(writes(0x4D) && writes(ptt::combo(&[0xA0, 0x4D])) && writes(0x20));
        // F8, Ctrl + M, bouton de souris.
        assert!(!writes(0x77) && !writes(ptt::combo(&[0xA2, 0x4D])) && !writes(0x05));
    }

    #[test]
    fn a_shortcut_never_reaches_someone_else() {
        const F5: u32 = 0x74;
        const CTRL: u32 = 0xA2;
        let keys = [(F5, 1), (ptt::combo(&[CTRL, F5]), 2), (0, 3)];
        let mut held = Held::default();
        let mut step = |down: &[u32]| held.step(&keys, |k| down.contains(&k));
        // Croit-on F5 tenue dès le début : elle ne compte pas.
        assert_eq!(step(&[F5]), 0);
        assert_eq!(step(&[]), 0);
        assert_eq!(step(&[F5]), 1);
        assert_eq!(step(&[]), 0);
        // Ctrl + F5 : pour l'autre personne, et Ctrl relâché en premier ne fait
        // pas passer à la première.
        assert_eq!(step(&[CTRL]), 0);
        assert_eq!(step(&[CTRL, F5]), 2);
        assert_eq!(step(&[F5]), 0);
        assert_eq!(step(&[F5]), 0);
        assert_eq!(step(&[]), 0);
        assert_eq!(step(&[F5]), 1);
    }
}

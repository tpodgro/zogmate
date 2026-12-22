//! Touches pour parler et chuchoter : surveillance (même fenêtre en
//! arrière-plan sous Windows), choix d'une touche, une touche par personne.
use crate::i18n::tr;
use crate::settings::WhisperKey;
use crate::theme::pal;
use crate::{App, Dialog, emoji, icons, ptt};
use eframe::egui::{self, RichText};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;
use zogmate_client::audio::{Controls, TransmitMode};
use zogmate_client::session::{self, Command, Session};
use zogmate_proto::{ClientId, ClientMsg};

/// Ce que l'interface dit au fil qui surveille les touches.
#[derive(Default)]
struct Shared {
    ptt: AtomicU32,
    reply: AtomicU32,
    /// Touches pour chuchoter, et à qui. Les premières l'emportent.
    whisper: Mutex<Vec<(u32, ClientId)>>,
    link: Mutex<Option<UnboundedSender<Command>>>,
    /// Le serveur veut savoir si l'on se sert de l'ordinateur.
    report: AtomicBool,
}

/// À quoi servira la touche qu'on est en train de choisir.
#[derive(Clone, PartialEq)]
pub enum Purpose {
    Talk,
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
}

enum Caught {
    Key(u32),
    Cancel,
}

impl Capture {
    fn catch(&mut self, down: &[u32]) -> Option<Caught> {
        self.held.retain(|k| down.contains(k));
        let fresh: Vec<u32> = down
            .iter()
            .copied()
            .filter(|k| !self.held.contains(k))
            .collect();
        // Alt Gr enfonce aussi Ctrl gauche.
        match fresh.iter().find(|k| **k == 0xA5).or(fresh.first()) {
            Some(0x1B) => Some(Caught::Cancel),
            Some(k) => Some(Caught::Key(*k)),
            None => None,
        }
    }
}

pub struct Keys {
    shared: Arc<Shared>,
    capture: Option<Capture>,
}

impl Keys {
    pub fn start(controls: Arc<Controls>, ptt: u32) -> Self {
        let shared = Arc::new(Shared::default());
        shared.ptt.store(ptt, Ordering::Relaxed);
        let watched = shared.clone();
        std::thread::spawn(move || watch(&controls, &watched));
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
        });
    }

    pub fn cancel(&mut self) {
        self.capture = None;
    }
}

fn watch(controls: &Controls, shared: &Shared) {
    let mut last = 0;
    let mut free: HashSet<u32> = HashSet::new();
    let mut reported = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(10));
        let ptt = shared.ptt.load(Ordering::Relaxed);
        controls
            .ptt_down
            .store(ptt::is_down(ptt), Ordering::Relaxed);
        let mut keys = shared.whisper.lock().map_or(Vec::new(), |k| k.clone());
        let reply = shared.reply.load(Ordering::Relaxed);
        keys.push((reply, controls.whisper.last_in()));
        // Une touche ne compte qu'une fois vue relâchée : celle que Windows
        // croit tenue depuis le début ne ferait que chuchoter.
        free.retain(|k| keys.iter().any(|(key, _)| key == k));
        let mut want = 0;
        for (key, id) in keys {
            if !ptt::is_down(key) {
                free.insert(key);
            } else if want == 0 && free.contains(&key) {
                want = id;
            }
        }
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
        if let Some(v) = self.view.as_ref().filter(|v| v.can_react) {
            report = v.social;
            for k in &self.settings.whisper_keys {
                let there = v
                    .clients
                    .values()
                    .find(|c| c.identity == k.identity && c.id != v.me);
                keys.extend(there.map(|c| (k.key, c.id)));
            }
        }
        let shared = &self.keys.shared;
        shared.report.store(report, Ordering::Relaxed);
        shared
            .reply
            .store(self.settings.reply_key, Ordering::Relaxed);
        if let Ok(mut known) = self.keys.shared.whisper.lock()
            && *known != keys
        {
            *known = keys;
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

    fn assign_key(&mut self, purpose: Purpose, key: u32) {
        let s = &mut self.settings;
        let talk = s.mode == TransmitMode::PushToTalk && key == s.ptt_key;
        if purpose != Purpose::Talk && talk {
            self.toast(
                tr("Cette touche sert déjà à parler : choisissez-en une autre."),
                true,
            );
            return;
        }
        // Une touche ne sert qu'à une chose : elle quitte son ancien usage.
        s.whisper_keys.retain(|k| k.key != key);
        if s.reply_key == key {
            s.reply_key = 0;
        }
        match purpose {
            Purpose::Talk => {
                s.ptt_key = key;
                self.keys.set_ptt(key);
            }
            Purpose::Reply => s.reply_key = key,
            Purpose::Person { identity, name } => {
                s.whisper_keys.retain(|k| k.identity != identity);
                let text = tf!(
                    "Maintenez {} pour chuchoter à {}.",
                    ptt::key_name(key),
                    name
                );
                s.whisper_keys.push(WhisperKey {
                    identity,
                    name,
                    key,
                });
                self.toast(text, false);
            }
        }
        self.settings.save();
    }

    /// Une touche, avec de quoi la changer ou la retirer.
    fn key_row(&mut self, ui: &mut egui::Ui, purpose: Purpose, key: u32) {
        let waiting = self
            .keys
            .capture
            .as_ref()
            .is_some_and(|c| c.purpose == purpose);
        if waiting {
            ui.label(RichText::new(tr("appuyez sur une touche…")).color(pal().accent));
            if ui.button(tr("Annuler")).clicked() {
                self.keys.cancel();
            }
            return;
        }
        let name = if key == 0 {
            tr("aucune").to_string()
        } else {
            ptt::key_name(key)
        };
        ui.label(RichText::new(name).strong());
        if ui.button(tr("Changer…")).clicked() {
            self.keys.choose(purpose.clone());
        }
        if purpose != Purpose::Talk && key != 0 && ui.button(tr("Retirer")).clicked() {
            match purpose {
                Purpose::Person { identity, .. } => self
                    .settings
                    .whisper_keys
                    .retain(|k| k.identity != identity),
                _ => self.settings.reply_key = 0,
            }
            self.settings.save();
        }
    }

    /// Réglages des touches (onglet « Voix et micro »).
    pub fn ui_keys(&mut self, ui: &mut egui::Ui) {
        if self.settings.mode == TransmitMode::PushToTalk {
            ui.horizontal(|ui| {
                ui.label(tr("Touche pour parler :"));
                self.key_row(ui, Purpose::Talk, self.settings.ptt_key);
            });
        }
        ui.add_space(10.0);
        ui.heading(tr("Chuchoter"));
        ui.label(
            RichText::new(tr(
                "Donnez une touche à chaque personne : tant que vous la tenez, elle seule vous \
                 entend, même dans un autre canal.",
            ))
            .small()
            .color(pal().dim),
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
        for (identity, name, key) in people {
            ui.horizontal(|ui| {
                ui.label(format!("{name} :"));
                self.key_row(ui, Purpose::Person { identity, name }, key);
            });
        }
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
                "Rejoignez un serveur ou ajoutez des amis pour choisir quelqu'un",
            ));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Répondre à qui vient de me chuchoter :"));
            self.key_row(ui, Purpose::Reply, self.settings.reply_key);
        });
        if !ptt::GLOBAL {
            ui.label(
                RichText::new(tr(
                    "Sur ce système, les touches marchent quand la fenêtre est au premier plan.",
                ))
                .small()
                .color(pal().dim),
            );
        }
    }

    /// Fenêtre « Touche pour chuchoter à… ». Renvoie faux quand c'est fini.
    pub fn ui_person_key(&mut self, ui: &mut egui::Ui, identity: &str, name: &str) -> bool {
        let mut keep = true;
        ui.heading(tf!("Chuchoter à {}", name));
        let key = self.settings.whisper_keys.iter();
        let key = key.clone().find(|k| k.identity == identity).map(|k| k.key);
        if self.keys.capturing() {
            ui.label(
                RichText::new(tr("Appuyez sur la touche de votre choix…"))
                    .size(15.0)
                    .color(pal().accent),
            );
        }
        ui.label(
            RichText::new(tr(
                "Tant que vous la tiendrez, seule cette personne vous entendra, même dans un \
                 autre canal. Une touche de fonction ou du pavé numérique évite les accidents.",
            ))
            .color(pal().dim),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if let Some(key) = key {
                ui.label(tf!("Touche actuelle : {}", ptt::key_name(key)));
                if ui.button(tr("Retirer")).clicked() {
                    self.settings
                        .whisper_keys
                        .retain(|k| k.identity != identity);
                    self.settings.save();
                    keep = false;
                }
            }
            if ui.button(tr("Fermer")).clicked() {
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
    fn a_key_believed_held_is_not_chosen() {
        // « J » (0x4A) passe pour enfoncée depuis le début.
        let mut c = Capture {
            purpose: Purpose::Reply,
            held: vec![0x4A],
        };
        assert!(c.catch(&[0x4A]).is_none());
        assert!(matches!(c.catch(&[0x4A, 0x74]), Some(Caught::Key(0x74))));
        // Relâchée puis pressée pour de bon, elle peut être choisie.
        assert!(c.catch(&[]).is_none());
        assert!(matches!(c.catch(&[0x4A]), Some(Caught::Key(0x4A))));
        // Alt Gr arrive avec Ctrl gauche ; Échap annule.
        assert!(matches!(c.catch(&[0xA2, 0xA5]), Some(Caught::Key(0xA5))));
        assert!(matches!(c.catch(&[0x1B]), Some(Caught::Cancel)));
    }
}

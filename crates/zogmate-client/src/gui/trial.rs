//! Le lobby d'essai : on découvre l'interface seul, sans serveur ni micro. Une
//! petite bande imaginaire parle, bouge et répond ; rien ne sort de ce PC.

use super::form::{self, Btn};
use super::i18n::tr;
use super::welcome::Welcome;
use super::{App, Page, icons};
use eframe::egui;
use std::cell::RefCell;
use std::time::{Duration, Instant};
use zogmate_proto::{ChannelInfo, ChatMessage, ChatTarget, ClientInfo, ClientMsg, Role, ServerMsg};

/// Adresse de ce faux serveur : jamais contactée, jamais retenue.
pub const ADDRESS: &str = "essai:";

const ME: u32 = 1;
const HOME: u32 = 1;

pub(super) struct Trial {
    since: Instant,
    /// Ce que j'aurais envoyé au serveur, traité à l'image suivante.
    asked: RefCell<Vec<ClientMsg>>,
    /// Prochaine réplique de la bande.
    line: usize,
    said: Instant,
    messages: u64,
    pub(super) toured: bool,
}

/// (numéro, nom, identité) : l'identité donne sa silhouette et sa couleur.
const BAND: [(u32, &str, &str); 4] = [
    (2, "Chloé", "essai-chloe"),
    (3, "Lucas", "essai-lucas"),
    (4, "Léna", "essai-lena"),
    (5, "Samir", "essai-samir"),
];

fn now() -> u64 {
    std::time::SystemTime::UNIX_EPOCH
        .elapsed()
        .map_or(0, |d| d.as_secs())
}

impl Trial {
    /// Note ce qu'on aurait envoyé.
    pub fn ask(&self, msg: ClientMsg) {
        self.asked.borrow_mut().push(msg);
    }

    fn message(&mut self, from: u32, name: &str, identity: &str, text: &str) -> ServerMsg {
        self.messages += 1;
        ServerMsg::Chat(ChatMessage {
            id: self.messages,
            time: now(),
            from,
            from_name: name.into(),
            from_identity: identity.into(),
            target: ChatTarget::Channel(HOME),
            text: text.into(),
            file: None,
        })
    }
}

/// Force de la voix de quelqu'un, `t` secondes après le début : chacun son
/// tour, avec des silences.
fn voice(i: usize, t: f32) -> f32 {
    let turn = (t / 3.4) as usize;
    // Le quatrième a coupé son micro.
    let order = [0, 1, 2, 0, 2, 1];
    let part = (t / 3.4).fract();
    if order[turn % order.len()] != i || part > 0.78 {
        return 0.0;
    }
    let beat = (t * 7.3 + i as f32).sin() * (t * 3.1).sin();
    (0.52 + 0.4 * beat).clamp(0.12, 1.0)
}

impl App {
    pub(super) fn start_trial(&mut self) {
        self.disconnect();
        self.trial = Some(Trial {
            since: Instant::now(),
            asked: RefCell::default(),
            line: 0,
            said: Instant::now(),
            messages: 0,
            toured: false,
        });
        self.form_server = ADDRESS.into();
        let nick = self.settings.nickname.trim().to_string();
        let person = |id, name: &str, identity: &str, channel, muted| ClientInfo {
            id,
            nickname: name.into(),
            channel,
            muted,
            deafened: false,
            role: Role::Member,
            sharing: false,
            identity: identity.into(),
        };
        let mut clients = vec![person(ME, &nick, &self.my_identity.clone(), HOME, true)];
        for (id, name, identity) in BAND {
            let away = id == 5;
            clients.push(person(
                id,
                name,
                identity,
                if away { 2 } else { HOME },
                away,
            ));
        }
        let names = [tr("Accueil"), tr("Jeux"), tr("Discussion")];
        let channels = names
            .iter()
            .zip(1..)
            .map(|(name, id)| ChannelInfo {
                id,
                parent: None,
                name: name.to_string(),
                topic: String::new(),
                permanent: true,
                has_password: false,
                max_clients: None,
                position: id,
            })
            .collect();
        self.handle_server(ServerMsg::Welcome {
            protocol: zogmate_proto::PROTOCOL_VERSION,
            your_id: ME,
            server_name: tr("Lobby d'essai").into(),
            motd: String::new(),
            rules: String::new(),
            channels,
            clients,
            permissions: Default::default(),
            web_port: 0,
            roles: zogmate_proto::default_role_styles(),
            icon: None,
        });
        self.controls
            .held
            .store(true, std::sync::atomic::Ordering::Relaxed);
        self.page = Page::Server;
    }

    /// La visite faite ici ne compte pas : chez soi, elle a deux étapes de plus.
    pub(super) fn tour_seen(&mut self) {
        match &mut self.trial {
            Some(trial) => trial.toured = true,
            None => {
                self.settings.toured = true;
                self.settings.save();
            }
        }
    }

    pub(super) fn end_trial(&mut self) {
        self.trial = None;
        self.form_server.clear();
        self.disconnect();
        let held = &self.controls.held;
        held.store(false, std::sync::atomic::Ordering::Relaxed);
        self.page = Page::Home;
    }

    /// Fait vivre la bande imaginaire.
    pub(super) fn trial_tick(&mut self, ctx: &egui::Context) {
        let Some(trial) = &mut self.trial else { return };
        let ours = self.view.as_ref().is_some_and(|v| v.address == ADDRESS);
        if !ours {
            // Parti vers un vrai serveur.
            self.trial = None;
            return;
        }
        let t = trial.since.elapsed().as_secs_f32();
        let mut news = Vec::new();
        let asked = std::mem::take(&mut *trial.asked.borrow_mut());
        for msg in asked {
            match msg {
                ClientMsg::JoinChannel { channel, .. } => {
                    news.push(ServerMsg::ClientMoved { id: ME, channel })
                }
                ClientMsg::SetState { muted, deafened } => news.push(ServerMsg::ClientState {
                    id: ME,
                    muted,
                    deafened,
                }),
                ClientMsg::Chat { text, .. } => {
                    let (nick, me) = (self.settings.nickname.clone(), self.my_identity.clone());
                    news.push(trial.message(ME, &nick, &me, &text));
                    // Quelqu'un répond un peu après.
                    trial.said = Instant::now();
                    trial.line = trial.line.max(3);
                }
                _ => {}
            }
        }
        let lines = [
            (0, tr("Salut ! Installe-toi, le feu est chaud.")),
            (2, tr("Quand quelqu'un parle, sa flamme grandit.")),
            (1, tr("Écris-nous quelque chose pour essayer.")),
            (0, tr("Bien reçu. Ici, tout reste sur ton PC.")),
        ];
        let wait = [2.0, 7.0, 9.0, 1.6][trial.line.min(3)];
        // La dernière attend que j'aie écrit.
        let answers = trial.line < 3 || trial.messages > 3 && trial.line == 3;
        if answers && trial.said.elapsed().as_secs_f32() > wait && trial.line < lines.len() {
            let (who, text) = lines[trial.line];
            let (id, name, identity) = BAND[who];
            news.push(trial.message(id, name, identity, text));
            trial.line += 1;
            trial.said = Instant::now();
        }
        for msg in news {
            self.handle_server(msg);
        }
        if let (Ok(mut who), Ok(mut levels)) =
            (self.controls.speaking.lock(), self.controls.levels.lock())
        {
            who.clear();
            levels.clear();
            for (i, (id, ..)) in BAND.iter().enumerate() {
                let level = voice(i, t);
                if level > 0.0 {
                    who.insert(*id);
                    levels.insert(*id, level);
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(100));
    }

    /// Le bandeau qui rappelle que c'est une démonstration.
    pub(super) fn ui_trial_banner(&mut self, ui: &mut egui::Ui) {
        if self.trial.is_none() {
            return;
        }
        let text = tr("Démonstration : personne ne t'entend.");
        let make = form::banner(ui, icons::INFO, text, tr("Créer mon serveur"));
        if make {
            self.end_trial();
            self.welcome = Some(Welcome::host());
        }
        ui.add_space(4.0);
    }

    /// Pour en sortir : un bouton sous les canaux.
    pub(super) fn ui_trial_exit(&mut self, ui: &mut egui::Ui) {
        let leave = Btn::plain(tr("Quitter la démonstration"));
        if leave.icon(icons::LEAVE).small().wide().show(ui) {
            self.end_trial();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une seule personne parle à la fois, et il y a des silences.
    #[test]
    fn they_take_turns() {
        let mut quiet = 0;
        for i in 0..2000 {
            let t = i as f32 * 0.05;
            let n = (0..BAND.len()).filter(|p| voice(*p, t) > 0.0).count();
            assert!(n <= 1);
            quiet += usize::from(n == 0);
        }
        assert!(quiet > 200 && quiet < 1000, "{quiet}");
    }
}

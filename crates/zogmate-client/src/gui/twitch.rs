//! Streams Twitch des autres : Zogmate dit qui est en direct, et le stream
//! s'ouvre dans le navigateur.

use super::i18n::tr;
use super::icons;
use super::theme::{self, pal};
use super::{App, tinted};
use eframe::egui::{self, Color32, RichText};
use zogmate_proto::{ClientId, ClientMsg, twitch_channel};

/// Violet de Twitch.
pub const PURPLE: Color32 = Color32::from_rgb(0x91, 0x46, 0xff);

/// Ouvre une chaîne dans le navigateur. Son nom vient d'un serveur : il est
/// vérifié avant de faire une adresse.
fn open_channel(channel: &str) {
    if let Some(channel) = twitch_channel(channel) {
        let _ = open::that_detached(format!("https://www.twitch.tv/{channel}"));
    }
}

/// Efface ce que gardait le lecteur intégré, jusqu'à la 0.29 : ses pages, son
/// cache et ses cookies.
pub fn forget_player() {
    let old = zogmate_client::net::config_dir().join("twitch");
    if old.exists() {
        std::thread::spawn(move || {
            if let Err(e) = std::fs::remove_dir_all(&old) {
                tracing::debug!("ancien lecteur Twitch : {e}");
            }
        });
    }
}

#[derive(Default)]
pub struct Twitch {
    /// Ma chaîne, en cours de saisie dans les réglages.
    draft: Option<String>,
    wrong: bool,
}

impl super::ServerView {
    /// Chaîne Twitch d'une personne.
    pub(super) fn twitch_of(&self, identity: &str) -> Option<&str> {
        self.twitch.as_ref()?.get(identity).map(String::as_str)
    }

    /// Cette personne est-elle en direct sur Twitch ?
    pub(super) fn on_twitch(&self, identity: &str) -> bool {
        self.twitch_of(identity)
            .is_some_and(|c| self.twitch_live.iter().any(|l| l == c))
    }
}

impl App {
    /// Ouvre le stream de cette personne dans le navigateur.
    pub(super) fn open_twitch(&self, id: ClientId) {
        let Some(v) = &self.view else { return };
        let who = v.clients.get(&id);
        if let Some(channel) = who.and_then(|c| v.twitch_of(&c.identity)) {
            open_channel(channel);
        }
    }

    /// Donne ma chaîne au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_twitch(&mut self) {
        let Some(v) = &self.view else { return };
        let Some(mine) = &self.settings.twitch else {
            return;
        };
        if v.twitch.is_some() && v.twitch_of(&self.my_identity).unwrap_or_default() != mine {
            self.send(ClientMsg::SetTwitch(mine.clone()));
        }
    }

    /// Ma chaîne, dans les réglages du profil.
    pub(super) fn ui_twitch_settings(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        super::finder::title(ui, tr("Ma chaîne Twitch"));
        ui.label(super::bold(tr("Ma chaîne Twitch"), 13.5));
        let saved = self.settings.twitch.clone().unwrap_or_default();
        let mut draft = self.twitch.draft.take().unwrap_or_else(|| saved.clone());
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut draft)
                .hint_text(tr("Nom ou adresse de la chaîne"))
                .desired_width((ui.available_width() - 130.0).min(260.0))
                .margin(egui::vec2(8.0, 6.0))
                .char_limit(80);
            let r = ui.add(field);
            let changed = draft.trim() != saved;
            let ink = if changed { theme::INK } else { p.dim };
            let b = egui::Button::new(RichText::new(tr("Enregistrer")).color(ink));
            let tint = if changed { p.accent } else { p.raised };
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (tinted(ui, changed, tint, b).clicked() || enter) && changed {
                let empty = draft.trim().is_empty();
                match twitch_channel(&draft) {
                    None if !empty => self.twitch.wrong = true,
                    channel => {
                        self.twitch.wrong = false;
                        draft = channel.unwrap_or_default();
                        self.settings.twitch = Some(draft.clone());
                        self.settings.save();
                        self.send_twitch();
                    }
                }
            }
        });
        let known = self.view.as_ref().is_none_or(|v| v.twitch.is_some());
        let (text, ink) = if self.twitch.wrong {
            (tr("Ce n'est pas le nom d'une chaîne Twitch."), p.red)
        } else if !known {
            (
                tr("Ce serveur ne connaît pas encore Twitch : il faut qu'il passe à la 0.21."),
                p.dim,
            )
        } else {
            (
                tr(
                    "Quand tu es en direct, les autres le voient et ouvrent ton stream dans leur navigateur.",
                ),
                p.dim,
            )
        };
        ui.label(RichText::new(text).color(ink).small());
        self.twitch.draft =
            Some(draft).filter(|d| *d != self.settings.twitch.clone().unwrap_or_default());
    }

    /// Sa chaîne, dans la carte d'une personne.
    pub(super) fn ui_twitch_card(
        &self,
        ui: &mut egui::Ui,
        identity: &str,
        id: Option<ClientId>,
        actions: &mut Vec<super::Action>,
    ) {
        let Some(v) = &self.view else { return };
        let Some(channel) = v.twitch_of(identity) else {
            return;
        };
        let width = egui::vec2(ui.available_width(), 30.0);
        if let Some(id) = id.filter(|_| v.on_twitch(identity)) {
            let text = icons::text_sized(
                icons::LIVE,
                tr("Regarder son stream Twitch"),
                13.5,
                Some(theme::INK),
            );
            let b = egui::Button::new(text).min_size(width);
            if tinted(ui, true, PURPLE, b).clicked() {
                actions.push(super::Action::WatchTwitch(id));
            }
            return;
        }
        let ink = theme::mix(PURPLE, pal().strong, 0.35);
        let text = icons::text_sized(
            icons::LIVE,
            &format!("twitch.tv/{channel}"),
            13.0,
            Some(ink),
        );
        let link = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
        let link = link.on_hover_cursor(egui::CursorIcon::PointingHand);
        if link
            .on_hover_text(tr("Ouvrir la chaîne dans le navigateur"))
            .clicked()
        {
            open_channel(channel);
        }
    }
}

//! Qui regarde un partage d'écran : la liste derrière l'œil, au survol comme au
//! clic, et l'œil à côté de ceux qui regardent.

use super::i18n::tr;
use super::theme::{bold, pal};
use super::{ServerView, emoji, icons};
use eframe::egui::{self, RichText};
use zogmate_proto::{ClientId, ClientInfo};

/// Personnes montrées au survol : une infobulle ne défile pas.
const GLIMPSE: usize = 12;

impl ServerView {
    /// Ceux qui regardent le partage de `sharer`, par ordre alphabétique, ou
    /// `None` si le serveur est trop ancien pour le dire.
    pub fn public(&self, sharer: ClientId) -> Option<Vec<&ClientInfo>> {
        let known = self.viewers.get(&sharer)?;
        let mut all: Vec<&ClientInfo> =
            known.iter().filter_map(|id| self.clients.get(id)).collect();
        all.sort_by_key(|c| c.nickname.to_lowercase());
        Some(all)
    }

    /// Les partages que `who` regarde, le mien en premier.
    fn watched_by(&self, who: ClientId) -> Vec<&ClientInfo> {
        let mut all: Vec<&ClientInfo> = self
            .viewers
            .iter()
            .filter(|(_, viewers)| viewers.contains(&who))
            .filter_map(|(sharer, _)| self.clients.get(sharer))
            .filter(|c| c.sharing)
            .collect();
        all.sort_by_key(|c| (c.id != self.me, c.nickname.to_lowercase()));
        all
    }

    /// `who` regarde-t-il un partage ? Vrai dedans si c'est le mien.
    pub fn eye_of(&self, who: ClientId) -> Option<bool> {
        self.watched_by(who).first().map(|c| c.id == self.me)
    }

    /// Ce que dit l'œil à côté de `who`.
    pub fn eye_tip(&self, who: ClientId) -> Option<String> {
        let all = self.watched_by(who);
        let mine = all.first()?.id == self.me;
        let others: Vec<&str> = all
            .iter()
            .skip(mine as usize)
            .map(|c| &*c.nickname)
            .collect();
        Some(match (mine, others.is_empty()) {
            (true, true) => tr("Regarde ton stream").to_string(),
            (true, false) => tf!("Regarde ton stream, et celui de {}", others.join(", ")),
            _ => tf!("Regarde le stream de {}", others.join(", ")),
        })
    }
}

/// Le nombre de personnes, puis chacune avec sa flamme. Celles d'un autre canal
/// que celui du partage disent lequel.
fn list(ui: &mut egui::Ui, v: &ServerView, sharer: ClientId, most: usize) {
    let p = pal();
    let all = v.public(sharer).unwrap_or_default();
    ui.set_max_width(260.0);
    let title = match all.len() {
        0 => tr("Personne ne regarde pour l'instant").to_string(),
        1 => tr("1 personne regarde").to_string(),
        n => tf!("{} personnes regardent", n),
    };
    ui.label(bold(title, 13.5));
    let home = v.clients.get(&sharer).map(|c| c.channel);
    for c in all.iter().take(most) {
        ui.horizontal(|ui| {
            super::avatar(ui, &c.nickname, v.face(&c.identity), 24.0, false);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                emoji::title(ui, &c.nickname, 14.0);
                if home != Some(c.channel) {
                    let place = RichText::new(v.channel_name(c.channel));
                    ui.add(egui::Label::new(place.size(12.0).color(p.dim)).truncate());
                }
            });
        });
    }
    if all.len() > most {
        let more = tf!("et {} de plus : clique pour tout voir", all.len() - most);
        ui.label(RichText::new(more).size(12.5).color(p.dim));
    }
}

/// La liste au survol de `r`.
pub fn hover(r: egui::Response, v: &ServerView, sharer: ClientId) -> egui::Response {
    r.on_hover_ui(|ui| list(ui, v, sharer, GLIMPSE))
}

/// La liste ouverte par un clic, accrochée à `anchor` ; `clicked` l'ouvre ou la
/// ferme. Vrai tant qu'elle est ouverte.
pub fn popup(
    ui: &egui::Ui,
    anchor: egui::Rect,
    clicked: bool,
    v: &ServerView,
    sharer: ClientId,
    place: &str,
) -> bool {
    let id = egui::Id::new(("public", place, sharer));
    egui::Popup::new(id, ui.ctx().clone(), anchor, ui.layer_id())
        .kind(egui::PopupKind::Menu)
        .gap(4.0)
        .open_memory(clicked.then_some(egui::SetOpenCommand::Toggle))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| list(ui, v, sharer, usize::MAX));
        });
    egui::Popup::is_id_open(ui.ctx(), id)
}

/// Un œil, suivi du nombre de spectateurs si `count` : la liste au survol et au clic.
pub fn eye(ui: &mut egui::Ui, v: &ServerView, sharer: ClientId, place: &str, count: bool) {
    let p = pal();
    let count = match count {
        true => v.public(sharer).map_or(0, |a| a.len()).to_string(),
        false => String::new(),
    };
    let text = icons::text_sized(icons::EYE, &count, 14.0, Some(p.dim));
    let padding = ui.spacing().button_padding;
    ui.spacing_mut().button_padding.x = 4.0;
    let b = egui::Button::new(text)
        .corner_radius(10)
        .fill(egui::Color32::TRANSPARENT);
    let r = ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand);
    ui.spacing_mut().button_padding = padding;
    if !popup(ui, r.rect, r.clicked(), v, sharer, place) {
        hover(r, v, sharer);
    }
}

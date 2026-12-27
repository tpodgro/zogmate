//! La flamme de quelqu'un en grand, par-dessus l'application : elle vit, parle
//! avec sa voix et suit la souris des yeux. Un clic n'importe où la referme.

use super::flame::Mood;
use super::i18n::tr;
use super::look::{self, Stir};
use super::{App, emoji, icons, lobby, motion, theme};
use eframe::egui::{self, Color32};
use std::sync::atomic::Ordering;

pub(super) struct Portrait {
    identity: String,
    name: String,
}

/// Ce qu'une flamme habillée occupe autour de son centre, en rayons : de chaque
/// côté, au-dessus, puis en dessous. Même le plus grand objet y tient.
const SIDE: f32 = 2.05;
const ABOVE: f32 = 1.75;
const BELOW: f32 = 1.55;
/// Rayon le plus grand.
const BIG: f32 = 170.0;
/// Hauteur gardée sous la flamme pour son pseudo.
const NAME: f32 = 64.0;

/// Rayon et centre de la flamme : elle tient entière dans `room`.
fn place(room: egui::Rect) -> (egui::Pos2, f32) {
    let tall = (room.height() - NAME) / (ABOVE + BELOW);
    let radius = (room.width() / (2.0 * SIDE)).min(tall).clamp(1.0, BIG);
    let whole = (ABOVE + BELOW) * radius + NAME;
    let top = room.center().y - whole / 2.0;
    (egui::pos2(room.center().x, top + ABOVE * radius), radius)
}

impl App {
    pub(super) fn show_flame(&mut self, identity: String, name: String) {
        self.profile.portrait = Some(Portrait { identity, name });
    }

    pub(super) fn ui_portrait(&mut self, ctx: &egui::Context) {
        let (Some(shown), Some(v)) = (&self.profile.portrait, &self.view) else {
            self.profile.portrait = None;
            return;
        };
        let here = v.clients.values().find(|c| c.identity == shown.identity);
        let name = here.map_or(shown.name.as_str(), |c| c.nickname.as_str());
        let voice = here.and_then(|c| {
            let me = c.id == v.me;
            let talking = if me {
                self.controls.transmitting.load(Ordering::Relaxed)
            } else {
                let speaking = self.controls.speaking.lock();
                speaking.is_ok_and(|s| s.contains(&c.id))
            };
            talking.then(|| lobby::level(&self.controls, c.id, me))
        });
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::new("flamme-en-grand"))
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(240))
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                let (_, back) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                close = back.clicked();
                let (center, radius) = place(screen.shrink2(egui::vec2(16.0, 24.0)));
                let mood = if voice.is_some() {
                    Mood::Talking
                } else {
                    Mood::Calm
                };
                let id = egui::Id::new("flamme-en-grand-humeur").with(&shown.identity);
                let alive = !motion::calm();
                let stir = if alive {
                    Stir::watching(ui, center, 1.0).settling(ctx, id, mood)
                } else {
                    Stir::default()
                };
                let level = alive.then(|| voice.unwrap_or(0.0));
                let face = v.face(&shown.identity);
                look::paint_with(ui, (center, radius), name, face, mood, level, stir);

                let under = egui::Rect::from_min_max(
                    egui::pos2(screen.left() + 24.0, center.y + BELOW * radius + 6.0),
                    screen.right_bottom() - egui::vec2(24.0, 0.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(under), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.vertical_centered(|ui| {
                        let mut line = |text: &str, font, ink| {
                            emoji::line(ui, text, font, ink, egui::Sense::hover());
                        };
                        line(name, theme::bold_font(24.0), Color32::WHITE);
                        let tag = format!("#{}", zogmate_proto::tag_of(&shown.identity));
                        let small = egui::FontId::proportional(14.0);
                        line(&tag, small, Color32::from_gray(180));
                    });
                });

                let corner = egui::Rect::from_min_size(
                    screen.right_top() + egui::vec2(-50.0, 9.0),
                    egui::Vec2::splat(34.0),
                );
                ui.scope_builder(egui::UiBuilder::new().max_rect(corner), |ui| {
                    let (tip, white) = (tr("Fermer (Échap)"), Some(Color32::WHITE));
                    close |=
                        icons::button_with(ui, icons::CLOSE, tip, 34.0, white, false).clicked();
                });
            });
        if close || modal.should_close() {
            self.profile.portrait = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La flamme et son pseudo restent à l'écran, dans une petite fenêtre comme
    /// dans une grande.
    #[test]
    fn the_whole_flame_fits_any_window() {
        for size in [
            [360.0, 300.0],
            [480.0, 900.0],
            [900.0, 600.0],
            [2560.0, 1440.0],
        ] {
            let room = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
            let (center, radius) = place(room);
            let around = egui::Rect::from_min_max(
                center - egui::vec2(SIDE, ABOVE) * radius,
                center + egui::vec2(SIDE * radius, BELOW * radius + NAME),
            );
            assert!(
                room.expand(0.5).contains_rect(around),
                "{size:?} : {around:?}"
            );
        }
    }
}

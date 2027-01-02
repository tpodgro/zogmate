//! La flamme de quelqu'un en grand, par-dessus l'application : elle vit, parle
//! avec sa voix et suit la souris des yeux. Un clic sur elle la retourne, la
//! glisser la fait tourner ; un clic à côté la referme.

use super::flame::{Flame, Gaze, Light, Mood, Now, Pose, turned_by};
use super::gum::Gum;
use super::i18n::tr;
use super::look::{self, Face, Stir};
use super::tools::Art;
use super::{App, emoji, icons, lobby, motion, pace, startle, theme};
use eframe::egui::{self, Color32};
use std::f32::consts::PI;
use std::sync::atomic::Ordering;

pub(super) struct Portrait {
    identity: String,
    name: String,
    turn: Turn,
}

/// Où elle en est de son tour, et où elle va, en radians : zéro de face.
#[derive(Clone, Copy, Default)]
pub(super) struct Turn {
    at: f32,
    goal: f32,
}

impl Turn {
    /// Un demi-tour de plus, jusqu'à être bien de face ou bien de dos.
    fn half(&mut self, way: f32) {
        self.goal = ((self.goal / PI).round() + way) * PI;
    }

    /// De face ou de dos, par le plus court chemin.
    pub(super) fn show(&mut self, back: bool) {
        let odd = if back { 1.0 } else { 0.0 };
        self.goal = (((self.goal / PI - odd) / 2.0).round() * 2.0 + odd) * PI;
    }

    /// Un clic la retourne, la glisser la fait tourner.
    pub(super) fn held(&mut self, hand: &egui::Response, radius: f32) {
        if hand.dragged() {
            self.drag(hand.drag_delta().x / radius);
            hand.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if hand.hovered() {
            hand.ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if hand.clicked() {
            self.half(1.0);
        }
    }

    /// La flamme, tournée jusque-là : en volume avec les programmes de `solid`, sinon à
    /// plat.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint(
        &self,
        ui: &egui::Ui,
        solid: Option<&lobby::Lobby>,
        (center, radius): (egui::Pos2, f32),
        (name, face): (&str, Face),
        mood: Mood,
        now: Now,
        gaze: Gaze,
    ) {
        let (back, spin) = turned_by(self.at);
        let form = look::form_of(name, face);
        let flame = Flame {
            form: &form,
            now,
            mood,
            color: look::badge_color(name, face.look),
            gaze,
            back,
            spin,
            light: None,
        };
        let (foot, size) = startle::standing(center, radius);
        if !solid.is_some_and(|l| l.stand(ui.painter(), &flame, LAMP, foot, size)) {
            let mut art = Art::new(ui.ctx());
            flame.mesh(&mut art, foot, size, 1.0 / ui.ctx().pixels_per_point());
            art.paint(ui.painter());
        }
    }

    /// Elle suit la main, et reste où on la lâche.
    fn drag(&mut self, by: f32) {
        self.at += by;
        self.goal = self.at;
    }

    /// Avance vers son but. Vrai tant qu'elle tourne.
    pub(super) fn step(&mut self, dt: f32, calm: bool) -> bool {
        self.at += (self.goal - self.at) * (1.0 - (-dt * 7.0).exp());
        let there = calm || (self.goal - self.at).abs() < 0.004;
        if there {
            self.at = self.goal;
        }
        !there
    }
}

/// Une lumière blanche, de face : sa couleur reste celle qu'on lui connaît.
const LAMP: Light = Light {
    sky: [1.0; 3],
    day: 1.0,
    fire: egui::Vec2::ZERO,
    behind: false,
    warm: 0.0,
    own: 0.35,
};

/// Ce qu'une flamme habillée occupe autour de son centre, en rayons : de chaque
/// côté, au-dessus, puis en dessous. Même le plus grand objet y tient.
const SIDE: f32 = 2.22;
const ABOVE: f32 = 1.75;
const BELOW: f32 = 1.55;
/// Rayon le plus grand.
const BIG: f32 = 170.0;
/// Hauteur gardée sous la flamme pour son pseudo et ce qu'on peut faire.
const NAME: f32 = 88.0;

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
        self.profile.portrait = Some(Portrait {
            identity,
            name,
            turn: Turn::default(),
        });
    }

    pub(super) fn ui_portrait(&mut self, ctx: &egui::Context) {
        let (Some(shown), Some(v)) = (&mut self.profile.portrait, &self.view) else {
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
                let whole = egui::Rect::from_min_max(
                    center - egui::vec2(SIDE, ABOVE) * radius,
                    center + egui::vec2(SIDE, BELOW) * radius,
                );
                let tip = tr("Clique ou glisse pour la faire tourner");
                let hand = ui.interact(whole, id.with("tour"), egui::Sense::click_and_drag());
                hand.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
                let turn = &mut shown.turn;
                turn.held(&hand, radius);
                let pressed = |key| ui.input(|i| i.key_pressed(key));
                if pressed(egui::Key::ArrowRight) {
                    turn.half(1.0);
                } else if pressed(egui::Key::ArrowLeft) {
                    turn.half(-1.0);
                }
                let turning = turn.step(pace::dt(ctx, 0.05), !alive);
                let face = v.face(&shown.identity);
                let now = Now {
                    t: if alive { pace::clock(ctx) } else { 0.0 },
                    level: voice.filter(|_| alive).unwrap_or(0.0),
                    pose: stir.pose.unwrap_or(Pose::of(mood)),
                    shock: stir.shock,
                    gum: Gum::follow(ctx, id, mood),
                    ..Default::default()
                };
                let solid = (self.settings.solid_flames).then_some(&self.lobby);
                let place = (center, radius);
                turn.paint(ui, solid, place, (name, face), mood, now, stir.gaze);
                if turning {
                    pace::animate(ctx, pace::LIVELY);
                } else if alive {
                    pace::animate(ctx, pace::REST);
                }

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
                        let small = egui::FontId::proportional(13.0);
                        line(tip, small, Color32::from_gray(150));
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

    /// Un clic la retourne, un autre la ramène de face, d'où qu'on l'ait lâchée.
    #[test]
    fn a_click_shows_the_other_side() {
        let settled = |turn: &mut Turn| {
            while turn.step(0.016, false) {}
            turned_by(turn.at)
        };
        let mut turn = Turn::default();
        for back in [true, false, true, false, true, false] {
            turn.half(1.0);
            assert_eq!(settled(&mut turn), (back, 0.0));
        }
        turn.drag(0.8);
        let (back, spin) = settled(&mut turn);
        assert!(!back && (spin - 0.8).abs() < 1e-3);
        turn.half(1.0);
        assert_eq!(settled(&mut turn), (true, 0.0));
        turn.half(-1.0);
        turn.step(0.0, true);
        assert_eq!(turned_by(turn.at), (false, 0.0));
        // Le tatouage du dos la montre de dos, où qu'elle en soit.
        for by in [0.0, 2.0, 4.0, -9.0] {
            turn.drag(by);
            for back in [true, true, false] {
                turn.show(back);
                assert_eq!(settled(&mut turn), (back, 0.0));
            }
        }
    }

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

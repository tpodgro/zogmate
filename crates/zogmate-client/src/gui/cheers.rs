//! Les réactions pendant les jeux : un émoji au-dessus de la flamme d'un joueur.
//!
//! Chaque table dit où elle a peint ses flammes (`Seats::spot`) ; les émojis
//! viennent se poser par-dessus. Une seule réaction par personne à la fois.

use super::games::{Seats, arc};
use super::i18n::tr;
use super::theme::{self, pal};
use super::{ServerView, emoji, icons, motion, pace};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use zogmate_proto::games::{CHEER_EVERY, CHEER_SHOWN, CHEERS, Stage, Table};
use zogmate_proto::refuge::RefugePhase;
use zogmate_proto::rights;
use zogmate_proto::wolves::WolfPhase;

const EVERY: Duration = Duration::from_millis(CHEER_EVERY);
const SHOWN: Duration = Duration::from_millis(CHEER_SHOWN);
/// L'arrivée et le départ, en secondes.
const ARRIVES: f32 = 0.3;
const LEAVES: f32 = 0.35;
/// Émojis par ligne, dans le choix.
const PER_ROW: usize = 6;

/// Une flamme qui vient d'être peinte.
pub struct Spot {
    pub(super) seat: usize,
    pub(super) center: Pos2,
    pub(super) r: f32,
    /// La réaction se met à côté de la tête, pas au-dessus.
    beside: bool,
}

#[derive(Default)]
pub struct Cheers {
    /// La réaction de chacun, par identité.
    live: HashMap<String, (String, Instant)>,
    /// Ma dernière réaction.
    sent: Option<Instant>,
}

impl Seats<'_> {
    /// Note où est la flamme de quelqu'un, si on la voit.
    pub fn spot(&self, p: &egui::Painter, seat: usize, center: Pos2, r: f32, beside: bool) {
        if p.clip_rect().contains(center) {
            self.spots.borrow_mut().push(Spot {
                seat,
                center,
                r,
                beside,
            });
        }
    }
}

/// Ce serveur et mon rôle permettent-ils de réagir ?
pub fn allowed(v: &ServerView) -> bool {
    v.protocol >= 33 && v.may_in(v.my_channel(), rights::REACT)
}

/// Une réaction en pleine nuit dirait qui est là, et un éteint se tairait mal :
/// au refuge, on ne réagit qu'en réunion, entre vivants, ou une fois le jour levé.
/// Au village, on ne réagit que le jour, entre vivants.
pub fn fair(t: &Table) -> bool {
    if let Stage::Wolves(w) = &t.stage {
        let alive = t.me.is_some_and(|m| !w.dead.contains(&m));
        return w.phase == WolfPhase::Over || !w.phase.is_night() && alive;
    }
    let Stage::Refuge(r) = &t.stage else {
        return true;
    };
    match r.phase {
        RefugePhase::Roles | RefugePhase::Night => false,
        RefugePhase::Meeting | RefugePhase::Verdict => t.me.is_some_and(|m| !r.gone.contains(&m)),
        RefugePhase::Over => true,
    }
}

/// Taille et transparence d'une réaction, `age` secondes après son arrivée.
fn pose(age: f32) -> (f32, f32) {
    if motion::calm() {
        return (1.0, 1.0);
    }
    let left = SHOWN.as_secs_f32() - age;
    let grown = motion::bounce(age / ARRIVES).max(0.0);
    (grown, (left / LEAVES).clamp(0.0, 1.0))
}

impl Cheers {
    /// Quelqu'un réagit : sa nouvelle réaction remplace la précédente.
    pub fn hear(&mut self, identity: &str, emoji: String) {
        self.live
            .insert(identity.to_string(), (emoji, Instant::now()));
    }

    /// Le bouton du bandeau, et ses émojis. Rend celui que j'ai choisi. `more` ajoute
    /// de quoi lancer un objet ; à `true`, son choix est fait et le menu se ferme.
    pub fn button(
        &mut self,
        ui: &mut egui::Ui,
        more: impl FnOnce(&mut egui::Ui) -> bool,
    ) -> Option<&'static str> {
        let since = self.sent.map(|at| at.elapsed()).filter(|t| *t < EVERY);
        let tip = tr("Réagir au-dessus de ta flamme");
        let r = ui
            .add_enabled_ui(since.is_none(), |ui| {
                icons::button_with(ui, icons::REACT, tip, 40.0, None, false)
            })
            .inner;
        if let Some(since) = since {
            // L'anneau se remplit jusqu'à la prochaine réaction permise.
            let k = since.as_secs_f32() / EVERY.as_secs_f32();
            let line = Stroke::new(3.0_f32, theme::ORANGE);
            arc(ui.painter(), r.rect.center(), 17.0, k, line);
            pace::animate(ui.ctx(), pace::REST);
            return None;
        }
        let mut chosen = None;
        // Choisir un objet mène au choix du joueur : le menu reste ouvert.
        let stays = egui::PopupCloseBehavior::CloseOnClickOutside;
        egui::Popup::menu(&r).close_behavior(stays).show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(2.0);
            for row in CHEERS.chunks(PER_ROW) {
                ui.horizontal(|ui| {
                    for e in row {
                        if emoji::emoji_button(ui, e, 30.0, tr("Réagir")) {
                            chosen = Some(*e);
                            ui.close();
                        }
                    }
                });
            }
            if more(ui) {
                ui.close();
            }
        });
        if chosen.is_some() {
            self.sent = Some(Instant::now());
        }
        chosen
    }

    /// Pose les réactions sur les flammes, dans la zone du jeu. `line` : les lignes
    /// déjà prises en haut.
    pub fn show(&mut self, ui: &egui::Ui, area: Rect, seats: &Seats, mut line: f32) {
        self.live.retain(|_, (_, at)| at.elapsed() < SHOWN);
        if self.live.is_empty() {
            return;
        }
        let spots = seats.spots.borrow();
        for (i, seat) in seats.all.iter().enumerate() {
            let Some((e, at)) = self.live.get(&seat.identity) else {
                continue;
            };
            let (grown, shown) = pose(at.elapsed().as_secs_f32());
            match spots.iter().find(|s| s.seat == i) {
                Some(spot) => bubble(ui, area, spot, e, grown, shown),
                None => {
                    // Sa flamme n'est pas à l'écran : on dit qui réagit.
                    named(ui, area, line, &seat.name, e, shown);
                    line += 1.0;
                }
            }
        }
        if motion::calm() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else {
            pace::animate(ui.ctx(), pace::REST);
        }
    }
}

/// L'émoji dans sa bulle, dont la pointe montre la flamme.
fn bubble(ui: &egui::Ui, area: Rect, spot: &Spot, e: &str, grown: f32, shown: f32) {
    let half = (spot.r * 0.62).clamp(15.0, 30.0);
    let up = if spot.beside {
        vec2(spot.r * 0.8 + half * 0.5, -spot.r * 0.75 - half * 0.3)
    } else {
        vec2(0.0, -spot.r * 1.05 - half * 0.75)
    };
    // Elle peut mordre un peu sur le bandeau, pour laisser voir le visage.
    let edge = area.with_min_y(area.top() - 12.0).shrink(half + 3.0);
    let center = edge.clamp(spot.center + up);
    let half = half * grown;
    let fill = pal().raised.gamma_multiply(shown);
    let p = ui.painter();
    let toward = (spot.center - center).normalized();
    let side = toward.rot90() * half * 0.34;
    let base = center + toward * half * 0.86;
    let tail = vec![base + side, base - side, center + toward * half * 1.36];
    p.circle_filled(
        center + vec2(0.0, 2.0),
        half + 1.5,
        Color32::from_black_alpha((70.0 * shown) as u8),
    );
    p.add(egui::Shape::convex_polygon(tail, fill, Stroke::NONE));
    p.circle_filled(center, half, fill);
    let inner = Rect::from_center_size(center, Vec2::splat(half * 1.36));
    emoji::paint_named(ui, e, inner, Color32::WHITE.gamma_multiply(shown));
}

/// L'émoji et le nom de qui réagit, en haut du jeu.
pub(super) fn named(ui: &egui::Ui, area: Rect, line: f32, name: &str, e: &str, shown: f32) {
    let top = pos2(area.center().x, area.top() + 8.0 + line * 40.0);
    let ink = pal().strong.gamma_multiply(shown);
    let font = theme::bold_font(14.0);
    let laid = emoji::fit(ui, name, &font, ink, 180.0);
    let wide = laid.galley.size().x;
    let rect = Rect::from_center_size(top + vec2(0.0, 17.0), vec2(wide + 56.0, 34.0));
    let fill = pal().raised.gamma_multiply(shown);
    ui.painter().rect_filled(rect, 17.0, fill);
    let at = Rect::from_center_size(rect.left_center() + vec2(22.0, 0.0), Vec2::splat(22.0));
    emoji::paint_named(ui, e, at, Color32::WHITE.gamma_multiply(shown));
    let from = rect.left_center() + vec2(40.0, 0.0);
    emoji::paint_line(ui, from, name, font, ink, 180.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cheer_is_drawn_and_accepted() {
        for e in CHEERS {
            assert!(zogmate_proto::valid_reaction(e), "{e}");
            assert_eq!(emoji::find(e).len(), 1, "{e} n'est pas sur la planche");
        }
    }

    #[test]
    fn a_new_cheer_replaces_the_last() {
        let mut cheers = Cheers::default();
        cheers.hear("ana", "😂".into());
        cheers.hear("ana", "👏".into());
        assert_eq!(cheers.live.len(), 1);
        assert_eq!(cheers.live["ana"].0, "👏");
    }
}

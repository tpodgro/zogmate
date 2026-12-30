//! Au poker, quand mon temps s'achève : la fenêtre passe devant, un décompte
//! s'affiche et elle tremble comme après un poke. Chacun choisit, depuis la table.
//! Mêmes règles que `nudgeTick` dans `poker.js`.

use super::alerts::Go;
use super::games::Seats;
use super::i18n::tr;
use super::{App, extras, form, games, motion, poker, theme};
use eframe::egui::{self, Rect, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use zogmate_proto::games::{Stage, Table};

/// Revenue devant, la fenêtre met un instant à reprendre sa place.
const SETTLE: Duration = Duration::from_millis(300);
/// Restée réduite plus longtemps, elle ne tremblera pas.
const GIVE_UP: Duration = Duration::from_secs(2);

/// Les dernières secondes, où le décompte change de couleur.
const HOT: u32 = 3;

/// Ce que je veux quand il ne me reste plus que `seconds` secondes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub seconds: u32,
    pub front: bool,
    pub count: bool,
    pub shake: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            seconds: 10,
            front: true,
            count: true,
            shake: true,
        }
    }
}

impl Options {
    /// Millisecondes avant la fin où l'on prévient. Sur un tour court, pas avant
    /// d'en avoir laissé passer le tiers.
    fn from(&self, total: u32) -> u32 {
        (self.seconds * 1000).min(total / 3 * 2)
    }
}

#[derive(Default)]
pub(super) struct Nudge {
    /// Ce tour a déjà prévenu.
    rung: bool,
    /// La fenêtre doit trembler à partir de cet instant.
    due: Option<Instant>,
    /// Une fenêtre agrandie ne bouge pas : la table tremble dedans.
    inside: Option<Instant>,
}

impl Nudge {
    /// Faut-il prévenir maintenant ? Une seule fois par tour.
    fn rings(&mut self, mine: bool, left: u32, from: u32) -> bool {
        if !mine || left > from + 1000 {
            self.rung = false;
        }
        let late = mine && left > 0 && left <= from;
        late && !std::mem::replace(&mut self.rung, true)
    }

    /// De combien la table est poussée en ce moment.
    pub fn push(&self) -> Vec2 {
        let since = self.inside.map(|at| at.elapsed().as_secs_f32());
        since.and_then(extras::tremor).unwrap_or_default()
    }
}

/// Est-ce à moi de jouer, au poker, sans m'être absenté ?
fn my_turn(t: &Table) -> bool {
    let Stage::Poker(p) = &t.stage else {
        return false;
    };
    let hand = t.me.and_then(|m| p.hands.get(usize::from(m)));
    p.turn.is_some() && p.turn == t.me && hand.is_some_and(|h| !h.away)
}

impl App {
    pub(super) fn nudge_tick(&mut self, ctx: &egui::Context) {
        let options = self.settings.poker_nudge.clone();
        let table = self.play.table.as_ref().filter(|_| !self.play.halt.on());
        let (mine, total) = table.map_or((false, 0), |t| (my_turn(t), t.total));
        let left = self.play.remaining();
        if self.play.nudge.rings(mine, left, options.from(total)) {
            let mut due = Instant::now();
            if options.front {
                // Des réglages de serveur ou de canal pas encore enregistrés restent
                // ouverts.
                if !self.game_on_screen() && self.desk.is_none() && self.room.is_none() {
                    self.follow_alert(Go::Game);
                }
                if !self.focused {
                    due += SETTLE;
                    self.come_forward(ctx);
                }
            }
            self.play.nudge.due = options.shake.then_some(due);
        }
        let Some(due) = self.play.nudge.due else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        let small = ctx.input(|i| i.viewport().minimized) == Some(true);
        if due.elapsed() > GIVE_UP {
            self.play.nudge.due = None;
        } else if !wait.is_zero() || small {
            ctx.request_repaint_after(wait.max(Duration::from_millis(50)));
        } else {
            self.play.nudge.due = None;
            if !self.shake_window(ctx) {
                self.play.nudge.inside = Some(Instant::now());
            }
        }
    }

    /// Les secondes qui me restent, en grand à côté de ma flamme.
    pub(super) fn ui_countdown(&self, ui: &egui::Ui, room: Rect, t: &Table, seats: &Seats) {
        let options = &self.settings.poker_nudge;
        let left = self.play.remaining();
        if !options.count || !my_turn(t) || left == 0 || left > options.from(t.total) {
            return;
        }
        let spots = seats.spots.borrow();
        let Some(me) = spots.iter().find(|s| Some(s.seat) == seats.me) else {
            return;
        };
        let secs = left.div_ceil(1000);
        let r = (room.height() * 0.06).clamp(32.0, 46.0);
        // À gauche de ma flamme et de son cercle, ou au-dessus quand c'est étroit.
        let ring = me.r * 1.28 + 14.0 + r;
        let mut at = me.center - vec2(ring, 0.0);
        if at.x - r < room.left() + 8.0 {
            at = pos2(me.center.x.max(room.left() + r + 8.0), me.center.y - ring);
        }
        let beat = motion::changed(ui.ctx(), ui.id().with("décompte"), secs, 0.35);
        let size = r * 1.05 * motion::pop(beat, 0.07);
        let p = ui.painter().with_clip_rect(room);
        // Une plaque sombre et de l'or, comme les noms et les jetons. Le bord se vide avec
        // le temps, et rougeoie à la fin.
        let ink = if secs <= HOT {
            theme::ORANGE
        } else {
            theme::HEART
        };
        p.circle_filled(at, r, poker::PLATE.gamma_multiply(0.9));
        let edge = r - 4.0;
        p.circle_stroke(at, edge, Stroke::new(3.0_f32, ink.gamma_multiply(0.18)));
        let k = left as f32 / options.from(t.total) as f32;
        games::arc(&p, at, edge, k, Stroke::new(3.0_f32, ink));
        let middle = egui::Align2::CENTER_CENTER;
        p.text(at, middle, secs, theme::title_font(size), ink);
    }

    /// Les options, sous le bouton du bandeau.
    pub(super) fn ui_nudge(&mut self, ui: &mut egui::Ui) {
        ui.set_width(350.0);
        let o = &mut self.settings.poker_nudge;
        let mut changed = false;
        form::group(ui, tr("Quand mon temps s'achève"), |ui| {
            let times = [(5, "5 s"), (10, "10 s"), (15, "15 s")];
            changed |= form::pick(ui, tr("Me prévenir à"), "", &mut o.seconds, &times);
            changed |= form::toggle(
                ui,
                &mut o.front,
                tr("Mettre Zogmate au premier plan"),
                tr("Et revenir à la table"),
            );
            changed |= form::toggle(ui, &mut o.count, tr("Afficher un grand décompte"), "");
            changed |= form::toggle(
                ui,
                &mut o.shake,
                tr("Faire trembler la fenêtre"),
                tr("Comme pour un poke"),
            );
        });
        if changed {
            self.settings.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turn_rings_once() {
        let mut n = Nudge::default();
        assert!(!n.rings(true, 20_000, 10_000));
        assert!(n.rings(true, 9_900, 10_000));
        // Une nouvelle vue de la table recale un peu le temps : on ne le redit pas.
        assert!(!n.rings(true, 10_200, 10_000));
        assert!(!n.rings(true, 9_800, 10_000));
        // Le tour suivant, même si celui des autres est passé inaperçu.
        assert!(!n.rings(true, 30_000, 10_000));
        assert!(n.rings(true, 10_000, 10_000));
        assert!(!n.rings(false, 5_000, 10_000));
        assert!(n.rings(true, 5_000, 10_000));
        // Trop tard, ou pas de limite de temps.
        assert!(!Nudge::default().rings(true, 0, 10_000));
    }

    #[test]
    fn a_short_turn_does_not_ring_at_once() {
        let o = Options::default();
        assert_eq!(o.from(30_000), 10_000);
        assert_eq!(o.from(15_000), 10_000);
        assert_eq!(o.from(9_000), 6_000);
    }
}

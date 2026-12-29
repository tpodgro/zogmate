//! Une corvée en cours : la carte où elle se joue, ce qu'elle fait entendre, et le
//! moment où elle est finie. Les mini-jeux eux-mêmes sont dans `toys`.

use super::easel::{Easel, HIGH, Hand, P, WIDE};
use super::i18n::tr;
use super::toys::{Dice, Going, Toy, Turn};
use super::{icons, motion, pace, theme};
use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke, vec2};
use zogmate_proto::refuge::Place;
use zogmate_server::games::chart::{Gesture, chart};

/// Taille du plateau, en points.
pub const BOARD: egui::Vec2 = vec2(WIDE, HIGH);
const TRAY: Color32 = Color32::from_rgb(0x1f, 0x14, 0x1b);
const GREEN: Color32 = Color32::from_rgb(0x7e, 0xd0, 0x69);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Chore(u8),
    /// Rallumer les lanternes après une bourrasque.
    Relight,
}

pub struct Doing {
    pub task: Task,
    place: Place,
    look: &'static str,
    toy: Toy,
    dice: Dice,
    from: f64,
    /// Où était le doigt à l'image d'avant.
    hand: Option<P>,
    missed: Option<f64>,
    done: Option<f64>,
    /// Les bruitages de cette image, et si l'on verse quelque chose.
    pub said: Vec<&'static str>,
    pub pours: bool,
}

impl Doing {
    pub fn new(task: Task, place: Place, now: f64) -> Self {
        let (gesture, look) = match task {
            Task::Chore(n) => {
                let c = &chart(place).chores[usize::from(n)];
                (c.gesture, c.look.as_str())
            }
            Task::Relight => (Gesture::Light, ""),
        };
        let mut dice = Dice((now * 1000.0) as u32 ^ 0x5bd1_e995);
        Self {
            task,
            place,
            look,
            toy: Toy::new(gesture, &mut dice),
            dice,
            from: now,
            hand: None,
            missed: None,
            done: None,
            said: vec![],
            pours: false,
        }
    }

    pub fn title(&self) -> &'static str {
        match self.task {
            Task::Chore(n) => tr(&chart(self.place).chores[usize::from(n)].name),
            Task::Relight => tr("Rallumer les lanternes"),
        }
    }

    pub fn hint(&self) -> &'static str {
        self.toy.hint()
    }

    /// Ce que fait la main sur le plateau.
    fn hand(&mut self, ui: &egui::Ui, area: Rect) -> Hand {
        let r = ui.interact(area, ui.id().with("corvée"), Sense::click_and_drag());
        let k = area.width() / WIDE;
        let (at, pressed, space) = ui.input(|i| {
            let at = i.pointer.latest_pos();
            (at, i.pointer.any_pressed(), i.key_pressed(Key::Space))
        });
        // Un geste commencé sur le plateau peut en déborder un peu.
        let down = r.is_pointer_button_down_on() || r.dragged();
        let at = at.filter(|at| down || area.contains(*at)).map(|at| {
            let q = (at - area.min) / k;
            (q.x, q.y)
        });
        let moved = match (at, self.hand) {
            (Some(a), Some(b)) => super::easel::apart(a, b),
            _ => 0.0,
        };
        self.hand = at;
        Hand {
            at,
            down,
            // Un clic bref peut commencer et finir dans la même image.
            pressed: pressed && (down || r.contains_pointer()) || space,
            moved,
        }
    }

    /// Le plateau. Vrai une fois la corvée finie, et montrée finie.
    pub fn ui(&mut self, ui: &mut egui::Ui, area: Rect) -> bool {
        let now = ui.input(|i| i.time);
        let p = ui.painter().with_clip_rect(area);
        pace::animate(ui.ctx(), pace::LIVELY);
        let mut h = self.hand(ui, area);
        if self.done.is_some() {
            h = Hand::default();
        }
        self.pours = false;
        let from = self.said.len();
        let going = self.toy.turn(&mut Turn {
            e: Easel { p: &p, area },
            h,
            t: (now - self.from) as f32,
            // Réussie, elle reste comme elle est.
            dt: if self.done.is_some() {
                0.0
            } else {
                pace::dt(ui.ctx(), 0.1)
            },
            dice: &mut self.dice,
            said: &mut self.said,
            pours: &mut self.pours,
            look: self.look,
            place: self.place,
        });
        if self.done.is_some() {
            self.said.truncate(from);
            self.pours = false;
        } else {
            match going {
                Going::On => {}
                Going::Missed => {
                    self.missed = Some(now);
                    self.said.push("rate");
                }
                Going::Done => {
                    self.done = Some(now);
                    self.pours = false;
                    self.said.push("corvee");
                }
            }
        }
        let line = |ink: Color32, width: f32| {
            let line = Stroke::new(width, ink);
            p.rect_stroke(area.shrink(2.0), 15.0, line, egui::StrokeKind::Inside);
        };
        if let Some(at) = self.missed.filter(|at| now - at < 0.35) {
            let k = 1.0 - ((now - at) / 0.35) as f32;
            line(theme::DANGER.gamma_multiply(k), 5.0);
        }
        let Some(at) = self.done else { return false };
        let k = (((now - at) / 0.3) as f32).min(1.0);
        p.rect_filled(area, 16.0, TRAY.gamma_multiply(0.6 * k));
        line(GREEN.gamma_multiply(k), 5.0);
        let size = 84.0 * motion::bounce(k).max(0.05);
        p.circle_filled(area.center(), size * 0.72, GREEN.gamma_multiply(k));
        icons::paint_scaled(
            &p,
            icons::CHECK,
            area.center(),
            84.0,
            theme::INK,
            size / 84.0,
        );
        now - at > 0.6
    }
}

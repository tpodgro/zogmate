//! Les corvées du refuge : six petits gestes, chacun fini en quelques secondes.
//! Mêmes règles et mêmes proportions que `chores.js`.

use super::i18n::tr;
use super::{icons, look, motion, pace, theme};
use eframe::egui::{self, Color32, Id, Pos2, Rect, Sense, Stroke, pos2, vec2};
use std::f32::consts::TAU;
use zogmate_server::games::chart::{Gesture, chart};

/// Taille du plateau, en points.
pub const BOARD: egui::Vec2 = vec2(392.0, 262.0);
const TRAY: Color32 = Color32::from_rgb(0x1f, 0x14, 0x1b);
const GOLD: Color32 = theme::HEART;
const GREEN: Color32 = Color32::from_rgb(0x7e, 0xd0, 0x69);
const TINTS: [u32; 6] = [0xff502b, 0xf2b84b, 0x2f9c86, 0x7cc4ff, 0xf08fc0, 0x8a4fd0];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    Chore(u8),
    /// Rallumer les lanternes après une bourrasque.
    Relight,
}

enum Game {
    Aim {
        hits: u8,
        zone: f32,
    },
    Recall {
        order: [usize; 4],
        said: usize,
        /// Début de la démonstration.
        from: f64,
        lit: Option<(usize, f64)>,
    },
    Scrub {
        spots: Vec<(Pos2, f32)>,
    },
    Tune {
        now: [f32; 3],
        goal: [f32; 3],
    },
    Fill {
        full: [f32; 3],
    },
    Sort {
        places: [usize; 6],
        next: usize,
    },
}

pub struct Doing {
    pub task: Task,
    game: Game,
    /// De quoi varier d'une fois sur l'autre.
    seed: u32,
    missed: Option<f64>,
    done: Option<f64>,
    /// Les bruitages de cette image, et si l'on verse quelque chose.
    pub said: Vec<&'static str>,
    pub pours: bool,
    /// Ce qui bouge en ce moment, pour n'en faire entendre que les changements.
    ticks: [i32; 3],
    rubbed: f32,
}

/// Une corvée réussie monte la gamme.
const NOTES: [&str; 6] = ["note1", "note2", "note3", "note4", "note5", "note6"];
const CHIMES: [&str; 4] = ["grelot1", "grelot2", "grelot3", "grelot4"];
const RUBS: [&str; 3] = ["frotte1", "frotte2", "frotte3"];

/// Où une corvée se remplit sans déborder.
const LEVEL: (f32, f32) = (0.70, 0.92);
/// Largeur de la zone à toucher.
const ZONE: f32 = 0.2;
const SHOW: f64 = 0.55;

impl Doing {
    pub fn new(task: Task, now: f64) -> Self {
        let gesture = match task {
            Task::Chore(n) => chart().chores[usize::from(n)].gesture,
            Task::Relight => Gesture::Sort,
        };
        let mut doing = Self {
            task,
            game: Game::Fill { full: [0.0; 3] },
            seed: (now * 1000.0) as u32 ^ 0x5bd1_e995,
            missed: None,
            done: None,
            said: vec![],
            pours: false,
            ticks: [-1; 3],
            rubbed: 0.0,
        };
        doing.game = match gesture {
            Gesture::Aim => Game::Aim {
                hits: 0,
                zone: doing.chance(),
            },
            Gesture::Recall => Game::Recall {
                order: [0; 4].map(|_| (doing.chance() * 4.0) as usize % 4),
                said: 0,
                from: now + 0.5,
                lit: None,
            },
            Gesture::Scrub => {
                let spot = |n: usize| {
                    let (col, row) = ((n % 4) as f32, (n / 4) as f32);
                    let (dx, dy) = (doing.chance() - 0.5, doing.chance() - 0.5);
                    let x = 0.14 + 0.24 * col + 0.1 * dx;
                    let y = 0.25 + 0.5 * row + 0.2 * dy;
                    (pos2(x, y), 1.0)
                };
                Game::Scrub {
                    spots: (0..8).map(spot).collect(),
                }
            }
            Gesture::Tune => {
                let goal = [0; 3].map(|_| 0.1 + 0.8 * doing.chance());
                // Au départ, chaque curseur est loin de son repère.
                Game::Tune {
                    now: goal.map(|g| if g > 0.5 { g - 0.4 } else { g + 0.4 }),
                    goal,
                }
            }
            Gesture::Fill => Game::Fill { full: [0.0; 3] },
            Gesture::Sort => {
                let mut places = [0, 1, 2, 3, 4, 5];
                for i in (1..6).rev() {
                    places.swap(i, (doing.chance() * (i + 1) as f32) as usize % (i + 1));
                }
                Game::Sort { places, next: 0 }
            }
        };
        doing
    }

    fn chance(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let x = self.seed ^ (self.seed >> 15);
        (x.wrapping_mul(2_246_822_519) >> 8) as f32 / (1 << 24) as f32
    }

    pub fn title(&self) -> &'static str {
        match self.task {
            Task::Chore(n) => tr(&chart().chores[usize::from(n)].name),
            Task::Relight => tr("Rallumer les lanternes"),
        }
    }

    pub fn hint(&self) -> &'static str {
        match self.game {
            Game::Aim { .. } => tr("Touche quand la braise passe dans la zone, trois fois"),
            Game::Recall { .. } => tr("Regarde l'ordre, puis refais-le"),
            Game::Scrub { .. } => tr("Frotte jusqu'à ce qu'il ne reste rien"),
            Game::Tune { .. } => tr("Amène chaque curseur sur son repère"),
            Game::Fill { .. } => tr("Reste appuyé, et lâche entre les deux traits"),
            Game::Sort { .. } => tr("Touche-les dans l'ordre"),
        }
    }

    /// Le plateau. Vrai une fois la corvée finie, et montrée finie.
    pub fn ui(&mut self, ui: &mut egui::Ui, area: Rect) -> bool {
        let t = ui.input(|i| i.time);
        let p = ui.painter().with_clip_rect(area);
        p.rect_filled(area, 16.0, TRAY);
        ui.ctx().request_repaint();
        let id = ui.id().with("corvée");
        let finished = match self.done {
            Some(_) => false,
            None => self.play(ui, &p, id, area, t),
        };
        if finished {
            self.done = Some(t);
            self.pours = false;
            self.said.push("corvee");
        }
        if let Some(at) = self.missed.filter(|at| t - at < 0.35) {
            let k = 1.0 - ((t - at) / 0.35) as f32;
            let red = theme::DANGER.gamma_multiply(k);
            let line = Stroke::new(3.0_f32, red);
            p.rect_stroke(area.shrink(2.0), 15.0, line, egui::StrokeKind::Inside);
        }
        let Some(at) = self.done else { return false };
        let k = (((t - at) / 0.3) as f32).min(1.0);
        p.rect_filled(area, 16.0, TRAY.gamma_multiply(0.75 * k));
        let size = 74.0 * motion::bounce(k).max(0.05);
        p.circle_filled(area.center(), size * 0.72, GREEN.gamma_multiply(k));
        icons::paint_scaled(
            &p,
            icons::CHECK,
            area.center(),
            74.0,
            theme::INK,
            size / 74.0,
        );
        t - at > 0.55
    }

    fn play(&mut self, ui: &egui::Ui, p: &egui::Painter, id: Id, area: Rect, t: f64) -> bool {
        let at = |x: f32, y: f32| area.min + vec2(x, y) * area.size();
        let mut fresh = None;
        let mut missed = false;
        let mut heard = vec![];
        let mut pours = false;
        let ticks = &mut self.ticks;
        let rubbed = &mut self.rubbed;
        let out = match &mut self.game {
            Game::Aim { hits, zone } => {
                let bar = Rect::from_center_size(at(0.5, 0.5), vec2(area.width() * 0.86, 44.0));
                let r = ui.interact(area, id, Sense::click());
                let key = ui.input(|i| i.key_pressed(egui::Key::Space));
                // Il va et vient, un peu plus vite à chaque coup.
                let pace = 0.75 + 0.15 * f64::from(*hits);
                let k = ((t * pace).fract() * 2.0 - 1.0).abs() as f32;
                let low = *zone * (1.0 - ZONE);
                p.rect_filled(bar, 22.0, look::rgb(0x3a2833));
                let x = |k: f32| bar.left() + 22.0 + k * (bar.width() - 44.0);
                let good = Rect::from_x_y_ranges(x(low)..=x(low + ZONE), bar.y_range());
                p.rect_filled(good, 8.0, GREEN);
                let ember = pos2(x(k), bar.center().y);
                p.circle_filled(ember, 27.0, theme::ORANGE.gamma_multiply(0.35));
                p.circle_filled(ember, 18.0, theme::ORANGE);
                p.circle_filled(ember, 9.0, GOLD);
                for n in 0..3 {
                    let on = n < *hits;
                    let ink = if on { GREEN } else { look::rgb(0x3a2833) };
                    p.circle_filled(at(0.42 + 0.08 * f32::from(n), 0.82), 9.0, ink);
                }
                if r.is_pointer_button_down_on() && ui.input(|i| i.pointer.any_pressed()) || key {
                    if (low - 0.02..=low + ZONE + 0.02).contains(&k) {
                        heard.push(NOTES[usize::from(*hits) * 2]);
                        *hits += 1;
                        fresh = Some(());
                    } else {
                        *hits = hits.saturating_sub(1);
                        missed = true;
                    }
                }
                *hits >= 3
            }
            Game::Recall {
                order,
                said,
                from,
                lit,
            } => {
                let step = (t - *from) / SHOW;
                let shown = ((0.0..4.0).contains(&step) && step.fract() < 0.72)
                    .then(|| order[step as usize]);
                // Chaque clochette sonne une fois, même deux fois de suite la même.
                let now = shown.map_or(-1, |_| step as i32);
                if let Some(n) = shown.filter(|_| ticks[0] != now) {
                    heard.push(CHIMES[n]);
                }
                ticks[0] = now;
                let mine = t >= *from + 4.0 * SHOW;
                for (n, tint) in TINTS.iter().enumerate().take(4) {
                    let c = at(0.16 + 0.227 * n as f32, 0.48);
                    let box_ = Rect::from_center_size(c, vec2(78.0, 120.0));
                    let r = ui.interact(box_, id.with(n), Sense::click());
                    let glows = shown == Some(n)
                        || lit.is_some_and(|(l, at)| l == n && t - at < 0.25)
                        || mine && r.hovered() && r.is_pointer_button_down_on();
                    let ink = look::rgb(*tint);
                    let body = if glows {
                        ink
                    } else {
                        theme::mix(TRAY, ink, 0.45)
                    };
                    if glows {
                        p.circle_filled(c, 54.0, ink.gamma_multiply(0.25));
                    }
                    // Une clochette.
                    p.circle_filled(c + vec2(0.0, 27.0), 9.0, body);
                    p.circle_filled(c - vec2(0.0, 6.0), 29.0, body);
                    let skirt = Rect::from_center_size(c + vec2(0.0, 9.0), vec2(58.0, 32.0));
                    p.rect_filled(skirt, 5.0, body);
                    let rim = Rect::from_center_size(c + vec2(0.0, 23.0), vec2(72.0, 9.0));
                    p.rect_filled(rim, 4.5, body);
                    if mine && r.clicked() {
                        *lit = Some((n, t));
                        heard.push(CHIMES[n]);
                        if order[*said] == n {
                            *said += 1;
                        } else {
                            (*said, *from) = (0, t + 0.6);
                            missed = true;
                        }
                    }
                }
                for n in 0..4 {
                    let ink = if n < *said {
                        GREEN
                    } else {
                        look::rgb(0x3a2833)
                    };
                    p.circle_filled(at(0.38 + 0.08 * n as f32, 0.87), 7.0, ink);
                }
                *said >= 4
            }
            Game::Scrub { spots } => {
                let r = ui.interact(area, id, Sense::click_and_drag());
                let brush = ui
                    .input(|i| i.pointer.latest_pos())
                    .filter(|b| area.contains(*b));
                let moved = ui.input(|i| i.pointer.delta().length());
                let on = r.is_pointer_button_down_on() || r.dragged();
                for (n, (spot, dirt)) in spots.iter_mut().enumerate() {
                    let c = at(spot.x, spot.y);
                    if let Some(b) = brush.filter(|b| on && b.distance(c) < 42.0)
                        && *dirt > 0.0
                    {
                        let _ = b;
                        *dirt -= (moved * 0.007).min(0.2);
                        *rubbed += moved;
                        if *dirt <= 0.02 {
                            heard.push("choix");
                        }
                    }
                    let k = dirt.max(0.0);
                    if k <= 0.02 {
                        continue;
                    }
                    let ash = look::rgb(0x8f8490).gamma_multiply(0.35 + 0.65 * k);
                    for i in 0..6 {
                        let a = i as f32 / 6.0 * TAU + n as f32;
                        let far = vec2(a.cos() * 17.0, a.sin() * 12.0);
                        p.circle_filled(c + far, (9.0 + (i * 7 % 5) as f32) * k.sqrt(), ash);
                    }
                    p.circle_filled(c, 15.0 * k.sqrt(), ash);
                }
                if *rubbed > 110.0 {
                    *rubbed = 0.0;
                    ticks[0] = (ticks[0] + 1) % 3;
                    heard.push(RUBS[ticks[0] as usize]);
                }
                if let Some(b) = brush {
                    let ink = if on {
                        GOLD
                    } else {
                        Color32::from_white_alpha(120)
                    };
                    p.circle_stroke(b, 24.0, Stroke::new(3.0_f32, ink));
                }
                spots.iter().all(|s| s.1 <= 0.02)
            }
            Game::Tune { now, goal } => {
                let mut held = false;
                let mut good = true;
                for n in 0..3 {
                    let y = at(0.0, 0.22 + 0.28 * n as f32).y;
                    let rail = Rect::from_x_y_ranges(
                        area.left() + 34.0..=area.right() - 34.0,
                        y - 5.0..=y + 5.0,
                    );
                    let hit = rail.expand2(vec2(24.0, 24.0));
                    let r = ui.interact(hit, id.with(n), Sense::click_and_drag());
                    if let Some(at) = r.interact_pointer_pos() {
                        now[n] = ((at.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
                        held = true;
                    }
                    let right = (now[n] - goal[n]).abs() < 0.035;
                    // Un cran tous les trentièmes, et un autre bruit à la bonne place.
                    let tick = if right { 100 } else { (now[n] * 30.0) as i32 };
                    let last = std::mem::replace(&mut ticks[n], tick);
                    if last >= 0 && last != tick {
                        heard.push(if right { "cale" } else { "cran" });
                    }
                    good &= right;
                    p.rect_filled(rail, 5.0, look::rgb(0x3a2833));
                    let x = |k: f32| rail.left() + k * rail.width();
                    let mark = Rect::from_center_size(pos2(x(goal[n]), y), vec2(26.0, 42.0));
                    let ink = if right { GREEN } else { GOLD };
                    p.rect_stroke(
                        mark,
                        9.0,
                        Stroke::new(3.0_f32, ink),
                        egui::StrokeKind::Middle,
                    );
                    p.circle_filled(pos2(x(now[n]), y), 15.0, look::rgb(TINTS[n]));
                    p.circle_filled(pos2(x(now[n]), y), 6.0, Color32::WHITE);
                }
                good && !held
            }
            Game::Fill { full } => {
                let dt = pace::dt(ui.ctx(), 0.05);
                let mut good = 0;
                for (n, k) in full.iter_mut().enumerate() {
                    let c = at(0.2 + 0.3 * n as f32, 0.5);
                    let pot = Rect::from_center_size(c, vec2(86.0, 170.0));
                    let r = ui.interact(pot, id.with(n), Sense::click_and_drag());
                    let level = |k: f32| pot.bottom() - 6.0 - k * (pot.height() - 12.0);
                    let right = (LEVEL.0..=LEVEL.1).contains(k);
                    let down = r.is_pointer_button_down_on();
                    let was = std::mem::replace(&mut ticks[n], i32::from(down));
                    pours |= down;
                    if was == 1 && !down && right {
                        heard.push("plein");
                    }
                    if down {
                        *k += dt * 0.55;
                        if *k > 1.0 {
                            *k = 0.0;
                            missed = true;
                        }
                    } else if *k > LEVEL.1 {
                        *k = 0.0;
                        missed = true;
                    } else if right {
                        good += 1;
                    }
                    p.rect_filled(pot, 18.0, look::rgb(0x3a2833));
                    let water = Rect::from_x_y_ranges(
                        pot.left() + 6.0..=pot.right() - 6.0,
                        level(*k)..=pot.bottom() - 6.0,
                    );
                    let ink = if right && !down {
                        GREEN
                    } else {
                        look::rgb(0x7cc4ff)
                    };
                    if *k > 0.0 {
                        p.rect_filled(water, 12.0, ink);
                    }
                    for edge in [LEVEL.0, LEVEL.1] {
                        let line = Stroke::new(3.0_f32, GOLD);
                        p.hline(pot.x_range(), level(edge), line);
                    }
                }
                good == 3
            }
            Game::Sort { places, next } => {
                let mut picked = None;
                for (place, n) in places.iter().enumerate() {
                    let (col, row) = ((place % 3) as f32, (place / 3) as f32);
                    let c = at(0.2 + 0.3 * col, 0.28 + 0.45 * row);
                    let jar = Rect::from_center_size(c, vec2(76.0, 84.0));
                    let r = ui.interact(jar, id.with(place), Sense::click());
                    let done = n < next;
                    let ink = look::rgb(TINTS[*n]);
                    let ink = if done { ink } else { ink.gamma_multiply(0.45) };
                    p.rect_filled(jar, 20.0, ink);
                    if r.hovered() && !done {
                        let line = Stroke::new(3.0_f32, GOLD);
                        p.rect_stroke(jar, 20.0, line, egui::StrokeKind::Outside);
                    }
                    let lid = Rect::from_center_size(jar.center_top(), vec2(52.0, 12.0));
                    p.rect_filled(lid, 5.0, look::rgb(0xf6e6cc));
                    let font = theme::title_font(32.0);
                    let middle = egui::Align2::CENTER_CENTER;
                    p.text(c + vec2(0.0, 4.0), middle, n + 1, font, Color32::WHITE);
                    if r.clicked() && !done {
                        picked = Some(*n);
                    }
                }
                match picked {
                    Some(n) if n == *next => {
                        heard.push(NOTES[n]);
                        *next += 1;
                    }
                    Some(_) => {
                        *next = 0;
                        missed = true;
                    }
                    None => {}
                }
                *next >= 6
            }
        };
        if fresh.is_some() {
            let new = self.chance();
            if let Game::Aim { zone, .. } = &mut self.game {
                *zone = new;
            }
        }
        if missed {
            self.missed = Some(t);
            heard.push("rate");
        }
        self.said.append(&mut heard);
        self.pours = pours;
        out
    }
}

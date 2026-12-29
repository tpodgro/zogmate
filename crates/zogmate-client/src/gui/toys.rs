//! Les mini-jeux des corvées. Mêmes règles et mêmes proportions que `chores.js` : un
//! plateau de 480 sur 320, le temps en secondes depuis l'ouverture.

use super::easel::{
    CREAM, DULL, Easel, GOLD, GREEN, HIGH, Hand, INK, P, RED, TINTS, WIDE, apart, rgb,
};
use super::i18n::tr;
use super::icons;
use eframe::egui::Color32;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use zogmate_proto::refuge::Place;
use zogmate_server::games::chart::{Gesture, chart};

/// De quoi varier d'une fois sur l'autre.
pub struct Dice(pub u32);

impl Dice {
    pub fn chance(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let x = self.0 ^ (self.0 >> 15);
        (x.wrapping_mul(2_246_822_519) >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.chance()
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.chance() * n as f32) as usize).min(n - 1)
    }

    fn order(&mut self, n: usize) -> Vec<usize> {
        let mut all: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            all.swap(i, self.below(i + 1));
        }
        all
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Going {
    On,
    /// Une erreur : on recule un peu.
    Missed,
    Done,
}

/// Une image du jeu : où dessiner, ce que fait la main, et ce qui s'entend.
pub struct Turn<'a> {
    pub e: Easel<'a>,
    pub h: Hand,
    pub t: f32,
    pub dt: f32,
    pub dice: &'a mut Dice,
    pub said: &'a mut Vec<&'static str>,
    pub pours: &'a mut bool,
    /// L'habit de la corvée, et la carte où l'on joue.
    pub look: &'a str,
    pub place: Place,
}

impl Turn<'_> {
    fn say(&mut self, name: &'static str) {
        self.said.push(name);
    }

    /// Où en est ce qui se rapproche de son but en douceur.
    fn ease(&self, pace: f32) -> f32 {
        1.0 - (-self.dt * pace).exp()
    }
}

const NOTES: [&str; 6] = ["note1", "note2", "note3", "note4", "note5", "note6"];
const CHIMES: [&str; 5] = ["grelot1", "grelot2", "grelot3", "grelot4", "grelot5"];
const RUBS: [&str; 3] = ["frotte1", "frotte2", "frotte3"];
const BELLS: [&str; 5] = ["cloche1", "cloche2", "cloche3", "cloche4", "cloche5"];
/// Trois familles de trois.
const THINGS: [&str; 9] = [
    "pomme",
    "carotte",
    "pain",
    "cle",
    "scie",
    "ampoule",
    "bonnet",
    "chaussette",
    "gant",
];
const NEEDLE: Color32 = rgb(0xe0483a);
const LEAF: Color32 = rgb(0x58a34a);
const NIGHT: Color32 = rgb(0x241b2b);

/// L'écart entre deux angles, du plus court côté.
fn veer(a: f32, b: f32) -> f32 {
    (b - a + PI).rem_euclid(TAU) - PI
}

fn white(alpha: f32) -> Color32 {
    Color32::from_white_alpha((alpha * 255.0) as u8)
}

fn black(alpha: f32) -> Color32 {
    Color32::from_black_alpha((alpha * 255.0) as u8)
}

fn down(line: &[P], x: f32, y: f32) -> Vec<P> {
    line.iter().map(|q| (q.0 + x, q.1 + y)).collect()
}

pub enum Toy {
    Aim(Aim),
    Recall(Recall),
    Scrub(Scrub),
    Tune(Tune),
    Fill(Fill),
    Sort(Sort),
    Link(Link),
    Wave(Wave),
    Wire(Wire),
    Pipe(Pipe),
    Catch(Catch),
    Crack(Crack),
    Weigh(Weigh),
    Mend(Mend),
    Pairs(Pairs),
    Clock(Clock),
    Trace(Trace),
    Crank(Crank),
    Code(Code),
    Track(Track),
    Light(Light),
}

impl Toy {
    pub fn new(gesture: Gesture, d: &mut Dice) -> Self {
        match gesture {
            Gesture::Aim => Self::Aim(Aim::new(d)),
            Gesture::Recall => Self::Recall(Recall::new(d)),
            Gesture::Scrub => Self::Scrub(Scrub::default()),
            Gesture::Tune => Self::Tune(Tune::new(d)),
            Gesture::Fill => Self::Fill(Fill::new(d)),
            Gesture::Sort => Self::Sort(Sort::new(d)),
            Gesture::Link => Self::Link(Link::new(d)),
            Gesture::Wave => Self::Wave(Wave::new(d)),
            Gesture::Wire => Self::Wire(Wire::new(d)),
            Gesture::Pipe => Self::Pipe(Pipe::new(d)),
            Gesture::Catch => Self::Catch(Catch::new(d)),
            Gesture::Crack => Self::Crack(Crack::new(d)),
            Gesture::Weigh => Self::Weigh(Weigh::new(d)),
            Gesture::Mend => Self::Mend(Mend::new(d)),
            Gesture::Pairs => Self::Pairs(Pairs::new(d)),
            Gesture::Clock => Self::Clock(Clock::new(d)),
            Gesture::Trace => Self::Trace(Trace::new(d)),
            Gesture::Crank => Self::Crank(Crank::default()),
            Gesture::Code => Self::Code(Code::new(d)),
            Gesture::Track => Self::Track(Track::new(d)),
            Gesture::Light => Self::Light(Light::new(d)),
        }
    }

    pub fn hint(&self) -> &'static str {
        match self {
            Self::Aim(_) => tr("Frappe quand la braise passe dans la zone verte"),
            Self::Recall(_) => tr("Écoute l'ordre, puis refais-le"),
            Self::Scrub(_) => tr("Frotte jusqu'à ce que tout soit propre"),
            Self::Tune(_) => tr("Tiens les trois aiguilles dans le vert, toutes en même temps"),
            Self::Fill(_) => tr("Reste appuyé, et lâche entre les deux traits"),
            Self::Sort(_) => tr("Glisse chaque objet dans la caisse de sa famille"),
            Self::Link(_) => tr("Relie les étoiles dans l'ordre du modèle"),
            Self::Wave(_) => tr("Tourne les boutons jusqu'à recouvrir l'onde dorée"),
            Self::Wire(_) => tr("Relie les fils de même couleur"),
            Self::Pipe(_) => tr("Tourne les tuyaux pour amener l'eau à la sortie"),
            Self::Catch(_) => tr("Attrape huit lucioles, sans toucher les guêpes"),
            Self::Crack(_) => tr("Tourne le cadran, et arrête-toi sur chaque nombre"),
            Self::Weigh(_) => tr("Pose les bons poids pour équilibrer la balance"),
            Self::Mend(_) => tr("Échange les morceaux pour refaire le dessin"),
            Self::Pairs(_) => tr("Retourne les cartes deux par deux, et trouve les paires"),
            Self::Clock(_) => tr("Tourne les deux aiguilles jusqu'à la bonne heure"),
            Self::Trace(_) => tr("Garde le bouton appuyé et suis la ligne"),
            Self::Crank(_) => tr("Tourne la manivelle, et garde l'aiguille dans le vert"),
            Self::Code(_) => tr("Retiens les signes, puis tape-les dans le même ordre"),
            Self::Track(_) => tr("Garde ta cible au milieu de la lunette"),
            Self::Light(_) => tr("Allume tout : chaque lanterne change aussi ses voisines"),
        }
    }

    /// Dessine, lit la main, et dit où l'on en est.
    pub fn turn(&mut self, c: &mut Turn) -> Going {
        match self {
            Self::Aim(g) => g.turn(c),
            Self::Recall(g) => g.turn(c),
            Self::Scrub(g) => g.turn(c),
            Self::Tune(g) => g.turn(c),
            Self::Fill(g) => g.turn(c),
            Self::Sort(g) => g.turn(c),
            Self::Link(g) => g.turn(c),
            Self::Wave(g) => g.turn(c),
            Self::Wire(g) => g.turn(c),
            Self::Pipe(g) => g.turn(c),
            Self::Catch(g) => g.turn(c),
            Self::Crack(g) => g.turn(c),
            Self::Weigh(g) => g.turn(c),
            Self::Mend(g) => g.turn(c),
            Self::Pairs(g) => g.turn(c),
            Self::Clock(g) => g.turn(c),
            Self::Trace(g) => g.turn(c),
            Self::Crank(g) => g.turn(c),
            Self::Code(g) => g.turn(c),
            Self::Track(g) => g.turn(c),
            Self::Light(g) => g.turn(c),
        }
    }
}

// -- Planter des clous ---------------------------------------------------------

pub struct Aim {
    hits: u8,
    zone: f32,
    swing: f32,
    fumble: f32,
}

impl Aim {
    fn new(d: &mut Dice) -> Self {
        Self {
            hits: 0,
            zone: d.chance(),
            swing: -9.0,
            fumble: -9.0,
        }
    }

    /// Où est la braise, et la zone à toucher : son début et sa largeur.
    fn now(&self, t: f32) -> (f32, f32, f32) {
        let hits = f32::from(self.hits);
        // Elle va et vient, un peu plus vite à chaque clou.
        let k = ((t * (0.62 + 0.13 * hits)).fract() * 2.0 - 1.0).abs();
        let wide = 0.19 - 0.025 * hits;
        (k, self.zone * (1.0 - wide), wide)
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        let (k, low, wide) = self.now(c.t);
        let blow = ((c.t - self.swing) / 0.16).clamp(0.0, 1.0);
        let x = |n: u8| 84.0 + 104.0 * f32::from(n);
        for n in 0..4 {
            let into = match (n + 1).cmp(&self.hits) {
                std::cmp::Ordering::Less => 1.0,
                std::cmp::Ordering::Equal => blow,
                std::cmp::Ordering::Greater => 0.0,
            };
            c.e.put("clou", x(n), 146.0 + 62.0 * into);
        }
        c.e.put("planche", 240.0, 216.0);
        let striking = blow < 1.0 && self.hits > 0;
        let on = if striking { self.hits - 1 } else { self.hits }.min(3);
        let dip = if striking {
            (blow * FRAC_PI_2).sin()
        } else {
            0.0
        };
        let late = c.t - self.fumble;
        let shake = if late < 0.35 {
            (late * 60.0).sin() * 5.0 * (1.0 - late / 0.35)
        } else {
            0.0
        };
        let at = (x(on) + 50.0 - 6.0 * dip, 74.0 + 62.0 * dip + shake);
        c.e.put_as("marteau", at, 1.0, 0.5 - 0.62 * dip, 1.0);
        let (y, left) = (286.0, 60.0);
        let bar = |k: f32| left + k * 360.0;
        c.e.plate(240.0, y, 400.0, 34.0);
        c.e.slab(bar(low), y - 13.0, wide * 360.0, 26.0, 7.0, GREEN);
        let middle = bar(low + wide / 2.0) - 3.0;
        c.e.slab(middle, y - 13.0, 6.0, 26.0, 3.0, rgb(0xd8ffc8));
        let ember = rgb(0xff502b);
        c.e.disc((bar(k), y), 20.0, ember.gamma_multiply(0.35));
        c.e.disc((bar(k), y), 13.0, ember);
        c.e.disc((bar(k), y), 6.5, GOLD);
        if !c.h.pressed || blow < 1.0 {
            return Going::On;
        }
        if !(low - 0.012..=low + wide + 0.012).contains(&k) {
            self.hits = self.hits.saturating_sub(1);
            self.fumble = c.t;
            return Going::Missed;
        }
        self.zone = c.dice.chance();
        self.hits += 1;
        self.swing = c.t;
        c.say("marteau");
        if self.hits >= 4 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Refaire un air ------------------------------------------------------------

pub struct Recall {
    order: Vec<usize>,
    done: usize,
    from: f32,
    lit: Option<(usize, f32)>,
    tick: i32,
}

/// Le temps de chaque cloche.
const RING: f32 = 0.44;

impl Recall {
    fn new(d: &mut Dice) -> Self {
        Self {
            order: (0..5).map(|_| d.below(5)).collect(),
            done: 0,
            from: 0.5,
            lit: None,
            tick: -1,
        }
    }

    fn mine(&self, t: f32) -> bool {
        t >= self.from + 5.0 * RING
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        let mut out = Going::On;
        let step = (c.t - self.from) / RING;
        let shown = ((0.0..5.0).contains(&step) && step.fract() < 0.75)
            .then(|| (step as i32, self.order[step as usize]));
        // Chaque cloche sonne une fois, même deux fois de suite la même.
        if let Some((_, n)) = shown.filter(|s| s.0 != self.tick) {
            c.say(CHIMES[n]);
            self.lit = Some((n, c.t));
        }
        self.tick = shown.map_or(-1, |s| s.0);
        let mine = self.mine(c.t);
        c.e.slab(22.0, 48.0, 436.0, 16.0, 8.0, rgb(0x5a3422));
        c.e.slab(22.0, 48.0, 436.0, 6.0, 3.0, rgb(0x8a5432));
        for n in 0..5 {
            let x = 64.0 + 88.0 * n as f32;
            let over = mine && c.h.over(x, 130.0, 84.0, 150.0);
            let rung = self.lit.filter(|l| l.0 == n).map_or(9.0, |l| c.t - l.1);
            let sway = if rung < 0.9 {
                (rung * 22.0).sin() * 0.28 * (-rung * 4.0).exp()
            } else {
                0.0
            };
            if rung < 0.35 {
                let k = 0.9 * (1.0 - rung / 0.35);
                c.e.glow((x, 134.0), 66.0, 72.0, TINTS[n], k);
            }
            // Elle se balance autour de son attache.
            let at = (x - 62.0 * sway.sin(), 62.0 + 62.0 * sway.cos());
            let alpha = if mine || rung < 0.4 { 1.0 } else { 0.62 };
            let k = if over { 1.11 } else { 1.05 };
            c.e.put_as(BELLS[n], at, k, sway, alpha);
            if over && c.h.pressed {
                self.lit = Some((n, c.t));
                c.say(CHIMES[n]);
                if self.order.get(self.done) == Some(&n) {
                    self.done += 1;
                    if self.done >= 5 {
                        out = Going::Done;
                    }
                } else {
                    (self.done, self.from) = (0, c.t + 0.8);
                    out = Going::Missed;
                }
            }
        }
        c.e.pips(240.0, 262.0, self.done, 5);
        out
    }
}

// -- Frotter ---------------------------------------------------------------------

struct Stain {
    at: P,
    r: f32,
    dirt: f32,
}

#[derive(Default)]
pub struct Scrub {
    spots: Vec<Stain>,
    rubbed: f32,
    tick: usize,
}

impl Scrub {
    fn turn(&mut self, c: &mut Turn) -> Going {
        let snow = c.look == "neige";
        let (scene, thing, w, h, round) = match c.look {
            "lentille" => ("metal", "lentille", 206.0, 206.0, true),
            "vitre" => ("pierre", "vitre", 270.0, 220.0, false),
            "neige" => ("etabli", "cour", 312.0, 232.0, false),
            _ => ("nappe", "assiette", 214.0, 214.0, true),
        };
        if self.spots.is_empty() {
            for n in 0..48 {
                let u = ((n % 8) as f32 + 0.5) / 8.0 - 0.5;
                let v = ((n / 8) as f32 + 0.5) / 6.0 - 0.5;
                if round && u.hypot(v) >= 0.46 {
                    continue;
                }
                let d = &mut *c.dice;
                self.spots.push(Stain {
                    at: (
                        240.0 + u * w + d.between(-7.0, 7.0),
                        160.0 + v * h + d.between(-7.0, 7.0),
                    ),
                    r: d.between(21.0, 29.0),
                    // Quelques taches tiennent plus que les autres.
                    dirt: if d.chance() < 0.18 { 2.0 } else { 1.0 },
                });
            }
        }
        c.e.ground(scene);
        c.e.put(thing, 240.0, 160.0);
        for one in &mut self.spots {
            if c.h.down && one.dirt > 0.0 && apart(c.h.spot(), one.at) < 34.0 {
                one.dirt -= (c.h.moved * 0.011).min(0.3);
                self.rubbed += c.h.moved * 0.4;
                if one.dirt <= 0.05 {
                    one.dirt = 0.0;
                }
            }
            if one.dirt <= 0.0 {
                continue;
            }
            let k = one.dirt.min(1.0);
            let (ink, alpha) = match (snow, one.dirt > 1.0) {
                (true, true) => (0xcfe0f2, 0.45 + 0.5 * k),
                (true, false) => (0xf4f9ff, 0.45 + 0.5 * k),
                (false, true) => (0x4d3b2c, 0.2 + 0.6 * k),
                (false, false) => (0x7d6a55, 0.2 + 0.6 * k),
            };
            for i in 0..4 {
                let a = i as f32 / 4.0 * TAU + one.r;
                let at = (
                    one.at.0 + a.cos() * one.r * 0.5,
                    one.at.1 + a.sin() * one.r * 0.42,
                );
                let r = one.r * (0.5 + 0.1 * (i % 3) as f32) * k.sqrt();
                c.e.disc(at, r, rgb(ink).gamma_multiply(alpha * 0.75));
            }
        }
        if self.rubbed > 60.0 {
            self.rubbed = 0.0;
            self.tick = (self.tick + 1) % 3;
            c.say(RUBS[self.tick]);
        }
        if let Some((x, y)) = c.h.at {
            if c.h.down && !snow {
                for i in 0..6 {
                    let i = i as f32;
                    let at = (
                        x + (c.t * 3.0 + i * 2.0).sin() * 42.0,
                        y + (c.t * 2.4 + i * 1.7).cos() * 28.0,
                    );
                    c.e.disc(at, 3.0 + i % 3.0 * 2.0, white(0.6));
                }
            }
            let tool = if snow { "pelle" } else { "eponge" };
            let sway = if c.h.down {
                (c.t * 16.0).sin() * 0.12
            } else {
                0.0
            };
            c.e.put_as(tool, (x, y), 1.0, sway, 1.0);
        }
        let left: f32 = self.spots.iter().map(|s| s.dirt).sum();
        let left = left / self.spots.len() as f32;
        c.e.gauge(240.0, 302.0, 180.0, 1.0 - left);
        if left < 0.02 { Going::Done } else { Going::On }
    }
}

// -- Tenir la pression -------------------------------------------------------------

pub struct Tune {
    at: [f32; 3],
    goal: [f32; 3],
    fall: [f32; 3],
    spin: [f32; 3],
    good: [bool; 3],
    kept: f32,
}

impl Tune {
    fn new(d: &mut Dice) -> Self {
        Self {
            at: [0; 3].map(|_| d.between(0.1, 0.35)),
            goal: [0; 3].map(|_| d.between(0.45, 0.8)),
            fall: [0; 3].map(|_| d.between(0.06, 0.1)),
            spin: [0.0; 3],
            good: [false; 3],
            kept: 0.0,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        let mut out = Going::On;
        for n in 0..3 {
            let x = 96.0 + 144.0 * n as f32;
            let down = c.h.down && c.h.over(x, 236.0, 110.0, 100.0);
            let dot = |v: f32, r: f32| {
                let a = PI * (0.75 + 1.5 * v);
                (x + a.cos() * r, 104.0 + a.sin() * r)
            };
            let pace = if down {
                0.5
            } else {
                -self.fall[n] - 0.03 * (c.t * 2.0 + n as f32 * 2.0).sin()
            };
            self.at[n] = (self.at[n] + pace * c.dt.min(0.05)).max(0.0);
            if down {
                self.spin[n] += c.dt * 3.4;
            }
            if self.at[n] >= 1.0 {
                self.at[n] = 0.15;
                out = Going::Missed;
            }
            let right = (self.at[n] - self.goal[n]).abs() < 0.115;
            if right && !self.good[n] {
                c.say("cale");
            }
            self.good[n] = right;
            c.e.slab(x - 7.0, 160.0, 14.0, 60.0, 4.0, rgb(0x8a5a3a));
            c.e.slab(x - 7.0, 160.0, 5.0, 60.0, 2.0, rgb(0xd9794a));
            c.e.put("manometre", x, 104.0);
            let arc: Vec<P> = (0..13)
                .map(|i| dot(self.goal[n] - 0.115 + 0.23 * i as f32 / 12.0, 35.0))
                .collect();
            c.e.wire(&arc, 7.0, if right { GREEN } else { LEAF });
            c.e.wire(&[dot(self.at[n], -9.0), dot(self.at[n], 38.0)], 4.5, NEEDLE);
            c.e.disc((x, 104.0), 7.0, NIGHT);
            let k = if down { 1.05 } else { 1.12 };
            c.e.put_as("soupape", (x, 236.0), k, self.spin[n], 1.0);
        }
        self.kept = if self.good == [true; 3] {
            self.kept + c.dt
        } else {
            (self.kept - c.dt * 0.7).max(0.0)
        };
        c.e.gauge(240.0, 300.0, 200.0, self.kept / 1.5);
        if self.kept >= 1.5 { Going::Done } else { out }
    }
}

// -- Remplir -------------------------------------------------------------------------

pub struct Fill {
    full: [f32; 3],
    goal: [f32; 3],
    ok: [bool; 3],
    held: Option<usize>,
}

/// Demi-hauteur de la zone où lâcher.
const BAND: f32 = 0.055;

impl Fill {
    fn new(d: &mut Dice) -> Self {
        Self {
            full: [0.0; 3],
            goal: [0; 3].map(|_| d.between(0.42, 0.86)),
            ok: [false; 3],
            held: None,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("nappe");
        let (ink, light) = match c.look {
            "huile" => (rgb(0xf2c33d), rgb(0xfff0a0)),
            "chocolat" => (rgb(0x7a4326), rgb(0xc98a5a)),
            _ => (rgb(0xf08a34), rgb(0xffc27a)),
        };
        let mut out = Going::On;
        let jar = |n: usize| 96.0 + 144.0 * n as f32;
        if c.h.pressed {
            self.held = (0..3).find(|n| !self.ok[*n] && c.h.over(jar(*n), 196.0, 112.0, 200.0));
        }
        *c.pours = c.h.down && self.held.is_some();
        let (low, high) = (286.0, 150.0);
        let y = |k: f32| low - k * high;
        for n in 0..3 {
            let x = jar(n);
            let down = *c.pours && self.held == Some(n);
            if down {
                self.full[n] += c.dt.min(0.05) * (0.3 + 0.55 * self.full[n]);
                if self.full[n] > 1.0 {
                    (self.full[n], self.held) = (0.0, None);
                    out = Going::Missed;
                }
            }
            if self.held == Some(n) && !c.h.down {
                self.held = None;
                if (self.full[n] - self.goal[n]).abs() <= BAND {
                    self.ok[n] = true;
                    c.say("plein");
                } else if self.full[n] > self.goal[n] {
                    self.full[n] = 0.0;
                    out = Going::Missed;
                }
            }
            // Un bocal : son ombre, ce qu'il contient, son verre et ses reflets.
            c.e.slab(x - 44.0, low, 96.0, 14.0, 7.0, black(0.2));
            c.e.slab(x - 44.0, 126.0, 88.0, 166.0, 16.0, white(0.38));
            if self.full[n] > 0.01 {
                let top = y(self.full[n]);
                let round = 12f32.min((low - top) / 2.0);
                c.e.slab(x - 38.0, top, 76.0, low - top, round, ink);
                let wave = if down { 2.5 } else { 0.8 };
                let line: Vec<P> = (0..13)
                    .map(|i| {
                        let i = i as f32;
                        let up = (c.t * 7.0 + i).sin() * wave;
                        (x - 36.0 + i * 6.0, top + 2.0 + up)
                    })
                    .collect();
                c.e.wire(&line, 5.0, light);
            }
            c.e.frame(x - 44.0, 126.0, 88.0, 166.0, 16.0, white(0.85));
            c.e.slab(x - 34.0, 142.0, 8.0, 118.0, 4.0, white(0.55));
            let ring = if self.ok[n] { GREEN } else { CREAM };
            c.e.slab(x - 50.0, 118.0, 100.0, 14.0, 7.0, ring);
            let mark = if self.ok[n] { GREEN } else { rgb(0xc2352b) };
            for edge in [-BAND, BAND] {
                let y = y(self.goal[n] + edge);
                c.e.wire(&[(x - 42.0, y), (x + 42.0, y)], 3.0, mark);
            }
            if down {
                let to = y(self.full[n]);
                c.e.wire(&[(x - 12.0, 92.0), (x - 12.0, to)], 9.0, ink);
                c.e.wire(&[(x - 14.0, 92.0), (x - 14.0, to)], 2.5, light);
            }
            let (at, a) = if down {
                ((x + 40.0, 62.0), -0.62)
            } else {
                ((x + 30.0, 72.0), 0.0)
            };
            let alpha = if self.ok[n] { 0.35 } else { 1.0 };
            c.e.put_as("pichet", at, 0.9, a, alpha);
        }
        if self.ok == [true; 3] {
            Going::Done
        } else {
            out
        }
    }
}

// -- Ranger ----------------------------------------------------------------------------

struct Thing {
    n: usize,
    home: P,
    at: P,
    put: bool,
}

pub struct Sort {
    list: Vec<Thing>,
    held: Option<usize>,
}

fn crate_x(n: usize) -> f32 {
    88.0 + 152.0 * n as f32
}

impl Sort {
    fn new(d: &mut Dice) -> Self {
        let spots = d.order(8);
        let things = d.order(9);
        let list = (things.into_iter().zip(spots))
            .map(|(n, s)| {
                let home = (
                    66.0 + 116.0 * (s % 4) as f32 + d.between(-14.0, 14.0),
                    52.0 + 78.0 * (s / 4) as f32 + d.between(-8.0, 8.0),
                );
                Thing {
                    n,
                    home,
                    at: home,
                    put: false,
                }
            })
            .collect();
        Self { list, held: None }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        let mut out = Going::On;
        if c.h.pressed {
            let near = |o: &Thing| !o.put && apart(c.h.spot(), o.at) < 34.0;
            self.held = self.list.iter().rposition(near);
            if self.held.is_some() {
                c.say("prend");
            }
        }
        for n in 0..3 {
            let x = crate_x(n);
            let over = self.held.is_some() && c.h.over(x, 256.0, 146.0, 110.0);
            c.e.put_as(
                "caisse",
                (x, 256.0),
                if over { 1.05 } else { 1.0 },
                0.0,
                1.0,
            );
            c.e.disc((x, 256.0), 25.0, CREAM);
            let ring = if over { GREEN } else { rgb(0x5a3422) };
            c.e.hoop((x, 256.0), 25.0, 3.0, ring);
            c.e.put_as(THINGS[n * 3], (x, 256.0), 0.68, 0.0, 1.0);
        }
        if let Some(i) = self.held.filter(|_| !c.h.down) {
            let o = &mut self.list[i];
            let inside =
                |n: &usize| (o.at.0 - crate_x(*n)).abs() <= 73.0 && (o.at.1 - 256.0).abs() <= 58.0;
            if let Some(n) = (0..3).find(inside) {
                if o.n / 3 == n {
                    o.put = true;
                    c.say("pose");
                } else {
                    out = Going::Missed;
                }
            }
            self.held = None;
        }
        let k = c.ease(12.0);
        for (i, o) in self.list.iter_mut().enumerate().filter(|o| !o.1.put) {
            if self.held == Some(i) {
                o.at = c.h.at.unwrap_or(o.at);
                continue;
            }
            o.at.0 += (o.home.0 - o.at.0) * k;
            o.at.1 += (o.home.1 - o.at.1) * k;
            let big = if c.h.over(o.at.0, o.at.1, 60.0, 60.0) {
                1.12
            } else {
                1.0
            };
            c.e.put_as(THINGS[o.n], o.at, big, 0.0, 1.0);
        }
        if let Some(i) = self.held {
            let o = &self.list[i];
            let at = (o.at.0, o.at.1 - 4.0);
            c.e.put_as(THINGS[o.n], at, 1.25, (c.t * 9.0).sin() * 0.08, 1.0);
        }
        if self.list.iter().all(|o| o.put) {
            Going::Done
        } else {
            out
        }
    }
}

// -- Relier les étoiles --------------------------------------------------------------------

pub struct Link {
    stars: Vec<P>,
    others: Vec<P>,
    next: usize,
}

const SKIES: [&[P]; 4] = [
    &[
        (0.0, 0.25),
        (0.2, 0.12),
        (0.38, 0.28),
        (0.55, 0.4),
        (0.62, 0.72),
        (0.92, 0.82),
        (1.0, 0.45),
    ],
    &[
        (0.0, 0.7),
        (0.18, 0.2),
        (0.42, 0.62),
        (0.6, 0.15),
        (0.8, 0.55),
        (1.0, 0.1),
    ],
    &[
        (0.1, 0.0),
        (0.32, 0.3),
        (0.5, 0.52),
        (0.86, 0.4),
        (1.0, 0.78),
        (0.6, 1.0),
        (0.22, 0.86),
    ],
    &[
        (0.0, 0.5),
        (0.22, 0.05),
        (0.5, 0.2),
        (0.78, 0.0),
        (1.0, 0.42),
        (0.7, 0.72),
        (0.4, 1.0),
    ],
];

impl Link {
    fn new(d: &mut Dice) -> Self {
        let flip = d.chance() < 0.5;
        let stars: Vec<P> = (SKIES[d.below(SKIES.len())].iter())
            .map(|(x, y)| {
                let x = if flip { 1.0 - x } else { *x };
                (70.0 + 270.0 * x, 62.0 + 150.0 * y)
            })
            .collect();
        let mut others: Vec<P> = vec![];
        while others.len() < 5 {
            let at = (d.between(40.0, 440.0), d.between(100.0, 232.0));
            if stars.iter().chain(&others).all(|o| apart(*o, at) > 40.0) {
                others.push(at);
            }
        }
        Self {
            stars,
            others,
            next: 1,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("nuit");
        let mut out = Going::On;
        let all: Vec<P> = self.stars.iter().chain(&self.others).copied().collect();
        let hand = c.h.spot();
        let near = (all.iter()).position(|o| c.h.down && apart(*o, hand) < 22.0);
        if near == Some(self.next) {
            c.say(NOTES[(self.next - 1).min(5)]);
            self.next += 1;
        } else if near.is_some_and(|n| n + 1 != self.next) && c.h.pressed {
            self.next = self.next.saturating_sub(2).max(1);
            out = Going::Missed;
        }
        let done = &self.stars[..self.next];
        let thread = rgb(0xffe9b0);
        c.e.wire(done, 9.0, rgb(0xffd58a).gamma_multiply(0.25));
        c.e.wire(done, 3.5, thread);
        if c.h.down && self.next < self.stars.len() {
            let from = self.stars[self.next - 1];
            c.e.wire(&[from, hand], 2.5, thread.gamma_multiply(0.5));
        }
        for (n, at) in all.iter().enumerate() {
            let (lit, last) = (n < self.next, n + 1 == self.next);
            let beat = 1.2 * (c.t * 3.0 + n as f32 * 1.7).sin();
            let r = 5.0 + beat + if last { 2.0 } else { 0.0 };
            let (halo, k, ink) = if lit {
                (0xffd58a, 0.9, 0xfff3d0)
            } else {
                (0xa9c4ff, 0.55, 0xe6eeff)
            };
            c.e.glow(*at, r * 4.5, r * 4.5, rgb(halo), k);
            c.e.disc(*at, r, rgb(ink));
            if last {
                let r = 13.0 + 2.0 * (c.t * 6.0).sin();
                c.e.hoop(*at, r, 2.5, rgb(0xffd58a));
            }
        }
        // Le modèle, sur son carton : le départ y est plus gros.
        let (mx, my, k) = (398.0, 262.0, 0.36);
        let small = |q: &P| (mx + (q.0 - 205.0) * k, my + (q.1 - 137.0) * k);
        c.e.slab(mx - 66.0, my - 44.0, 132.0, 88.0, 12.0, CREAM);
        c.e.frame(mx - 66.0, my - 44.0, 132.0, 88.0, 12.0, rgb(0xb98a50));
        let model: Vec<P> = self.stars.iter().map(small).collect();
        c.e.wire(&model, 2.5, rgb(0x7a4630));
        for (n, at) in model.iter().enumerate() {
            let (r, ink) = if n == 0 {
                (6.5, 0xff502b)
            } else {
                (4.0, 0x5a3422)
            };
            c.e.disc(*at, r, rgb(ink));
        }
        if self.next >= self.stars.len() {
            Going::Done
        } else {
            out
        }
    }
}

// -- Capter une onde ------------------------------------------------------------------------

pub struct Wave {
    goal: [f32; 3],
    now: [f32; 3],
    held: Option<usize>,
    from: f32,
    ticks: [i32; 3],
    kept: f32,
}

/// De combien chaque bouton peut s'écarter.
const SLACK: [f32; 3] = [0.035, 0.07, 0.05];

impl Wave {
    fn new(d: &mut Dice) -> Self {
        let goal = [0; 3].map(|_| d.between(0.12, 0.88));
        // Au départ, chaque bouton est loin de sa place.
        let now = goal.map(|v| {
            let far = d.between(0.3, 0.45);
            if v > 0.5 { v - far } else { v + far }
        });
        Self {
            goal,
            now,
            held: None,
            from: 0.0,
            ticks: now.map(|v| (v * 24.0) as i32),
            kept: 0.0,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        c.e.put("ecran", 240.0, 104.0);
        let curve = |v: &[f32; 3]| -> Vec<P> {
            let high = 12.0 + 42.0 * v[1];
            (0..61)
                .map(|i| {
                    let k = i as f32 / 60.0;
                    let a = k * TAU * (1.2 + 3.4 * v[0]) + v[2] * TAU;
                    (66.0 + 348.0 * k, 104.0 + high * a.sin())
                })
                .collect()
        };
        let grid = rgb(0x5effb4).gamma_multiply(0.13);
        for i in 1..8 {
            let x = 62.0 + 44.5 * i as f32;
            c.e.wire(&[(x, 40.0), (x, 168.0)], 1.0, grid);
        }
        for i in 0..3 {
            let y = 72.0 + 32.0 * i as f32;
            c.e.wire(&[(62.0, y), (418.0, y)], 1.0, grid);
        }
        let knob = |n: usize| 96.0 + 144.0 * n as f32;
        let hand = c.h.spot().0 - c.h.spot().1;
        if c.h.pressed {
            self.held = (0..3).find(|n| c.h.over(knob(*n), 236.0, 120.0, 110.0));
            self.from = hand;
        }
        if !c.h.down {
            self.held = None;
        }
        if let Some(n) = self.held {
            self.now[n] = (self.now[n] + (hand - self.from) / 260.0).clamp(0.0, 1.0);
            self.from = hand;
        }
        let right = (0..3).all(|n| (self.now[n] - self.goal[n]).abs() < SLACK[n]);
        let (goal, mine) = (curve(&self.goal), curve(&self.now));
        let gold = rgb(0xf2b84b);
        c.e.wire(&goal, 7.0, gold.gamma_multiply(0.35));
        c.e.wire(&goal, 3.0, gold);
        let (halo, ink) = if right {
            (GREEN, rgb(0xc8ffb0))
        } else {
            (rgb(0x5dffc0), rgb(0x5dffc0))
        };
        c.e.wire(&mine, 7.0, halo.gamma_multiply(0.28));
        c.e.wire(&mine, 3.0, ink);
        for (n, name) in [tr("Vitesse"), tr("Hauteur"), tr("Décalage")]
            .into_iter()
            .enumerate()
        {
            let tick = (self.now[n] * 24.0) as i32;
            if std::mem::replace(&mut self.ticks[n], tick) != tick {
                c.say("cran");
            }
            let k = if self.held == Some(n) { 1.1 } else { 1.02 };
            let a = (self.now[n] - 0.5) * 4.7;
            c.e.put_as("bouton", (knob(n), 230.0), k, a, 1.0);
            c.e.text(name, (knob(n), 288.0), 14.0, CREAM);
        }
        self.kept = if right { self.kept + c.dt } else { 0.0 };
        if self.kept > 0.45 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Brancher des fils ------------------------------------------------------------------------

pub struct Wire {
    left: Vec<usize>,
    right: Vec<usize>,
    done: Vec<usize>,
    held: Option<usize>,
    spark: Option<(P, f32)>,
}

fn plug(i: usize) -> f32 {
    44.0 + 58.0 * i as f32
}

impl Wire {
    fn new(d: &mut Dice) -> Self {
        Self {
            left: d.order(5),
            right: d.order(5),
            done: vec![],
            held: None,
            spark: None,
        }
    }

    fn cable(c: &Turn, a: P, b: P, n: usize) {
        let line: Vec<P> = (0..21)
            .map(|i| {
                let k = i as f32 / 20.0;
                let e = k * k * (3.0 - 2.0 * k);
                let sag = (k * PI).sin() * 14.0;
                (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * e + sag)
            })
            .collect();
        c.e.wire(&down(&line, 2.0, 5.0), 13.0, black(0.28));
        c.e.wire(&line, 13.0, TINTS[n]);
        c.e.wire(&down(&line, 0.0, -3.0), 3.0, white(0.45));
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        let mut out = Going::On;
        if c.h.pressed {
            let free = |i: &usize| {
                !self.done.contains(&self.left[*i]) && c.h.over(60.0, plug(*i), 116.0, 54.0)
            };
            self.held = (0..5).find(free);
            if self.held.is_some() {
                c.say("prend");
            }
        }
        for i in 0..5 {
            let y = plug(i);
            for (x, n, side) in [(36.0, self.left[i], 44.0), (444.0, self.right[i], -44.0)] {
                c.e.put("borne", x, y);
                c.e.wire(&[(x, y), (x + side, y)], 13.0, TINTS[n]);
                c.e.wire(&[(x, y - 3.0), (x + side, y - 3.0)], 3.0, white(0.45));
                c.e.disc((x, y), 12.0, NIGHT);
                // Un signe par couleur, pour qui les confond.
                c.e.sign([0, 2, 3, 4, 1][n], (x, y), 6.5, Some(TINTS[n]), 1.0);
            }
        }
        let place = |list: &[usize], n: usize| list.iter().position(|m| *m == n).unwrap_or(0);
        for n in &self.done {
            let a = (80.0, plug(place(&self.left, *n)));
            let b = (400.0, plug(place(&self.right, *n)));
            Self::cable(c, a, b, *n);
        }
        if let Some(i) = self.held {
            let n = self.left[i];
            let hand = c.h.at.unwrap_or((80.0, plug(i)));
            Self::cable(c, (80.0, plug(i)), hand, n);
            c.e.disc(hand, 9.0, rgb(0xe8ad42));
            if !c.h.down {
                match (0..5).find(|i| c.h.over(430.0, plug(*i), 100.0, 56.0)) {
                    Some(to) if self.right[to] == n => {
                        self.done.push(n);
                        self.spark = Some(((400.0, plug(to)), c.t));
                        c.say("etincelle");
                    }
                    Some(_) => {
                        self.done.pop();
                        out = Going::Missed;
                    }
                    None => {}
                }
                self.held = None;
            }
        }
        if let Some((at, from)) = self.spark.filter(|s| c.t - s.1 < 0.3) {
            let k = (c.t - from) / 0.3;
            c.e.glow(at, 60.0, 60.0, rgb(0xffe9a0), 1.0 - k);
            burst(&c.e, at, 46.0 * k, 4.0 * (1.0 - k), rgb(0xfff3b0));
        }
        if self.done.len() >= 5 {
            Going::Done
        } else {
            out
        }
    }
}

/// Des étincelles en cercle.
fn burst(e: &Easel, at: P, far: f32, r: f32, ink: Color32) {
    for i in 0..9 {
        let a = i as f32 / 9.0 * TAU;
        e.disc((at.0 + a.cos() * far, at.1 + a.sin() * far), r, ink);
    }
}

// -- Amener l'eau --------------------------------------------------------------------------------

struct Elbow {
    bend: bool,
    turn: u8,
    shown: f32,
}

impl Elbow {
    /// Ses deux ouvertures : droite, bas, gauche, haut.
    fn opens(&self) -> [u8; 2] {
        let far = if self.bend { 3 } else { 2 };
        [self.turn % 4, (self.turn + far) % 4]
    }
}

pub struct Pipe {
    from: usize,
    to: usize,
    cells: Vec<Elbow>,
    wet: usize,
    kept: f32,
}

const COLS: usize = 5;
const ROWS: usize = 4;
const CELL: f32 = 66.0;
const PIPES: P = (75.0, 28.0);
const SIDES: [(i32, i32); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

fn cell(x: usize, y: usize) -> P {
    (
        PIPES.0 + CELL * (x as f32 + 0.5),
        PIPES.1 + CELL * (y as f32 + 0.5),
    )
}

impl Pipe {
    fn new(d: &mut Dice) -> Self {
        // Un chemin de gauche à droite, puis de quoi le cacher.
        let from = d.below(ROWS);
        let mut bends: Vec<Option<bool>> = vec![None; COLS * ROWS];
        let (mut y, mut by) = (from, 2);
        for x in 0..COLS {
            let mut next = d.below(ROWS);
            if next == y && d.chance() < 0.6 {
                next = (y + 1) % ROWS;
            }
            while y != next {
                let back = if next > y { 3 } else { 1 };
                bends[y * COLS + x] = Some(back != by);
                // La case d'après s'ouvre du côté d'où l'on vient.
                by = back;
                y = if next > y { y + 1 } else { y - 1 };
            }
            bends[y * COLS + x] = Some(by != 2);
            by = 2;
        }
        let mut cells = vec![];
        for bend in bends {
            let turn = d.below(4) as u8;
            cells.push(Elbow {
                bend: bend.unwrap_or_else(|| d.chance() < 0.6),
                turn,
                shown: f32::from(turn),
            });
        }
        let new = Self {
            from,
            to: y,
            cells,
            wet: 0,
            kept: 0.0,
        };
        if new.flooded().1 { Self::new(d) } else { new }
    }

    /// Les tuyaux où l'eau passe, et si elle arrive à la sortie.
    fn flooded(&self) -> (Vec<usize>, bool) {
        let (mut wet, mut out) = (vec![], false);
        let (mut x, mut y, mut by) = (0i32, self.from as i32, 2u8);
        loop {
            if x == COLS as i32 && y == self.to as i32 && by == 2 {
                out = true;
                break;
            }
            if x < 0 || y < 0 || x >= COLS as i32 || y >= ROWS as i32 {
                break;
            }
            let i = y as usize * COLS + x as usize;
            let [a, b] = self.cells[i].opens();
            let on = match by {
                _ if wet.contains(&i) => break,
                _ if a == by => b,
                _ if b == by => a,
                _ => break,
            };
            wet.push(i);
            let (dx, dy) = SIDES[usize::from(on)];
            (x, y, by) = (x + dx, y + dy, (on + 2) % 4);
        }
        (wet, out)
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("pierre");
        c.e.plate(
            240.0,
            PIPES.1 + CELL * 2.0,
            CELL * COLS as f32 + 16.0,
            CELL * ROWS as f32 + 16.0,
        );
        let hot = (0..COLS * ROWS).find(|i| {
            let (x, y) = cell(i % COLS, i / COLS);
            c.h.over(x, y, CELL - 0.1, CELL - 0.1)
        });
        if let Some(i) = hot.filter(|_| c.h.pressed) {
            self.cells[i].turn = (self.cells[i].turn + 1) % 4;
            // Il tourne toujours dans le même sens.
            if self.cells[i].turn == 0 {
                self.cells[i].shown -= 4.0;
            }
            c.say("cran");
        }
        let (wet, out) = self.flooded();
        if wet.len() > self.wet {
            c.say("choix");
        }
        self.wet = wet.len();
        let water = |line: &[P]| {
            c.e.wire(line, 11.0, rgb(0x2f8fe0));
            c.e.wire(line, 5.0, rgb(0x8fdcff));
        };
        for (x, y, on, side) in [(44.0, self.from, true, -14.0), (436.0, self.to, out, 14.0)] {
            let y = cell(0, y).1;
            c.e.put("tuyau_droit", x, y);
            if on {
                water(&[(x - 24.0, y), (x + 24.0, y)]);
            }
            let spin = if out { c.t * 2.0 } else { 0.0 };
            c.e.put_as("soupape", (x + side, y), 0.5, spin, 1.0);
        }
        let k = c.ease(22.0);
        for (i, one) in self.cells.iter_mut().enumerate() {
            let (x, y) = cell(i % COLS, i / COLS);
            one.shown += (f32::from(one.turn) - one.shown) * k;
            if hot == Some(i) {
                c.e.slab(x - 32.0, y - 32.0, 64.0, 64.0, 9.0, white(0.1));
            }
            let name = if one.bend {
                "tuyau_coude"
            } else {
                "tuyau_droit"
            };
            c.e.put_as(name, (x, y), 1.0, one.shown * FRAC_PI_2, 1.0);
            if !wet.contains(&i) {
                continue;
            }
            let [a, b] = one.opens().map(|d| {
                let (dx, dy) = SIDES[usize::from(d)];
                (24.0 * dx as f32, 24.0 * dy as f32)
            });
            if !one.bend {
                water(&[(x + a.0, y + a.1), (x + b.0, y + b.1)]);
                continue;
            }
            let line: Vec<P> = (0..9)
                .map(|i| {
                    let k = i as f32 / 8.0;
                    let (p, q) = ((1.0 - k) * (1.0 - k), k * k);
                    (x + a.0 * p + b.0 * q, y + a.1 * p + b.1 * q)
                })
                .collect();
            water(&line);
        }
        self.kept = if out { self.kept + c.dt } else { 0.0 };
        if self.kept > 0.35 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Attraper des lucioles ---------------------------------------------------------------------------

struct Bug {
    bad: bool,
    seed: f32,
    pace: f32,
    born: f32,
}

impl Bug {
    fn at(&self, t: f32) -> P {
        let k = t * self.pace;
        let wave = |a: f32, b: f32| 0.5 + 0.5 * (k * a + self.seed * b).sin();
        let high = 0.5 + 0.5 * (k * 1.17 + self.seed * 3.7 + 1.0).sin();
        (60.0 + 360.0 * wave(0.83, 2.1), 60.0 + 190.0 * high)
    }
}

pub struct Catch {
    got: usize,
    bugs: Vec<Bug>,
    puff: Option<(P, f32, bool)>,
}

impl Catch {
    fn new(d: &mut Dice) -> Self {
        let bug = |n| Bug {
            bad: n >= 5,
            seed: d.chance() * 40.0,
            pace: d.between(0.75, 1.15),
            born: 0.0,
        };
        Self {
            got: 0,
            bugs: (0..9).map(bug).collect(),
            puff: None,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("jardin");
        let mut out = Going::On;
        let hand = c.h.spot();
        let near = |b: &Bug| apart(hand, b.at(c.t));
        let hit = (self.bugs.iter().enumerate())
            .filter(|(_, b)| c.h.pressed && c.t - b.born > 0.4 && near(b) < 30.0)
            .min_by(|a, b| near(a.1).total_cmp(&near(b.1)))
            .map(|(i, _)| i);
        if let Some(i) = hit {
            let b = &mut self.bugs[i];
            self.puff = Some((b.at(c.t), c.t, b.bad));
            if b.bad {
                self.got = self.got.saturating_sub(2);
                out = Going::Missed;
            } else {
                b.seed += 7.3 + c.dice.chance() * 9.0;
                b.born = c.t;
                c.said.push(NOTES[self.got.min(5)]);
                self.got += 1;
            }
        }
        for b in &self.bugs {
            let k = ((c.t - b.born) / 0.4).clamp(0.0, 1.0);
            let (x, y) = b.at(c.t);
            let ahead = b.at(c.t + 0.05).0 - x;
            if !b.bad {
                let beat = 0.55 + 0.35 * (c.t * 5.0 + b.seed).sin();
                c.e.glow((x, y), 46.0, 46.0, rgb(0xfff08a), beat * k);
            }
            let name = if b.bad { "guepe" } else { "luciole" };
            let at = (x, y + (c.t * 30.0 + b.seed).sin() * 1.5);
            let lean = (ahead * 0.12).clamp(-0.6, 0.6);
            c.e.put_as(name, at, 1.05 * k, lean, 1.0);
        }
        if let Some((at, from, bad)) = self.puff.filter(|p| c.t - p.1 < 0.4) {
            let k = (c.t - from) / 0.4;
            let ink = if bad { RED } else { rgb(0xfff3a0) };
            burst(&c.e, at, 44.0 * k, 5.0 * (1.0 - k), ink);
        }
        c.e.pips(240.0, 300.0, self.got, 8);
        if self.got >= 8 { Going::Done } else { out }
    }
}

// -- Ouvrir un coffre ------------------------------------------------------------------------------------

pub struct Crack {
    code: [usize; 3],
    next: usize,
    turn: f32,
    last: Option<f32>,
    kept: f32,
    tick: i32,
}

const DIAL: P = (160.0, 160.0);

impl Crack {
    fn new(d: &mut Dice) -> Self {
        let a = d.below(20) + 6;
        let b = (a + 20 + d.below(20)) % 60;
        let c = (b + 20 + d.below(20)) % 60;
        Self {
            code: [a, b, c],
            next: 0,
            turn: 0.0,
            last: None,
            kept: 0.0,
            tick: 0,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        let (cx, cy) = DIAL;
        let (x, y) = c.h.spot();
        let a = (y - cy).atan2(x - cx);
        if let Some(last) = self.last.filter(|_| c.h.down && !c.h.pressed) {
            self.turn += veer(last, a) * 0.6;
        }
        self.last = (c.h.down && apart((x, y), DIAL) < 190.0).then_some(a);
        c.e.put_as("cadran", DIAL, 1.18, self.turn, 1.0);
        for n in 0..6 {
            let q = n as f32 / 6.0 * TAU + self.turn - FRAC_PI_2;
            let at = (cx + q.cos() * 82.0, cy + q.sin() * 82.0);
            c.e.text(n * 10, at, 17.0, CREAM);
        }
        let arrow = [(cx - 11.0, 14.0), (cx + 11.0, 14.0), (cx, 36.0)];
        c.e.shape(&arrow, rgb(0xff502b));
        // Le nombre sous la flèche.
        let now = (-self.turn / TAU * 60.0).rem_euclid(60.0);
        let tick = now.round() as i32;
        if std::mem::replace(&mut self.tick, tick) != tick {
            c.say("cran");
        }
        let goal = self.code.get(self.next).map_or(0.0, |n| *n as f32);
        let off = ((now - goal + 30.0).rem_euclid(60.0) - 30.0).abs();
        self.kept = if off < 0.85 { self.kept + c.dt } else { 0.0 };
        if self.kept > 0.5 {
            self.kept = 0.0;
            self.next += 1;
            c.say("cale");
        }
        for (i, n) in self.code.iter().enumerate() {
            let y = 78.0 + 82.0 * i as f32;
            let (ok, on) = (i < self.next, i == self.next);
            c.e.plate(386.0, y, 120.0, 66.0);
            if on {
                c.e.frame(326.0, y - 33.0, 120.0, 66.0, 14.0, GOLD);
            }
            let ink = match (ok, on) {
                (true, _) => GREEN,
                (_, true) => Color32::WHITE,
                _ => rgb(0x8d7a88),
            };
            c.e.text(n, (372.0, y), 34.0, ink);
            if ok {
                let at = c.e.at((420.0, y));
                icons::paint(c.e.p, icons::CHECK, at, 24.0 * c.e.k(), GREEN);
            } else if on && self.kept > 0.0 {
                let arc: Vec<P> = (0..=16)
                    .map(|i| {
                        let a = i as f32 / 16.0 * self.kept / 0.5 * TAU - FRAC_PI_2;
                        (420.0 + a.cos() * 10.0, y + a.sin() * 10.0)
                    })
                    .collect();
                c.e.wire(&arc, 5.0, GREEN);
            }
        }
        if self.next >= 3 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Peser ---------------------------------------------------------------------------------------------------

pub struct Weigh {
    load: i32,
    on: [bool; 6],
    tilt: f32,
    kept: f32,
}

const WEIGHTS: [i32; 6] = [1, 2, 3, 5, 7, 11];

fn tray(n: usize) -> f32 {
    52.0 + 75.0 * n as f32
}

impl Weigh {
    fn new(d: &mut Dice) -> Self {
        let pick = d.order(6);
        Self {
            load: pick[..3].iter().map(|i| WEIGHTS[*i]).sum(),
            on: [false; 6],
            tilt: -1.0,
            kept: 0.0,
        }
    }

    fn sum(&self) -> i32 {
        (0..6).filter(|n| self.on[*n]).map(|n| WEIGHTS[n]).sum()
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        let sum = self.sum();
        let (px, py) = (240.0, 66.0);
        let goal = ((sum - self.load) as f32 * 0.075).clamp(-1.0, 1.0);
        self.tilt += (goal - self.tilt) * c.ease(5.0);
        let lean = self.tilt * 0.3 + (c.t * 2.2).sin() * 0.008;
        let end = |side: f32| {
            let far = side * 124.0;
            (px + far * lean.cos(), py + far * lean.sin())
        };
        c.e.put_as("pied", (px, 136.0), 1.05, 0.0, 1.0);
        let pans = [end(-1.0), end(1.0)].map(|(x, y)| {
            for side in [-50.0, 50.0] {
                c.e.wire(&[(x, y), (x + side, y + 84.0)], 2.5, rgb(0xc9a05a));
            }
            (x, y + 84.0)
        });
        c.e.put_as("sac", (pans[0].0, pans[0].1 - 36.0), 1.02, 0.0, 1.0);
        let all = self.on.iter().filter(|on| **on).count() as f32;
        let (mut row, mut hit) = (0.0, None);
        for n in 0..6 {
            let size = 0.62 + 0.035 * WEIGHTS[n] as f32;
            let on = self.on[n];
            let (x, y) = if on {
                let x = pans[1].0 + (row - (all - 1.0) / 2.0) * (104.0 / all).min(34.0);
                row += 1.0;
                (x, pans[1].1 - 22.0 * size - 4.0)
            } else {
                c.e.plate(tray(n), 282.0, 66.0, 62.0);
                (tray(n), 276.0)
            };
            let over = if on {
                c.h.over(x, y, 32.0, 50.0)
            } else {
                c.h.over(x, y, 68.0, 64.0)
            };
            let k = match (on, over) {
                (true, _) => size * 0.85,
                (_, true) => size + 0.08,
                _ => size,
            };
            c.e.put_as("poids", (x, y), k, 0.0, 1.0);
            let font = if on { 13.0 } else { 18.0 };
            c.e.text(WEIGHTS[n], (x, y + 6.0 * size), font, Color32::WHITE);
            if c.h.pressed && over && hit.is_none() {
                hit = Some(n);
            }
        }
        if let Some(n) = hit {
            c.say(if self.on[n] { "prend" } else { "pose" });
            self.on[n] = !self.on[n];
        }
        for (x, y) in pans {
            c.e.put("plateau", x, y + 8.0);
        }
        c.e.wire(&[end(-1.0), end(1.0)], 10.0, rgb(0xa9772a));
        c.e.wire(&[end(-1.0), end(1.0)], 5.0, rgb(0xf0c060));
        c.e.disc((px, py), 10.0, rgb(0xe8ad42));
        c.e.disc((px, py), 4.0, rgb(0x7a5520));
        self.kept = if sum == self.load {
            self.kept + c.dt
        } else {
            0.0
        };
        if self.kept > 0.0 {
            c.e.glow((px, py), 60.0, 60.0, GREEN, 0.7);
        }
        if self.kept > 0.7 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Recoller une carte ------------------------------------------------------------------------------------------

pub struct Mend {
    order: Vec<usize>,
    held: Option<usize>,
}

const TILE: f32 = 88.0;

fn tile(i: usize) -> P {
    (
        108.0 + TILE * ((i % 3) as f32 + 0.5),
        28.0 + TILE * ((i / 3) as f32 + 0.5),
    )
}

impl Mend {
    fn new(d: &mut Dice) -> Self {
        let order = loop {
            let order = d.order(9);
            if order.iter().enumerate().filter(|(i, n)| i == *n).count() <= 1 {
                break order;
            }
        };
        Self { order, held: None }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("bureau");
        c.e.slab(99.0, 19.0, 282.0, 282.0, 10.0, rgb(0xf3e2bd));
        // Un carré de la carte, autour du feu.
        let fire = chart(c.place).fire;
        let show = |n: usize, at: P, k: f32| {
            let from = (
                fire.0 - 8.25 + 5.5 * (n % 3) as f32,
                fire.1 - 8.25 + 5.5 * (n / 3) as f32,
            );
            c.e.piece(c.place, from, 5.5, at, TILE * k - 2.0);
        };
        let over = (0..9).find(|i| {
            let (x, y) = tile(*i);
            c.h.over(x, y, TILE - 0.1, TILE - 0.1)
        });
        let took = c.h.pressed && over.is_some();
        if took {
            self.held = over;
        }
        let mut swapped = false;
        for (i, n) in self.order.iter().enumerate() {
            if self.held == Some(i) {
                continue;
            }
            let (x, y) = tile(i);
            show(*n, (x, y), 1.0);
            if self.held.is_some() && over == Some(i) {
                c.e.frame(x - 43.0, y - 43.0, 86.0, 86.0, 4.0, GOLD);
            }
        }
        if let Some(from) = self.held {
            if c.h.down {
                let at = c.h.at.unwrap_or(tile(from));
                let r = TILE * 0.56;
                c.e.slab(
                    at.0 - r + 4.0,
                    at.1 - r + 8.0,
                    r * 2.0,
                    r * 2.0,
                    8.0,
                    black(0.35),
                );
                show(self.order[from], at, 1.08);
            } else {
                if let Some(to) = over.filter(|to| *to != from) {
                    self.order.swap(from, to);
                    swapped = true;
                }
                self.held = None;
            }
        }
        if took {
            c.say("prend");
        }
        if swapped {
            c.say("carte");
        }
        if self.held.is_none() && self.order.is_sorted() {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Retrouver les paires ------------------------------------------------------------------------------------------

pub struct Pairs {
    cards: Vec<usize>,
    found: Vec<usize>,
    open: Vec<usize>,
    wait: f32,
    turn: [f32; 10],
}

fn card(i: usize) -> P {
    (72.0 + 84.0 * (i % 5) as f32, 94.0 + 132.0 * (i / 5) as f32)
}

impl Pairs {
    fn new(d: &mut Dice) -> Self {
        let kinds = d.order(9);
        Self {
            cards: d.order(10).into_iter().map(|n| kinds[n / 2]).collect(),
            found: vec![],
            open: vec![],
            wait: 0.0,
            turn: [1.0; 10],
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("bureau");
        // On les voit toutes un instant.
        let show = c.t < 1.5;
        if self.open.len() == 2 && c.t > self.wait {
            self.open.clear();
            c.say("carte");
        }
        let k = c.ease(14.0);
        for i in 0..10 {
            let (x, y) = card(i);
            let over = c.h.over(x, y, 78.0, 118.0);
            let won = self.found.contains(&i);
            let up = show || won || self.open.contains(&i);
            if c.h.pressed && !up && self.open.len() < 2 && over {
                self.open.push(i);
                c.say("carte");
                if let [a, b] = self.open[..] {
                    if self.cards[a] == self.cards[b] {
                        self.found.extend([a, b]);
                        self.open.clear();
                        c.say(NOTES[self.found.len() / 2]);
                    } else {
                        self.wait = c.t + 0.75;
                    }
                }
            }
            self.turn[i] += (if up { 1.0 } else { -1.0 } - self.turn[i]) * k;
            // Une carte qui se retourne s'amincit.
            let w = self.turn[i].abs().max(0.06);
            let y = if !up && over { y - 4.0 } else { y };
            let slab = |half: f32, high: f32, round: f32, ink: Color32| {
                let round = round * w;
                c.e.slab(
                    x - half * w,
                    y - high,
                    half * 2.0 * w,
                    high * 2.0,
                    round,
                    ink,
                );
            };
            c.e.slab(
                x - 36.0 * w + 3.0,
                y - 50.0,
                72.0 * w,
                112.0,
                10.0 * w,
                black(0.3),
            );
            if self.turn[i] > 0.0 {
                slab(36.0, 56.0, 10.0, if won { GREEN } else { rgb(0xe2c48e) });
                slab(33.0, 53.0, 8.0, rgb(0xfbf0d9));
                c.e.squeeze(THINGS[self.cards[i]], (x, y), (1.02 * w, 1.02), 0.0, 1.0);
            } else {
                slab(36.0, 56.0, 10.0, rgb(0xb53a34));
                slab(32.0, 52.0, 8.0, rgb(0xf2b84b));
                slab(29.0, 49.0, 6.0, rgb(0xb53a34));
                for (dx, dy) in [(0.0, -26.0), (-14.0, 0.0), (14.0, 0.0), (0.0, 26.0)] {
                    c.e.disc((x + dx * w, y + dy), 7.0 * w, rgb(0xf2b84b));
                }
                c.e.disc((x, y), 6.0 * w, rgb(0xfbf0d9));
            }
        }
        if self.found.len() >= 10 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Mettre à l'heure --------------------------------------------------------------------------------------------------

pub struct Clock {
    goal: (usize, usize),
    text: String,
    /// La petite aiguille, puis la grande.
    hands: [f32; 2],
    held: Option<usize>,
    tick: i32,
}

const FACE: P = (162.0, 160.0);
const LONG: [f32; 2] = [62.0, 96.0];

fn tip(a: f32, r: f32) -> P {
    (FACE.0 + a.sin() * r, FACE.1 - a.cos() * r)
}

impl Clock {
    fn new(d: &mut Dice) -> Self {
        let (h, five) = (d.below(12), d.below(12));
        let day = match h {
            0 => 12,
            _ if d.chance() < 0.5 => h + 12,
            _ => h,
        };
        Self {
            goal: (h, five * 5),
            text: format!("{day} h {:02}", five * 5),
            hands: [
                ((h + 4 + d.below(5)) % 12) as f32 / 12.0 * TAU,
                ((five + 3 + d.below(6)) % 12) as f32 / 12.0 * TAU,
            ],
            held: None,
            tick: 0,
        }
    }

    /// Où doivent être les deux aiguilles.
    fn aims(&self) -> [f32; 2] {
        let (h, m) = (self.goal.0 as f32, self.goal.1 as f32 / 60.0);
        [(h + m) / 12.0 * TAU, m * TAU]
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        c.e.put_as("horloge", FACE, 1.12, 0.0, 1.0);
        let hand = c.h.spot();
        let a = (hand.0 - FACE.0).atan2(FACE.1 - hand.1).rem_euclid(TAU);
        // On prend l'aiguille la plus proche du doigt.
        if c.h.pressed && apart(hand, FACE) < 150.0 {
            let far = |n: usize| {
                [0.4, 0.7, 1.0]
                    .map(|k| apart(hand, tip(self.hands[n], LONG[n] * k)))
                    .into_iter()
                    .fold(f32::MAX, f32::min)
            };
            self.held = Some(usize::from(far(0) >= far(1)));
            c.say("prend");
        }
        if !c.h.down {
            self.held = None;
        }
        if let Some(n) = self.held {
            // La grande va de minute en minute.
            self.hands[n] = if n == 1 {
                (a / TAU * 60.0).round() % 60.0 / 60.0 * TAU
            } else {
                a
            };
            let tick = (self.hands[n] / TAU * 60.0).round() as i32;
            if std::mem::replace(&mut self.tick, tick) != tick {
                c.say("cran");
            }
        }
        let aims = self.aims();
        let right = [
            veer(self.hands[0], aims[0]).abs() < 0.13,
            veer(self.hands[1], aims[1]).abs() < 0.06,
        ];
        for (n, w) in [11.0, 7.0].into_iter().enumerate() {
            let line = [tip(self.hands[n], -14.0), tip(self.hands[n], LONG[n])];
            c.e.wire(&down(&line, 2.0, 4.0), w, black(0.2));
            let ink = if self.held == Some(n) {
                rgb(0xff502b)
            } else {
                INK
            };
            c.e.wire(&line, w, ink);
        }
        c.e.disc(FACE, 10.0, rgb(0xe8ad42));
        c.e.disc(FACE, 4.0, rgb(0x7a5520));
        c.e.plate(386.0, 120.0, 156.0, 76.0);
        c.e.text(&self.text, (386.0, 122.0), 34.0, rgb(0xffe0a0));
        for (n, name) in [tr("Petite aiguille"), tr("Grande aiguille")]
            .into_iter()
            .enumerate()
        {
            let y = 192.0 + 34.0 * n as f32;
            c.e.plate(386.0, y, 156.0, 28.0);
            c.e.disc((324.0, y), 6.0, if right[n] { GREEN } else { DULL });
            c.e.left(name, (338.0, y), 13.0, CREAM);
        }
        if right == [true, true] && self.held.is_none() {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Coudre ----------------------------------------------------------------------------------------------------------------

pub struct Trace {
    a: f32,
    b: f32,
    k: f32,
    slip: f32,
    tick: i32,
}

impl Trace {
    fn new(d: &mut Dice) -> Self {
        Self {
            a: d.chance() * TAU,
            b: d.chance() * TAU,
            k: 0.0,
            slip: -9.0,
            tick: 0,
        }
    }

    /// La ligne à suivre, de gauche à droite.
    fn at(&self, k: f32) -> P {
        let y = 44.0 * (k * 7.2 + self.a).sin() + 26.0 * (k * 15.0 + self.b).sin();
        (44.0 + 392.0 * k, 160.0 + y)
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("etabli");
        c.e.put_as("tissu", (240.0, 160.0), 1.06, 0.0, 1.0);
        let hand = c.h.spot();
        let mut lost = false;
        if c.h.down && c.t - self.slip > 0.5 {
            let mut best = (apart(self.at(self.k), hand), self.k);
            if best.0 < 40.0 {
                for n in 1..=17 {
                    let k = (self.k + n as f32 * 0.004).min(1.0);
                    let far = apart(self.at(k), hand);
                    if far < best.0 {
                        best = (far, k);
                    }
                }
                if best.0 <= 17.0 {
                    self.k = best.1;
                } else {
                    lost = self.k > 0.01;
                }
            } else {
                lost = self.k > 0.01 && !c.h.pressed;
            }
        }
        if lost {
            // Le fil saute : quelques points à refaire.
            self.slip = c.t;
            self.k = (self.k - 0.16).max(0.0);
        }
        let mut k = self.k;
        while k <= 1.0 {
            c.e.disc(self.at(k), 3.0, white(0.75));
            k += 0.022;
        }
        let thread = rgb(0x141e3c);
        let path: Vec<P> = (0..60).map(|i| self.at(self.k * i as f32 / 59.0)).collect();
        c.e.wire(&path, 2.0, thread.gamma_multiply(0.5));
        let mut k = 0.0;
        while k + 0.018 < self.k {
            let stitch = [self.at(k), self.at(k + 0.018)];
            c.e.wire(&down(&stitch, 0.0, 2.0), 6.0, thread.gamma_multiply(0.35));
            c.e.wire(&stitch, 6.0, rgb(0xffd04a));
            k += 0.03;
        }
        c.e.disc(self.at(1.0), 9.0, GREEN);
        c.e.disc(self.at(0.0), 6.0, rgb(0xffd04a));
        let tick = (self.k / 0.06) as i32;
        if std::mem::replace(&mut self.tick, tick) < tick {
            c.say("cran");
        }
        let now = self.at(self.k);
        let dip = if c.h.down {
            (c.t * 18.0).sin() * 0.12
        } else {
            c.e.hoop(now, 15.0 + 3.0 * (c.t * 5.0).sin(), 3.0, Color32::WHITE);
            0.0
        };
        c.e.put_as("aiguille", (now.0 + 32.0, now.1 - 32.0), 0.95, dip, 1.0);
        match lost {
            _ if self.k >= 0.985 => Going::Done,
            true => Going::Missed,
            false => Going::On,
        }
    }
}

// -- Tourner une manivelle ----------------------------------------------------------------------------------------------------

#[derive(Default)]
pub struct Crank {
    turn: f32,
    last: Option<f32>,
    pace: f32,
    kept: f32,
    tick: i32,
}

const HUB: P = (156.0, 166.0);

impl Crank {
    /// Tours par seconde à tenir en ce moment.
    fn goal(t: f32) -> f32 {
        1.35 + 0.45 * (t * 0.8).sin()
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        let hand = c.h.spot();
        let a = (hand.1 - HUB.1).atan2(hand.0 - HUB.0);
        let by = match self.last.filter(|_| c.h.down && !c.h.pressed) {
            Some(last) => veer(last, a),
            None => 0.0,
        };
        self.turn += by;
        self.last = (c.h.down && apart(hand, HUB) < 200.0).then_some(a);
        if c.dt > 0.0 {
            self.pace += (by.abs() / c.dt / TAU - self.pace) * c.ease(5.0);
        }
        let goal = Self::goal(c.t);
        let right = (self.pace - goal).abs() < 0.42;
        let by = if right { c.dt } else { -c.dt * 0.35 };
        self.kept = (self.kept + by).clamp(0.0, 4.0);
        let tick = (self.turn / 0.8).floor() as i32;
        if std::mem::replace(&mut self.tick, tick) != tick {
            c.say("cran");
        }
        c.e.disc((HUB.0, HUB.1 + 4.0), 116.0, black(0.25));
        c.e.disc(HUB, 112.0, rgb(0x333c4b));
        c.e.hoop(HUB, 104.0, 5.0, if right { GREEN } else { rgb(0x59657a) });
        c.e.put_as("manivelle", HUB, 1.0, self.turn, 1.0);
        let spot = |v: f32, r: f32| {
            let q = PI * (0.75 + 1.5 * (v / 2.8).clamp(0.0, 1.0));
            (382.0 + q.cos() * r, 128.0 + q.sin() * r)
        };
        c.e.put_as("manometre", (382.0, 128.0), 1.3, 0.0, 1.0);
        let arc: Vec<P> = (0..13)
            .map(|i| spot(goal - 0.42 + 0.84 * i as f32 / 12.0, 45.0))
            .collect();
        c.e.wire(&arc, 9.0, if right { GREEN } else { LEAF });
        c.e.wire(
            &[spot(self.pace, -12.0), spot(self.pace, 48.0)],
            5.0,
            NEEDLE,
        );
        c.e.disc((382.0, 128.0), 9.0, NIGHT);
        c.e.gauge(382.0, 250.0, 130.0, self.kept / 3.8);
        if self.kept >= 3.8 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Taper un code -----------------------------------------------------------------------------------------------------------------

pub struct Code {
    code: Vec<usize>,
    keys: Vec<usize>,
    done: usize,
    until: f32,
    lit: Option<(usize, f32)>,
}

/// Le temps de retenir les signes.
const LOOK: f32 = 2.6;

fn key(i: usize) -> P {
    (
        240.0 + 84.0 * ((i % 3) as f32 - 1.0),
        132.0 + 72.0 * (i / 3) as f32,
    )
}

impl Code {
    fn new(d: &mut Dice) -> Self {
        let mut code = d.order(9);
        code.truncate(5);
        Self {
            code,
            keys: d.order(9),
            done: 0,
            until: LOOK,
            lit: None,
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("metal");
        let mut out = Going::On;
        let show = c.t < self.until;
        c.e.slab(84.0, 14.0, 312.0, 74.0, 14.0, rgb(0x141f22));
        c.e.frame(84.0, 14.0, 312.0, 74.0, 14.0, rgb(0x7a8296));
        for (n, sign) in self.code.iter().enumerate() {
            let x = 128.0 + 56.0 * n as f32;
            if show || n < self.done {
                c.e.sign(*sign, (x, 51.0), 17.0, None, 1.0);
            } else {
                c.e.slab(x - 14.0, 64.0, 28.0, 5.0, 2.0, rgb(0x41595a));
            }
        }
        if show {
            let part = ((self.until - c.t) / LOOK).clamp(0.0, 1.0);
            c.e.slab(96.0, 80.0, 288.0 * part, 4.0, 2.0, GOLD);
        }
        for i in 0..9 {
            let n = self.keys[i];
            let (x, y) = key(i);
            let over = !show && c.h.over(x, y, 78.0, 68.0);
            let hot = self.lit.is_some_and(|l| l.0 == i && c.t - l.1 < 0.15);
            let dip = if hot || over && c.h.down { 3.0 } else { 0.0 };
            let k = if over { 1.03 } else { 0.98 };
            let alpha = if show { 0.55 } else { 1.0 };
            c.e.put_as("touche", (x, y + dip), k, 0.0, alpha);
            let alpha = if show { 0.4 } else { 1.0 };
            c.e.sign(n, (x, y - 2.0 + dip), 15.0, None, alpha);
            if !over || !c.h.pressed || self.done >= 5 {
                continue;
            }
            self.lit = Some((i, c.t));
            if self.code[self.done] == n {
                c.say("bip");
                self.done += 1;
                if self.done >= 5 {
                    out = Going::Done;
                }
            } else {
                (self.done, self.until) = (0, c.t + LOOK);
                out = Going::Missed;
            }
        }
        out
    }
}

// -- Suivre à la lunette ----------------------------------------------------------------------------------------------------------------

pub struct Track {
    seed: f32,
    at: P,
    kept: f32,
    /// Le temps de la cible : il ne saute pas quand l'écran ralentit.
    time: f32,
    tick: i32,
}

impl Track {
    fn new(d: &mut Dice) -> Self {
        Self {
            seed: d.chance() * 40.0,
            at: (240.0, 160.0),
            kept: 0.0,
            time: 0.0,
            tick: 0,
        }
    }

    fn target(&self, sky: bool, late: f32) -> P {
        let q = self.time * 0.62 + self.seed - late;
        let x = 240.0 + 150.0 * q.sin() + 34.0 * (q * 2.7 + 1.0).sin();
        let y = if sky {
            140.0 + 72.0 * (q * 1.6 + 2.0).sin() + 18.0 * (q * 4.1).sin()
        } else {
            196.0 + 26.0 * (q * 1.9).sin() + 8.0 * (q * 5.0).sin()
        };
        (x, y)
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("nuit");
        self.time += c.dt.min(0.05);
        let sky = !matches!(c.look, "bateau" | "train");
        let (x, y) = self.target(sky, 0.0);
        if c.look == "bateau" {
            c.e.slab(0.0, 216.0, WIDE, HIGH - 216.0, 16.0, rgb(0x16335c));
            for i in 0..5 {
                let line: Vec<P> = (0..25)
                    .map(|n| {
                        let up = (n as f32 * 1.3 + c.t * 2.0 + i as f32).sin() * 3.0;
                        (n as f32 * 20.0, 222.0 + 20.0 * i as f32 + up)
                    })
                    .collect();
                let ink = rgb(0x7cc4ff).gamma_multiply(0.4 - 0.06 * i as f32);
                c.e.wire(&line, 2.5, ink);
            }
        }
        if sky {
            for i in (1..10).rev() {
                let i = i as f32;
                let ink = rgb(0x8fd0ff).gamma_multiply(0.4 - i * 0.035);
                c.e.disc(self.target(sky, i * 0.055), 9.0 - i * 0.75, ink);
            }
            c.e.glow((x, y), 44.0, 44.0, rgb(0xbfe8ff), 1.0);
            c.e.disc((x, y), 8.0, Color32::WHITE);
        } else {
            c.e.glow((x, y), 70.0, 50.0, rgb(0xffd58a), 0.35);
            let at = (x, y + (c.t * 5.0).sin() * 1.5);
            c.e.put_as(c.look, at, 0.72, 0.0, 1.0);
            for i in (0..5).filter(|_| c.look == "train") {
                let k = (c.t * 0.9 + i as f32 / 5.0).fract();
                let puff = (x - 20.0 + 40.0 * k, y - 26.0 - 34.0 * k);
                c.e.disc(puff, 4.0 + 9.0 * k, white(0.4 * (1.0 - k)));
            }
        }
        // La lunette est lourde : elle suit la main avec du retard.
        let k = c.ease(4.5);
        let goal = c.h.at.unwrap_or(self.at);
        self.at.0 += (goal.0 - self.at.0) * k;
        self.at.1 += (goal.1 - self.at.1) * k;
        let at = self.at;
        let right = apart(at, (x, y)) < 25.0;
        let by = if right { c.dt } else { -c.dt * 0.4 };
        self.kept = (self.kept + by).clamp(0.0, 4.0);
        let tick = (self.kept / 0.55) as i32;
        if std::mem::replace(&mut self.tick, tick) < tick {
            c.say("cran");
        }
        let dark = Color32::from_rgba_unmultiplied(12, 8, 18, 230);
        c.e.outside(at, 120.0, dark);
        c.e.put_as("viseur", at, 0.86, 0.0, 1.0);
        let ink = |alpha| if right { GREEN } else { white(alpha) };
        c.e.hoop(at, 25.0, 3.0, ink(0.8));
        for (dx, dy) in SIDES.map(|(x, y)| (x as f32, y as f32)) {
            let dot = |r: f32| (at.0 + dx * r, at.1 + dy * r);
            c.e.wire(&[dot(34.0), dot(58.0)], 3.0, ink(0.6));
        }
        c.e.gauge(240.0, 302.0, 200.0, self.kept / 3.6);
        if self.kept >= 3.6 {
            Going::Done
        } else {
            Going::On
        }
    }
}

// -- Rallumer les lanternes -----------------------------------------------------------------------------------------------------------------

pub struct Light {
    on: [bool; 5],
}

impl Light {
    fn new(d: &mut Dice) -> Self {
        let mut new = Self { on: [true; 5] };
        let many = 2 + d.below(2);
        for i in &d.order(5)[..many] {
            new.flip(*i);
        }
        if new.on == [true; 5] {
            Self::new(d)
        } else {
            new
        }
    }

    fn flip(&mut self, i: usize) {
        for on in &mut self.on[i.saturating_sub(1)..=(i + 1).min(4)] {
            *on = !*on;
        }
    }

    fn turn(&mut self, c: &mut Turn) -> Going {
        c.e.ground("pierre");
        let rope = [
            (0.0, 54.0),
            (120.0, 66.0),
            (240.0, 70.0),
            (360.0, 66.0),
            (480.0, 54.0),
        ];
        c.e.wire(&rope, 6.0, INK);
        let mut hit = None;
        for (n, on) in self.on.iter().enumerate() {
            let x = 64.0 + 88.0 * n as f32;
            let over = c.h.over(x, 150.0, 86.0, 180.0);
            let name = if *on {
                let beat = 0.65 + 0.08 * (c.t * 9.0 + n as f32 * 2.0).sin();
                c.e.glow((x, 156.0), 90.0, 96.0, rgb(0xffc85a), beat);
                "lanterne_allumee"
            } else {
                "lanterne_eteinte"
            };
            let k = if over { 1.12 } else { 1.05 };
            c.e.put_as(name, (x, 136.0), k, 0.0, 1.0);
            if over && c.h.pressed {
                hit = Some(n);
            }
        }
        if let Some(n) = hit {
            self.flip(n);
            c.say("etincelle");
        }
        let lit = self.on.iter().filter(|on| **on).count();
        c.e.pips(240.0, 268.0, lit, 5);
        if lit == 5 { Going::Done } else { Going::On }
    }
}

#[cfg(test)]
#[path = "toys_tests.rs"]
mod tests;

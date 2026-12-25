//! La flamme de chacun : un contour calculé à chaque image, jamais étiré ni
//! tourné. Les mêmes nombres donnent toujours le même contour.
//!
//! Repère : posée sur `y = 368`, centrée sur `x = 199`, corps d'environ 286 de
//! large. Une flamme tient dans un cadre de 360 sur 380 qui commence en (20, 0),
//! et ses mèches en débordent quand elle parle fort.

use super::theme::{INK, mix};
use eframe::egui::{self, Color32, Pos2, epaint::Mesh, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

const BASE: f32 = 368.0;
const CX: f32 = 199.0;

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn cl(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

/// Une mèche : bout, angle du bout, demi-ouverture et rayon du bout (degrés).
type Lock = [f32; 5];

struct Hair {
    name: &'static str,
    /// Largeur du corps.
    wide: f32,
    locks: &'static [Lock],
    /// Creux entre deux mèches.
    dips: &'static [[f32; 2]],
}

/// Dix coiffures. La première est celle de la mascotte : personne ne la porte.
const HAIRS: [Hair; 10] = [
    Hair {
        name: "Mascotte",
        wide: 1.0,
        locks: &[
            [170.0, 27.0, -35.0, 30.0, 11.0],
            [278.0, 61.0, -10.0, 28.0, 13.0],
        ],
        dips: &[[244.0, 88.0]],
    },
    Hair {
        name: "Trident",
        wide: 1.0,
        locks: &[
            [112.0, 66.0, -34.0, 22.0, 11.0],
            [212.0, 2.0, 12.0, 20.0, 12.0],
            [300.0, 88.0, 34.0, 24.0, 11.0],
        ],
        dips: &[[148.0, 112.0], [262.0, 116.0]],
    },
    Hair {
        name: "Vague",
        wide: 1.02,
        locks: &[
            [112.0, 98.0, -30.0, 26.0, 10.0],
            [262.0, 26.0, 62.0, 24.0, 12.0],
        ],
        dips: &[[138.0, 122.0]],
    },
    Hair {
        name: "Goutte",
        wide: 0.95,
        locks: &[[186.0, -14.0, -22.0, 17.0, 11.0]],
        dips: &[],
    },
    Hair {
        name: "Couronne",
        wide: 1.03,
        locks: &[
            [84.0, 108.0, -34.0, 24.0, 10.0],
            [150.0, 24.0, -26.0, 20.0, 12.0],
            [236.0, 62.0, -8.0, 24.0, 12.0],
            [312.0, 102.0, 26.0, 24.0, 10.0],
        ],
        dips: &[[110.0, 134.0], [204.0, 110.0], [282.0, 124.0]],
    },
    Hair {
        name: "Fourche",
        wide: 1.0,
        locks: &[
            [122.0, 10.0, -36.0, 21.0, 12.0],
            [284.0, 46.0, 30.0, 24.0, 12.0],
        ],
        dips: &[[214.0, 122.0]],
    },
    Hair {
        name: "Balayée",
        wide: 1.0,
        locks: &[
            [104.0, 42.0, -66.0, 22.0, 12.0],
            [218.0, 58.0, -52.0, 22.0, 12.0],
            [300.0, 98.0, -34.0, 24.0, 11.0],
        ],
        dips: &[[190.0, 96.0], [276.0, 122.0]],
    },
    Hair {
        name: "Brasier",
        wide: 1.05,
        locks: &[
            [74.0, 130.0, -42.0, 24.0, 9.0],
            [122.0, 72.0, -30.0, 22.0, 11.0],
            [192.0, -4.0, -16.0, 19.0, 12.0],
            [266.0, 48.0, 8.0, 22.0, 12.0],
            [326.0, 114.0, 36.0, 24.0, 10.0],
        ],
        dips: &[[98.0, 146.0], [154.0, 110.0], [238.0, 98.0], [300.0, 136.0]],
    },
    Hair {
        name: "Bougie",
        wide: 0.88,
        locks: &[
            [212.0, -22.0, 24.0, 16.0, 10.0],
            [270.0, 96.0, 28.0, 26.0, 10.0],
        ],
        dips: &[[250.0, 116.0]],
    },
    Hair {
        name: "Braise",
        wide: 1.08,
        locks: &[
            [140.0, 60.0, -38.0, 28.0, 13.0],
            [244.0, 84.0, 20.0, 30.0, 12.0],
        ],
        dips: &[[204.0, 110.0]],
    },
];

/// Nom d'une silhouette, de 1 à `SHAPES`.
pub fn shape_name(shape: u8) -> &'static str {
    HAIRS.get(shape as usize).map_or("", |h| h.name)
}

/// La flamme d'une personne : sa coiffure, retouchée par son identité.
#[derive(Clone, Debug, PartialEq)]
pub struct Form {
    wide: f32,
    mirror: bool,
    phase: f32,
    locks: Vec<Lock>,
    dips: Vec<[f32; 2]>,
}

impl Form {
    /// Silhouette que donne une identité quand on n'en a pas choisi.
    pub fn natural(key: &str) -> u8 {
        let locks = Self::new(key, 0).locks;
        let same = |h: &Hair| {
            h.locks.len() == locks.len() && h.locks.iter().zip(&locks).all(|(a, b)| a[3] == b[3])
        };
        let found = HAIRS.iter().skip(1).position(same);
        found.map_or(1, |i| i as u8 + 1)
    }

    /// Une même clé donne toujours la même flamme. `shape` vaut zéro quand la
    /// personne n'a pas choisi sa silhouette.
    pub fn new(key: &str, shape: u8) -> Self {
        let mut h = 2166136261u32;
        for c in key.chars() {
            h = (h ^ c as u32).wrapping_mul(16777619);
        }
        let mut next = || {
            h = (h ^ (h >> 15)).wrapping_mul(2246822519);
            h ^= h >> 13;
            (h as f64 / 4294967296.0) as f32
        };
        next();
        let hair = if (1..HAIRS.len()).contains(&(shape as usize)) {
            &HAIRS[shape as usize]
        } else {
            &HAIRS[1 + (next() * 9.0) as usize % 9]
        };
        let wide = hair.wide * (1.0 + (next() - 0.5) * 0.05);
        let mirror = next() < 0.5;
        let phase = next() * TAU;
        let mut around = |v: f32, by: f32| v + (next() - 0.5) * by;
        let locks = hair
            .locks
            .iter()
            .map(|&[x, y, a, o, r]| [around(x, 14.0), around(y, 20.0), around(a, 12.0), o, r]);
        let locks = locks.collect();
        let dips = hair.dips.iter();
        let dips = dips.map(|&[x, y]| [around(x, 6.0), around(y, 10.0)]);
        Self {
            wide,
            mirror,
            phase,
            locks,
            dips: dips.collect(),
        }
    }
}

/// Ce que dit le visage.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Mood {
    #[default]
    Calm,
    Talking,
    /// Micro coupé : paupières closes, mèches basses.
    Mute,
    /// Son coupé : yeux serrés, mèches rabattues.
    Deaf,
    /// Inactif : le corps s'affaisse, une seule mèche veille.
    Away,
}

/// Tenue d'une flamme. On passe d'une pose à l'autre en les mélangeant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    /// Hauteur de la mèche la plus haute, puis des autres.
    tall: f32,
    others: f32,
    /// Les bouts retombent.
    fold: f32,
    /// Le corps s'étale.
    sag: f32,
    /// Ampleur du mouvement au repos.
    lively: f32,
}

impl Pose {
    pub fn of(mood: Mood) -> Self {
        let (tall, others, fold, sag, lively) = match mood {
            Mood::Calm | Mood::Talking => (1.0, 1.0, 0.0, 0.0, 1.0),
            Mood::Mute => (0.5, 0.26, 0.1, 0.04, 0.45),
            Mood::Deaf => (0.62, 0.62, 1.0, 0.03, 0.3),
            Mood::Away => (0.42, 0.0, 0.9, 0.13, 0.5),
        };
        Self {
            tall,
            others,
            fold,
            sag,
            lively,
        }
    }

    /// Mèches raccourcies : le volume que je laisse à cette personne.
    pub fn lowered(mut self, by: f32) -> Self {
        self.tall *= 1.0 - by;
        self.others *= 1.0 - by;
        self
    }

    pub fn toward(self, to: Self, k: f32) -> Self {
        Self {
            tall: lerp(self.tall, to.tall, k),
            others: lerp(self.others, to.others, k),
            fold: lerp(self.fold, to.fold, k),
            sag: lerp(self.sag, to.sag, k),
            lively: lerp(self.lively, to.lively, k),
        }
    }
}

/// Réglages d'un instant.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    /// Secondes ; 0 donne la pose fixe.
    pub t: f32,
    /// Niveau de la voix, de 0 à 1.
    pub level: f32,
    pub pose: Pose,
    /// 0 : éteinte, 1 : là.
    pub life: f32,
    /// Penchée vers quelqu'un.
    pub lean: f32,
    /// Mèches hérissées par un poke.
    pub shock: f32,
}

impl Default for Now {
    fn default() -> Self {
        Self {
            t: 0.0,
            level: 0.0,
            pose: Pose::of(Mood::Calm),
            life: 1.0,
            lean: 0.0,
            shock: 0.0,
        }
    }
}

type P = [f32; 2];
/// Un point de départ, puis des courbes de Bézier.
struct Curve(P, Vec<[P; 3]>);

fn dir(x: f32, y: f32) -> P {
    let d = x.hypot(y).max(1e-6);
    [x / d, y / d]
}

fn mid(a: P, b: P) -> P {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

struct Tip {
    x: f32,
    y: f32,
    angle: f32,
    open: f32,
    round: f32,
    /// À quel point la mèche est sortie du corps.
    out: f32,
    h: f32,
    height: f32,
    cycle: f32,
    q: f32,
}

/// Le contour, puis les flammèches qui s'en détachent.
fn trace(a: &Form, now: Now) -> Vec<Curve> {
    let Now {
        t,
        level: l,
        pose: p,
        lean,
        shock,
        ..
    } = now;
    let v = cl(now.life);
    let body = 1.0 - (1.0 - cl(v / 0.62)).powi(2);
    let on = cl(t);
    let awake = on * p.lively;
    // Une onde qui monte de la base vers les pointes : lente au repos, rapide
    // avec la voix.
    let wave = |y: f32, q: f32| {
        awake
            * (0.62 * (t * 2.3 + y * 0.017 + q + a.phase).sin()
                + 0.38 * (t * 3.7 + y * 0.029 + q * 1.7).sin())
            + on * l * 1.25 * (t * 9.4 + y * 0.024 + q * 1.3 + a.phase).sin()
    };
    let y0 = lerp(352.0, 232.0 + p.sag * 120.0, body);
    let roof = lerp(346.0, 128.0 + p.sag * 330.0, body);
    let g = a.wide * lerp(0.42, 1.0, body) * (1.0 + p.sag * 0.4);
    let left = [
        CX - 143.0 * g + wave(y0, 0.0) * 3.0,
        y0 + 4.0 + wave(y0, 2.0) * 4.0,
    ];
    let right = [
        CX + 143.0 * g + wave(y0, 3.0) * 3.0,
        y0 - 6.0 + wave(y0, 5.0) * 4.0,
    ];
    let up = |y: f32, h: f32| roof - (128.0 - y) * h * body;
    // Sans mèche, le dessus du corps est un dôme : hauteur et pente à cet endroit.
    let dome = |x: f32| {
        let e = ((x - CX) / (143.0 * g)).clamp(-0.96, 0.96);
        let slope = e.asin() * (y0 - roof) / (143.0 * g).max(60.0);
        (
            (1.0 - (1.0 - e * e).sqrt()) * (y0 - roof) * 0.9,
            slope.to_degrees() * 0.8,
        )
    };
    let top = (0..a.locks.len())
        .min_by(|&i, &j| a.locks[i][1].total_cmp(&a.locks[j][1]))
        .unwrap_or(0);
    let tip = |(i, &[x, y, angle, open, round]): (usize, &Lock)| {
        let n = i as f32;
        let side = (x - CX) / 143.0;
        let q = a.phase + n * 2.4;
        let period = 1.05 + 0.17 * ((i * 5 + 3) % 4) as f32;
        let f = (t / period + n * 0.37 + a.phase).rem_euclid(1.0);
        // Chaque mèche a son rythme : elle grimpe, lâche une flammèche, retombe.
        let climb = if f < 0.6 {
            (f / 0.6 * PI / 2.0).sin()
        } else {
            ((f - 0.6) / 0.4 * PI / 2.0).cos()
        };
        let reach = (100.0 / (128.0 - y).max(1.0)).min(1.0);
        let breath = awake * (0.09 * (t * 1.9 + q).sin() + 0.06 * (t * 3.1 + q * 2.1).sin())
            + on * l * reach * (0.12 + 0.62 * climb * (0.55 + 0.45 * (t * 4.3 + q).sin().powi(2)));
        let grown = cl((v - 0.42 - n * 0.06) / 0.42);
        let kept = if i == top { p.tall } else { p.others };
        let h = ((kept + breath * lerp(0.5, 1.0, p.lively) + shock * 0.4) * grown).max(0.0);
        let height = ((128.0 - y) * h).max(0.0);
        let s = cl(h * 1.55);
        let b = wave(y, n * 2.1);
        let x = CX
            + (x - CX) * g * lerp(0.84, 1.0, s)
            + b * (4.0 + height * 0.105) * lerp(0.4, 1.0, s)
            + lean * height * 0.6
            + p.fold * s * side * 26.0
            + shock * side * 34.0;
        let z = dome(x);
        let bent = if side == 0.0 { 0.4 } else { side };
        Tip {
            x,
            y: up(y, h) + p.fold * s * side.abs() * 14.0 + z.0 * (1.0 - s),
            angle: lerp(
                z.1,
                angle
                    + wave(y - 60.0, n * 2.1) * (13.0 + l * 9.0)
                    + lean * 30.0
                    + p.fold * bent * 70.0,
                s,
            ),
            open: lerp(86.0, open, s),
            round: round * lerp(0.6, 1.0, s),
            out: s,
            h,
            height,
            cycle: f,
            q,
        }
    };
    let tips: Vec<Tip> = a.locks.iter().enumerate().map(tip).collect();
    let dip = |(i, &[x, y]): (usize, &[f32; 2])| {
        let (a, b) = (&tips[i], &tips[i + 1]);
        let n = i as f32;
        let s = a.out.min(b.out);
        let x = CX
            + (x - CX) * g * lerp(0.84, 1.0, s)
            + wave(y, n * 2.1 + 1.0) * (5.0 + l * 5.0)
            + lean * 8.0;
        let z = dome(x);
        let open = up(y, ((a.h + b.h) / 2.0).min(1.05)) + l * 20.0 * on + wave(y, n + 4.0) * 4.0;
        let bare = |t: &Tip| t.y - dome(t.x).0 * (1.0 - t.out);
        let (low, high) = (a.x.min(b.x) + 6.0, a.x.max(b.x) - 6.0);
        (
            [
                x.min(high).max(low.min(high)),
                z.0 * (1.0 - s) + open.max(bare(a).max(bare(b)) + 16.0 * s),
            ],
            s,
            z.1.to_radians(),
        )
    };
    let dips: Vec<(P, f32, f32)> = a.dips.iter().enumerate().map(dip).collect();

    let toward = |a: f32| {
        let a = a.to_radians();
        [a.sin(), -a.cos()]
    };
    let mut curves: Vec<[P; 3]> = Vec::new();
    // Un bord : une courbe coupée en deux, dont le milieu suit l'onde. Le nombre
    // de points ne change jamais.
    let edge = |curves: &mut Vec<[P; 3]>, from: P, a: P, b: P, to: P, q: f32| {
        let d = (to[0] - from[0]).hypot(to[1] - from[1]);
        let p1 = [from[0] + a[0] * d * 0.45, from[1] + a[1] * d * 0.45];
        let p2 = [to[0] - b[0] * d * 0.42, to[1] - b[1] * d * 0.42];
        let (m1, m, m3) = (mid(from, p1), mid(p1, p2), mid(p2, to));
        let (q1, q2) = (mid(m1, m), mid(m, m3));
        let at = mid(q1, q2);
        let z = dir(q2[0] - q1[0], q2[1] - q1[1]);
        let sway = (d * 0.05).min(8.0) * wave(at[1], q);
        let turn = wave(at[1] + 50.0, q) * 0.09 * cl(d / 60.0);
        let n = [-z[1] * sway, z[0] * sway];
        let tangent = |r: P, s: f32| {
            let far = (r[0] - at[0]).hypot(r[1] - at[1]);
            [
                n[0] + r[0] - z[1] * s * turn * far,
                n[1] + r[1] + z[0] * s * turn * far,
            ]
        };
        curves.push([m1, tangent(q1, -1.0), [at[0] + n[0], at[1] + n[1]]]);
        curves.push([tangent(q2, 1.0), m3, to]);
    };
    let start = [CX - 3.0, BASE];
    curves.push([
        [CX - 3.0 - 86.0 * g, BASE],
        [left[0], lerp(BASE, left[1], 0.42)],
        left,
    ]);
    let (mut from, mut leave) = (left, [0.0, -1.0]);
    for (i, m) in tips.iter().enumerate() {
        let (a1, a2) = (m.angle + m.open, m.angle - m.open);
        let (u1, u2) = (toward(a1), toward(a2));
        let c = |a: f32| a.to_radians().cos() * m.round;
        let s = |a: f32| a.to_radians().sin() * m.round;
        let p1 = [m.x - c(a1), m.y + m.round - s(a1)];
        let p2 = [m.x + c(a2), m.y + m.round + s(a2)];
        let k = m.round * 4.0 / 3.0 * ((180.0 - 2.0 * m.open) / 4.0).to_radians().tan();
        let q = i as f32 * 2.1;
        edge(&mut curves, from, leave, u1, p1, q);
        curves.push([
            [p1[0] + u1[0] * k, p1[1] + u1[1] * k],
            [p2[0] + u2[0] * k, p2[1] + u2[1] * k],
            p2,
        ]);
        let back = [-u2[0], -u2[1]];
        match dips.get(i) {
            Some(&(to, s, slope)) => {
                let (cos, sin) = (slope.cos(), slope.sin());
                let arrive = dir(lerp(cos, 0.28, s), lerp(sin, 0.96, s));
                edge(&mut curves, p2, back, arrive, to, q + 0.8);
                from = to;
                leave = dir(lerp(cos, 0.62, s), lerp(sin, -0.78, s));
            }
            None => edge(&mut curves, p2, back, [0.0, 1.0], right, q + 0.8),
        }
    }
    curves.push([
        [right[0], lerp(right[1], BASE, 0.6)],
        [CX - 3.0 + 88.0 * g, BASE],
        start,
    ]);
    let mut out = vec![Curve(start, curves)];

    // Flammèches : le bout se détache, monte et s'éteint.
    let strong = cl((l - 0.42) * 2.4) * on * v;
    if strong > 0.02 || (v < 1.0 && v > 0.55) {
        for (i, m) in tips.iter().enumerate() {
            if (m.height < 34.0 && v == 1.0) || m.cycle < 0.5 {
                continue;
            }
            let k = (m.cycle - 0.5) / 0.5;
            let side = (a.locks[i][0] - CX) / 143.0;
            let least: f32 = if v < 1.0 { 0.7 } else { 0.0 };
            let s = ((k * 4.0).min(1.0) * PI / 2.0).sin()
                * (1.0 - k).powf(0.8)
                * (15.0 + (m.height * 0.1).min(14.0))
                * strong.max(least);
            if s < 1.0 {
                continue;
            }
            let x = m.x
                + m.angle.to_radians().sin() * 10.0
                + (k * 6.0 + m.q).sin() * 10.0 * k
                + side * k * 16.0
                + lean * 40.0 * k;
            let y = m.y + 8.0 - k * 92.0;
            let w = wave(y, i as f32) * s * 0.35;
            let head = [x + w, y - s * 2.0];
            out.push(Curve(
                head,
                vec![
                    [
                        [x + s * 0.2 + w * 0.6, y - s * 1.05],
                        [x + s * 0.95, y - s * 0.6],
                        [x + s * 0.95, y + s * 0.1],
                    ],
                    [
                        [x + s * 0.95, y + s * 0.7],
                        [x + s * 0.5, y + s],
                        [x, y + s],
                    ],
                    [
                        [x - s * 0.5, y + s],
                        [x - s * 0.95, y + s * 0.7],
                        [x - s * 0.95, y + s * 0.1],
                    ],
                    [
                        [x - s * 0.95, y - s * 0.6],
                        [x - s * 0.2 + w * 0.6, y - s * 1.05],
                        head,
                    ],
                ],
            ));
        }
    }
    if a.mirror {
        for Curve(start, curves) in &mut out {
            start[0] = 398.0 - start[0];
            for p in curves.iter_mut().flatten() {
                p[0] = 398.0 - p[0];
            }
        }
    }
    out
}

/// Découpe une courbe en segments ; `steps` par courbe de Bézier.
fn flatten(curve: &Curve, steps: usize, out: &mut Vec<Pos2>) {
    out.clear();
    let mut from = curve.0;
    for &[a, b, to] in &curve.1 {
        for i in 1..=steps {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |i: usize| from[i] * k[0] + a[i] * k[1] + b[i] * k[2] + to[i] * k[3];
            let p = pos2(at(0), at(1));
            if out.last().is_none_or(|l| l.distance_sq(p) > 0.04) {
                out.push(p);
            }
        }
        from = to;
    }
    if out.len() > 1 && out[0].distance_sq(out[out.len() - 1]) < 0.04 {
        out.pop();
    }
}

/// Remplit un contour quelconque, bord adouci compris. egui ne sait remplir que
/// des formes sans creux.
pub fn fill(mesh: &mut Mesh, points: &[Pos2], color: Color32, feather: f32) {
    let n = points.len();
    if n < 3 {
        return;
    }
    let area: f32 = (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a.x * b.y - b.x * a.y
        })
        .sum();
    // Toujours dans le même sens.
    let pts: Vec<Pos2> = if area < 0.0 {
        points.iter().rev().copied().collect()
    } else {
        points.to_vec()
    };
    let first = mesh.vertices.len() as u32;
    for i in 0..n {
        let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let normal = |v: egui::Vec2| {
            let v = v.normalized();
            vec2(v.y, -v.x)
        };
        let out = normal(b - a) + normal(c - b);
        let out = out / out.length_sq().max(0.6) * feather;
        mesh.colored_vertex(b - out, color);
        mesh.colored_vertex(b + out, Color32::TRANSPARENT);
    }
    for i in 0..n as u32 {
        let j = (i + 1) % n as u32;
        let (a, b) = (first + i * 2, first + j * 2);
        mesh.add_triangle(a, a + 1, b);
        mesh.add_triangle(b, a + 1, b + 1);
    }
    // On retire les oreilles une à une.
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b - a).x * (c - a).y - (b - a).y * (c - a).x;
    let mut left: Vec<u32> = (0..n as u32).collect();
    let mut i = 0;
    let mut missed = 0;
    while left.len() > 3 {
        let m = left.len();
        let (ia, ib, ic) = (left[(i + m - 1) % m], left[i % m], left[(i + 1) % m]);
        let (a, b, c) = (pts[ia as usize], pts[ib as usize], pts[ic as usize]);
        let turn = cross(a, b, c);
        let ear = (-1e-6..=1e-6).contains(&turn)
            || turn > 0.0
                && !left.iter().any(|&k| {
                    let p = pts[k as usize];
                    // Un point posé sur un coin de l'oreille n'est pas dedans.
                    p != a
                        && p != b
                        && p != c
                        && cross(a, b, p) >= 0.0
                        && cross(b, c, p) >= 0.0
                        && cross(c, a, p) >= 0.0
                });
        // Un contour qui se touche n'a parfois plus d'oreille franche : on
        // retire alors le plus petit coin plutôt que de laisser un trou.
        if !ear && missed >= m {
            let size = |j: usize| {
                let at = |k: usize| pts[left[k % m] as usize];
                cross(at(j + m - 1), at(j), at(j + 1)).abs()
            };
            let j = (0..m)
                .min_by(|&a, &b| size(a).total_cmp(&size(b)))
                .unwrap_or(0);
            left.remove(j);
            missed = 0;
            i = j.saturating_sub(1);
            continue;
        }
        if ear {
            mesh.add_triangle(first + ia * 2, first + ib * 2, first + ic * 2);
            left.remove(i % m);
            missed = 0;
            i = i.saturating_sub(1);
        } else {
            missed += 1;
            i = (i + 1) % m;
        }
    }
    if let [a, b, c] = left[..] {
        mesh.add_triangle(first + a * 2, first + b * 2, first + c * 2);
    }
}

/// Ce qui éclaire une flamme dans un lieu. Le relief vient de là : le corps est
/// traité comme un volume rond, que le ciel éclaire par le haut et le feu de
/// camp par le côté.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Light {
    /// Teinte de la lumière du lieu : 1 partout quand elle est blanche.
    pub sky: [f32; 3],
    /// Force de cette lumière, de 0 (nuit noire) à 1 (plein jour).
    pub day: f32,
    /// Vers le feu, à l'écran, et s'il est derrière la flamme.
    pub fire: egui::Vec2,
    pub behind: bool,
    /// Force du feu, de 0 à 1.
    pub warm: f32,
    /// La flamme éclaire elle-même quand elle parle, de 0 à 1.
    pub own: f32,
}

impl Light {
    /// Couleur du corps à cet endroit du repère de la flamme.
    fn on(&self, color: Color32, at: Pos2, low: f32) -> Color32 {
        // La boule du corps ; au-dessus, les mèches prolongent son arrondi.
        let middle = 246.0 + low * 0.5;
        let x = ((at.x - CX) / 158.0).clamp(-0.94, 0.94);
        let y = (at.y - middle) / if at.y < middle { 215.0 } else { 134.0 };
        let y = y.clamp(-0.9, 0.94);
        let z = (1.0 - x * x - y * y).max(0.05).sqrt();
        let lit = |l: [f32; 3]| x * l[0] + y * l[1] + z * l[2];
        // Le ciel, en haut à gauche ; l'ombre propre, douce, à l'opposé.
        let top = lit([-0.42, -0.70, 0.58]).max(0.0);
        let bright = 0.90 + 0.14 * self.day;
        let own = 0.45 * self.own;
        let shade = (0.52 + 0.64 * top) * bright;
        let shade = lerp(shade, 1.04, own);
        // Le pied se perd dans l'ombre du siège.
        let foot = cl((at.y - 300.0) / 68.0);
        let shade = shade * (1.0 - 0.20 * foot * foot * (1.0 - own));
        // Le feu : de face pour ceux d'en face, un liseré quand il est derrière.
        let [fx, fy] = [self.fire.x, self.fire.y];
        let warm = if self.behind {
            let rim = (1.0 - z).powf(1.6) * (x * fx + y * fy + 0.25).max(0.0);
            1.5 * rim
        } else {
            0.95 * lit([fx * 0.8, fy * 0.8, 0.45]).max(0.0).powf(1.4)
        } * self.warm;
        // Un reflet mat, là où la lumière du ciel frappe de face.
        let gloss = lit([-0.36, -0.52, 0.775]).max(0.0).powi(16) * 0.17 * (0.6 + 0.4 * self.day);
        // L'ombre garde un peu de la couleur du lieu, la lumière aussi.
        let part = 0.22 * (1.0 - own);
        let glow = [1.0, 0.56, 0.24];
        let body = [color.r(), color.g(), color.b()];
        let out: [u8; 3] = std::array::from_fn(|i| {
            let c = f32::from(body[i]) / 255.0;
            let sky = lerp(1.0, self.sky[i], part);
            let v = c * shade * sky + (c * 0.55 + 0.20) * glow[i] * warm;
            ((v + (1.0 - v).max(0.0) * gloss).clamp(0.0, 1.0) * 255.0) as u8
        });
        Color32::from_rgb(out[0], out[1], out[2])
    }
}

/// Remplit un contour dont la couleur change d'un point à l'autre. Les grands
/// triangles sont coupés par le milieu de leur plus long côté, toujours le même
/// des deux côtés d'une arête : aucun joint ne se voit.
fn fill_lit(
    mesh: &mut Mesh,
    points: &[Pos2],
    color: impl Fn(Pos2) -> Color32,
    feather: f32,
    largest: f32,
) {
    let mut flat = Mesh::default();
    fill(&mut flat, points, Color32::WHITE, feather);
    let first = mesh.vertices.len() as u32;
    for v in &flat.vertices {
        let inside = v.color != Color32::TRANSPARENT;
        mesh.colored_vertex(v.pos, if inside { color(v.pos) } else { v.color });
    }
    let edge = flat.vertices.len() as u32 / 2 * 6;
    let (rim, inner) = flat
        .indices
        .split_at((edge as usize).min(flat.indices.len()));
    for t in rim.as_chunks::<3>().0 {
        mesh.add_triangle(first + t[0], first + t[1], first + t[2]);
    }
    let mut halves: HashMap<(u32, u32), u32> = HashMap::new();
    let mut left: Vec<[u32; 3]> = (inner.as_chunks::<3>().0.iter())
        .map(|t| [first + t[0], first + t[1], first + t[2]])
        .collect();
    let limit = largest * largest;
    while let Some([a, b, c]) = left.pop() {
        let at = |i: u32| mesh.vertices[i as usize].pos;
        let sides = [(a, b, c), (b, c, a), (c, a, b)];
        let long = |s: &(u32, u32, u32)| at(s.0).distance_sq(at(s.1));
        let longest = sides.into_iter().max_by(|p, q| long(p).total_cmp(&long(q)));
        let Some((p, q, r)) = longest.filter(|s| long(s) > limit) else {
            mesh.add_triangle(a, b, c);
            continue;
        };
        let middle = at(p).lerp(at(q), 0.5);
        let m = *halves.entry((p.min(q), p.max(q))).or_insert_with(|| {
            let next = mesh.vertices.len() as u32;
            mesh.colored_vertex(middle, color(middle));
            next
        });
        left.push([p, m, r]);
        left.push([m, q, r]);
    }
}

/// Où se posent les yeux.
#[derive(Clone, Copy, Default, Debug)]
pub struct Gaze {
    /// De -1 à 1 : direction du regard.
    pub x: f32,
    pub y: f32,
    /// Le visage se lève vers un écran, de 0 à 1.
    pub aim: f32,
    /// Paupières fermées le temps d'un clignement.
    pub blink: bool,
}

/// Une flamme entière. `at` : le point où elle est posée ; `size` : largeur de
/// son cadre de 400 unités, en points.
pub struct Flame<'a> {
    pub form: &'a Form,
    pub now: Now,
    pub mood: Mood,
    pub color: Color32,
    pub gaze: Gaze,
    /// De dos : on ne voit pas le visage.
    pub back: bool,
    /// La lumière du lieu. Sans elle, la flamme est d'une seule couleur.
    pub light: Option<Light>,
}

impl Flame<'_> {
    pub fn mesh(&self, mesh: &mut Mesh, at: Pos2, size: f32, pixel: f32) {
        let u = size / 400.0;
        let place = |p: Pos2| at + vec2((p.x - 200.0) * u, (p.y - BASE) * u);
        let feather = pixel * 0.6;
        // Assez de points pour la taille, pas plus.
        let steps = ((size / pixel / 5.0).sqrt().ceil() as usize).clamp(3, 12);
        let shown = cl(self.now.life * 9.0);
        if shown <= 0.0 {
            return;
        }
        let color = self.color.gamma_multiply(shown);
        let mut points = Vec::new();
        for curve in trace(self.form, self.now) {
            flatten(&curve, steps, &mut points);
            points.iter_mut().for_each(|p| *p = place(*p));
            if let Some(light) = &self.light {
                let low = self.now.pose.sag * 150.0;
                let from = |p: Pos2| pos2(200.0 + (p.x - at.x) / u, BASE + (p.y - at.y) / u);
                let lit = |p: Pos2| light.on(self.color, from(p), low).gamma_multiply(shown);
                fill_lit(mesh, &points, lit, feather, 46.0 * u);
            } else {
                fill(mesh, &points, color, feather);
            }
        }
        if self.back {
            return;
        }
        let open = cl((self.now.life - 0.5) * 2.6);
        if open > 0.02 {
            self.face(mesh, &place, u, feather, open);
        }
    }

    fn face(
        &self,
        mesh: &mut Mesh,
        place: &impl Fn(Pos2) -> Pos2,
        u: f32,
        feather: f32,
        open: f32,
    ) {
        let Gaze { x, y, aim, blink } = self.gaze;
        let ink = INK.gamma_multiply(open);
        let white = Color32::WHITE.gamma_multiply(open);
        let calm = self.mood == Mood::Calm;
        let talking = self.mood == Mood::Talking;
        let grown = if talking {
            0.86 + self.now.level * 0.3
        } else {
            1.0
        } * open;
        let shut = if blink && (calm || talking) {
            0.12
        } else {
            1.0
        };
        let pivot = if calm { 234.0 } else { 258.0 };
        // Le corps affaissé emporte le visage avec lui.
        let moved = vec2(x * aim * 16.0, -aim * 24.0 + self.now.pose.sag * 150.0);
        let set = |p: Pos2| {
            place(pos2(
                200.0 + (p.x - 200.0) * grown + moved.x,
                pivot + (p.y - pivot) * grown * shut + moved.y,
            ))
        };
        let look = vec2(
            x * (17.0 + aim * 4.0),
            y * if calm { 5.0 } else { 14.0 + aim * 9.0 },
        );
        for s in [-1.0, 1.0] {
            let c = 200.0 + s * 62.0;
            let disc = |r: f32, o: egui::Vec2| -> Vec<Pos2> {
                let n = ((r * u * 3.0) as usize).clamp(10, 40);
                let at = |i| i as f32 / n as f32 * TAU;
                (0..n)
                    .map(|i| {
                        let (sin, cos) = at(i).sin_cos();
                        set(pos2(c + cos * r, 258.0 + sin * r) + o)
                    })
                    .collect()
            };
            let mut line = |points: &[Pos2]| {
                let points: Vec<Pos2> = points.iter().map(|p| set(*p)).collect();
                stroke(mesh, &points, 17.0 * u * open, ink, feather);
            };
            match self.mood {
                Mood::Mute => line(&[pos2(c - 46.0, 263.0), pos2(c + 46.0, 263.0)]),
                Mood::Away => {
                    let arc = |i: usize| {
                        let t = i as f32 / 10.0;
                        pos2(c - 46.0 + 92.0 * t, 262.0 + 88.0 * t * (1.0 - t))
                    };
                    line(&(0..=10).map(arc).collect::<Vec<_>>());
                }
                Mood::Deaf => {
                    let (from, tip) = if s < 0.0 {
                        (104.0, 162.0)
                    } else {
                        (296.0, 238.0)
                    };
                    line(&[pos2(from, 236.0), pos2(tip, 262.0), pos2(from, 288.0)]);
                }
                Mood::Talking => {
                    fill(mesh, &disc(46.0, vec2(0.0, 0.0)), ink, feather);
                    fill(mesh, &disc(23.0, look), white, feather);
                }
                Mood::Calm => {
                    // Une demi-lune, un peu penchée vers l'extérieur.
                    let tilt = -s * 5.0;
                    let bowl = |w: f32, top: f32, deep: f32, tilt: f32, o: egui::Vec2| {
                        let (l, r) = (pos2(c - w, top - tilt), pos2(c + w, top + tilt));
                        let mut pts = vec![l, r];
                        for i in 1..14 {
                            let t = i as f32 / 14.0;
                            let v = 1.0 - t;
                            let a = pos2(c + w, deep);
                            let b = pos2(c - w, deep);
                            let k = [v * v * v, 3.0 * v * v * t, 3.0 * v * t * t, t * t * t];
                            pts.push(pos2(
                                r.x * k[0] + a.x * k[1] + b.x * k[2] + l.x * k[3],
                                r.y * k[0] + a.y * k[1] + b.y * k[2] + l.y * k[3],
                            ));
                        }
                        pts.iter().map(|p| set(*p + o)).collect::<Vec<_>>()
                    };
                    let whole = bowl(46.0, 234.0, 307.6, tilt, vec2(0.0, 0.0));
                    fill(mesh, &whole, ink, feather);
                    fill(
                        mesh,
                        &bowl(23.0, 232.0, 282.0, tilt * 0.5, look),
                        white,
                        feather,
                    );
                }
            }
        }
    }
}

/// Un trait à bouts ronds.
fn stroke(mesh: &mut Mesh, points: &[Pos2], width: f32, color: Color32, feather: f32) {
    let r = width / 2.0;
    let dot = |c: Pos2| -> Vec<Pos2> {
        (0..12)
            .map(|i| {
                let (sin, cos) = (i as f32 / 12.0 * TAU).sin_cos();
                c + vec2(cos, sin) * r
            })
            .collect()
    };
    for p in points {
        fill(mesh, &dot(*p), color, feather);
    }
    for w in points.windows(2) {
        let n = (w[1] - w[0]).normalized().rot90() * r;
        fill(
            mesh,
            &[w[0] - n, w[1] - n, w[1] + n, w[0] + n],
            color,
            feather,
        );
    }
}

/// Le corps s'éteint quand la personne s'est absentée. Micro ou son coupé, le
/// visage et l'icône le disent déjà : la flamme garde sa couleur.
pub fn dimmed(color: Color32, mood: Mood) -> Color32 {
    let k = if mood == Mood::Away { 0.6 } else { 0.0 };
    mix(color, Color32::from_rgb(0x2a, 0x22, 0x20), k)
}

/// Braises : une voix se voit partout de la même façon, des points qui
/// s'allument de bas en haut.
pub fn embers(
    painter: &egui::Painter,
    rect: egui::Rect,
    (cols, rows): (usize, usize),
    t: f32,
    level: f32,
    off: Color32,
) {
    let step = vec2(rect.width() / cols as f32, rect.height() / rows as f32);
    let beat = (t * 14.0).floor();
    for i in 0..cols * rows {
        let (col, row) = (i % cols, i / cols);
        let x = if cols > 1 {
            col as f32 / (cols - 1) as f32
        } else {
            0.5
        };
        let shape = 0.42 + 0.58 * (-(x - 0.42).powi(2) / 0.07).exp();
        let h = level
            * shape
            * (0.62 + 0.38 * (beat * 0.9 + col as f32 * 2.3).sin())
            * (rows as f32 + 0.6);
        let k = cl(h - row as f32);
        let lit = k > 0.1 || (row == 0 && level > 0.03);
        let at = pos2(
            rect.left() + (col as f32 + 0.5) * step.x,
            rect.bottom() - (row as f32 + 0.5) * step.y,
        );
        let color = if lit {
            mix(
                Color32::from_rgb(0xff, 0x50, 0x2b),
                Color32::from_rgb(0xff, 0xd0, 0x8a),
                cl(row as f32 / (rows as f32 - 0.4)),
            )
        } else {
            off
        };
        let r = step.x.min(step.y) * if lit { 0.3 + 0.12 * k.max(0.3) } else { 0.2 };
        painter.circle_filled(at, r, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(mesh: &Mesh) -> f32 {
        let at = |i: u32| mesh.vertices[i as usize].pos;
        let one = |t: &[u32]| {
            let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
            ((b - a).x * (c - a).y - (b - a).y * (c - a).x).abs() / 2.0
        };
        mesh.indices.chunks(3).map(one).sum()
    }

    /// Le remplissage couvre toute la forme et rien d'autre, creux compris.
    #[test]
    fn every_flame_is_filled() {
        for shape in 1..=zogmate_proto::SHAPES {
            for mood in [Mood::Calm, Mood::Mute, Mood::Deaf, Mood::Away] {
                for step in 0..40 {
                    let level = (step % 5) as f32 / 4.0;
                    let now = Now {
                        t: step as f32 * 0.37,
                        level: if mood == Mood::Calm { level } else { 0.0 },
                        pose: Pose::of(mood),
                        ..Default::default()
                    };
                    let form = Form::new(&format!("p{step}"), shape);
                    let mut points = Vec::new();
                    flatten(&trace(&form, now)[0], 6, &mut points);
                    assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
                    let n = points.len();
                    let whole: f32 = (0..n)
                        .map(|i| {
                            let (a, b) = (points[i], points[(i + 1) % n]);
                            a.x * b.y - b.x * a.y
                        })
                        .sum::<f32>()
                        .abs()
                        / 2.0;
                    let mut mesh = Mesh::default();
                    fill(&mut mesh, &points, Color32::WHITE, 0.0);
                    let got = area(&mesh);
                    assert!(
                        (got - whole).abs() < whole * 0.05,
                        "{shape} {mood:?} {step} : {got} au lieu de {whole}"
                    );
                }
            }
        }
    }

    /// Éclairée, une flamme garde le même contour, sans trou ni recouvrement.
    #[test]
    fn a_lit_flame_has_the_same_shape() {
        let light = Light {
            sky: [0.8, 0.9, 1.2],
            day: 0.4,
            fire: vec2(0.6, 0.8),
            behind: false,
            warm: 0.7,
            own: 0.0,
        };
        for shape in 1..=zogmate_proto::SHAPES {
            let form = Form::new("abc", shape);
            let mut points = Vec::new();
            flatten(&trace(&form, Now::default())[0], 8, &mut points);
            let (mut flat, mut lit) = (Mesh::default(), Mesh::default());
            fill(&mut flat, &points, Color32::WHITE, 0.4);
            let color = |p: Pos2| light.on(Color32::from_rgb(0xe8, 0xb0, 0x4a), p, 0.0);
            fill_lit(&mut lit, &points, color, 0.4, 46.0);
            assert!((area(&flat) - area(&lit)).abs() < area(&flat) * 0.001);
            assert!(lit.vertices.len() < 3500, "{}", lit.vertices.len());
        }
    }

    /// Une même personne garde sa flamme, deux voisines n'ont pas la même.
    #[test]
    fn a_flame_belongs_to_someone() {
        assert_eq!(Form::new("abc", 3), Form::new("abc", 3));
        assert_ne!(Form::new("abc", 3), Form::new("abd", 3));
        assert_ne!(Form::new("abc", 3), Form::new("abc", 4));
    }

    /// Une voix fait vraiment changer le contour, et la pose fixe ne bouge pas.
    #[test]
    fn the_voice_moves_the_flame() {
        let form = Form::new("abc", 1);
        let top = |t: f32, level: f32| {
            let now = Now {
                t,
                level,
                ..Default::default()
            };
            let mut points = Vec::new();
            flatten(&trace(&form, now)[0], 6, &mut points);
            points.iter().map(|p| p.y).fold(f32::MAX, f32::min)
        };
        let calm = (1..60).map(|i| top(i as f32 * 0.1, 0.0));
        let loud = (1..60).map(|i| top(i as f32 * 0.1, 1.0));
        assert!(loud.fold(f32::MAX, f32::min) + 25.0 < calm.fold(f32::MAX, f32::min));
        assert_eq!(top(0.0, 0.0), top(0.0, 0.0));
    }
}

//! Ce qui jaillit d'une bouche : du feu, une cascade. Chaque image se calcule, à plat comme
//! en volume, et la voix pousse le jet. Mêmes règles que `jets` dans `skin.js` du client web ;
//! `JETS`, dans `tools/gen-accessoires.py`, les décrit.

use eframe::egui::{Color32, Pos2, pos2};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

type P3 = [f32; 3];

/// Sa sorte, ses encres, ses nombres.
#[derive(Deserialize)]
pub struct Raw(String, Vec<Vec<serde_json::Value>>, Vec<f32>);

impl Raw {
    pub fn new(kind: String, inks: Vec<Vec<serde_json::Value>>, d: Vec<f32>) -> Self {
        Self(kind, inks, d)
    }
}

/// Une encre des grains : sa part de leur taille, l'âge où elle s'éteint, son opacité.
pub struct Ink {
    color: Color32,
    part: f32,
    until: f32,
    alpha: f32,
}

pub enum Jet {
    Grains(Vec<Ink>, [f32; 28]),
    /// Le liseré, puis la couleur et le reflet de chaque bande.
    Sheet(Color32, Vec<[Color32; 2]>, [f32; 18]),
}

/// Une forme pleine.
pub struct Shape {
    pub color: Color32,
    pub alpha: f32,
    pub points: Vec<Pos2>,
}

impl Jet {
    pub fn new(Raw(kind, inks, d): Raw) -> Option<Self> {
        let color = |v: Option<&serde_json::Value>| Color32::from_hex(v?.as_str()?).ok();
        if kind == "nappe" {
            let all = inks
                .iter()
                .map(|i| Some([color(i.first())?, color(i.get(1))?]));
            let mut all = all.collect::<Option<Vec<_>>>()?;
            if all.len() < 2 {
                return None;
            }
            let rim = all.remove(0)[0];
            return Some(Self::Sheet(rim, all, d.try_into().ok()?));
        }
        let ink = |i: &Vec<serde_json::Value>| {
            let at = |n: usize| Some(i.get(n)?.as_f64()? as f32);
            Some(Ink {
                color: color(i.first())?,
                part: at(1)?,
                until: at(2)?,
                alpha: at(3)?,
            })
        };
        let inks = inks.iter().map(ink).collect::<Option<Vec<_>>>()?;
        (!inks.is_empty()).then_some(Self::Grains(inks, d.try_into().ok()?))
    }

    /// Ses formes à cet instant, de la première à la dernière peinte. `put` place un point, avec
    /// sa profondeur.
    pub fn shapes(&self, t: f32, voice: f32, put: &dyn Fn(P3) -> P3, out: &mut Vec<Shape>) {
        match self {
            Self::Grains(inks, d) => grains(inks, d, t.max(0.0), voice, put, out),
            Self::Sheet(rim, inks, d) => sheet(*rim, inks, d, t.max(0.0), voice, put, out),
        }
    }
}

fn mixed(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Un point d'une courbe : départ, milieu, arrivée.
fn along(d: &[f32], s: f32) -> P3 {
    let u = 1.0 - s;
    std::array::from_fn(|k| u * u * d[k] + 2.0 * s * u * d[3 + k] + s * s * d[6 + k])
}

/// Un hasard régulier, le même partout.
pub fn loose(seed: f32, by: f32) -> f32 {
    (seed * by).fract()
}

/// Un grain à cet instant.
struct Grain {
    age: f32,
    seed: usize,
    /// Son avancée sur le chemin, et ses trois hasards.
    along: f32,
    luck: P3,
    size: f32,
    aim: f32,
    stretch: f32,
}

fn grains(
    inks: &[Ink],
    d: &[f32; 28],
    t: f32,
    voice: f32,
    put: &dyn Fn(P3) -> P3,
    out: &mut Vec<Shape>,
) {
    let (n, life) = (d[0], d[1]);
    let [r0, r1, peak, r2, near, far, rise, point] = std::array::from_fn(|i| d[11 + i]);
    let [rush, reach, grow, puff, puffs, swirl, star, single] = std::array::from_fn(|i| d[19 + i]);
    let (star, single, fade) = (star != 0.0, single != 0.0, d[27] != 0.0);
    let at = |s: f32, tight: f32, [a, b, c]: P3| -> P3 {
        let p = along(&d[2..11], s);
        let wide = mixed(near, far, s) * tight;
        let away = wide * (2.0 * a - 1.0) * (1.0 + reach * voice);
        let up = wide * (2.0 * c - 1.0) * rise;
        let go = 1.0 + reach * voice * s;
        let wave = swirl * s * (s * 8.0 - t * 6.0 + b * TAU).sin();
        [
            d[2] + (p[0] - d[2]) * go + away,
            d[3] + (p[1] - d[3]) * go + up + wave,
            p[2] + up,
        ]
    };
    let born = |i: usize| {
        let turn = t / life + i as f32 / n;
        let age = turn.fract();
        let seed = (i + turn as usize * n as usize) % 997;
        let luck = [0.618_034, 0.754_878, 0.569_84].map(|by| loose(seed as f32, by));
        let k = if age < peak {
            age / peak
        } else {
            (age - peak) / (1.0 - peak)
        };
        let whole = if age < peak {
            mixed(r0, r1, k * k * (3.0 - 2.0 * k))
        } else {
            mixed(r1, r2, k)
        };
        let gust = 1.0 - puff * (0.5 + 0.5 * ((t - age * life) * puffs).sin());
        let size = whole * (1.0 + grow * voice) * (0.75 + 0.5 * luck[1]) * gust;
        let s = age.powf(rush);
        let (from, to) = (at(s, 1.0, luck), at(s + 0.04, 1.0, luck));
        let (p, q) = (put(from), put(to));
        let flat = (q[0] - p[0]).hypot(q[1] - p[1]);
        let long = (0..3)
            .map(|i| (to[i] - from[i]).powi(2))
            .sum::<f32>()
            .sqrt();
        let back = if point < 0.0 { PI } else { 0.0 };
        Grain {
            age,
            seed,
            along: s,
            luck,
            size,
            aim: if star {
                luck[0] + t
            } else {
                (q[1] - p[1]).atan2(q[0] - p[0]) + back
            },
            stretch: point.abs() * (age * 3.0).min(1.0) * (flat / long.max(1e-3)).min(1.0),
        }
    };
    let all: Vec<Grain> = (0..n as usize).map(born).collect();
    let mut one = |ink: &Ink, g: &Grain| {
        // Une encre s'éteint en rapetissant.
        let r = g.size * ink.part * ((ink.until - g.age) * 6.0).clamp(0.0, 1.0);
        if r < 0.7 {
            return;
        }
        let p = put(at(g.along, ink.part.min(1.0), g.luck));
        let (sin, cos) = g.aim.sin_cos();
        // Une petite goutte se contente de moins de points.
        let count = if star {
            8
        } else if r < 7.0 {
            10
        } else {
            18
        };
        let corner = |i: usize| {
            let e = i as f32 / count as f32 * TAU;
            if star {
                let q = if i % 2 == 1 { r * 0.26 } else { r };
                let (b, a) = (e + cos * 0.3).sin_cos();
                return pos2(p[0] + a * q, p[1] + b * q);
            }
            let ahead = e.cos().max(0.0);
            let x = e.cos() * r * (1.0 + g.stretch * ahead * ahead);
            let y = e.sin() * r * (1.0 - 0.5 * g.stretch.min(1.0) * ahead);
            pos2(p[0] + x * cos - y * sin, p[1] + x * sin + y * cos)
        };
        out.push(Shape {
            color: ink.color,
            alpha: ink.alpha * if fade { 1.0 - g.age * g.age } else { 1.0 },
            points: (0..count).map(corner).collect(),
        });
    };
    if single {
        for g in &all {
            one(&inks[g.seed % inks.len()], g);
        }
    } else {
        for ink in inks {
            for g in &all {
                one(ink, g);
            }
        }
    }
}

fn sheet(
    rim: Color32,
    inks: &[[Color32; 2]],
    d: &[f32; 18],
    t: f32,
    voice: f32,
    put: &dyn Fn(P3) -> P3,
    out: &mut Vec<Shape>,
) {
    const ROWS: usize = 12;
    let [top, low, wave, quick, bulge, grow, runs, long, life] = std::array::from_fn(|i| d[9 + i]);
    let n = inks.len() as f32;
    let at = |j: f32, s: f32, more: f32| {
        let k = 2.0 * j / n - 1.0;
        let p = along(&d[..9], s);
        let half = (mixed(top, low, s * s) + more) * (1.0 + grow * voice * (0.4 + 0.6 * s));
        let ripple = wave * s * (s * 7.0 - t * quick + j * 0.9).sin();
        let p = put([p[0] + k * half + ripple, p[1], p[2] + bulge * (1.0 - k * k)]);
        pos2(p[0], p[1])
    };
    // D'un bord à l'autre, entre deux hauteurs.
    let mut strip = |color, alpha, sides: &dyn Fn(f32) -> [f32; 2], [a, b]: [f32; 2], more| {
        let row = |i: usize, side: usize| {
            let k = i as f32 / ROWS as f32;
            at(sides(k)[side], mixed(a, b, k), more)
        };
        let down = (0..=ROWS).map(|i| row(i, 0));
        let points = down.chain((0..=ROWS).rev().map(|i| row(i, 1))).collect();
        out.push(Shape {
            color,
            alpha,
            points,
        });
    };
    strip(rim, 1.0, &|_| [0.0, n], [0.0, 1.0], 2.6);
    // Chaque bande passe un peu sous la suivante : aucun joint ne s'ouvre.
    for (j, [color, _]) in inks.iter().enumerate() {
        let j = j as f32;
        strip(*color, 1.0, &|_| [j, (j + 1.3).min(n)], [0.0, 1.0], 0.0);
    }
    for (j, [_, shine]) in inks.iter().enumerate() {
        for i in 0..runs as usize {
            let late = loose((j * 5 + i * 3 + 1) as f32, 0.618_034) + i as f32 / runs;
            let head = (t / life + late).fract() * (1.0 + long);
            let ends = [(head - long).max(0.0).powf(1.4), head.min(1.0).powf(1.4)];
            let middle = j as f32 + 0.5;
            let thin = |k: f32| 0.24 * (PI * (k * 0.92 + 0.04)).sin();
            let sides = |k: f32| [middle - thin(k), middle + thin(k)];
            strip(*shine, 0.9, &sides, ends, 0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin;
    use zogmate_proto::skin::{MOUTH, count, name};

    fn all() -> impl Iterator<Item = &'static [Jet]> {
        ["Souffle de feu", "Cascade arc-en-ciel"]
            .map(|own| {
                let item = (1..=count(MOUTH)).find(|n| name(MOUTH, *n) == Some(own));
                let mut worn = [0; zogmate_proto::skin::PLACES];
                worn[MOUTH] = item.unwrap();
                skin::jets(skin::mouth(skin::Skin::new(&worn)).unwrap().2)
            })
            .into_iter()
    }

    /// Le feu et l'eau coulent sans fin, même après des heures, sans saut d'une image à
    /// l'autre, et la voix les pousse plus loin.
    #[test]
    fn a_jet_flows_and_the_voice_pushes_it() {
        for own in all() {
            assert!(own.len() > 2);
            let wide = |t: f32, voice: f32| {
                let mut out = Vec::new();
                for jet in own {
                    jet.shapes(t, voice, &|p| p, &mut out);
                }
                assert!(out.len() > 30, "{}", out.len());
                let points = || out.iter().flat_map(|s| &s.points);
                assert!(points().all(|p| p.is_finite() && p.x.abs() < 320.0 && p.y.abs() < 200.0));
                let rect = eframe::egui::Rect::from_points(&points().copied().collect::<Vec<_>>());
                (rect.width(), points().copied().collect::<Vec<_>>())
            };
            for t in [0.0, 1.0, 37.3, 40_000.0] {
                assert_ne!(wide(t, 0.0).1, wide(t + 0.05, 0.0).1);
            }
            let mean = |voice: f32| (0..40).map(|i| wide(i as f32 * 0.13, voice).0).sum::<f32>();
            assert!(mean(1.0) > mean(0.0) * 1.1);
        }
    }
}

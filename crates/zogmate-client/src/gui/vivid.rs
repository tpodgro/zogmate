//! Les couches vives d'un accessoire : du feu, une lueur qui court, un reflet qui passe, un
//! éclair. Leurs formes se calculent à chaque image, autour de leur dessin. Mêmes règles que
//! `vivid` dans `skin.js` du client web ; `vive`, dans `tools/gen-accessoires.py`, les décrit.

use super::jets::{self, Jet};
use eframe::egui::{Color32, Pos2, Vec2, pos2};
use serde::Deserialize;
use std::f32::consts::PI;

/// Sa sorte, ses encres, ses nombres, et si elle reste dans son dessin.
#[derive(Deserialize)]
pub struct Raw(
    String,
    Vec<Vec<serde_json::Value>>,
    Vec<f32>,
    #[serde(default)] u8,
);

/// Une encre : sa couleur et ses nombres.
type Ink<const N: usize> = (Color32, [f32; N]);

pub enum Vivid {
    /// Des grains, et s'ils restent dans le dessin, qui est alors sans creux.
    Grains(Jet, bool),
    /// Une lueur qui court le long du dessin : sa durée, sa longueur (en part du chemin), sa
    /// largeur, son retard, puis la part du temps où elle court.
    Runner(Vec<Ink<2>>, [f32; 5]),
    /// Un reflet qui le traverse : sa durée, la part du temps où il passe, son angle, son
    /// retard. Chaque encre est une bande : opacité, décalage et largeur.
    Gleam(Vec<Ink<3>>, [f32; 4]),
    /// Un éclair, de son premier à son dernier point : sa durée, la part du temps où on le
    /// voit, ses écarts, son nombre de coudes, son retard.
    Bolt(Vec<Ink<2>>, [f32; 5]),
}

/// Une forme d'un instant : sa couleur, son opacité, son trait (zéro la remplit), ses points.
pub type Shape = (Color32, f32, f32, Vec<Pos2>);

fn inks<const N: usize>(all: &[Vec<serde_json::Value>]) -> Option<Vec<Ink<N>>> {
    let ink = |i: &Vec<serde_json::Value>| {
        let (color, rest) = i.split_first()?;
        let rest = rest.iter().map(|v| Some(v.as_f64()? as f32));
        let rest = rest.collect::<Option<Vec<_>>>()?.try_into().ok()?;
        Some((Color32::from_hex(color.as_str()?).ok()?, rest))
    };
    all.iter().map(ink).collect()
}

fn mixed(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

impl Vivid {
    pub fn new(Raw(kind, all, d, inside): Raw) -> Option<Self> {
        Some(match kind.as_str() {
            "grains" => Self::Grains(Jet::new(jets::Raw::new(kind, all, d))?, inside != 0),
            "filet" => Self::Runner(inks(&all)?, d.try_into().ok()?),
            "reflet" => Self::Gleam(inks(&all)?, d.try_into().ok()?),
            "eclair" => Self::Bolt(inks(&all)?, d.try_into().ok()?),
            _ => return None,
        })
    }

    /// Ses formes à cet instant, autour de `points`, de la première à la dernière peinte.
    /// `ring` : ce dessin est une boucle.
    pub fn shapes(&self, points: &[Pos2], ring: bool, t: f32, level: f32) -> Vec<Shape> {
        let mut out = match self {
            Self::Grains(jet, inside) => {
                let mut all = Vec::new();
                jet.shapes(t, level, &|p| p, &mut all);
                let shape = |s: jets::Shape| match inside {
                    true => (s.color, s.alpha, 0.0, clipped(s.points, points)),
                    false => (s.color, s.alpha, 0.0, s.points),
                };
                all.into_iter().map(shape).collect()
            }
            Self::Runner(inks, d) => runner(inks, d, t, points, ring),
            Self::Gleam(inks, d) => gleam(inks, d, t, points),
            Self::Bolt(inks, d) => bolt(inks, d, t, points),
        };
        out.retain(|(_, _, width, points)| *width > 0.0 || points.len() > 2);
        out
    }
}

/// La part d'une forme d'un côté d'une droite : là où `side` est positif.
fn halved(points: &[Pos2], side: impl Fn(Pos2) -> f32) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(points.len() + 2);
    for (i, p) in points.iter().enumerate() {
        let q = points[(i + 1) % points.len()];
        let (a, b) = (side(*p), side(q));
        if a >= 0.0 {
            out.push(*p);
        }
        if (a >= 0.0) != (b >= 0.0) {
            out.push(p.lerp(q, a / (a - b)));
        }
    }
    out
}

/// Une forme, coupée au bord d'une autre, sans creux.
fn clipped(mut points: Vec<Pos2>, edge: &[Pos2]) -> Vec<Pos2> {
    let next = |i: usize| edge[(i + 1) % edge.len()];
    let area = |(i, a): (usize, &Pos2)| a.x * next(i).y - next(i).x * a.y;
    let turn = edge.iter().enumerate().map(area).sum::<f32>().signum();
    for (i, a) in edge.iter().enumerate() {
        let way = next(i) - *a;
        let side = |p: Pos2| turn * (way.x * (p.y - a.y) - way.y * (p.x - a.x));
        if points.iter().any(|p| side(*p) < 0.0) {
            points = halved(&points, side);
        }
    }
    points
}

/// Où en est ce qui revient toutes les `life` secondes et dure `busy` de ce temps.
fn turn(t: f32, life: f32, late: f32, busy: f32) -> Option<f32> {
    let turn = (t / life + late).fract() / busy;
    (turn < 1.0).then_some(turn)
}

fn runner(
    inks: &[Ink<2>],
    &[life, long, wide, late, busy]: &[f32; 5],
    t: f32,
    points: &[Pos2],
    ring: bool,
) -> Vec<Shape> {
    const ROWS: usize = 12;
    let Some(turn) = turn(t, life, late, busy).filter(|_| points.len() > 1) else {
        return Vec::new();
    };
    let mut path = points.to_vec();
    if ring {
        path.push(points[0]);
    }
    let mut far = vec![0.0];
    for two in path.windows(2) {
        far.push(far[far.len() - 1] + two[0].distance(two[1]));
    }
    let whole = far[far.len() - 1];
    let at = |s: f32| {
        let s = if ring {
            (s + 1.0).fract()
        } else {
            s.clamp(0.0, 1.0)
        };
        let d = s * whole;
        let i = far.partition_point(|f| *f < d).clamp(1, far.len() - 1);
        let step = far[i] - far[i - 1];
        let k = if step > 0.0 {
            (d - far[i - 1]) / step
        } else {
            0.0
        };
        path[i - 1].lerp(path[i], k)
    };
    // Sur une boucle, elle ne s'arrête jamais ; sinon, elle entre par un bout et sort par
    // l'autre.
    let head = if ring && busy >= 1.0 {
        turn
    } else {
        turn * (1.0 + long)
    };
    let part = |i: usize| i as f32 / ROWS as f32;
    let line: [Pos2; ROWS + 1] = std::array::from_fn(|i| at(head - long * (1.0 - part(i))));
    let soft = if ring && busy < 1.0 {
        (turn * PI).sin()
    } else {
        1.0
    };
    let ink = |(color, [part_, alpha]): &Ink<2>| {
        let edge = |i: usize, side: f32| {
            let way = line[(i + 1).min(ROWS)] - line[i.saturating_sub(1)];
            let way = if way == Vec2::ZERO {
                way
            } else {
                way.normalized()
            };
            let k = part(i);
            let end = (k * 6.0 - 5.0).max(0.0);
            let round = (1.0 - end * end).max(0.0).sqrt();
            let r = wide / 2.0 * part_ * (k * 1.25).min(1.0) * round;
            line[i] + Vec2::new(-way.y, way.x) * r * side
        };
        let left = (0..=ROWS).map(|i| edge(i, 1.0));
        let right = (0..=ROWS).rev().map(|i| edge(i, -1.0));
        (*color, alpha * soft, 0.0, left.chain(right).collect())
    };
    inks.iter().map(ink).collect()
}

fn gleam(
    inks: &[Ink<3>],
    &[life, busy, angle, late]: &[f32; 4],
    t: f32,
    points: &[Pos2],
) -> Vec<Shape> {
    let Some(turn) = turn(t, life, late, busy) else {
        return Vec::new();
    };
    let (sin, cos) = angle.sin_cos();
    let along = |p: Pos2| p.x * cos + p.y * sin;
    let low = points.iter().map(|p| along(*p)).fold(f32::MAX, f32::min);
    let high = points.iter().map(|p| along(*p)).fold(f32::MIN, f32::max);
    let room = inks.iter().map(|(_, [_, by, wide])| by.abs() + wide);
    let room = room.fold(0.0, f32::max);
    let soft = turn * turn * (3.0 - 2.0 * turn);
    let middle = mixed(low - room, high + room, soft);
    let ink = |(color, [alpha, by, wide]): &Ink<3>| {
        let (from, to) = (middle + by - wide / 2.0, middle + by + wide / 2.0);
        let band = halved(points, |p| along(p) - from);
        (*color, *alpha, 0.0, halved(&band, |p| to - along(p)))
    };
    inks.iter().map(ink).collect()
}

fn bolt(
    inks: &[Ink<2>],
    &[life, busy, jag, bends, late]: &[f32; 5],
    t: f32,
    points: &[Pos2],
) -> Vec<Shape> {
    let Some(turn) = turn(t, life, late, busy).filter(|_| points.len() > 1) else {
        return Vec::new();
    };
    // Il change de chemin plusieurs fois par seconde.
    let beat = ((t / life + late) * 97.0).floor() % 991.0 + (t * 14.0).floor() % 997.0;
    let (a, b) = (points[0], points[points.len() - 1]);
    let way = (b - a).normalized();
    let corner = |i: usize| {
        let k = i as f32 / bends;
        let off = if i == 0 || i == bends as usize {
            0.0
        } else {
            let luck = jets::loose(beat * 7.0 + i as f32 * 13.0 + 1.0, 0.618_034);
            (luck * 2.0 - 1.0) * jag
        };
        let p = a.lerp(b, k);
        pos2(p.x - way.y * off, p.y + way.x * off)
    };
    let line: Vec<Pos2> = (0..=bends as usize).map(corner).collect();
    let power = (1.0 - turn * turn) * (0.7 + 0.3 * jets::loose(beat + 3.0, 0.754_878));
    inks.iter()
        .map(|(color, [alpha, wide])| (*color, alpha * power, *wide, line.clone()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made(kind: &str, inks: &str, d: &str, inside: u8) -> Vivid {
        let raw = format!("[{kind:?},{inks},{d},{inside}]");
        Vivid::new(serde_json::from_str(&raw).unwrap()).unwrap()
    }

    fn square() -> [Pos2; 4] {
        [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)].map(|(x, y)| pos2(x, y))
    }

    /// Un reflet reste dans son dessin, et ne passe qu'une part du temps.
    #[test]
    fn a_gleam_crosses_its_drawing() {
        let gleam = made("reflet", r##"[["#ffffff",0.5,0,20]]"##, "[4,0.5,0,0]", 0);
        assert!(gleam.shapes(&square(), false, 3.0, 0.0).is_empty());
        let band = gleam.shapes(&square(), false, 1.0, 0.0);
        let inside = |p: &Pos2| (39.9..=60.1).contains(&p.x) && (-0.1..=100.1).contains(&p.y);
        assert!(band.len() == 1 && band[0].3.iter().all(inside));
    }

    /// Une lueur avance le long du chemin et n'en sort que de sa largeur.
    #[test]
    fn a_glow_runs_along_its_path() {
        let path = [pos2(0.0, 0.0), pos2(100.0, 0.0)];
        let glow = made("filet", r##"[["#ffffff",1,1]]"##, "[2,0.2,10,0,1]", 0);
        let far = |t: f32| {
            let all = glow.shapes(&path, false, t, 0.0);
            assert!(all[0].3.iter().all(|p| p.y.abs() <= 5.01));
            all[0].3.iter().map(|p| p.x).fold(0.0, f32::max)
        };
        assert!(far(0.4) < far(0.8) && far(0.8) < far(1.2));
    }

    /// Un éclair va d'un bout à l'autre et change de chemin.
    #[test]
    fn a_bolt_links_its_ends() {
        let path = [pos2(0.0, 0.0), pos2(100.0, 0.0)];
        let bolt = made("eclair", r##"[["#ffffff",1,4]]"##, "[2,0.5,12,6,0]", 0);
        let (a, b) = (
            bolt.shapes(&path, false, 0.1, 0.0),
            bolt.shapes(&path, false, 0.3, 0.0),
        );
        assert!(a[0].3.len() == 7 && a[0].2 == 4.0 && a[0].3 != b[0].3);
        assert!(a[0].3[0] == path[0] && a[0].3[6].distance(path[1]) < 0.01);
    }

    /// Une forme coupée ne dépasse pas, dans un sens comme dans l'autre.
    #[test]
    fn grains_stay_inside() {
        let mut edge = square();
        for _ in 0..2 {
            let big = [(-50.0, 50.0), (50.0, -50.0), (150.0, 50.0), (50.0, 150.0)];
            let cut = clipped(big.map(|(x, y)| pos2(x, y)).to_vec(), &edge);
            let inside = |p: &Pos2| p.x.min(p.y) >= -0.01 && p.x.max(p.y) <= 100.01;
            assert!(cut.len() > 2 && cut.iter().all(inside));
            edge.reverse();
        }
    }
}

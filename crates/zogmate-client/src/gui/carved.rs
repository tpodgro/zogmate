//! Les objets en vrai volume : une pipe, une sucette, une corne. Des tubes, des boules et
//! des plaques, coupés en facettes que la lumière nuance une à une. Mêmes règles que
//! `skin.js` du client web ; `SOLIDES`, dans `tools/gen-accessoires.py`, les décrit.

use super::flame::CX;
use super::gum::{self, Gum};
use super::skin::{Hold, Life, Piece, Side};
use super::theme::mix;
use eframe::egui::{Color32, Pos2, Vec2, pos2, vec2};
use serde::Deserialize;
use std::f32::consts::{PI, TAU};

type P3 = [f32; 3];

/// Forme, drapeaux, couleur, brillance, nombres, et sa vie si elle bouge.
#[derive(Deserialize)]
pub struct Raw(
    String,
    String,
    String,
    f32,
    Vec<f32>,
    #[serde(default)] Option<Life>,
);

enum Shape {
    /// Ses contours, et vers où chacun regarde.
    Facets(Vec<(Vec<P3>, P3)>),
    /// Une bulle : son centre et son rayon.
    Bubble(P3, f32),
    /// Une bulle de chewing-gum : où elle tient aux lèvres, son milieu et son rayon.
    Gum(P3, P3, f32),
    /// Un trait posé sur une boule : son épaisseur, le centre de la boule, ses points.
    Line(f32, P3, Vec<P3>),
}

pub struct Part {
    flags: String,
    color: Color32,
    gloss: f32,
    shape: Shape,
    life: Life,
}

fn minus(a: P3, b: P3) -> P3 {
    std::array::from_fn(|i| a[i] - b[i])
}

fn cross(a: P3, b: P3) -> P3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: P3, b: P3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: P3) -> P3 {
    let long = dot(a, a).sqrt();
    a.map(|v| if long > 0.0 { v / long } else { v })
}

/// Une direction en travers de `w`.
fn beside(w: P3) -> P3 {
    let up = if w[1].abs() < 0.9 {
        [0.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    unit(cross(w, up))
}

/// Un cercle de `n` points, dans le plan de `u` et `v`.
fn ring(n: usize, c: P3, u: P3, v: P3, r: f32) -> Vec<P3> {
    let at = |j: usize| {
        let (sin, cos) = (j as f32 / n as f32 * TAU).sin_cos();
        std::array::from_fn(|i| c[i] + (u[i] * cos + v[i] * sin) * r)
    };
    (0..n).map(at).collect()
}

/// Des anneaux qui se suivent.
fn strung(rings: &[Vec<P3>], out: &mut Vec<Vec<P3>>) {
    for (a, b) in rings.iter().zip(rings.iter().skip(1)) {
        for j in 0..a.len() {
            let k = (j + 1) % a.len();
            out.push(vec![a[j], a[k], b[k], b[j]]);
        }
    }
}

/// Plus c'est gros, plus il faut de facettes pour paraître rond.
fn count(r: f32) -> usize {
    match r {
        r if r < 5.0 => 8,
        r if r < 14.0 => 14,
        r if r < 40.0 => 22,
        _ => 32,
    }
}

fn tube(d: &[f32], open: bool) -> Vec<Vec<P3>> {
    let at = d.as_chunks::<4>().0;
    let n = count(at.iter().map(|p| p[3]).fold(0.0, f32::max));
    let center = |i: usize| [at[i][0], at[i][1], at[i][2]];
    let way = |i: usize| {
        let (to, from) = ((i + 1).min(at.len() - 1), i.saturating_sub(1));
        unit(minus(center(to), center(from)))
    };
    let mut u = beside(way(0));
    let rings: Vec<Vec<P3>> = (0..at.len())
        .map(|i| {
            let w = way(i);
            let k = dot(u, w);
            u = unit(std::array::from_fn(|j| u[j] - w[j] * k));
            ring(n, center(i), u, cross(w, u), at[i][3])
        })
        .collect();
    let mut out = Vec::new();
    strung(&rings, &mut out);
    if let (false, Some(first), Some(last)) = (open, rings.first(), rings.last()) {
        out.push(first.iter().rev().copied().collect());
        out.push(last.clone());
    }
    out
}

/// Un profil qui tourne autour d'un axe.
fn turned(d: &[f32]) -> Vec<Vec<P3>> {
    let (Some((from, rest)), mut out) = (d.split_first_chunk::<3>(), Vec::new()) else {
        return Vec::new();
    };
    if let Some((axis, profile)) = rest.split_first_chunk::<3>() {
        let profile = profile.as_chunks::<2>().0;
        let n = count(profile.iter().map(|p| p[1]).fold(0.0, f32::max));
        let w = unit(*axis);
        let u = beside(w);
        let at = |[up, r]: &[f32; 2]| {
            let c = std::array::from_fn(|i| from[i] + w[i] * up);
            ring(n, c, u, cross(w, u), *r)
        };
        strung(&profile.iter().map(at).collect::<Vec<_>>(), &mut out);
    }
    out
}

fn ball(&[x, y, z, a, b, c, turn]: &[f32; 7]) -> Vec<Vec<P3>> {
    let n = count(a.max(b).max(c));
    let (si, co) = turn.to_radians().sin_cos();
    let rows = n / 2;
    let ring = |i: usize| -> Vec<P3> {
        let (se, ce) = (PI * i as f32 / rows as f32).sin_cos();
        let at = |j: usize| {
            let (sh, ch) = (j as f32 / n as f32 * TAU).sin_cos();
            let (p, q) = (se * ch * a, se * sh * b);
            [x + p * co - q * si, y + p * si + q * co, z - ce * c]
        };
        (0..n).map(at).collect()
    };
    let mut out = Vec::new();
    strung(&(0..=rows).map(ring).collect::<Vec<_>>(), &mut out);
    out
}

/// Un contour épais, entre deux profondeurs.
fn plate(far: f32, near: f32, line: &[f32]) -> Vec<Vec<P3>> {
    let mut line: Vec<[f32; 2]> = line.as_chunks::<2>().0.to_vec();
    let next = |i: usize, n: usize| (i + 1) % n;
    let n = line.len();
    let area: f32 = (0..n)
        .map(|i| line[i][0] * line[next(i, n)][1] - line[next(i, n)][0] * line[i][1])
        .sum();
    if area < 0.0 {
        line.reverse();
    }
    let at = |z: f32| -> Vec<P3> { line.iter().map(|p| [p[0], p[1], z]).collect() };
    let (front, rear) = (at(near), at(far));
    let mut out = vec![front.clone(), rear.iter().rev().copied().collect()];
    for i in 0..n {
        let k = next(i, n);
        out.push(vec![front[i], rear[i], rear[k], front[k]]);
    }
    out
}

impl Part {
    pub fn new(Raw(kind, flags, color, gloss, d, life): Raw) -> Option<Self> {
        let shape = match (kind.as_str(), &d[..]) {
            ("bulle", &[x, y, z, r]) => Shape::Bubble([x, y, z], r),
            ("gomme", &[a, b, c, x, y, z, r]) => Shape::Gum([a, b, c], [x, y, z], r),
            ("trait", [width, x, y, z, line @ ..]) => {
                Shape::Line(*width, [*x, *y, *z], line.as_chunks::<3>().0.to_vec())
            }
            (kind, _) => {
                let faces = match (kind, &d[..]) {
                    ("tube", _) => tube(&d, flags.contains('o')),
                    ("tour", _) => turned(&d),
                    ("boule", _) => ball(d.first_chunk()?),
                    ("plaque", [far, near, line @ ..]) => plate(*far, *near, line),
                    _ => return None,
                };
                let sided = |points: Vec<P3>| {
                    let mut n = [0.0f32; 3];
                    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
                    }
                    (dot(n, n) > 1e-6).then(|| (points, unit(n)))
                };
                Shape::Facets(faces.into_iter().filter_map(sided).collect())
            }
        };
        Some(Self {
            flags,
            color: Color32::from_hex(&color).ok()?,
            gloss,
            shape,
            life: life.unwrap_or_default(),
        })
    }

    /// Sa bulle de chewing-gum à plat, si c'en est une : ses lèvres, son milieu, son rayon.
    pub fn gum(&self) -> Option<(Vec2, Vec2, f32)> {
        match self.shape {
            Shape::Gum([a, b, _], [x, y, _], r) => Some((vec2(a, b), vec2(x, y), r)),
            _ => None,
        }
    }
}

/// Où est un objet, et comment il est tourné.
#[derive(Clone, Copy)]
pub struct Place {
    /// Ce qui s'ajoute à ses points, dans le repère du dessin.
    pub by: P3,
    /// Sinus et cosinus de son tour.
    pub turn: (f32, f32),
    /// Un chapeau et une parure vont à la largeur de chacun.
    pub wide: f32,
    /// Tenu par la bouche, et si elle est fermée. Rien : un chapeau ou une parure.
    pub closed: Option<bool>,
    /// Son chewing-gum, et s'il parle.
    pub gum: (Gum, bool),
}

/// Les facettes visibles d'un objet, avec leur profondeur. `rear` : ce qui passe derrière
/// la flamme, ou devant.
pub fn pieces(parts: &[Part], at: Place, t: f32, rear: bool, out: &mut Vec<(f32, Piece)>) {
    let shine = unit([-0.45, -0.75, 0.55]);
    let glint = unit([shine[0], shine[1], shine[2] + 1.0]);
    let (s, c) = at.turn;
    let spin = |[x, y, z]: P3| [x * c + z * s, y, z * c - x * s];
    let (mouth, closed) = (at.closed.is_some(), at.closed.unwrap_or(true));
    for part in parts {
        let has = |f: char| part.flags.contains(f);
        if has('r') && !closed || has('g') && closed {
            continue;
        }
        let drop = if has('j') && !closed { 12.0 } else { 0.0 };
        // Vu un peu d'en haut : un anneau couché montre son rond.
        let dip = if has('p') { 0.3 } else { 0.0 };
        let [px, py, swing, speed, late, swell, round, dx, dy] = part.life;
        // Un tour complet, sans fin, autour de la verticale de son milieu : un globe, une lune.
        let (sr, cr) = (round * t).sin_cos();
        let wave = t.clamp(0.0, 1.0) * (t * speed + late).sin();
        let (si, co) = (swing * wave).sin_cos();
        let size = 1.0 + swell * wave;
        let put = |[u, y, w]: P3| {
            let x = px + (u - px) * cr + w * sr;
            let z = w * cr - (u - px) * sr;
            let (a, b) = ((x - px) * size, (y - py) * size);
            let p = spin([
                at.by[0] + (px + a * co - b * si + dx * wave) * at.wide,
                at.by[1] + py + a * si + b * co + dy * wave + drop,
                at.by[2] + z * if mouth { size } else { at.wide },
            ]);
            (pos2(CX + p[0], p[1] + p[2] * dip), p[2])
        };
        let mut push = |points: Vec<Pos2>, z: f32, color, alpha, width: f32, facet: bool| {
            if (z < 0.0) == rear {
                out.push((
                    z,
                    Piece {
                        color: Some(color),
                        alpha,
                        width,
                        glow: has('l'),
                        hair: true,
                        closed: true,
                        facet,
                        hold: Hold::Still,
                        side: Side::Both,
                        points,
                        ..Default::default()
                    },
                ));
            }
        };
        match &part.shape {
            Shape::Gum(lip, middle, r) => {
                let ((lip, _), (middle, z)) = (put(*lip), put(*middle));
                let (gum, talking) = at.gum;
                let all = gum::shapes(lip, middle, *r, gum, talking, t);
                for (i, d) in all.into_iter().enumerate() {
                    let z = z + i as f32 * 0.01;
                    push(d.points, z, d.color, d.alpha, d.width, false);
                }
            }
            // Une bulle se voit toujours de face : un voile, un liseré, un reflet.
            Shape::Bubble(center, r) => {
                let (p, z) = put(*center);
                let disc = |x: f32, y: f32, r: f32| -> Vec<Pos2> {
                    let at = |i: usize| {
                        let (sin, cos) = (i as f32 / 20.0 * TAU).sin_cos();
                        pos2(p.x + x + cos * r, p.y + y + sin * r)
                    };
                    (0..20).map(at).collect()
                };
                let edge = Color32::from_rgb(0xe6, 0xf8, 0xff);
                push(disc(0.0, 0.0, *r), z, part.color, 0.35, 0.0, false);
                push(disc(0.0, 0.0, *r), z + 0.01, edge, 0.9, 1.8, false);
                for (x, y, size, alpha) in [(-0.35, -0.4, 0.26, 0.95), (0.4, 0.42, 0.12, 0.6)] {
                    let spot = disc(r * x, r * y, r * size);
                    push(spot, z + 0.02, Color32::WHITE, alpha, 0.0, false);
                }
            }
            // D'un trait posé sur une boule, on ne voit que ce qui est de ce côté.
            Shape::Line(width, center, line) => {
                let far = put(*center).1;
                let all: Vec<(Pos2, f32)> = line.iter().map(|p| put(*p)).collect();
                for run in all.split(|p| p.1 < far).filter(|run| run.len() > 1) {
                    let z = run.iter().map(|p| p.1).fold(f32::MIN, f32::max) + 6.0;
                    let points = run.iter().map(|p| p.0).collect();
                    push(points, z, part.color, 1.0, *width, false);
                }
            }
            Shape::Facets(faces) => {
                for (points, [u, y, w]) in faces {
                    let (x, z) = (u * cr + w * sr, w * cr - u * sr);
                    let n = spin([x * co - y * si, x * si + y * co, z]);
                    if n[2] - n[1] * dip <= 0.0 {
                        continue;
                    }
                    let all: Vec<(Pos2, f32)> = points.iter().map(|p| put(*p)).collect();
                    let z = all.iter().map(|p| p.1).sum::<f32>() / all.len() as f32;
                    let mut ink = part.color;
                    if !has('l') {
                        let lit = 0.56 + 0.56 * dot(n, shine).max(0.0) + 0.1 * (1.0 - n[2]);
                        ink = if lit < 1.0 {
                            mix(Color32::BLACK, ink, lit)
                        } else {
                            mix(ink, Color32::WHITE, (lit - 1.0) * 1.2)
                        };
                        let shiny = dot(n, glint).max(0.0).powi(26) * part.gloss;
                        ink = mix(ink, Color32::WHITE, shiny);
                    }
                    let points = all.into_iter().map(|p| p.0).collect();
                    push(points, z, ink, 1.0, 0.0, true);
                }
            }
        }
    }
}

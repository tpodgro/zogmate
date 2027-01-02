//! La bulle de chewing-gum : elle éclate dès qu'on parle, puis se regonfle une fois le
//! silence revenu. Mêmes règles que `gumShapes` dans `skin.js` du client web.

use super::flame::Mood;
use super::motion;
use super::theme::mix;
use eframe::egui::{self, Color32, Pos2, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// Le temps d'éclater, de se taire avant d'en refaire une, et de la gonfler.
const POP: f32 = 0.75;
const REST: f32 = 0.9;
const BLOW: f32 = 2.4;
/// Juste avant d'éclater, elle enfle.
const SWELL: f32 = 0.05;

const DEEP: Color32 = Color32::from_rgb(0xd9, 0x48, 0x7f);
const PINK: Color32 = Color32::from_rgb(0xff, 0x8f, 0xbb);
const PALE: Color32 = Color32::from_rgb(0xff, 0xb3, 0xd1);

/// Où en est celle de quelqu'un. Sans suivi, elle est entière, et absente d'une bouche
/// qui parle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gum {
    size: f32,
    /// Depuis quand elle éclate. Rien : elle tient.
    burst: Option<f32>,
    /// Depuis quand il se tait.
    quiet: f32,
}

impl Default for Gum {
    fn default() -> Self {
        Self {
            size: 1.0,
            burst: None,
            quiet: 0.0,
        }
    }
}

impl Gum {
    pub fn chew(&mut self, talking: bool, dt: f32) {
        self.quiet = if talking { 0.0 } else { self.quiet + dt };
        if let Some(since) = self.burst {
            self.burst = Some(since + dt).filter(|s| *s < POP);
            if self.burst.is_none() {
                self.size = 0.0;
            }
        } else if talking {
            if self.size > 0.25 {
                self.burst = Some(0.0);
            } else {
                self.size = 0.0;
            }
        } else if self.size < 1.0 && self.quiet > REST {
            self.size = (self.size + dt / BLOW).min(1.0);
        }
    }

    /// Celle d'une flamme que rien d'autre ne suit d'une image à l'autre.
    pub fn follow(ctx: &egui::Context, id: egui::Id, mood: Mood) -> Self {
        if motion::calm() {
            return Self::default();
        }
        let (id, now) = (id.with("chewing-gum"), ctx.input(|i| i.time));
        let kept: Option<(Self, f64)> = ctx.data(|d| d.get_temp(id));
        let (mut gum, seen) = (kept.filter(|k| now - k.1 < 1.0)).unwrap_or((Self::default(), now));
        gum.chew(mood == Mood::Talking, (now - seen) as f32);
        ctx.data_mut(|d| d.insert_temp(id, (gum, now)));
        gum
    }
}

/// Un aplat, ou un trait si `width` compte.
pub struct Dab {
    pub points: Vec<Pos2>,
    pub color: Color32,
    pub alpha: f32,
    pub width: f32,
}

fn round(n: usize, c: Pos2, far: impl Fn(f32) -> Vec2) -> Vec<Pos2> {
    let at = |i: usize| {
        let a = i as f32 / n as f32 * TAU;
        c + Vec2::angled(a) * far(a)
    };
    (0..n).map(at).collect()
}

/// Ses formes, du fond vers l'avant. `lip` : où elle tient aux lèvres ; `middle` et `full` :
/// son milieu et son rayon, bien gonflée.
pub fn shapes(lip: Pos2, middle: Pos2, full: f32, gum: Gum, talking: bool, t: f32) -> Vec<Dab> {
    let mut out = Vec::new();
    if gum.burst.is_none() && (talking || gum.size < 0.02) {
        return out;
    }
    // Elle grossit par bouffées.
    let puff = if gum.size >= 1.0 {
        1.0
    } else {
        (gum.size + 0.035 * (gum.size * 5.0 * TAU).sin()).clamp(0.0, 1.0)
    };
    let grown = puff.sqrt();
    let swell = 1.0 + 2.4 * gum.burst.unwrap_or(0.0).min(SWELL);
    let r = full * (0.16 + 0.84 * grown) * swell;
    let c = lip.lerp(middle, grown);
    match gum.burst {
        Some(since) if since >= SWELL => torn(lip, c, r, since - SWELL, &mut out),
        _ => blown(lip, c, r, t, &mut out),
    }
    out
}

/// La bulle entière, au bout de la gomme plissée qui la tient.
fn blown(lip: Pos2, c: Pos2, r: f32, t: f32, out: &mut Vec<Dab>) {
    let mut add = |points, color, alpha, width| {
        out.push(Dab {
            points,
            color,
            alpha,
            width,
        });
    };
    let way = (c - lip) / (c - lip).length().max(1e-3);
    let side = vec2(-way.y, way.x);
    let (neck, wide) = ((r * 0.55).min(10.0), r * 0.72);
    let sleeve = vec![
        lip + side * neck,
        c + side * wide,
        c - side * wide,
        lip - side * neck,
    ];
    add(sleeve, DEEP, 1.0, 0.0);
    let knot = round(16, lip, |_| vec2(neck * 1.25, neck * 0.72));
    add(knot, DEEP, 1.0, 0.0);
    for k in [-0.5, 0.0, 0.5] {
        let fold = vec![lip + side * neck * k, c + side * wide * k];
        add(fold, Color32::from_rgb(0xff, 0xa3, 0xc8), 0.8, 1.6);
    }
    // Une membrane molle : son bord est épais et foncé, son milieu, fin, laisse passer le
    // jour.
    let soft = t.clamp(0.0, 1.0) * 0.022;
    let bend = vec2(
        1.0 + soft * (t * 2.3).sin(),
        1.0 - soft * (t * 2.3 + 0.5).sin(),
    );
    let disc = |k: f32, by: Vec2| round(36, c + by * r, |_| bend * r * k);
    let edge = Color32::from_rgb(0xe0, 0x55, 0x8f);
    add(disc(1.0, Vec2::ZERO), edge, 1.0, 0.0);
    let (from, to) = (
        Color32::from_rgb(0xf2, 0x77, 0xa8),
        Color32::from_rgb(0xff, 0xb9, 0xd5),
    );
    for i in 0..9 {
        let k = i as f32 / 8.0;
        let inner = disc(0.955 - 0.6 * k, vec2(-0.17, -0.19) * k);
        add(inner, mix(from, to, k), 1.0, 0.0);
    }
    // Le jour qui la traverse, en bas ; puis ses reflets, doux comme sur de la gomme.
    let band = |from: f32, to: f32, far: f32, thick: f32| -> Vec<Pos2> {
        let at = |i: usize, q: f32| {
            let k = i as f32 / 10.0;
            let a = (from + (to - from) * k).to_radians();
            c + Vec2::angled(a) * bend * r * (far + q * thick * (k * PI).sin())
        };
        let (upper, lower) = (
            (0..=10).map(|i| at(i, 1.0)),
            (0..=10).rev().map(|i| at(i, -1.0)),
        );
        upper.chain(lower).collect()
    };
    let (glow, soft_light) = (
        Color32::from_rgb(0xff, 0xd0, 0xe2),
        Color32::from_rgb(0xff, 0xe3, 0xee),
    );
    add(band(8.0, 92.0, 0.79, 0.09), glow, 0.45, 0.0);
    add(band(182.0, 286.0, 0.6, 0.2), soft_light, 0.45, 0.0);
    add(band(204.0, 256.0, 0.64, 0.08), Color32::WHITE, 0.85, 0.0);
    // Les plis de la gomme étirée, du côté des lèvres.
    let to = (-way).angle();
    for (turn, deep) in [
        (-0.62, 0.84),
        (-0.3, 0.76),
        (0.02, 0.8),
        (0.34, 0.74),
        (0.66, 0.85),
    ] {
        let fold = [(0.97, 1.0), ((0.97 + deep) / 2.0, 0.92), (deep, 0.84)];
        let fold = fold.map(|(q, lean)| c + Vec2::angled(to + turn * lean) * r * q);
        add(fold.to_vec(), DEEP, 0.55, 1.8);
    }
}

/// Un hasard toujours le même.
fn chance(i: usize, n: usize) -> f32 {
    let v = (i as f32 * 12.9898 + n as f32 * 78.233).sin() * 43_758.547;
    v - v.floor()
}

/// La bulle qui vient d'éclater, `time` secondes après.
fn torn(lip: Pos2, c: Pos2, r: f32, time: f32, out: &mut Vec<Dab>) {
    let mut add = |points, color, alpha, width| {
        out.push(Dab {
            points,
            color,
            alpha,
            width,
        });
    };
    let k = (time / (POP - SWELL)).clamp(0.0, 1.0);
    // La peau déchirée : elle claque autour de la bouche, pend, puis rentre entre les lèvres.
    let back = ((k - 0.28) / 0.72).clamp(0.0, 1.0);
    let hung = (1.0 - back).powf(1.5);
    let heart = lip.lerp(c, hung);
    let skin = |q: f32| {
        round(56, heart, |a| {
            let lobes = 0.2 * (a * 7.0 + 0.9 * (a * 2.0).sin()).cos()
                + 0.13 * (a * 4.0 + 1.0).sin()
                + 0.07 * (a * 3.0).sin();
            let z = r * q * (0.05 + 0.95 * hung) * (1.0 + lobes);
            let fall = if a.sin() > 0.0 { 1.0 + 0.3 * k } else { 0.85 };
            vec2(z * 1.08, z * fall)
        })
    };
    add(skin(1.0), DEEP, 1.0, 0.0);
    add(skin(0.91), PINK, 1.0, 0.0);
    add(skin(0.55), PALE, 0.7, 0.0);
    // Ses lambeaux volent et retombent ; un éclat s'ouvre autour.
    for i in 0..12 {
        let out = Vec2::angled((i as f32 + 0.7 * chance(i, 1)) / 12.0 * TAU);
        let big = r * (0.09 + 0.1 * chance(i, 4)) * (1.0 - k * k);
        if big <= 0.3 {
            continue;
        }
        let speed = out * r * (2.9 + 2.4 * chance(i, 2)) - vec2(0.0, r);
        let at = c + out * r * 0.8 + speed * time * (1.0 - 0.35 * k);
        let at = at + vec2(0.0, r * 5.0 * time * time);
        let (s, co) = (speed + vec2(0.0, r * 10.0 * time)).angle().sin_cos();
        let drop = |q: f32| -> Vec<Pos2> {
            let flat = round(12, pos2(0.0, 0.0), |_| {
                vec2(big * q * (1.7 - 0.7 * k), big * q)
            });
            let turned = |p: Pos2| at + vec2(p.x * co - p.y * s, p.x * s + p.y * co);
            flat.into_iter().map(turned).collect()
        };
        add(drop(1.0), DEEP, 1.0, 0.0);
        let inner = if i % 3 == 0 {
            Color32::from_rgb(0xff, 0xc4, 0xdc)
        } else {
            PINK
        };
        add(drop(0.72), inner, 1.0, 0.0);
    }
    let snap = time / 0.24;
    if snap < 1.0 {
        for i in 0..10 {
            let out = Vec2::angled((i as f32 + 0.5) / 10.0 * TAU) * r;
            let ray = vec![
                c + out * (1.2 + 0.75 * snap),
                c + out * (1.42 + 0.95 * snap.powf(0.6)),
            ];
            let light = Color32::from_rgb(0xff, 0xf0, 0xf7);
            add(ray, light, 1.0 - snap, 3.2 * (1.0 - 0.6 * snap));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(gum: Gum, talking: bool) -> usize {
        let (lip, middle) = (pos2(200.0, 313.0), pos2(208.0, 332.0));
        let all = shapes(lip, middle, 34.0, gum, talking, 2.0);
        for p in all.iter().flat_map(|d| &d.points) {
            assert!((p.x - 200.0).abs() < 200.0 && (150.0..520.0).contains(&p.y));
        }
        all.len()
    }

    /// Elle éclate au premier mot, ne revient pas tant qu'on parle, puis se regonfle.
    #[test]
    fn a_bubble_pops_on_the_first_word_and_comes_back() {
        let mut gum = Gum::default();
        assert!(drawn(gum, false) > 0);
        gum.chew(true, 0.02);
        assert_eq!(gum.burst, Some(0.0));
        let mut steps = 0;
        while gum.burst.is_some() {
            assert!(drawn(gum, true) > 0);
            gum.chew(true, 0.02);
            steps += 1;
            assert!(steps < 60);
        }
        for _ in 0..100 {
            gum.chew(true, 0.02);
            assert_eq!(drawn(gum, true), 0);
        }
        // Une courte pause entre deux phrases n'en refait pas une.
        for _ in 0..20 {
            gum.chew(false, 0.02);
        }
        assert_eq!(drawn(gum, false), 0);
        for _ in 0..200 {
            gum.chew(false, 0.02);
            drawn(gum, false);
        }
        assert_eq!(gum.size, 1.0);
    }

    /// Un seul mot suffit : elle finit d'éclater même si l'on se tait aussitôt.
    #[test]
    fn a_pop_goes_to_its_end() {
        let mut gum = Gum::default();
        gum.chew(true, 0.02);
        for _ in 0..10 {
            gum.chew(false, 0.02);
        }
        assert!(gum.burst.is_some() && drawn(gum, false) > 0);
    }

    /// Une pastille immobile la montre entière ; celle de quelqu'un qui parle, pas du tout.
    #[test]
    fn a_still_flame_shows_it_whole_or_not_at_all() {
        assert!(drawn(Gum::default(), false) > 0);
        assert_eq!(drawn(Gum::default(), true), 0);
    }
}

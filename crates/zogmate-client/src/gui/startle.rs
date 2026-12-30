//! Les animations d'un poke : ce que fait la flamme de qui le reçoit. Mêmes
//! mouvements que `startle` et `startleDots` dans `lobby.js`.

use super::flame::{Flame, Volume};
use super::motion;
use super::tools::Art;
use eframe::egui::{Color32, Painter, Pos2, Stroke, Vec2, epaint::PathShape, pos2, vec2};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};
use zogmate_proto::pokes;

/// Un bond, en part de la taille de la flamme.
const HOP: f32 = 0.3;
/// Hauteur de la fusée, en bonds.
const HIGH: f32 = 6.5;
/// Le bond le plus haut dans une liste, où la place manque.
const LOW: f32 = 1.3;
/// Quand la foudre tombe.
const STRUCK: f32 = 0.12;
/// Du pied au milieu du corps, autour duquel la flamme bascule.
const MIDDLE: f32 = 0.42;

/// Où en est une flamme pokée.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Startle {
    style: u8,
    /// L'avancée de l'animation, de 0 à 1.
    a: f32,
    /// Mèches hérissées, de 0 à 1.
    pub shock: f32,
    pub lean: f32,
    /// Hauteur, en bonds, et la plus grande permise.
    pub hop: f32,
    top: f32,
    /// Écart de côté, en part de la taille.
    shift: f32,
    wide: f32,
    tall: f32,
    /// Bascule autour du corps, et tour sur elle-même, en radians.
    roll: f32,
    pub spin: f32,
}

impl Default for Startle {
    fn default() -> Self {
        Self {
            style: 0,
            a: 0.0,
            shock: 0.0,
            lean: 0.0,
            hop: 0.0,
            top: HIGH,
            shift: 0.0,
            wide: 1.0,
            tall: 1.0,
            roll: 0.0,
            spin: 0.0,
        }
    }
}

/// L'avancée entre deux instants, de 0 à 1.
fn part(a: f32, from: f32, to: f32) -> f32 {
    ((a - from) / (to - from)).clamp(0.0, 1.0)
}

fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

fn arc(k: f32) -> f32 {
    4.0 * k * (1.0 - k)
}

/// Hauteur de la fusée : elle part, plane, puis retombe.
fn rocket(a: f32) -> f32 {
    HIGH * (part(a, 0.15, 0.45).powi(2) - part(a, 0.6, 0.88).powi(2))
}

impl Startle {
    pub fn at(style: u8, a: f32) -> Self {
        let left = 1.0 - a;
        let mut s = Self {
            style,
            a,
            ..Default::default()
        };
        match style {
            // Tremblote.
            1 => {
                let force = (a * 8.0).min(1.0) * left;
                s.shift = (a * 62.0).sin() * 0.045 * force;
                s.roll = (a * 62.0 + 1.0).sin() * 0.09 * force;
                s.shock = 0.6 * force;
            }
            // Pirouette.
            2 => {
                s.spin = 2.0 * TAU * smooth(a);
                s.hop = 0.7 * arc(a);
            }
            // Salto.
            3 => {
                s.hop = 1.7 * arc(part(a, 0.0, 0.82));
                s.roll = TAU * smooth(part(a, 0.08, 0.76));
                s.tall = 1.0 - 0.22 * (part(a, 0.82, 1.0) * PI).sin();
                s.wide = 2.0 - s.tall;
            }
            // Crêpe : aplatie d'un coup, puis elle se déplie en rebondissant.
            4 => {
                let k = part(a, 0.42, 1.0);
                let flat = part(a, 0.0, 0.1).powi(2) * (k * 5.0 * PI).cos() * (1.0 - k).powi(4);
                s.tall = 1.0 - 0.68 * flat;
                s.wide = 1.0 + 0.62 * flat;
                s.shock = 0.7 * arc(k) * (1.0 - k);
            }
            // Ballon : trois souffles, puis il se dégonfle en zigzag.
            5 => {
                let puffs = (0..3).map(|i| 0.16 * i as f32);
                let air = puffs.map(|t| smooth(part(a, t, t + 0.12))).sum::<f32>() / 3.0;
                let k = part(a, 0.62, 1.0);
                let sway = (k * 6.0).min(1.0) * (1.0 - k);
                s.wide = 1.0 + 0.55 * air * (1.0 - k).powi(2);
                s.tall = 1.0 + 0.4 * air * (1.0 - k).powi(2);
                s.hop = 0.6 * smooth(part(a, 0.3, 0.6)) * (1.0 - k) + 1.2 * arc(k) * (1.0 - k);
                s.shift = (k * 22.0).sin() * 0.16 * sway;
                s.roll = (k * 22.0 + 1.0).sin() * 0.4 * sway;
            }
            // Fusée.
            6 => {
                s.hop = rocket(a);
                let flight = part(a, 0.15, 0.2) * (1.0 - part(a, 0.45, 0.6));
                s.tall = 1.0 - 0.25 * part(a, 0.0, 0.15) * (1.0 - part(a, 0.15, 0.2))
                    + 0.14 * flight
                    - 0.3 * (part(a, 0.88, 1.0) * PI).sin();
                s.wide = 2.0 - s.tall;
                s.shift = (a * 95.0).sin() * 0.02 * flight;
                s.shock = 0.8 * flight;
            }
            // Coup de foudre.
            7 => {
                if a >= STRUCK {
                    let force = (1.0 - (a - STRUCK) / (1.0 - STRUCK)).powi(2);
                    s.shock = force.sqrt();
                    s.shift = (a * 90.0).sin() * 0.06 * force;
                    s.tall = 1.0 - 0.32 * force.powi(3);
                    s.wide = 1.0 + 0.22 * force.powi(3);
                }
            }
            // Feu d'artifice : elle saute de joie dessous.
            8 => {
                s.hop = 0.6 * arc((part(a, 0.0, 0.8) * 4.0).fract());
                s.shock = 0.5 * arc(a);
            }
            // Sursaut : un bond, un petit rebond.
            _ => {
                s.shock = ((a * 3.4).min(1.0) * PI / 2.0).sin() * left.powf(1.6);
                s.lean = (a * 30.0).sin() * 0.7 * left.powi(2);
                s.hop = if a < 0.6 {
                    arc(a / 0.6)
                } else {
                    0.2 * arc((a - 0.6) / 0.4)
                };
            }
        }
        s
    }

    /// Où en est l'animation commencée à cet instant. Rien si elle est finie, ou
    /// avec « Réduire les animations ».
    pub fn since(style: u8, start: Instant) -> Option<Self> {
        let past = start.elapsed();
        let playing = past < length(style) && !motion::calm();
        playing.then(|| Self::at(style, past.as_secs_f32() / length(style).as_secs_f32()))
    }

    /// Pour une liste : elle monte moins haut.
    pub fn small(mut self) -> Self {
        self.top = LOW;
        self.hop = self.hop.min(LOW);
        self
    }

    /// Un vecteur de la flamme, étiré puis basculé.
    fn bent(&self, v: Vec2) -> Vec2 {
        let (sin, cos) = self.roll.sin_cos();
        let v = v * vec2(self.wide, self.tall);
        vec2(v.x * cos - v.y * sin, v.x * sin + v.y * cos)
    }

    /// Où passe un point d'une flamme de cette taille, posée sur `foot`.
    fn moved(&self, p: Pos2, foot: Pos2, size: f32) -> Pos2 {
        let middle = vec2(0.0, -MIDDLE * size);
        let by = vec2(self.shift, MIDDLE * (1.0 - self.tall) - self.hop * HOP) * size;
        foot + middle + by + self.bent(p - foot - middle)
    }

    /// Déplace ce qui est déjà dessiné.
    pub fn bend(&self, art: &mut Art, foot: Pos2, size: f32) {
        art.map(|p| self.moved(p, foot, size));
    }

    /// Déplace une flamme en volume.
    pub fn bend_volume(&self, v: &mut Volume, foot: Pos2, size: f32) {
        v.center = self.moved(v.center, foot, size);
        v.axes = v.axes.map(|axis| self.bent(axis));
    }

    /// Rien d'autre qu'un tour sur elle-même, en radians.
    pub fn turned(spin: f32) -> Self {
        Self {
            spin,
            ..Default::default()
        }
    }

    /// Ajoute son tour à celui de la flamme : de dos la moitié du temps.
    pub fn turn(&self, flame: &mut Flame) {
        if self.spin == 0.0 {
            return;
        }
        let own = flame.spin + if flame.back { PI } else { 0.0 };
        let angle = (own + self.spin + PI).rem_euclid(TAU) - PI;
        flame.back = angle.abs() > PI / 2.0;
        flame.spin = if flame.back {
            angle - PI * angle.signum()
        } else {
            angle
        };
    }

    /// Ce qui jaillit : place depuis le pied, rayon, couleur et force. En parts de
    /// la taille.
    fn dots(&self) -> Vec<(Vec2, f32, Color32, f32)> {
        let a = self.a;
        let gold = Color32::from_rgb(0xff, 0xd1, 0x66);
        let mut out = Vec::new();
        match self.style {
            // La traînée de la fusée.
            6 => {
                for i in 0..26u8 {
                    let i = f32::from(i);
                    let born = 0.15 + i * 0.012;
                    let k = (a - born) / 0.26;
                    if !(0.0..1.0).contains(&k) {
                        continue;
                    }
                    let at = vec2(
                        (i * 2.4).sin() * (0.05 + 0.16 * k),
                        0.02 + 0.22 * k - rocket(born).min(self.top) * HOP,
                    );
                    let smoke = Color32::from_rgb(0xb8, 0xb2, 0xac);
                    let color = if k < 0.35 { gold } else { smoke };
                    out.push((at, 0.045 + 0.05 * k, color, 0.85 * (1.0 - k)));
                }
            }
            // Les étincelles de l'impact.
            7 => {
                let k = (a - STRUCK) / 0.4;
                if (0.0..1.0).contains(&k) {
                    let far = 0.3 + 0.55 * (1.0 - (1.0 - k).powi(2));
                    for i in 0..10u8 {
                        let (sin, cos) = (f32::from(i) * TAU / 10.0 + 0.3).sin_cos();
                        let at = vec2(cos * far, sin * far * 0.8 - 0.5);
                        out.push((at, 0.036 * (1.0 - 0.5 * k), gold, 1.0 - k));
                    }
                }
            }
            // Trois gerbes.
            8 => {
                let pink = Color32::from_rgb(0xff, 0x6f, 0xa3);
                let blue = Color32::from_rgb(0x6f, 0xc3, 0xff);
                for (start, x, y, color) in [
                    (0.1, -0.5, -1.15, gold),
                    (0.28, 0.5, -1.25, pink),
                    (0.46, 0.0, -1.45, blue),
                ] {
                    let k = (a - start) / 0.5;
                    if !(0.0..1.0).contains(&k) {
                        continue;
                    }
                    let far = 0.46 * (1.0 - (1.0 - k).powi(3));
                    for i in 0..18u8 {
                        let (sin, cos) = (f32::from(i) * TAU / 9.0 + start * 9.0).sin_cos();
                        let far = if i < 9 { far } else { far * 0.55 };
                        let at = vec2(x + cos * far, y + sin * far + 0.22 * k * k);
                        out.push((at, 0.042 * (1.0 - 0.6 * k), color, 1.0 - k * k));
                    }
                }
            }
            _ => {}
        }
        out
    }

    /// L'éclair, de haut en bas, et sa force.
    fn bolt(&self) -> Option<([Vec2; 6], f32)> {
        let k = (self.a - 0.05) / 0.25;
        let shown = self.style == 7 && (0.0..1.0).contains(&k);
        let points = [
            vec2(0.22, -2.4),
            vec2(-0.06, -1.95),
            vec2(0.16, -1.85),
            vec2(-0.12, -1.4),
            vec2(0.1, -1.3),
            vec2(0.0, -0.82),
        ];
        // Il clignote.
        let force = (1.0 - k * k) * if (k * 5.0) as u8 == 1 { 0.3 } else { 1.0 };
        shown.then_some((points, force))
    }

    /// Dessine par-dessus la flamme ce qui jaillit d'elle.
    pub fn paint(&self, painter: &Painter, foot: Pos2, size: f32) {
        for (at, r, color, force) in self.dots() {
            painter.circle_filled(foot + at * size, r * size, color.gamma_multiply(force));
        }
        if let Some((points, force)) = self.bolt() {
            let points: Vec<Pos2> = points.iter().map(|p| foot + *p * size).collect();
            for (width, color) in [
                (0.13, Color32::from_rgba_unmultiplied(0xff, 0xd1, 0x66, 90)),
                (0.05, Color32::from_rgb(0xff, 0xf6, 0xd6)),
            ] {
                let stroke = Stroke::new(width * size, color.gamma_multiply(force));
                painter.add(PathShape::line(points.clone(), stroke));
            }
        }
    }
}

pub fn length(style: u8) -> Duration {
    Duration::from_millis(pokes::style(style).2.into())
}

/// Le pied d'une flamme dans une pastille, et la taille de son cadre.
pub fn standing(center: Pos2, radius: f32) -> (Pos2, f32) {
    (
        pos2(center.x, center.y + radius * 184.0 / 180.0),
        radius * 400.0 / 180.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque animation part du repos et y revient, sans à-coup à la fin.
    #[test]
    fn every_poke_lands_where_it_began() {
        for style in 0..pokes::STYLES.len() as u8 {
            for a in [0.0, 1.0] {
                let s = Startle::at(style, a);
                let turned = [s.roll, s.spin].map(|r| (r + PI).rem_euclid(TAU) - PI);
                let rest = [s.shock, s.lean, s.hop, s.shift, s.wide - 1.0, s.tall - 1.0];
                for v in rest.into_iter().chain(turned) {
                    assert!(v.abs() < 2e-3, "{style} à {a} : {s:?}");
                }
                assert!(s.dots().is_empty() && s.bolt().is_none(), "{style} à {a}");
            }
            let middle = Startle::at(style, 0.3);
            assert!(
                middle
                    != Startle {
                        style,
                        a: 0.3,
                        ..Default::default()
                    }
            );
            // Son pied reste au sol quand elle s'écrase.
            let foot = pos2(50.0, 80.0);
            let flat = Startle {
                hop: 0.0,
                shift: 0.0,
                roll: 0.0,
                ..middle
            };
            assert!((flat.moved(foot, foot, 100.0) - foot).length() < 1e-3);
        }
        assert!(Startle::at(0, 0.3).hop > 0.99);
        assert!(Startle::at(6, 0.5).small().hop <= LOW);
    }

    /// Une animation inconnue, d'une version plus récente, est un sursaut.
    #[test]
    fn an_unknown_poke_still_startles() {
        assert_eq!(length(200), length(0));
        assert_eq!(Startle::at(200, 0.3).hop, Startle::at(0, 0.3).hop);
    }
}

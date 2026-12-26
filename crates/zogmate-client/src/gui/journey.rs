//! Le passage d'un lieu à l'autre : le nouveau s'ouvre depuis le feu de camp, et
//! ce qui restait de l'ancien brûle par les bords.

use std::f32::consts::PI;

use eframe::egui::{Color32, Mesh, Pos2, Rect, vec2};

/// Durée du passage, en secondes.
pub(super) const LASTS: f32 = 1.15;
/// Largeur du bord, en part de la vue.
const SOFT: f32 = 0.022;

/// Un passage en cours, à cet instant.
#[derive(Clone, Copy)]
pub(super) struct Journey {
    /// D'où il part, et la largeur de la vue.
    hearth: Pos2,
    width: f32,
    reach: f32,
    /// Avancement, de 0 à 1.
    part: f32,
    time: f32,
}

impl Journey {
    /// `since` : secondes écoulées. Il s'achève quand il couvre `area`.
    pub(super) fn new(hearth: Pos2, area: Rect, width: f32, since: f32) -> Self {
        let part = (since / LASTS).clamp(0.0, 1.0);
        let corners = [
            area.left_top(),
            area.right_top(),
            area.left_bottom(),
            area.right_bottom(),
        ];
        let mut one = Self {
            hearth,
            width,
            reach: 0.0,
            part,
            time: since,
        };
        let most = corners.map(|c| one.far(c)).into_iter().fold(0.0, f32::max);
        // Le feu couve, puis gagne de vitesse.
        let gone = part * part * (1.6 - 0.6 * part);
        one.reach = gone * (most + 0.12);
        one
    }

    pub(super) fn done(&self) -> bool {
        self.part >= 1.0
    }

    /// Distance au foyer : le feu monte plus vite qu'il ne s'étale.
    fn far(&self, at: Pos2) -> f32 {
        let d = (at - self.hearth) / self.width;
        vec2(d.x, d.y * if d.y < 0.0 { 0.8 } else { 1.15 }).length()
    }

    /// Position par rapport au bord : 0 sur le bord, positif dans le nouveau lieu.
    fn edge(&self, at: Pos2) -> f32 {
        let d = (at - self.hearth) / self.width;
        let t = self.time;
        let tongues = 0.040 * (d.x * 21.0 + d.y * 9.0 + t * 3.0).sin()
            + 0.026 * (d.y * 19.0 - d.x * 37.0 - t * 5.0).sin()
            + 0.013 * (d.y * 71.0 + d.x * 29.0 + t * 8.0).sin();
        let tongues = tongues * (self.reach * 4.0).min(1.0);
        (self.reach - self.far(at) + tongues) / SOFT
    }

    /// Ce qu'on voit du nouveau lieu en ce point, de 0 à 1.
    pub(super) fn shown(&self, at: Pos2) -> f32 {
        let k = (self.edge(at) * 0.5 + 0.5).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    }

    /// Ne garde d'une image que sa part déjà ouverte.
    pub(super) fn reveal(&self, mesh: &mut Mesh) {
        for v in &mut mesh.vertices {
            v.color = v.color.gamma_multiply(self.shown(v.pos));
        }
    }

    /// Le bord : roussi devant, puis la braise et la flamme.
    pub(super) fn burn(&self, area: Rect) -> Mesh {
        const N: (u32, u32) = (150, 90);
        let mut mesh = Mesh::default();
        for j in 0..=N.1 {
            for i in 0..=N.0 {
                let k = vec2(i as f32 / N.0 as f32, j as f32 / N.1 as f32);
                let at = area.min + k * area.size();
                mesh.colored_vertex(at, heat(self.edge(at)));
            }
        }
        for j in 0..N.1 {
            for i in 0..N.0 {
                let a = j * (N.0 + 1) + i;
                let b = a + N.0 + 1;
                mesh.add_triangle(a, a + 1, b);
                mesh.add_triangle(b, a + 1, b + 1);
            }
        }
        mesh
    }

    /// Les étincelles que le bord soulève : où, taille et force.
    pub(super) fn sparks(&self) -> impl Iterator<Item = (Pos2, f32, f32)> + '_ {
        (0..44).map(|i| {
            let n = i as f32;
            let (sin, cos) = (n * 2.399 + 0.6 * (self.time * 2.0 + n).sin()).sin_cos();
            let life = (self.time * (1.1 + 0.13 * (i % 5) as f32) + n * 0.377).fract();
            let out = self.reach * (0.9 + 0.2 * (n * 0.618).fract());
            let at = vec2(cos * out, sin * out * 0.95 - life * 0.07) * self.width;
            let strength = (life * PI).sin() * (self.part * PI).sin();
            let size = self.width * (0.0022 + 0.0022 * (n * 0.271).fract());
            (self.hearth + at, size, strength)
        })
    }
}

/// La couleur à cette distance du bord.
fn heat(edge: f32) -> Color32 {
    let bump = |at: f32, wide: f32| (-((edge - at) / wide).powi(2)).exp();
    // Une lueur large, la flamme, puis son cœur presque blanc.
    let (glow, flame, core) = (bump(-0.4, 4.5) * 0.30, bump(0.0, 1.3), bump(0.25, 0.5));
    let burnt = (bump(-2.6, 2.6) * 0.62 * (1.0 - flame)).clamp(0.0, 1.0);
    let mix = |g: f32, f: f32, c: f32| ((g * glow + f * flame + c * core).min(1.0) * 255.0) as u8;
    let add = [
        mix(1.0, 0.95, 0.4),
        mix(0.34, 0.36, 0.55),
        mix(0.10, 0.06, 0.40),
    ];
    Color32::from_rgba_premultiplied(add[0], add[1], add[2], (burnt * 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn the_new_place_spreads_from_the_fire_to_every_corner() {
        let area = Rect::from_min_size(pos2(300.0, 60.0), vec2(1200.0, 900.0));
        let hearth = pos2(900.0, 640.0);
        let at = |since: f32| Journey::new(hearth, area, 1600.0, since);
        assert!(at(0.0).shown(area.left_top()) == 0.0);
        let half = at(LASTS * 0.6);
        assert!(half.shown(hearth) == 1.0 && half.shown(area.left_top()) == 0.0);
        let mut before = 0.0;
        for i in 0..=20 {
            let now = at(LASTS * i as f32 / 20.0).reach;
            assert!(now >= before);
            before = now;
        }
        // À la fin, rien ne reste de l'ancien : pas de saut.
        let end = at(LASTS);
        assert!(end.done());
        for i in 0..100 {
            let k = vec2((i % 10) as f32 / 9.0, (i / 10) as f32 / 9.0);
            assert_eq!(end.shown(area.min + k * area.size()), 1.0);
        }
        assert_eq!(heat(500.0), Color32::TRANSPARENT);
    }
}

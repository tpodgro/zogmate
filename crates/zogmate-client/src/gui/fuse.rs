//! La mèche du poker : une flamme court sur le bord de la table et arrive devant
//! moi quand mon temps est fini. Même dessin que `paintFuse` dans `poker.js`.

use super::parlor::{FELT, View};
use super::{blazing, lobby, theme};
use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2, pos2, vec2};

/// Où la mèche s'arrête de chaque côté de mes cartes, et où brûlent les secondes, en
/// part du tour de la table : entre le bout de la mèche et mes cartes.
const WIDE: (f32, f32) = (0.14, 0.105);
/// Dans la salle en hauteur, le bord tourne trop vite pour que les secondes le suivent :
/// elles restent droites.
const TALL: (f32, f32) = (0.13, 0.088);
/// Les dernières millisecondes, où tout rougeoie.
const HOT: u32 = 3000;

const RED: Color32 = Color32::from_rgb(0xff, 0x50, 0x2b);
const AMBER: Color32 = Color32::from_rgb(0xff, 0x8f, 0x3f);
const PALE: Color32 = Color32::from_rgb(0xff, 0xe0, 0x9a);
const WHITE_HOT: Color32 = Color32::from_rgb(0xff, 0xf0, 0xd0);
const ASH: Color32 = Color32::from_rgb(0x17, 0x0c, 0x0c);

/// Une langue de feu : elle suit une colonne qui penche et ondule, la pointe en
/// retard sur le pied. `size` donne sa demi-largeur et sa hauteur.
fn tongue(p: &egui::Painter, foot: Pos2, size: Vec2, lean: f32, t: f32, color: Color32) {
    const STEPS: u32 = 16;
    let soft = 1.0 / p.pixels_per_point();
    let mut mesh = Mesh::default();
    for n in 0..=STEPS {
        let s = n as f32 / STEPS as f32;
        let sway =
            ((t * 10.0 - s * 5.0).sin() * 0.15 + (t * 16.7 - s * 8.0 + 1.0).sin() * 0.07) * s;
        let x = foot.x + size.y * (lean * s.powf(1.5) + sway);
        let y = foot.y - size.y * s * (1.0 - 0.22 * lean.abs() * s);
        let w = size.x
            * (s / 0.2 + 0.03).min(1.0).sqrt()
            * (1.0 - s).powf(0.8)
            * (1.0 + 0.12 * (t * 13.0 - s * 9.0).sin());
        let edges = [(-w - soft, false), (-w, true), (w, true), (w + soft, false)];
        for (dx, solid) in edges {
            let down = if dx > 0.0 { w * lean * 0.5 } else { 0.0 };
            mesh.vertices.push(Vertex {
                pos: pos2(x + dx, y + down),
                uv: WHITE_UV,
                color: if solid { color } else { Color32::TRANSPARENT },
            });
        }
        if n > 0 {
            for k in 0..3 {
                let a = (n - 1) * 4 + k;
                mesh.add_triangle(a, a + 1, a + 4);
                mesh.add_triangle(a + 1, a + 4, a + 5);
            }
        }
    }
    p.add(mesh);
}

/// La mèche et les secondes, quand il reste `left` millisecondes sur `from`. Sans temps,
/// le décor est calme : la mèche raccourcit, la flamme ne bouge pas.
pub fn paint(p: &egui::Painter, view: &View, (left, from): (u32, u32), time: Option<f32>) {
    let rail = view.rail();
    let wide = view.room.is_wide();
    let (gap, count) = if wide { WIDE } else { TALL };
    let t = time.unwrap_or(0.6);
    let unit = view.unit([0.0, -3.0, FELT]);
    let hot = left <= HOT;
    let ink = if hot { theme::ORANGE } else { theme::HEART };
    let end = 1.0 - gap;
    let tip = gap + (end - gap) * (left as f32 / from as f32).min(1.0);
    let at = rail.at(tip);

    let line = |from: f32, to: f32, wide: f32, color: Color32| {
        if to - from < 0.001 {
            return;
        }
        let steps = ((to - from) * 160.0).ceil().max(2.0) as usize;
        let point = |n: usize| rail.at(from + (to - from) * n as f32 / steps as f32);
        let stroke = Stroke::new(wide * unit, color);
        p.add(egui::Shape::line((0..=steps).map(point).collect(), stroke));
    };
    // Un mince cordon doré, et sa cendre derrière.
    line(tip, end, 0.05, ASH.gamma_multiply(0.45));
    line(gap, tip, 0.05, ink);
    p.circle_filled(rail.at(gap), 0.025 * unit, ink);
    line(gap, tip, 0.016, WHITE_HOT.gamma_multiply(0.7));

    // Ce qui vient de brûler refroidit.
    for n in 0..9 {
        let k = n as f32;
        let spot = tip + (k + 0.5) * 0.003;
        if spot > end {
            break;
        }
        let heat = (1.0 - k / 9.0) * (0.6 + 0.3 * (t * 7.0 + k * 2.3).sin());
        lobby::halo(p, rail.at(spot), vec2(0.07, 0.05) * unit, RED, heat);
    }

    // Une flammèche, couchée à l'opposé de sa course.
    let back = rail.along(tip).x;
    let lean = back * 0.8 + 0.2 * (t * 3.1).sin();
    let breath = 1.0 + 0.16 * (t * 8.3).sin() + 0.1 * (t * 13.1).sin();
    let size = vec2(0.055, 0.27 * breath) * unit;
    lobby::halo(p, at, vec2(0.42, 0.32) * unit, AMBER, 0.34);
    let foot = at + vec2(0.0, 0.02) * unit;
    tongue(p, foot, size, lean, t, AMBER);
    tongue(p, foot, size * vec2(0.55, 0.6), lean, t, PALE);
    // Quelques étincelles giclent du point qui brûle.
    for n in 0..if time.is_some() { 7 } else { 0 } {
        let k = n as f32;
        let go = t * (1.3 + (n % 3) as f32 * 0.35) + k / 7.0;
        let life = go.fract();
        let odd = (go.floor() * 78.2 + k * 37.7).sin();
        let up = (go.floor() * 41.3 + k * 11.1).cos().abs();
        let away = vec2(
            life * (back * 0.35 + odd * 0.4),
            0.45 * life * life - (up * 0.55 + 0.15) * life,
        );
        let r = Vec2::splat(0.04 * (1.2 - life) * unit);
        lobby::halo(p, at + away * unit, r, PALE, 1.0 - life);
    }
    lobby::halo(p, at, vec2(0.11, 0.09) * unit, WHITE_HOT, 0.95);

    // Les secondes brûlent sur le rebord.
    let along = if wide {
        rail.along(count)
    } else {
        vec2(1.0, 0.0)
    };
    let high = (unit * 0.74).clamp(24.0, 72.0);
    blazing::paint(p, rail.at(count), along, high, (left, from), time);
}

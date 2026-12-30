//! La mèche du poker : une flamme court sur le bord de la table et arrive devant
//! moi quand mon temps est fini. Même dessin que `paintFuse` dans `poker.js`.

use super::parlor::{FELT, View};
use super::{lobby, theme};
use eframe::egui::epaint::{Mesh, Vertex, WHITE_UV};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2, pos2, vec2};

/// Où la mèche s'arrête, de chaque côté de mes cartes, en part du tour de la table.
const GAP: f32 = 0.14;
/// Où se pose le chiffre : entre le bout de la mèche et mes cartes.
const COUNT: f32 = 0.105;
/// Les dernières secondes, où tout rougeoie.
const HOT: u32 = 3;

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

/// La mèche dont il reste la part `left`, et les secondes en chiffre. Sans temps,
/// le décor est calme : la mèche raccourcit, la flamme ne bouge pas.
pub fn paint(p: &egui::Painter, view: &View, left: f32, secs: u32, time: Option<f32>) {
    let rail = view.rail();
    let t = time.unwrap_or(0.6);
    let unit = view.unit([0.0, -3.0, FELT]);
    let hot = secs <= HOT;
    let ink = if hot { theme::ORANGE } else { theme::HEART };
    let end = 1.0 - GAP;
    let tip = GAP + (end - GAP) * left.clamp(0.0, 1.0);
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
    line(GAP, tip, 0.05, ink);
    p.circle_filled(rail.at(GAP), 0.025 * unit, ink);
    line(GAP, tip, 0.016, WHITE_HOT.gamma_multiply(0.7));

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
    let back = (rail.at(tip + 0.012) - rail.at(tip - 0.012)).normalized().x;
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

    // Le chiffre suit le rebord, gravé dans le cuir : l'ombre en haut, le jour en bas.
    let size = (unit * 0.76).clamp(25.0, 72.0);
    let along = (rail.at(COUNT + 0.01) - rail.at(COUNT - 0.01)).normalized();
    // Dans la salle en hauteur, le bord tourne trop vite pour rester lisible.
    let along = vec2(along.x, along.y.clamp(-0.3, 0.3)).normalized();
    let deep = size * 0.045;
    let shade = Color32::from_black_alpha(200);
    let shine = Color32::from_rgba_unmultiplied(0xff, 0xd8, 0xa8, 60);
    let spot = rail.at(COUNT) - vec2(0.0, 0.03 * unit);
    // Il chauffe à mesure que la mèche brûle, puis il prend feu.
    let heat = ((0.85 - left) / 0.85).clamp(0.0, 1.0);
    let fire = heat * heat * (3.0 - 2.0 * heat);
    let glow = fire * (0.34 + 0.06 * (t * 9.0).sin());
    lobby::halo(p, spot, vec2(1.1, 0.9) * size, AMBER, glow);
    // Les langues sortent de derrière, chacune à son heure.
    let wide = size * if secs > 9 { 0.95 } else { 0.5 };
    for n in 0..7 {
        let k = n as f32;
        let lit = ((heat - 0.12 * (k * 3.0 % 7.0) / 1.6) / 0.35).clamp(0.0, 1.0);
        if lit <= 0.0 {
            continue;
        }
        let beat = 1.0 + 0.28 * (t * (6.0 + k * 0.7) + k * 2.1).sin();
        let foot = spot + along * (k / 6.0 - 0.5) * wide - vec2(0.0, size * 0.12);
        let tall = size * (0.24 + 0.26 * fire) * lit * beat;
        let shape = vec2(size * 0.085 * (0.5 + 0.5 * lit), tall);
        let sway = 0.18 * (t * 2.3 + k).sin();
        tongue(p, foot, shape, sway, t + k * 1.7, RED.gamma_multiply(0.9));
        tongue(p, foot, shape * vec2(0.6, 0.72), sway, t + k * 1.7, AMBER);
    }
    // Le fond du creux reste dans l'ombre du haut.
    let metal = [
        Color32::from_rgb(0xb8, 0x74, 0x2c)
            .lerp_to_gamma(Color32::from_rgb(0xd8, 0x34, 0x18), heat),
        Color32::from_rgb(0xff, 0xcf, 0x7c)
            .lerp_to_gamma(Color32::from_rgb(0xff, 0x9a, 0x48), heat),
    ];
    for (down, colors) in [(-deep, [shade; 2]), (deep * 0.8, [shine; 2]), (0.0, metal)] {
        engrave(p, spot + vec2(0.0, down), along, secs, size, colors);
    }
}

/// Un nombre centré ici, posé le long de `along`, un peu couché comme le bord.
/// `colors` va du haut vers le bas.
fn engrave(p: &egui::Painter, at: Pos2, along: Vec2, n: u32, size: f32, colors: [Color32; 2]) {
    let white = Color32::WHITE;
    let text = p.layout_no_wrap(n.to_string(), theme::bold_font(size), white);
    let shape = egui::Shape::galley(Pos2::ZERO, text, white);
    let clip_rect = egui::Rect::EVERYTHING;
    let shapes = vec![egui::epaint::ClippedShape { clip_rect, shape }];
    for part in p.ctx().tessellate(shapes, p.pixels_per_point()) {
        if let egui::epaint::Primitive::Mesh(mut mesh) = part.primitive {
            let bounds = mesh.calc_bounds();
            for v in &mut mesh.vertices {
                let d = v.pos - bounds.center();
                let low = (d.y / bounds.height() + 0.5).clamp(0.0, 1.0);
                v.color = colors[0].lerp_to_gamma(colors[1], low);
                v.pos = at + along * d.x + vec2(0.0, d.y * 0.88);
            }
            p.add(mesh);
        }
    }
}

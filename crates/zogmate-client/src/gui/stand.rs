//! L'écran du lobby est un meuble du lieu : un cadre de la matière de l'endroit,
//! deux pieds qui passent derrière le banc, et la lumière de l'image autour.

use eframe::egui::{self, Color32, Pos2, Rect, pos2, vec2};

/// Épaisseur du cadre autour de l'image.
pub(super) const FRAME: f32 = 8.0;
/// Arrondi de l'image. Le cadre et le bord noir tournent autour du même centre :
/// leur épaisseur reste la même dans les coins.
pub(super) const ROUND: f32 = 10.0;
/// Bord noir entre l'image et le cadre.
const EDGE: f32 = 2.0;
/// Taille de l'écran, en part de la plus grande qui tienne dans la scène.
pub(super) const SIZE: f32 = 0.7;
pub(super) const SMALLEST: f32 = 0.35;
/// En dessous de cette largeur, on ne voit plus rien.
const NARROWEST: f32 = 240.0;

/// La matière de l'écran dans chaque lieu, et son liseré s'il brille.
const LOOKS: [(u32, Option<u32>); zogmate_proto::PLACES as usize] = [
    (0x7a5238, None),
    (0x343842, None),
    (0xc99a5a, None),
    (0x91603a, None),
    (0x74502f, None),
    (0x241a3d, Some(0xff4fa3)),
    (0xb06a40, None),
    (0xb23a2c, None),
    (0x805c38, None),
    (0xcdd6e2, Some(0x6fe3ff)),
    (0xb98a44, Some(0x6fe8dc)),
];

fn color(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn lit(c: Color32, by: [f32; 3]) -> Color32 {
    let one = |v: u8, k: f32| (f32::from(v) * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(one(c.r(), by[0]), one(c.g(), by[1]), one(c.b(), by[2]))
}

/// Ce que la nuit laisse des couleurs, de 0 (plein jour) à 1.
fn ambient(night: f32, k: f32) -> [f32; 3] {
    [0.56, 0.56, 0.40].map(|loss| k * (1.0 - loss * night))
}

/// L'écran dans la scène. `full` est sa plus grande largeur, `size` ce qu'on en
/// garde ; `foot` est le milieu de son bord bas, et `area` la scène visible.
pub(super) fn place(area: Rect, foot: Pos2, full: f32, size: f32, ratio: f32) -> Rect {
    let width = (full * size).max(full.min(NARROWEST));
    let size = vec2(width, width / ratio);
    let side = |half: f32| {
        let least = area.left() + half + FRAME + 4.0;
        let most = (area.right() - half - FRAME - 4.0).max(least);
        foot.x.clamp(least, most)
    };
    let top = (foot.y - size.y).max(area.top() + FRAME + 4.0);
    Rect::from_min_size(pos2(side(width / 2.0) - width / 2.0, top), size)
}

/// La taille que demande un coin tiré jusqu'à `to` : l'écran reste centré.
pub(super) fn stretch(screen: Rect, to: Pos2, full: f32) -> f32 {
    let wide = (to.x - screen.center().x).abs() * 2.0;
    (wide / full.max(1.0)).clamp(SMALLEST, 1.0)
}

/// Un poteau rond, éclairé d'un côté.
fn post(painter: &egui::Painter, from: Pos2, to: Pos2, wide: f32, paint: Color32) {
    let mut mesh = egui::Mesh::default();
    for (i, (x, k)) in [(-0.5, 0.45), (-0.18, 1.12), (0.12, 0.92), (0.5, 0.38)]
        .into_iter()
        .enumerate()
    {
        let ink = lit(paint, [k; 3]);
        mesh.colored_vertex(from + vec2(x * wide, 0.0), ink);
        mesh.colored_vertex(to + vec2(x * wide, 0.0), ink);
        if i > 0 {
            let a = i as u32 * 2 - 2;
            mesh.add_triangle(a, a + 1, a + 2);
            mesh.add_triangle(a + 2, a + 1, a + 3);
        }
    }
    painter.add(mesh);
}

/// Où passent les deux pieds, de part et d'autre du milieu.
pub(super) fn legs(screen: Rect) -> [f32; 2] {
    let half = screen.width() * 0.33;
    [screen.center().x - half, screen.center().x + half]
}

pub(super) fn leg_width(screen: Rect) -> f32 {
    (screen.width() * 0.018).clamp(5.0, 16.0)
}

/// Un pied, du cadre jusqu'à l'endroit où le banc le cache.
pub(super) fn paint_leg(painter: &egui::Painter, screen: Rect, foot: Pos2, place: u8, night: f32) {
    let top = pos2(foot.x, screen.bottom() + FRAME - 2.0);
    if foot.y <= top.y {
        return;
    }
    let (paint, _) = LOOKS[usize::from(place.clamp(1, zogmate_proto::PLACES)) - 1];
    let paint = lit(color(paint), ambient(night, 0.82));
    post(painter, top, foot, leg_width(screen), paint);
}

/// Le cadre, son ombre, et le halo de l'image. `light` est sa couleur moyenne,
/// et `on` va de 0 à 1 quand on regarde quelque chose.
pub(super) fn paint_frame(
    painter: &egui::Painter,
    screen: Rect,
    place: u8,
    night: f32,
    light: Color32,
    on: f32,
) {
    let (paint, neon) = LOOKS[usize::from(place.clamp(1, zogmate_proto::PLACES)) - 1];
    let paint = lit(color(paint), ambient(night, 1.0));
    let frame = screen.expand(FRAME);
    let round = ROUND + FRAME;
    let shade = |blur: u8, spread: u8, y: i8, color: Color32| egui::epaint::Shadow {
        offset: [0, y],
        blur,
        spread,
        color,
    };
    let halo = |c: Color32, k: f32| {
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (255.0 * k) as u8)
    };
    let strength = (0.12 + 0.20 * night) * on;
    painter.add(shade(80, 6, 0, halo(light, strength)).as_shape(frame, round));
    painter.add(shade(18, 0, 7, Color32::from_black_alpha(120)).as_shape(frame, round));
    if let Some(neon) = neon {
        painter.add(shade(16, 1, 0, halo(color(neon), 0.45)).as_shape(frame, round));
    }
    // La tranche du bas reste dans l'ombre, celle du haut prend la lumière.
    painter.rect_filled(frame, round, lit(paint, [0.55; 3]));
    let face = Rect::from_min_max(frame.min, frame.max - vec2(0.0, 2.5));
    painter.rect_filled(face, round, paint);
    let edge = egui::Stroke::new(1.0_f32, lit(paint, [1.35; 3]));
    let inside = egui::StrokeKind::Inside;
    painter
        .with_clip_rect(Rect::from_min_max(
            painter.clip_rect().min,
            pos2(painter.clip_rect().right(), frame.top() + 12.0),
        ))
        .rect_stroke(face, round, edge, inside);
    if let Some(neon) = neon {
        let line = egui::Stroke::new(1.5_f32, color(neon));
        painter.rect_stroke(face.shrink(2.0), round - 2.0, line, inside);
    }
    let black = Color32::from_rgb(9, 9, 12);
    painter.rect_filled(screen.expand(EDGE), ROUND + EDGE, black);
}

/// Les coins qu'on tire pour changer la taille, visibles au survol. Renvoie la
/// nouvelle taille, et vrai quand on la lâche.
pub(super) fn corners(
    ui: &mut egui::Ui,
    screen: Rect,
    full: f32,
    shown: bool,
    tip: &str,
) -> Option<(f32, bool)> {
    let frame = screen.expand(FRAME);
    let mut found = None;
    let spots = [
        (frame.left_top(), vec2(1.0, 1.0)),
        (frame.right_top(), vec2(-1.0, 1.0)),
        (frame.left_bottom(), vec2(1.0, -1.0)),
        (frame.right_bottom(), vec2(-1.0, -1.0)),
    ];
    for (i, (corner, inward)) in spots.into_iter().enumerate() {
        let hit = Rect::from_center_size(corner + inward * 5.0, vec2(30.0, 30.0));
        let sense = egui::Sense::click_and_drag();
        let r = ui.interact(hit, ui.id().with(("coin-ecran", i)), sense);
        let cursor = if inward.x == inward.y {
            egui::CursorIcon::ResizeNwSe
        } else {
            egui::CursorIcon::ResizeNeSw
        };
        let active = r.hovered() || r.dragged();
        if active || shown {
            let ink = if active {
                super::theme::ORANGE
            } else {
                Color32::from_white_alpha(210)
            };
            let at = corner + inward * 3.0;
            let line = [
                at + vec2(0.0, 17.0 * inward.y),
                at + vec2(0.0, 6.0 * inward.y),
                at + vec2(1.8, 1.8) * inward,
                at + vec2(6.0 * inward.x, 0.0),
                at + vec2(17.0 * inward.x, 0.0),
            ];
            let stroke = egui::Stroke::new(4.0_f32, ink);
            ui.painter().add(egui::Shape::line(line.to_vec(), stroke));
        }
        if r.double_clicked() {
            found = Some((SIZE, true));
        } else if (r.dragged() || r.drag_stopped())
            && let Some(p) = r.interact_pointer_pos()
        {
            found = Some((stretch(screen, p, full), r.drag_stopped()));
        }
        let r = r.on_hover_cursor(cursor);
        if !r.dragged() {
            r.on_hover_text(tip);
        }
    }
    found
}

/// Couleur moyenne d'une image, prise sur quelques points.
pub(super) fn mean(pixels: &[u8]) -> [f32; 3] {
    let count = pixels.len() / 4;
    let step = (count / 400).max(1);
    let mut sum = [0.0f32; 3];
    let mut seen = 0.0f32;
    for i in (0..count).step_by(step) {
        for (total, v) in sum.iter_mut().zip(&pixels[i * 4..]) {
            *total += f32::from(*v);
        }
        seen += 1.0;
    }
    sum.map(|v| v / seen.max(1.0))
}

/// La lumière que jette une image de cette couleur : jamais tout à fait noire.
pub(super) fn glare(mean: [f32; 3]) -> Color32 {
    let most = mean.iter().fold(1.0f32, |a, b| a.max(*b));
    let lift = |v: f32| (v / most * 0.75 + 0.25).min(1.0) * (120.0 + most * 0.53).min(255.0);
    let [r, g, b] = mean.map(|v| lift(v) as u8);
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(1000.0, 700.0),
    };

    #[test]
    fn the_screen_stands_on_its_foot() {
        let r = place(AREA, pos2(500.0, 400.0), 600.0, 0.5, 2.0);
        assert_eq!(r.size(), vec2(300.0, 150.0));
        assert_eq!(r.center_bottom(), pos2(500.0, 400.0));
        // Il ne sort pas de la scène, et reste lisible.
        let r = place(AREA, pos2(950.0, 400.0), 600.0, 0.5, 2.0);
        assert!(r.right() + FRAME <= AREA.right());
        let r = place(AREA, pos2(500.0, 400.0), 300.0, 0.35, 2.0);
        assert_eq!(r.width(), NARROWEST);
    }

    #[test]
    fn a_corner_sets_the_size() {
        let r = place(AREA, pos2(500.0, 400.0), 600.0, 0.5, 2.0);
        assert_eq!(stretch(r, r.right_top(), 600.0), 0.5);
        assert_eq!(stretch(r, pos2(260.0, 100.0), 600.0), 0.8);
        assert_eq!(stretch(r, pos2(505.0, 100.0), 600.0), SMALLEST);
        assert_eq!(stretch(r, pos2(0.0, 0.0), 600.0), 1.0);
    }

    #[test]
    fn the_light_has_the_color_of_the_picture() {
        let red = [200u8, 0, 0, 255].repeat(1000);
        let c = glare(mean(&red));
        assert!(c.r() > c.g() * 2 && c.g() == c.b());
        assert!(glare(mean(&[0, 0, 0, 255])).r() > 20);
        assert_eq!(mean(&[]), [0.0; 3]);
    }
}

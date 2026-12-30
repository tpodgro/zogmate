//! Icônes de l'interface : une petite police (`tools/gen-icons.py`), la même
//! collection que le client web, et les boutons qui les portent.

use super::theme::{self, pal};
use super::{blaze, motion};
use eframe::egui::{self, Align2, Color32, FontFamily, FontId, text::LayoutJob};

#[allow(dead_code)]
#[path = "icon_table.rs"]
mod table;
pub use table::*;

/// La police des icônes, à installer avec celles du texte.
pub const FONT: &[u8] = include_bytes!("../../assets/icons.ttf");

fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// Peint une icône centrée sur `center`.
pub fn paint(
    painter: &egui::Painter,
    icon: &str,
    center: egui::Pos2,
    size: f32,
    color: Color32,
) -> egui::Rect {
    // La police des icônes n'a pas de marge : son carré est centré tel quel.
    let galley = painter.layout_no_wrap(icon.to_string(), font(size), color);
    let rect = Align2::CENTER_CENTER.anchor_size(center, galley.size());
    painter.galley(rect.min, galley, color);
    rect
}

/// Comme [`paint`], penchée de `angle` autour de son sommet, comme une cloche.
pub fn paint_swung(
    painter: &egui::Painter,
    icon: &str,
    center: egui::Pos2,
    size: f32,
    color: Color32,
    angle: f32,
) {
    let galley = painter.layout_no_wrap(icon.to_string(), font(size), color);
    let rect = Align2::CENTER_CENTER.anchor_size(center, galley.size());
    let top = center - egui::vec2(0.0, size * 0.4);
    let at = top + egui::emath::Rot2::from_angle(angle) * (rect.min - top);
    painter.add(egui::epaint::TextShape::new(at, galley, color).with_angle(angle));
}

/// Comme [`paint`], plus grande ou plus petite le temps d'un mouvement. L'échelle
/// s'applique au dessin : la police n'en garde pas une taille par image.
pub fn paint_scaled(
    painter: &egui::Painter,
    icon: &str,
    center: egui::Pos2,
    size: f32,
    color: Color32,
    by: f32,
) {
    if by == 1.0 {
        paint(painter, icon, center, size, color);
        return;
    }
    let galley = painter.layout_no_wrap(icon.to_string(), font(size), color);
    let rect = Align2::CENTER_CENTER.anchor_size(center, galley.size());
    let mut shape = egui::Shape::galley(rect.min, galley, color);
    let to = center.to_vec2() * (1.0 - by);
    shape.transform(egui::emath::TSTransform::new(to, by));
    painter.add(shape);
}

/// Le chevron d'un volet : vers la droite à 0, vers le bas à 1.
pub fn chevron(painter: &egui::Painter, center: egui::Pos2, open: f32, color: Color32) {
    let turn = egui::emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
    let points = [(-2.2, -4.4), (2.2, 0.0), (-2.2, 4.4)];
    let points = points.map(|(x, y)| center + turn * egui::vec2(x, y));
    let line = egui::Stroke::new(2.0_f32, color);
    painter.add(egui::Shape::line(points.to_vec(), line));
}

/// Une icône suivie d'un texte, pour un bouton ou un menu. La couleur suit
/// l'état du bouton, sauf si `color` en impose une.
pub fn text_sized(icon: &str, text: &str, size: f32, color: Option<Color32>) -> LayoutJob {
    let color = color.unwrap_or(Color32::PLACEHOLDER);
    let format = |font_id| egui::TextFormat {
        font_id,
        color,
        valign: egui::Align::Center,
        ..Default::default()
    };
    let mut job = LayoutJob::default();
    job.append(icon, 0.0, format(font((size * 1.18).round())));
    if !text.is_empty() {
        job.append(text, 8.0, format(FontId::proportional(size)));
    }
    job
}

pub fn text(icon: &str, label: &str) -> LayoutJob {
    text_sized(icon, label, 14.5, None)
}

/// Ligne de menu : icône, texte, sur toute la largeur.
pub fn item(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    line(ui, text_sized(icon, label, 15.0, None))
}

/// Une ligne de menu, assez haute pour ne pas se tromper.
pub fn line(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.spacing_mut().button_padding.x = 12.0;
    ui.spacing_mut().item_spacing.y = 2.0;
    let b = egui::Button::new(text)
        .corner_radius(12)
        .min_size(egui::vec2(0.0, 36.0));
    // Un seul fond de survol pour tout le menu : il passe d'une ligne à l'autre.
    let back = blaze::shared(ui);
    let w = &mut ui.visuals_mut().widgets;
    let fill = w.hovered.weak_bg_fill;
    for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        w.weak_bg_fill = Color32::TRANSPARENT;
    }
    let r = ui.add(b);
    ui.visuals_mut().widgets.hovered.weak_bg_fill = fill;
    if r.hovered() || r.has_focus() {
        let id = egui::Id::new(("ligne-menu", ui.layer_id()));
        blaze::chosen(ui, back, (id, r.id), (r.rect, 12.0), fill);
    }
    r
}

/// Ligne de menu qui s'active et se désactive : une coche à droite quand
/// c'est actif.
pub fn check(ui: &mut egui::Ui, icon: &str, label: &str, on: bool) -> egui::Response {
    let p = pal();
    let color = on.then_some(p.strong);
    let r = line(ui, text_sized(icon, label, 15.0, color));
    let center = egui::pos2(ui.max_rect().right() - 14.0, r.rect.center().y);
    if on {
        paint(ui.painter(), CHECK, center, 17.0, p.accent);
    }
    r
}

/// Ligne de menu pour une action qui détruit ou exclut.
pub fn danger(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    line(ui, text_sized(icon, label, 15.0, Some(pal().red)))
}

/// Bouton carré discret : l'icône seule, un fond au survol.
pub fn button(ui: &mut egui::Ui, icon: &str, tip: &str) -> egui::Response {
    button_with(ui, icon, tip, 28.0, None, false)
}

/// Comme [`button`] ; `side` : côté, `color` : teinte de l'icône, `lit` :
/// état enclenché.
pub fn button_with(
    ui: &mut egui::Ui,
    icon: &str,
    tip: &str,
    side: f32,
    color: Option<Color32>,
    lit: bool,
) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::click());
    let r = r.on_hover_text(tip);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let enabled = ui.is_enabled();
    let hot = motion::hover(ui, &r);
    let painted = motion::painted(ui);
    let rest = if lit { p.raised } else { Color32::TRANSPARENT };
    blaze::body(ui, &r, (rect, 7.0), (rest, p.hover));
    let ink = match color {
        Some(c) => c,
        None if lit => p.strong,
        None => theme::mix(theme::mix(p.dim, p.text, 0.35), p.strong, hot),
    };
    let ink = if enabled {
        ink
    } else {
        ink.gamma_multiply(0.4)
    };
    let size = (side * 0.66).round();
    // « Copier » répond là où l'on a cliqué : une coche, le temps de la voir.
    let done = r.id.with("copie");
    if icon == COPY && r.clicked() {
        motion::copy(ui.ctx(), done);
    }
    let (icon, ink) = if icon == COPY && motion::copied(ui.ctx(), done) {
        (CHECK, p.green)
    } else {
        (icon, ink)
    };
    // Une icône qui change d'état (épinglé, ouvert…) rebondit.
    let turned = motion::changed(ui.ctx(), r.id.with("icone"), icon, motion::NORMAL);
    let grown = turned.map_or(1.0, |k| 0.6 + 0.4 * motion::bounce(k));
    paint_scaled(ui.painter(), icon, rect.center(), size, ink, grown);
    motion::press(ui, &r, painted, 0.1);
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque icône citée dans le code existe dans la police.
    #[test]
    fn every_icon_is_drawn() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let _ = ctx.run(Default::default(), |ctx| {
            for icon in [MIC, HEADSET_OFF, EDIT, PIN, TAG, MOVE] {
                let c = icon.chars().next().unwrap();
                assert!(ctx.fonts(|f| f.has_glyph(&font(16.0), c)), "{c:?}");
                assert!(ctx.fonts(|f| f.glyph_width(&font(16.0), c)) > 15.0);
            }
        });
    }
}

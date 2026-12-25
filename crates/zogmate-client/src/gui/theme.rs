//! Thèmes de l'interface : palettes, style egui et polices du système.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke};
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    /// Bande des serveurs et fonds de saisie (la teinte la plus profonde).
    pub rail: Color32,
    /// Panneaux latéraux.
    pub panel: Color32,
    /// Zone centrale (chat).
    pub chat: Color32,
    /// Boutons, cartes.
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub strong: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub green: Color32,
    pub red: Color32,
    pub gold: Color32,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const THEMES: [Theme; 7] = [
    Theme {
        id: "zogmate",
        name: "Zogmate",
        dark: true,
        rail: rgb(0x141518),
        panel: rgb(0x1b1c20),
        chat: rgb(0x222327),
        raised: rgb(0x2d2e34),
        hover: rgb(0x393a42),
        line: rgb(0x303137),
        text: rgb(0xdcdde2),
        strong: rgb(0xffffff),
        dim: rgb(0x8d8f99),
        accent: rgb(0xff502b),
        green: rgb(0x3ecf7a),
        red: rgb(0xf23d6b),
        gold: rgb(0xf2b84b),
    },
    Theme {
        id: "zog",
        name: "Nuit bleue",
        dark: true,
        rail: rgb(0x0c0e13),
        panel: rgb(0x13161d),
        chat: rgb(0x181c24),
        raised: rgb(0x222733),
        hover: rgb(0x2c3342),
        line: rgb(0x272c38),
        text: rgb(0xd7dce5),
        strong: rgb(0xffffff),
        dim: rgb(0x8590a4),
        accent: rgb(0x3d8bfd),
        green: rgb(0x3ecf7a),
        red: rgb(0xef5b5b),
        gold: rgb(0xf2b84b),
    },
    Theme {
        id: "ardoise",
        name: "Ardoise",
        dark: true,
        rail: rgb(0x1e1f22),
        panel: rgb(0x2b2d31),
        chat: rgb(0x313338),
        raised: rgb(0x3b3d44),
        hover: rgb(0x474a52),
        line: rgb(0x3f4147),
        text: rgb(0xdbdee1),
        strong: rgb(0xffffff),
        dim: rgb(0x949ba4),
        accent: rgb(0x5865f2),
        green: rgb(0x23a55a),
        red: rgb(0xf23f43),
        gold: rgb(0xf0b232),
    },
    Theme {
        id: "marine",
        name: "Marine",
        dark: true,
        rail: rgb(0x0a101b),
        panel: rgb(0x101827),
        chat: rgb(0x152032),
        raised: rgb(0x1d2b42),
        hover: rgb(0x273855),
        line: rgb(0x22304a),
        text: rgb(0xd3deee),
        strong: rgb(0xffffff),
        dim: rgb(0x7f92b0),
        accent: rgb(0x2f9bff),
        green: rgb(0x35d07f),
        red: rgb(0xf0606a),
        gold: rgb(0xf5c04e),
    },
    Theme {
        id: "carbone",
        name: "Carbone",
        dark: true,
        rail: rgb(0x000000),
        panel: rgb(0x0a0a0b),
        chat: rgb(0x101012),
        raised: rgb(0x1b1b1f),
        hover: rgb(0x27272d),
        line: rgb(0x1f1f24),
        text: rgb(0xd4d4d8),
        strong: rgb(0xffffff),
        dim: rgb(0x80808a),
        accent: rgb(0x22c7e0),
        green: rgb(0x34d17d),
        red: rgb(0xf05252),
        gold: rgb(0xeab63e),
    },
    Theme {
        id: "aurore",
        name: "Aurore",
        dark: true,
        rail: rgb(0x120d1b),
        panel: rgb(0x191226),
        chat: rgb(0x1f172e),
        raised: rgb(0x2b2140),
        hover: rgb(0x382b53),
        line: rgb(0x2e2444),
        text: rgb(0xe0d8ee),
        strong: rgb(0xffffff),
        dim: rgb(0x9485ad),
        accent: rgb(0xa06bff),
        green: rgb(0x43d58a),
        red: rgb(0xf26178),
        gold: rgb(0xf3bf55),
    },
    Theme {
        id: "clair",
        name: "Clair",
        dark: false,
        rail: rgb(0xdfe2e7),
        panel: rgb(0xeef0f3),
        chat: rgb(0xffffff),
        raised: rgb(0xe2e5ea),
        hover: rgb(0xd3d8e0),
        line: rgb(0xd5d9e0),
        text: rgb(0x2f343b),
        strong: rgb(0x0b0d10),
        dim: rgb(0x616b79),
        accent: rgb(0x2f6fe4),
        green: rgb(0x1f9d57),
        red: rgb(0xd83c3e),
        gold: rgb(0xb97f0c),
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Palette du thème actif.
pub fn pal() -> &'static Theme {
    &THEMES[CURRENT.load(Ordering::Relaxed) % THEMES.len()]
}

pub fn index_of(id: &str) -> usize {
    THEMES.iter().position(|t| t.id == id).unwrap_or(0)
}

/// Mélange deux couleurs (`t` = part de `b`).
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Clarté perçue d'une couleur, de 0 à 1.
pub fn luminance(c: Color32) -> f32 {
    let part = |v: u8| (v as f32 / 255.0).powf(2.2);
    0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
}

/// Clarté d'une couleur, calculée comme le demandent les règles d'accessibilité.
fn relative_luminance(c: Color32) -> f32 {
    let part = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
}

/// Contraste entre deux couleurs : il en faut 4,5 pour lire un texte.
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// La même couleur, assombrie juste assez pour porter un texte blanc.
pub fn solid(c: Color32) -> Color32 {
    (0..=30)
        .map(|i| mix(c, Color32::BLACK, i as f32 * 0.02))
        .find(|c| contrast(*c, Color32::WHITE) >= 4.5)
        .unwrap_or(Color32::BLACK)
}

/// Une couleur choisie par quelqu'un, éclaircie ou assombrie juste assez pour
/// se lire sur le fond de mon thème.
pub fn readable(c: Color32) -> Color32 {
    let p = pal();
    let back = luminance(p.panel);
    let toward = if p.dark {
        Color32::WHITE
    } else {
        Color32::BLACK
    };
    let contrast = |c: Color32| {
        let l = luminance(c);
        (l.max(back) + 0.05) / (l.min(back) + 0.05)
    };
    let steps = (0..=10).map(|i| mix(c, toward, i as f32 * 0.08));
    steps
        .into_iter()
        .find(|c| contrast(*c) >= 3.5)
        .unwrap_or(toward)
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Texte en gras (police semi-grasse du système si elle existe).
pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name("bold".into()))
        .size(size)
        .color(pal().strong)
}

pub fn apply(ctx: &egui::Context, id: &str) {
    CURRENT.store(index_of(id), Ordering::Relaxed);
    let p = pal();
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.chat;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.extreme_bg_color = p.rail;
    v.faint_bg_color = p.raised;
    v.code_bg_color = p.rail;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = mix(p.chat, p.accent, 0.45);
    v.selection.stroke = Stroke::new(1.0_f32, p.strong);
    // Curseur « main » sur tout ce qui se clique, comme dans un navigateur.
    v.interact_cursor = Some(egui::CursorIcon::PointingHand);
    v.warn_fg_color = p.gold;
    v.error_fg_color = p.red;
    let radius = CornerRadius::same(8);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.panel;
    w.noninteractive.weak_bg_fill = p.panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.line);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = radius;
    // Cases à cocher et rails des curseurs : visibles sur tous les fonds.
    w.inactive.bg_fill = mix(p.raised, p.strong, 0.22);
    w.inactive.weak_bg_fill = p.raised;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.corner_radius = radius;
    w.hovered.bg_fill = p.hover;
    w.hovered.weak_bg_fill = p.hover;
    // Survol bien visible : fond plus clair et fin liseré.
    w.hovered.bg_stroke = Stroke::new(1.0_f32, mix(p.hover, p.strong, 0.22));
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.strong);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = mix(p.hover, p.accent, 0.5);
    w.active.weak_bg_fill = mix(p.hover, p.accent, 0.5);
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0_f32, p.strong);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;
    w.open.bg_fill = p.hover;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_stroke = Stroke::NONE;
    w.open.corner_radius = radius;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(11.0, 6.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;
        for (style, font) in s.text_styles.iter_mut() {
            font.size = match style {
                egui::TextStyle::Heading => 19.0,
                egui::TextStyle::Small => 11.5,
                egui::TextStyle::Monospace => 13.0,
                _ => 14.5,
            };
        }
    });
}

/// Utilise la police d'interface du système (Segoe UI sous Windows) pour un
/// rendu net et familier, sans alourdir l'exécutable. Les polices d'egui
/// restent en secours (icônes, émojis).
pub fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let regular = [
        format!("{windir}\\Fonts\\segoeui.ttf"),
        "/usr/share/fonts/truetype/inter/Inter-Regular.ttf".into(),
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf".into(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(),
        "/System/Library/Fonts/Supplemental/Arial.ttf".into(),
    ];
    let semibold = [
        format!("{windir}\\Fonts\\seguisb.ttf"),
        format!("{windir}\\Fonts\\segoeuib.ttf"),
        "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf".into(),
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf".into(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf".into(),
        "/System/Library/Fonts/Supplemental/Arial Bold.ttf".into(),
    ];
    let load = |paths: &[String]| paths.iter().find_map(|p| std::fs::read(p).ok());
    let mut fonts = egui::FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut bold_family = fallback.clone();
    if let Some(data) = load(&regular) {
        fonts.font_data.insert(
            "ui".into(),
            std::sync::Arc::new(egui::FontData::from_owned(data)),
        );
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".into());
        bold_family.insert(0, "ui".into());
    }
    if let Some(data) = load(&semibold) {
        fonts.font_data.insert(
            "ui-bold".into(),
            std::sync::Arc::new(egui::FontData::from_owned(data)),
        );
        bold_family.insert(0, "ui-bold".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), bold_family);
    fonts.font_data.insert(
        "icons".into(),
        std::sync::Arc::new(egui::FontData::from_static(super::icons::FONT)),
    );
    // Les autres polices suivent, pour les caractères que celle-ci n'a pas.
    let mut icon_family = vec!["icons".to_string()];
    icon_family.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("icons".into()), icon_family);
    ctx.set_fonts(fonts);
}

/// Couleur de rang `i` dans `format::INKS`, lisible sur le thème choisi.
pub fn ink(i: u8) -> Color32 {
    const DARK: [u32; 8] = [
        0xf26d6d, 0xf5a04a, 0xf0d054, 0x5fd38a, 0x6aa8ff, 0xb58cff, 0xff85c2, 0x9a9ca6,
    ];
    const LIGHT: [u32; 8] = [
        0xc62828, 0xb85c00, 0x8a6d00, 0x1f8a4c, 0x1f5fd0, 0x6f42c1, 0xc2257a, 0x6b6e78,
    ];
    let table = if pal().dark { DARK } else { LIGHT };
    rgb(table[i as usize % table.len()])
}

/// Couleur d'un morceau de code, comme dans un éditeur.
pub fn token(t: zogmate_proto::syntax::Token) -> Color32 {
    use zogmate_proto::syntax::Token::*;
    let (dark, light) = match t {
        Keyword => (0xc678dd, 0xa626a4),
        Text => (0x98c379, 0x3d8b3d),
        Comment => (0x7f848e, 0x80838c),
        Number => (0xd19a66, 0x986801),
        Function => (0x61afef, 0x2f63d8),
        Type => (0xe5c07b, 0xa8730a),
        Name => (0xe06c75, 0xc9382c),
    };
    rgb(if pal().dark { dark } else { light })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texte blanc sur les fonds colorés, texte courant et texte discret :
    /// tout se lit, dans chaque thème.
    #[test]
    fn everything_is_readable() {
        for t in &THEMES {
            for c in [t.accent, t.green, t.red, t.gold] {
                assert!(contrast(solid(c), Color32::WHITE) >= 4.5, "{} {c:?}", t.id);
            }
            for back in [t.panel, t.chat] {
                assert!(contrast(t.text, back) >= 4.5, "{} texte", t.id);
                assert!(contrast(t.dim, back) >= 4.5, "{} discret", t.id);
            }
        }
    }
}

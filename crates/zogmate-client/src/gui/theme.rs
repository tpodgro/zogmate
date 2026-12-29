//! Thèmes de l'interface : palettes, style egui et polices du système.

use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, RichText, Stroke};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use zogmate_client::styles;
use zogmate_proto::games::Kind;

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
    /// Famille de ses titres.
    pub title: &'static str,
    /// Le liseré de ses cadres. Seuls les jeux en ont un.
    pub edge: Option<Color32>,
}

const fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Orange de la marque : le seul fond d'une action principale.
pub const ORANGE: Color32 = rgb(0xff502b);
/// Fond de ce qui coupe, retire ou supprime.
pub const DANGER: Color32 = rgb(0xff5c7a);
/// Texte posé sur une couleur vive.
pub const INK: Color32 = rgb(0x141518);

/// Quelqu'un est là, une étape est faite. Jamais pour autre chose.
pub const ONLINE: Color32 = rgb(0x3ecf7a);

/// Fond discret de ce qui retire ou alerte.
pub fn danger_soft() -> Color32 {
    rgb(if pal().dark { 0x4a2630 } else { 0xffdde4 })
}

/// Fond du choix retenu, sans couleur.
pub fn firm() -> Color32 {
    if in_game() {
        return mix(pal().hover, pal().strong, 0.12);
    }
    rgb(if pal().dark { 0x4a4b54 } else { 0xc6c6cf })
}

/// Trait d'une commande vide.
pub fn outline() -> Color32 {
    if in_game() {
        return pal().dim;
    }
    rgb(if pal().dark { 0x8a8c97 } else { 0x6d6f7a })
}

/// Fond derrière les écrans plein cadre, le plus profond.
pub fn page() -> Color32 {
    rgb(if pal().dark { 0x0e0f11 } else { 0xe3e3e8 })
}

/// Menus et cartes posés par-dessus le reste.
pub fn floating() -> Color32 {
    if in_game() {
        return pal().panel;
    }
    rgb(if pal().dark { 0x26272c } else { 0xffffff })
}

/// Le fond brun de la nuit autour du feu, dans les deux thèmes.
pub const SCENE: Color32 = rgb(0x2b2321);
/// Texte discret posé sur ce fond.
pub const ON_SCENE: Color32 = rgb(0xc9b8b0);

/// Ce qui assombrit l'écran derrière une fenêtre.
pub fn veil() -> Color32 {
    if pal().dark {
        Color32::from_black_alpha(168)
    } else {
        Color32::from_rgba_unmultiplied(20, 21, 24, 128)
    }
}

pub fn shadow() -> egui::Shadow {
    egui::Shadow {
        offset: [0, 18],
        blur: 60,
        spread: 0,
        color: Color32::from_black_alpha(if pal().dark { 130 } else { 60 }),
    }
}

/// Sombre, puis clair. « Comme Windows » choisit entre les deux.
pub const THEMES: [Theme; 2] = [
    Theme {
        id: "zogmate",
        name: "Sombre",
        dark: true,
        rail: rgb(0x141518),
        panel: rgb(0x1b1c20),
        chat: rgb(0x222327),
        raised: rgb(0x2d2e34),
        hover: rgb(0x393a42),
        line: rgb(0x2d2e34),
        text: rgb(0xdcdde2),
        strong: rgb(0xffffff),
        dim: rgb(0xa5a7b0),
        accent: rgb(0xff8a5c),
        green: rgb(0x6fe0a0),
        red: rgb(0xffa8b8),
        gold: rgb(0xf2b84b),
        title: "title",
        edge: None,
    },
    Theme {
        id: "clair",
        name: "Clair",
        dark: false,
        rail: rgb(0xdadae1),
        panel: rgb(0xf4f4f6),
        chat: rgb(0xffffff),
        raised: rgb(0xe6e6eb),
        hover: rgb(0xd8d8df),
        line: rgb(0xe6e6eb),
        text: rgb(0x2d2e34),
        strong: rgb(0x141518),
        dim: rgb(0x595b65),
        accent: rgb(0xa52c0b),
        green: rgb(0x0f5932),
        red: rgb(0x980f32),
        gold: rgb(0x7a5200),
        title: "title",
        edge: None,
    },
];

/// Identifiant du thème qui suit celui du système.
pub const SYSTEM: &str = "systeme";

static CURRENT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// Le jeu qui se peint en ce moment, avec ses couleurs à lui.
    static GAME: Cell<Option<&'static Theme>> = const { Cell::new(None) };
}

/// Palette du thème actif, ou celle du jeu qui se peint.
pub fn pal() -> &'static Theme {
    let app = &THEMES[CURRENT.load(Ordering::Relaxed) % THEMES.len()];
    GAME.get().unwrap_or(app)
}

pub fn in_game() -> bool {
    GAME.get().is_some()
}

/// Le thème d'un jeu, d'après son style et le thème de l'application : Gribouille est
/// clair ou sombre comme elle.
fn game(kind: Kind) -> &'static Theme {
    // Le dernier jeu de la liste donne leur nombre.
    const COUNT: usize = Kind::Wolves as usize + 1;
    static GAMES: [[OnceLock<Theme>; 2]; COUNT] = [const { [const { OnceLock::new() }; 2] }; COUNT];
    let app = THEMES[CURRENT.load(Ordering::Relaxed) % THEMES.len()].dark;
    GAMES[kind as usize][usize::from(app)].get_or_init(|| {
        let style = styles::of(kind);
        let c = |name: &str| rgb(style.color(name, app));
        Theme {
            id: "jeu",
            name: "",
            dark: style.is_dark(app),
            rail: c("rail"),
            panel: c("panel"),
            chat: c("chat"),
            raised: c("raised"),
            hover: c("hover"),
            line: c("line"),
            text: c("text"),
            strong: c("strong"),
            dim: c("dim"),
            accent: c("accent"),
            green: c("green"),
            red: c("red"),
            gold: c("gold"),
            title: &style.font,
            edge: Some(c("edge")),
        }
    })
}

/// Tant qu'elle existe, tout se peint dans le style d'un jeu : commandes, bulles et
/// fenêtres comprises. Le thème de l'application revient ensuite.
pub struct Dressed {
    ctx: egui::Context,
    app: Arc<egui::Style>,
    before: Option<&'static Theme>,
}

pub fn dress(ctx: &egui::Context, kind: Kind) -> Dressed {
    let app = ctx.style();
    let before = GAME.replace(Some(game(kind)));
    ctx.set_visuals(visuals(pal()));
    Dressed {
        ctx: ctx.clone(),
        app,
        before,
    }
}

impl Drop for Dressed {
    fn drop(&mut self) {
        GAME.set(self.before);
        self.ctx.set_style(self.app.clone());
    }
}

/// Rang du thème à montrer. Un thème d'une ancienne version devient « Sombre ».
fn index_of(ctx: &egui::Context, id: &str) -> usize {
    match id {
        "clair" => 1,
        SYSTEM if ctx.system_theme() == Some(egui::Theme::Light) => 1,
        _ => 0,
    }
}

/// Suit le système quand il passe du clair au sombre.
pub fn follow_system(ctx: &egui::Context, id: &str) {
    if index_of(ctx, id) != CURRENT.load(Ordering::Relaxed) {
        apply(ctx, id);
    }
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

/// Fond vif qui porte un texte à l'encre ([`INK`]). Les couleurs de texte du
/// thème retrouvent ici leur teinte franche.
pub fn solid(c: Color32) -> Color32 {
    let p = pal();
    if c == p.accent {
        return ORANGE;
    }
    if c == p.red {
        return DANGER;
    }
    (0..=30)
        .map(|i| mix(c, Color32::WHITE, i as f32 * 0.03))
        .find(|c| contrast(*c, INK) >= 4.5)
        .unwrap_or(Color32::WHITE)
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

pub fn title_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(pal().title.into()))
}

/// Titre d'une section de page.
pub fn title(text: impl Into<String>) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name("bold".into()))
        .size(13.0)
        .color(pal().dim)
}

/// Un vide qui ne répond qu'au clic droit : il garde la flèche.
pub fn ground(r: &egui::Response) {
    r.ctx.data_mut(|d| d.insert_temp(r.id.with("vide"), ()));
}

/// Le curseur « main » sur tout ce qui se clique, comme dans un navigateur : egui ne
/// s'en occupe pas. À appeler une fois par image, quand tout est peint ; un curseur
/// déjà choisi reste.
pub fn hand(ctx: &egui::Context) {
    if ctx.output(|o| o.cursor_icon) != egui::CursorIcon::Default {
        return;
    }
    let under: Vec<egui::Id> = ctx.interaction_snapshot(|i| i.hovered.iter().copied().collect());
    let clicks = under.into_iter().any(|id| {
        ctx.read_response(id).is_some_and(|r| {
            // Une fenêtre qui passe devant, un fond de page ou une barre de défilement
            // répondent aussi au clic, mais ce ne sont pas des commandes.
            let window = id == r.layer_id.id.with("move");
            let page = r.rect.width() > 240.0 && r.rect.height() > 240.0;
            let slides = r.sense.senses_drag();
            let bar = slides && r.rect.size().min_elem() <= 14.0;
            let command = r.sense.senses_click() || slides;
            let ground = ctx.data(|d| d.get_temp::<()>(id.with("vide")).is_some());
            r.enabled() && command && !window && !page && !bar && !ground
        })
    });
    if clicks {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// Le cœur d'une flamme.
pub const HEART: Color32 = Color32::from_rgb(0xff, 0xb4, 0x5c);

/// L'orange qui a pris feu : le survol du bouton principal.
pub fn blaze() -> Color32 {
    mix(ORANGE, HEART, 0.42)
}

/// Texte appuyé.
pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .family(FontFamily::Name("bold".into()))
        .size(size)
        .color(pal().strong)
}

pub fn apply(ctx: &egui::Context, id: &str) {
    CURRENT.store(index_of(ctx, id), Ordering::Relaxed);
    ctx.set_visuals(visuals(pal()));
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.window_margin = egui::Margin::same(14);
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;
        for (style, font) in s.text_styles.iter_mut() {
            font.size = match style {
                egui::TextStyle::Heading => 20.0,
                egui::TextStyle::Small => 13.0,
                egui::TextStyle::Monospace => 13.0,
                _ => 14.5,
            };
        }
    });
}

/// Le style egui de cette palette.
fn visuals(p: &Theme) -> egui::Visuals {
    let mut v = if p.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.chat;
    v.window_fill = floating();
    v.window_stroke = Stroke::NONE;
    v.window_corner_radius = CornerRadius::same(22);
    v.menu_corner_radius = CornerRadius::same(16);
    v.extreme_bg_color = p.rail;
    v.faint_bg_color = p.raised;
    v.code_bg_color = p.rail;
    v.hyperlink_color = p.accent;
    v.selection.bg_fill = mix(p.chat, ORANGE, 0.45);
    // Sans trait : le cadre du champ où l'on écrit est celui de `blaze::focus`.
    v.selection.stroke = Stroke::new(0.0_f32, p.strong);
    v.warn_fg_color = p.gold;
    v.error_fg_color = p.red;
    let radius = CornerRadius::same(12);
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
    w.hovered.bg_stroke = Stroke::NONE;
    w.hovered.fg_stroke = Stroke::new(1.0_f32, p.strong);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;
    w.active.bg_fill = mix(p.hover, p.strong, 0.12);
    w.active.weak_bg_fill = mix(p.hover, p.strong, 0.12);
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.0_f32, p.strong);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;
    w.open.bg_fill = p.hover;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_stroke = Stroke::NONE;
    w.open.corner_radius = radius;
    v
}

/// Rubik, la police de la marque. Celle du système prend le relais pour les
/// alphabets qu'elle n'a pas, puis celles d'egui (icônes, émojis).
pub fn install_fonts(ctx: &egui::Context) {
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let system = [
        format!("{windir}\\Fonts\\segoeui.ttf"),
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf".into(),
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into(),
        "/System/Library/Fonts/Supplemental/Arial.ttf".into(),
    ];
    let mut fonts = egui::FontDefinitions::default();
    let mut after = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut add = |name: &str, data: egui::FontData| {
        fonts
            .font_data
            .insert(name.into(), std::sync::Arc::new(data));
    };
    if let Some(data) = system.iter().find_map(|p| std::fs::read(p).ok()) {
        add("systeme", egui::FontData::from_owned(data));
        after.insert(0, "systeme".into());
    }
    let regular = include_bytes!("../../../../assets/polices/Rubik-Regular.ttf");
    let medium = include_bytes!("../../../../assets/polices/Rubik-Medium.ttf");
    let heavy = include_bytes!("../../../../assets/polices/Rubik-Bold.ttf");
    add("rubik", egui::FontData::from_static(regular));
    add("rubik-medium", egui::FontData::from_static(medium));
    add("rubik-bold", egui::FontData::from_static(heavy));
    // Les titres de chaque jeu (`assets/jeux/styles.json`).
    let draw = include_bytes!("../../../../assets/polices/Atelier.ttf");
    let poker = include_bytes!("../../../../assets/polices/Salle.ttf");
    add("atelier", egui::FontData::from_static(draw));
    let tale = include_bytes!("../../../../assets/polices/Village.ttf");
    add("salle", egui::FontData::from_static(poker));
    add("village", egui::FontData::from_static(tale));
    for (family, first) in [
        (FontFamily::Proportional, "rubik"),
        (FontFamily::Name("bold".into()), "rubik-medium"),
        (FontFamily::Name("title".into()), "rubik-bold"),
        (FontFamily::Name("atelier".into()), "atelier"),
        (FontFamily::Name("salle".into()), "salle"),
        (FontFamily::Name("village".into()), "village"),
    ] {
        let mut list = vec![first.to_string()];
        if matches!(first, "atelier" | "salle" | "village") {
            // Un pseudo peut porter une lettre que ces polices n'ont pas.
            list.push("rubik-bold".into());
        }
        list.extend(after.iter().cloned());
        fonts.families.insert(family, list);
    }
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

    /// Un jeu garde son style le temps de se peindre, puis rend le sien à l'application.
    #[test]
    fn a_game_gives_the_theme_back() {
        let ctx = egui::Context::default();
        apply(&ctx, "zogmate");
        {
            let _style = dress(&ctx, Kind::Draw);
            assert!(pal().dark && pal().title == "atelier");
            assert_eq!(ctx.style().visuals.panel_fill, pal().chat);
            {
                let _card = dress(&ctx, Kind::Poker);
                assert!(pal().dark && pal().title == "salle");
            }
            {
                let _night = dress(&ctx, Kind::Refuge);
                assert!(pal().dark && pal().title == "title");
                let _village = dress(&ctx, Kind::Wolves);
                assert_eq!(pal().chat, rgb(0x101230));
            }
            assert_eq!(pal().title, "atelier");
        }
        assert_eq!(pal().id, "zogmate");
        assert_eq!(ctx.style().visuals.panel_fill, pal().chat);
        // Gribouille suit l'application ; le poker reste dans sa salle sombre.
        apply(&ctx, "clair");
        {
            let _style = dress(&ctx, Kind::Draw);
            assert!(!pal().dark);
            let _card = dress(&ctx, Kind::Poker);
            assert!(pal().dark);
        }
        apply(&ctx, "zogmate");
    }

    /// Encre sur les fonds colorés, texte courant et texte discret :
    /// tout se lit, dans chaque thème.
    #[test]
    fn everything_is_readable() {
        for t in &THEMES {
            for c in [t.accent, t.green, t.red, t.gold] {
                assert!(contrast(solid(c), INK) >= 4.5, "{} {c:?}", t.id);
                assert!(contrast(c, t.panel) >= 4.5, "{} {c:?} en texte", t.id);
            }
            for back in [t.panel, t.chat] {
                assert!(contrast(t.text, back) >= 4.5, "{} texte", t.id);
                assert!(contrast(t.dim, back) >= 4.5, "{} discret", t.id);
            }
        }
    }
}

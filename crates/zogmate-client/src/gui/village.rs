//! Le village de « Loup-garou », vivant : son ciel, ses fumées, son feu et sa brume,
//! puis les cartes, les panneaux et les boutons de ce jeu. Mêmes images et mêmes
//! mouvements que `village.js`.

use super::{look, motion, pace, parlor, theme};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, Shape, Stroke, pos2, vec2};
use egui::epaint::Vertex;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;
use zogmate_proto::wolves::{ROLES, Role};
use zogmate_server::scenes;

pub const GOLD: Color32 = Color32::from_rgb(0xff, 0xd9, 0x8a);
/// Largeur d'une carte de rôle, pour une hauteur de 1.
pub const CARD: f32 = 0.7;
const WHOLE: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
const PIECES: [&str; 11] = [
    "village-ciel.webp",
    "village-lune.webp",
    "village-nuages.webp",
    "village-nuit.webp",
    "village-jour.webp",
    "village-lueurs.webp",
    "village-halo.webp",
    "village-devant.webp",
    "village-roles.webp",
    "village-tetes.webp",
    "village-tombe.webp",
];

/// D'où montent les fumées et les flammes, en parts de l'image.
#[derive(serde::Deserialize)]
struct Plan {
    #[serde(rename = "taille")]
    size: [f32; 2],
    #[serde(rename = "fumees")]
    smokes: Vec<[f32; 3]>,
    #[serde(rename = "feu")]
    fire: [f32; 3],
}

fn plan() -> &'static Plan {
    static PLAN: OnceLock<Plan> = OnceLock::new();
    PLAN.get_or_init(|| {
        let plan = scenes::game("village.json").expect("plan du village");
        serde_json::from_slice(plan).expect("plan du village")
    })
}

/// Le village se charge pendant qu'on attend les joueurs.
pub fn warm(ctx: &egui::Context) {
    for name in PIECES {
        parlor::image(ctx, name);
    }
}

/// Toujours le même tirage pour la même chose.
fn luck(i: usize, salt: u32) -> f32 {
    let v = (i as f32 * 127.1 + salt as f32 * 311.7).sin() * 43758.547;
    v - v.floor()
}

fn gently(x: f32) -> f32 {
    x * x * (3.0 - 2.0 * x)
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// Une lumière qui s'ajoute à ce qu'elle éclaire.
fn light(ink: u32, a: f32) -> Color32 {
    let c = look::rgb(ink);
    let f = |v: u8| (f32::from(v) * a.clamp(0.0, 1.0)) as u8;
    Color32::from_rgba_premultiplied(f(c.r()), f(c.g()), f(c.b()), 0)
}

fn tint(ink: u32, a: f32) -> Color32 {
    look::rgb(ink).gamma_multiply(a.clamp(0.0, 1.0))
}

/// Entre deux couleurs, transparence comprise.
fn blend(a: Color32, b: Color32, k: f32) -> Color32 {
    let f = |x: u8, y: u8| lerp(f32::from(x), f32::from(y), k).round() as u8;
    let [r, g, u, v] = std::array::from_fn(|i| f(a.to_array()[i], b.to_array()[i]));
    Color32::from_rgba_premultiplied(r, g, u, v)
}

fn image(p: &egui::Painter, name: &'static str, rect: Rect, uv: Rect, tint: Color32) {
    if tint == Color32::TRANSPARENT {
        return;
    }
    if let Some(one) = parlor::image(p.ctx(), name) {
        p.image(one.id(), rect, uv, tint);
    }
}

/// Des taches douces, peintes d'un coup.
struct Blobs(Mesh);

impl Blobs {
    fn new(ctx: &egui::Context) -> Option<Self> {
        let halo = parlor::image(ctx, "village-halo.webp")?;
        Some(Self(Mesh::with_texture(halo.id())))
    }

    fn add(&mut self, at: Pos2, r: f32, tall: f32, ink: Color32) {
        if ink != Color32::TRANSPARENT {
            let rect = Rect::from_center_size(at, vec2(r * 2.0, r * 2.0 * tall));
            self.0.add_rect_with_uv(rect, WHOLE, ink);
        }
    }

    fn paint(self, p: &egui::Painter) {
        p.add(Shape::mesh(self.0));
    }
}

/// Une bande de nuages qui défile et se répète.
fn band(p: &egui::Painter, all: Rect, y: f32, high: f32, slide: f32, ink: Color32) {
    let wide = high * 4.0;
    let mut x = all.left() - slide.rem_euclid(wide);
    while x < all.right() {
        let rect = Rect::from_min_size(pos2(x, all.top() + y), vec2(wide, high));
        image(p, "village-nuages.webp", rect, WHOLE, ink);
        x += wide;
    }
}

/// Un voile dont la couleur dépend de l'endroit, de 0 à 1 dans chaque sens.
fn veil(p: &egui::Painter, all: Rect, ink: impl Fn(f32, f32) -> Color32) {
    const N: u32 = 14;
    let mut mesh = Mesh::default();
    for j in 0..=N {
        for i in 0..=N {
            let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
            mesh.colored_vertex(all.min + vec2(u, v) * all.size(), ink(u, v));
            if i > 0 && j > 0 {
                let k = j * (N + 1) + i;
                mesh.add_triangle(k - N - 2, k - N - 1, k);
                mesh.add_triangle(k - N - 2, k, k - 1);
            }
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Le village, du plus loin au plus près. `day` : le jour s'est levé ; `red` : les
/// Loups-garous rôdent, ou ont gagné.
pub fn paint(p: &egui::Painter, all: Rect, day: bool, red: bool) {
    let ctx = p.ctx();
    let id = egui::Id::new("village");
    let d = gently(motion::toward(ctx, id.with("jour"), day, 2.6));
    let r = gently(motion::toward(ctx, id.with("loups"), red, 1.6));
    let n = 1.0 - d;
    let calm = motion::calm();
    let t = if calm { 20.0 } else { pace::clock(ctx) };
    let (w, h) = (all.width(), all.height());
    let [pw, ph] = plan().size;
    let k = (w / pw).max(h / ph) * 1.02;
    let size = vec2(pw, ph) * k;
    let from = pos2(all.center().x - size.x / 2.0, all.bottom() - size.y * 0.99);
    let ground = Rect::from_min_size(from, size);
    let at = |[u, v, _]: [f32; 3]| from + vec2(u, v) * size;

    p.rect_filled(all, 0.0, look::rgb(0x0b1030));
    let half = |i: f32| Rect::from_min_max(pos2(0.0, i * 0.5), pos2(1.0, 0.5 + i * 0.5));
    image(p, "village-ciel.webp", all, half(0.0), Color32::WHITE);
    image(p, "village-ciel.webp", all, half(1.0), tint(0xffffff, d));

    // La lune se couche quand le soleil se lève.
    let ball = (w.min(h) * 0.085).clamp(28.0, 74.0);
    let moon = all.min
        + vec2(
            w / 2.0 + (w * 0.36).min(size.x * 0.26),
            h * (0.14 + 0.6 * d),
        );
    let sun = all.min
        + vec2(
            w / 2.0 - (w * 0.34).min(size.x * 0.27),
            h * (0.14 + 0.62 * n),
        );
    if let Some(mut b) = Blobs::new(ctx) {
        for i in 0..46 {
            let (x, y, s) = (luck(i, 1), luck(i, 2), luck(i, 3));
            let lit = 0.25 + 0.75 * (t * (0.5 + s) + i as f32 * 2.0).sin().abs();
            let place = all.min + vec2(x * w, y * y * h * 0.42);
            b.add(place, 1.6 + 3.2 * s, 1.0, light(0xdfe6ff, n * lit));
        }
        b.add(moon, ball * 4.6, 1.0, light(0xffe0a0, 0.36 * n * (1.0 - r)));
        b.add(moon, ball * 5.4, 1.0, light(0xff4a30, 0.62 * n * r));
        b.add(sun, ball * 6.0, 1.0, light(0xfff0c0, 0.5 * d));
        b.add(sun, ball * 1.9, 1.0, light(0xfffbe8, d));
        b.add(sun, ball * 1.2, 1.0, light(0xffffff, d));
        b.paint(p);
    }
    let disc = Rect::from_center_size(moon, egui::Vec2::splat(ball * 2.0));
    let ink = theme::mix(Color32::WHITE, look::rgb(0xff8a68), r);
    image(p, "village-lune.webp", disc, WHOLE, ink.gamma_multiply(n));
    let deck = (h * 0.2).max(90.0);
    let far = theme::mix(look::rgb(0x7f86c8), Color32::WHITE, d);
    let near = theme::mix(look::rgb(0xa99ad0), Color32::WHITE, d);
    let far = far.gamma_multiply(lerp(0.42, 0.9, d));
    band(p, all, h * 0.015, deck * 1.25, t * 7.0, far);
    let near = near.gamma_multiply(lerp(0.36, 0.75, d));
    band(p, all, h * 0.15, deck, t * 13.0 + deck * 1.8, near);
    if !calm {
        fliers(p, all, t, d, r);
    }

    if d < 1.0 {
        image(p, "village-nuit.webp", ground, WHOLE, Color32::WHITE);
    }
    image(p, "village-jour.webp", ground, WHOLE, tint(0xffffff, d));
    for (i, a, b) in [(0.0, 2.3, 5.9), (1.0, 1.7, 4.6)] {
        let lit = 0.87 + 0.08 * (t * a + i * 2.0).sin() + 0.05 * (t * b + i).sin();
        image(
            p,
            "village-lueurs.webp",
            ground,
            half(i),
            light(0xffffff, n * lit),
        );
    }
    if let Some(mut b) = Blobs::new(ctx) {
        smokes(&mut b, size, t, d, at);
        fire(&mut b, at(plan().fire), size, t, n);
        b.paint(p);
    }
    let low = tint(0xb3b8f0, 0.17 * n + 0.05 * d);
    band(p, all, h * 0.56, h * 0.3, h * 0.24 - t * 10.0, low);
    let low = tint(0xa8a4e0, 0.2 * n + 0.04 * d);
    band(p, all, h * 0.7, h * 0.36, h + t * 16.0, low);
    drift(p, all, t, d);
    boughs(p, all, t, d);

    // De l'ombre sous les textes, et la peur quand les loups sortent.
    let (top, mid) = (lerp(0.5, 0.3, d), lerp(0.16, 0.05, d));
    veil(p, all, |_, v| {
        let a = if v < 0.3 {
            lerp(top, mid, v / 0.3)
        } else {
            lerp(mid, 0.6, ((v - 0.72) / 0.28).max(0.0))
        };
        Color32::from_rgba_unmultiplied(8, 8, 30, (a * 255.0) as u8)
    });
    if r > 0.004 {
        let beat = (0.34 + 0.08 * (t * 1.8).sin()) * r;
        let (inner, outer) = (w.min(h) * 0.3, w.hypot(h) * 0.56);
        veil(p, all, |u, v| {
            let far = ((u - 0.5) * w).hypot((v - 0.5) * h);
            let a = ((far - inner) / (outer - inner)).clamp(0.0, 1.0) * beat;
            Color32::from_rgba_unmultiplied(150, 10, 20, (a * 255.0) as u8)
        });
    }
}

/// Les cheminées fument.
fn smokes(b: &mut Blobs, size: egui::Vec2, t: f32, d: f32, at: impl Fn([f32; 3]) -> Pos2) {
    for (i, spot) in plan().smokes.iter().enumerate() {
        let i = i as f32;
        for q in 0..7 {
            let k = (t * 0.1 + q as f32 / 7.0 + i * 0.37).fract();
            let a = (k * 7.0).min(1.0) * (1.0 - k).powf(1.4);
            let sway = (t * 0.7 + k * 5.0 + i).sin() * 0.006 * k;
            let puff = at(*spot) + vec2((0.045 * k * k + sway) * size.x, -0.15 * k * size.y);
            let ink = theme::mix(look::rgb(0x9a98c4), Color32::WHITE, d);
            let ink = ink.gamma_multiply(a * lerp(0.34, 0.6, d));
            b.add(puff, (0.006 + 0.022 * k) * size.x, 1.0, ink);
        }
    }
}

/// Le feu de la place et ses étincelles.
fn fire(b: &mut Blobs, foot: Pos2, size: egui::Vec2, t: f32, n: f32) {
    let glow = (0.42 + 0.06 * (t * 9.0).sin()) * (0.35 + 0.65 * n);
    let heart = foot - vec2(0.0, 0.02 * size.y);
    b.add(heart, 0.075 * size.x, 1.0, light(0xff7a28, glow));
    for q in 0..16 {
        let i = q as f32;
        let k = (t * 1.15 + i * 0.618).fract();
        let side = (luck(q, 5) - 0.5) * 0.026 * (1.0 - k);
        let wave = (t * 6.0 + i * 2.4).sin() * 0.003 * k;
        let ink = if k < 0.35 {
            0xffc860
        } else if k < 0.7 {
            0xff8a2c
        } else {
            0xe8401c
        };
        let place = foot + vec2((side + wave) * size.x, (0.006 - 0.075 * k) * size.y);
        let r = 0.0155 * size.x * (1.0 - k * 0.72);
        b.add(place, r, 1.35, light(ink, 0.62 * (1.0 - k).powf(0.7)));
    }
    for q in 0..9 {
        let i = q as f32;
        let k = (t * 0.32 + i * 0.271).fract();
        let side = (t * 1.3 + i * 3.0).sin() * 0.018 * k + (luck(q, 6) - 0.5) * 0.03;
        let place = foot + vec2(side * size.x, -(0.03 + 0.24 * k) * size.y);
        b.add(place, 2.6 * (1.0 - k) + 0.8, 1.0, light(0xffb050, 1.0 - k));
    }
}

/// Des lucioles la nuit, des feuilles le jour.
fn drift(p: &egui::Painter, all: Rect, t: f32, d: f32) {
    let (w, h) = (all.width(), all.height());
    if let (true, Some(mut b)) = (d < 1.0, Blobs::new(p.ctx())) {
        for q in 0..18 {
            let i = q as f32;
            let (x, y, c) = (luck(q, 7), luck(q, 8), luck(q, 9));
            let place = all.min
                + vec2(
                    (x + 0.035 * (t * (0.3 + c * 0.4) + i).sin()) * w,
                    (0.52 + 0.42 * y + 0.03 * (t * (0.5 + x * 0.5) + i * 2.0).sin()) * h,
                );
            let lit = (t * (0.7 + c) + i * 1.7).sin().max(0.0) * (1.0 - d);
            b.add(place, 9.0, 1.0, light(0xd8ff7a, 0.5 * lit));
            b.add(place, 3.0, 1.0, light(0xfbffd0, lit));
        }
        b.paint(p);
    }
    if d < 0.01 {
        return;
    }
    for q in 0..9 {
        let (x, y, c) = (luck(q, 7), luck(q, 8), luck(q, 9));
        let k = (t * (0.035 + 0.02 * c) + x).fract();
        let turn = t * (1.0 + c) + q as f32;
        let place = pos2((y + k * 0.35).fract() * w + turn.sin() * 16.0, k * h);
        let (along, across) = (vec2(turn.cos(), turn.sin()), vec2(-turn.sin(), turn.cos()));
        let thin = 1.2 + 2.4 * turn.sin().abs();
        let leaf = (0..12).map(|i| {
            let a = i as f32 / 12.0 * TAU;
            all.min + place.to_vec2() + along * a.cos() * 5.5 + across * a.sin() * thin
        });
        let ink = [0xe8803a, 0xf0b04a, 0xc85a34][q % 3];
        let ink = tint(ink, d * (5.0 * (1.0 - k)).min(1.0));
        p.add(Shape::convex_polygon(leaf.collect(), ink, Stroke::NONE));
    }
}

/// Les branches, tout près : les mêmes de chaque côté, retournées à droite.
fn boughs(p: &egui::Painter, all: Rect, t: f32, d: f32) {
    let Some(one) = parlor::image(p.ctx(), "village-devant.webp") else {
        return;
    };
    let high = all.height() * 1.04;
    let broad = high / 2.0;
    let away = (broad * 0.62 - all.width() * 0.17).max(0.0);
    let ink = theme::mix(look::rgb(0x3d4a86), look::rgb(0xe6f0dc), d);
    for side in [1.0, -1.0] {
        let shift = vec2(
            -away - 8.0 + (t * 0.55 + side).sin() * 4.0,
            -all.height() * 0.02 + (t * 0.4 + side * 2.0).sin() * 3.0,
        );
        let turn = (t * 0.5 + side).sin() * 0.006;
        let mut mesh = Mesh::with_texture(one.id());
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let (x, y) = (u * broad, v * high);
            let (x, y) = (x - y * turn + shift.x, y + x * turn + shift.y);
            let x = if side > 0.0 {
                all.left() + x
            } else {
                all.right() - x
            };
            mesh.vertices.push(Vertex {
                pos: pos2(x, all.top() + y),
                uv: pos2(u, v),
                color: ink,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(Shape::mesh(mesh));
    }
}

/// Des oiseaux le jour, des chauves-souris la nuit.
fn fliers(p: &egui::Painter, all: Rect, t: f32, d: f32, r: f32) {
    let place = |i: usize, speed: f32, size: f32, flap: f32| {
        let q = i as f32;
        let k = (t * speed * (0.8 + 0.4 * luck(i, 11)) + luck(i, 12)) % 1.3 - 0.15;
        let x = if i % 2 == 1 { 1.0 - k } else { k };
        let y = 0.08 + 0.22 * luck(i, 13) + 0.025 * (t * 0.8 + q * 3.0).sin();
        let s = size * (0.7 + 0.6 * luck(i, 14));
        let up = (t * flap + q * 2.0).sin();
        (all.min + vec2(x, y) * all.size(), s, up)
    };
    if d > 0.01 {
        let line = Stroke::new(1.8_f32, tint(0x2d4a68, d * 0.8));
        for i in 0..5 {
            let (at, s, up) = place(i, 0.022, 10.0, 6.0);
            for c in [-1.0, 1.0] {
                let wing = vec![
                    at,
                    at + vec2(c * s * 0.45, -s * 0.28 - s * 0.05 * up),
                    at + vec2(c * s, -s * 0.4 * up),
                ];
                p.add(Shape::line(wing, line));
            }
        }
    }
    let ink = tint(0x0c0a20, (1.0 - d) * (0.55 + 0.4 * r));
    if ink == Color32::TRANSPARENT {
        return;
    }
    for i in 0..4 {
        let (at, s, up) = place(i, 0.05, 13.0, 13.0);
        let mut mesh = Mesh::default();
        mesh.colored_vertex(at - vec2(0.0, s * 0.12), ink);
        mesh.colored_vertex(at + vec2(0.0, s * 0.3), ink);
        for c in [-1.0, 1.0] {
            let k = mesh.vertices.len() as u32;
            mesh.colored_vertex(at + vec2(c * s * 0.5, -s * 0.5 * up - s * 0.15), ink);
            mesh.colored_vertex(at + vec2(c * s, -s * 0.35 * up), ink);
            mesh.colored_vertex(at + vec2(c * s * 0.52, -s * 0.1 * up + s * 0.1), ink);
            mesh.add_triangle(0, k, k + 2);
            mesh.add_triangle(0, k + 2, 1);
            mesh.add_triangle(k, k + 1, k + 2);
        }
        p.add(Shape::mesh(mesh));
    }
}

// --- Les cartes ----------------------------------------------------------------------

fn rank(role: Role) -> usize {
    ROLES.iter().position(|r| *r == role).unwrap_or(0)
}

/// Une carte de la planche, quatre par rangée ; le dos vient après les rôles.
/// `turn` : de quel angle elle est tournée autour de son axe.
fn sheet(p: &egui::Painter, center: Pos2, tall: f32, n: usize, turn: f32, ink: Color32) {
    let Some(one) = parlor::image(p.ctx(), "village-roles.webp") else {
        return;
    };
    let (x, y) = ((n % 4) as f32 / 4.0, (n / 4) as f32 / 2.0);
    let mut mesh = Mesh::with_texture(one.id());
    // Assez de bandes pour que la perspective ne plie pas l'image.
    const BANDS: u32 = 12;
    for i in 0..=BANDS {
        let u = i as f32 / BANDS as f32;
        let side = (u - 0.5) * tall * CARD;
        let deep = 1.0 / (1.0 + side * turn.sin() / (tall * 2.4));
        for v in [0.0, 1.0] {
            mesh.vertices.push(Vertex {
                pos: center + vec2(side * turn.cos() * deep, (v - 0.5) * tall * deep),
                uv: pos2(x + u / 4.0, y + v / 2.0),
                color: ink,
            });
        }
        if i > 0 {
            let k = i * 2;
            mesh.add_triangle(k - 2, k, k + 1);
            mesh.add_triangle(k - 2, k + 1, k - 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// La carte d'un rôle, à cette hauteur, sans son nom.
pub fn card(p: &egui::Painter, center: Pos2, tall: f32, role: Role, ink: Color32) {
    sheet(p, center, tall, rank(role), 0.0, ink);
}

/// Le visage d'un rôle, en médaillon : une carte entière serait illisible en petit.
pub fn face(p: &egui::Painter, center: Pos2, size: f32, role: Role, ink: Color32) {
    let k = ROLES.len() as f32;
    let n = rank(role) as f32;
    let uv = Rect::from_min_max(pos2(n / k, 0.0), pos2((n + 1.0) / k, 1.0));
    let rect = Rect::from_center_size(center, egui::Vec2::splat(size));
    image(p, "village-tetes.webp", rect, uv, ink);
}

/// Une grande carte et son nom. Elle se retourne la première fois qu'on la voit.
pub fn big(p: &egui::Painter, center: Pos2, tall: f32, role: Role, name: &str) {
    const FLIP: f32 = 1.6;
    let ctx = p.ctx();
    let id = egui::Id::new(("grande carte", rank(role)));
    let k = motion::appears(ctx, id, FLIP);
    let t = if motion::calm() {
        0.0
    } else {
        pace::clock(ctx)
    };
    let sway = (t * TAU / 6.0).sin();
    let center = center - vec2(0.0, tall * 0.008 * (1.0 + sway));
    // D'abord le dos, puis elle tourne, dans un éclat de lumière.
    let (turn, grown) = k.map_or((0.0, 1.0), |k| {
        let k = gently(((k - 0.25) / 0.6).clamp(0.0, 1.0));
        (PI * (1.0 - k), 0.82 + 0.18 * k)
    });
    let tall = tall * grown;
    let size = vec2(tall * CARD, tall);
    if let Some(mut b) = Blobs::new(ctx) {
        let under = center + vec2(0.0, tall * 0.06);
        b.add(
            under,
            size.x * 0.86,
            1.3,
            Color32::from_black_alpha((150.0 * turn.cos().abs()) as u8),
        );
        if let Some(k) = k.filter(|k| *k > 0.5) {
            let k = (k - 0.5) / 0.5;
            let a = (k * PI).sin();
            b.add(
                center,
                tall * (0.5 + 0.5 * k),
                1.0,
                light(0xffd06e, a * 0.8),
            );
        }
        b.paint(p);
    }
    if turn > PI / 2.0 {
        sheet(p, center, tall, ROLES.len(), turn - PI, Color32::WHITE);
        return;
    }
    let lean = if k.is_some() { 0.0 } else { sway * 0.1 };
    sheet(p, center, tall, rank(role), turn + lean, Color32::WHITE);
    let across = (turn + lean).cos();
    if across > 0.9 && tall > 110.0 {
        let mut font = tall * 0.056;
        let room = size.x * 0.7;
        let mut text = p.layout_no_wrap(name.to_string(), theme::title_font(font), GOLD);
        if text.size().x > room {
            font *= room / text.size().x;
            text = p.layout_no_wrap(name.to_string(), theme::title_font(font), GOLD);
        }
        let at = center + vec2(0.0, tall * 0.377) - text.size() / 2.0;
        p.galley(at, text, GOLD);
    }
    // Un reflet la traverse de temps en temps.
    let k = (t / 7.0).fract() / 0.3;
    if k < 1.0 && turn == 0.0 && t > 0.0 {
        let card = Rect::from_center_size(center, size * 0.985);
        let q = p.with_clip_rect(card.intersect(p.clip_rect()));
        let x = lerp(card.left() - size.x * 0.7, card.right() + size.x * 0.7, k);
        let mut mesh = Mesh::default();
        for (i, (dx, a)) in [(-0.2, 0.0), (0.0, 0.3), (0.2, 0.0)].iter().enumerate() {
            let ink = light(0xfffae0, *a);
            let x = x + dx * size.x;
            mesh.colored_vertex(pos2(x + size.x * 0.28, card.top()), ink);
            mesh.colored_vertex(pos2(x - size.x * 0.28, card.bottom()), ink);
            if i > 0 {
                let k = i as u32 * 2;
                mesh.add_triangle(k - 2, k, k + 1);
                mesh.add_triangle(k - 2, k + 1, k - 1);
            }
        }
        q.add(Shape::mesh(mesh));
    }
}

/// Une tombe et sa bougie ; `k` : elle sort de terre.
pub fn grave(p: &egui::Painter, foot: Pos2, size: f32, k: f32) {
    let s = size * 1.02;
    let clip = Rect::from_min_max(foot - vec2(s, s * 1.2), foot + vec2(s, s * 0.04));
    let p = p.with_clip_rect(clip.intersect(p.clip_rect()));
    let y = -s * 0.97 + (1.0 - gently(k)) * s * 0.8;
    let rect = Rect::from_min_size(foot + vec2(-s / 2.0, y), egui::Vec2::splat(s));
    let ink = Color32::WHITE.gamma_multiply((k * 4.0).min(1.0));
    image(&p, "village-tombe.webp", rect, WHOLE, ink);
}

/// Trois coups de griffe sur cette carte. `k` va de 0 à 1.
pub fn claws(p: &egui::Painter, card: Rect, k: f32) {
    let come = (k / 0.14).min(1.0);
    let fade = 1.0 - ((k - 0.55) / 0.45).max(0.0);
    let ink = tint(0xe8202c, fade);
    for x in [0.18, 0.42, 0.66] {
        let (top, end) = (vec2(x + 0.14, 0.06), vec2(x - 0.06, 0.06 + 0.88 * come));
        let mut mesh = Mesh::default();
        for i in 0..=10 {
            let q = i as f32 / 10.0;
            let at = top + (end - top) * q;
            let wide = 0.045 * (q * PI).sin();
            for c in [-0.4, 1.0] {
                let spot = card.min + (at + vec2(wide * c, 0.0)) * card.size();
                mesh.colored_vertex(spot, ink);
            }
            if i > 0 {
                let k = i * 2;
                mesh.add_triangle(k - 2, k, k + 1);
                mesh.add_triangle(k - 2, k + 1, k - 1);
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

// --- Les panneaux et les boutons -----------------------------------------------------

/// Un fond aux coins ronds, dégradé de haut en bas.
pub fn slab(p: &egui::Painter, rect: Rect, round: f32, top: Color32, low: Color32) {
    const CORNER: u32 = 8;
    let round = round.min(rect.height() / 2.0);
    // Une ligne par marche des coins : sa hauteur depuis le bord, et son retrait.
    let step = |i: u32| {
        let a = i as f32 / CORNER as f32 * PI / 2.0;
        (round * (1.0 - a.sin()), round * (1.0 - a.cos()))
    };
    let above = (0..=CORNER).rev().map(step);
    let below = (0..=CORNER).map(step).map(|(y, x)| (rect.height() - y, x));
    let mut mesh = Mesh::default();
    for (i, (y, x)) in above.chain(below).enumerate() {
        let ink = blend(top, low, y / rect.height());
        let half = rect.width() / 2.0 - x;
        for c in [-1.0, 1.0] {
            mesh.colored_vertex(pos2(rect.center().x + c * half, rect.top() + y), ink);
        }
        if i > 0 {
            let k = i as u32 * 2;
            mesh.add_triangle(k - 2, k - 1, k);
            mesh.add_triangle(k - 1, k + 1, k);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// Une lueur autour d'un cadre.
pub fn glow(p: &egui::Painter, rect: Rect, round: f32, ink: Color32, spread: u8) {
    let shadow = egui::epaint::Shadow {
        offset: [0, 0],
        blur: spread,
        spread: 1,
        color: ink,
    };
    p.add(shadow.as_shape(rect, round));
}

/// L'ombre d'un panneau posé devant le village.
pub fn shade(p: &egui::Painter, rect: Rect, round: f32) {
    let shadow = egui::epaint::Shadow {
        offset: [0, 7],
        blur: 16,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(5, 4, 20, 110),
    };
    p.add(shadow.as_shape(rect, round));
}

/// Un panneau de nuit au liseré doré.
pub fn plate(p: &egui::Painter, rect: Rect, round: f32) {
    let (top, low) = (tint(0x261e4a, 0.93), tint(0x120e2a, 0.95));
    slab(p, rect, round, top, low);
    let line = Stroke::new(1.0_f32, GOLD.gamma_multiply(0.42));
    p.rect_stroke(rect, round, line, egui::StrokeKind::Inside);
}

/// Un texte sur son panneau, gardé dans la zone. Rend la hauteur prise.
pub fn note(p: &egui::Painter, at: Pos2, all: Rect, text: &str) -> f32 {
    told(p, at, all, text, theme::bold_font(14.5), Color32::WHITE)
}

/// Le même, avec la police et la couleur voulues.
pub fn told(
    p: &egui::Painter,
    at: Pos2,
    all: Rect,
    text: &str,
    font: egui::FontId,
    ink: Color32,
) -> f32 {
    let wide = (all.width() - 72.0).min(600.0);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font.clone(), ink, wide);
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let size = galley.size();
    let pad = vec2(font.size * 2.4, font.size * 1.05);
    let rect = Rect::from_center_size(at, size + pad);
    let rect = rect.translate(vec2(0.0, (size.y - font.size * 1.3).max(0.0) / 2.0));
    plate(p, rect, 12.0);
    p.galley(pos2(rect.center().x, rect.top() + pad.y / 2.0), galley, ink);
    rect.height()
}

/// Le filet doré sous un titre.
pub fn rule(p: &egui::Painter, at: Pos2, wide: f32) {
    let mut mesh = Mesh::default();
    for c in [-1.0, 1.0] {
        let k = mesh.vertices.len() as u32;
        for (x, thick, a) in [(18.0, 1.1, 1.0), (wide / 2.0, 0.4, 0.0)] {
            for s in [-1.0, 1.0] {
                mesh.colored_vertex(at + vec2(c * x, s * thick), GOLD.gamma_multiply(a));
            }
        }
        mesh.add_triangle(k, k + 1, k + 3);
        mesh.add_triangle(k, k + 3, k + 2);
    }
    p.add(Shape::mesh(mesh));
    for (x, r) in [(0.0, 6.0), (-12.0, 2.7), (12.0, 2.7)] {
        let c = at + vec2(x, 0.0);
        let diamond = [vec2(0.0, -r), vec2(r, 0.0), vec2(0.0, r), vec2(-r, 0.0)];
        let points = diamond.iter().map(|d| c + *d).collect();
        p.add(Shape::convex_polygon(points, GOLD, Stroke::NONE));
    }
}

/// Des rayons qui tournent derrière un titre de victoire.
pub fn rays(p: &egui::Painter, at: Pos2, r: f32, ink: u32) {
    let t = if motion::calm() {
        0.0
    } else {
        pace::clock(p.ctx())
    };
    let mut mesh = Mesh::default();
    for i in 0..16 {
        let a = i as f32 / 16.0 * TAU + t * TAU / 60.0;
        let k = mesh.vertices.len() as u32;
        mesh.colored_vertex(at, light(ink, 0.24));
        for c in [-0.08, 0.08] {
            mesh.colored_vertex(at + egui::Vec2::angled(a + c) * r, Color32::TRANSPARENT);
        }
        mesh.add_triangle(k, k + 1, k + 2);
    }
    p.add(Shape::mesh(mesh));
}

/// Un bouton du village : doré pour ce qui compte, sinon de nuit.
pub fn button(ui: &mut egui::Ui, text: &str, main: bool, on: bool) -> egui::Response {
    let size = vec2(ui.available_width(), 48.0);
    let on = on && ui.is_enabled();
    let sense = if on {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, text));
    let hot = if on { motion::hover(ui, &r) } else { 0.0 };
    let painted = motion::painted(ui);
    let p = ui.painter();
    shade(p, rect, 14.0);
    let mix = |a, b| theme::mix(look::rgb(a), look::rgb(b), hot);
    let (top, low, line, ink) = if !on {
        (
            tint(0x3a325c, 0.92),
            tint(0x221c3e, 0.94),
            GOLD.gamma_multiply(0.24),
            look::rgb(0xffe9bd).gamma_multiply(0.62),
        )
    } else if main {
        (
            mix(0xffe39a, 0xfff0ba),
            mix(0xdd8a26, 0xec9c34),
            look::rgb(0xa8611a),
            look::rgb(0x3a1c06),
        )
    } else {
        (
            mix(0x423674, 0x5c4c9a),
            mix(0x201944, 0x302660),
            GOLD.gamma_multiply(0.55),
            look::rgb(0xffe9bd),
        )
    };
    slab(p, rect, 14.0, top, low);
    p.rect_stroke(
        rect,
        14.0,
        Stroke::new(1.5_f32, line),
        egui::StrokeKind::Inside,
    );
    if main && on {
        let (y, x) = (rect.top() + 2.2, rect.x_range().shrink(12.0));
        p.hline(x, y, Stroke::new(1.4_f32, Color32::from_white_alpha(150)));
    }
    if r.has_focus() {
        let line = Stroke::new(2.0_f32, Color32::WHITE);
        p.rect_stroke(rect.expand(3.0), 16.0, line, egui::StrokeKind::Inside);
    }
    let room = rect.width() - 18.0;
    let laid = super::emoji::fit(ui, text, &theme::title_font(18.5), ink, room);
    let at = rect.center() - laid.galley.size() / 2.0;
    p.galley(at, laid.galley.clone(), ink);
    laid.paint(ui, at);
    motion::press(ui, &r, painted, 0.04);
    if on {
        r.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        r
    }
}

/// Le village en petit, et trois cartes en éventail : la vignette du jeu.
pub fn art(p: &egui::Painter, rect: Rect) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 20.0, look::rgb(0x0b1030));
    parlor::cover(p, rect, 20.0, "village-mini.webp", Color32::from_gray(225));
    let h = rect.height();
    for (x, y, tall, turn, role) in [
        (-0.5, 0.1, 0.8, -0.19, Role::Seer),
        (0.5, 0.1, 0.8, 0.19, Role::Witch),
        (0.0, 0.0, 0.94, 0.0, Role::Wolf),
    ] {
        fan(p, rect.center() + vec2(x, y) * h, tall * h, turn, role);
    }
}

/// Une carte penchée, comme tenue en main.
fn fan(p: &egui::Painter, center: Pos2, tall: f32, turn: f32, role: Role) {
    let Some(one) = parlor::image(p.ctx(), "village-roles.webp") else {
        return;
    };
    let n = rank(role);
    let (x, y) = ((n % 4) as f32 / 4.0, (n / 4) as f32 / 2.0);
    let uv = Rect::from_min_size(pos2(x, y), vec2(0.25, 0.5));
    let mut mesh = Mesh::with_texture(one.id());
    let card = Rect::from_center_size(center, vec2(tall * CARD, tall));
    mesh.add_rect_with_uv(card, uv, Color32::WHITE);
    mesh.rotate(egui::emath::Rot2::from_angle(turn), center);
    p.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une image illisible ne se verrait qu'en pleine partie.
    #[test]
    fn every_village_picture_opens() {
        for name in PIECES.iter().chain(&["village-mini.webp"]) {
            let data = scenes::game(name).unwrap_or_else(|| panic!("{name} manque"));
            let image = image::load_from_memory(data);
            let image = image.unwrap_or_else(|e| panic!("{name} : {e}"));
            assert!(image.width().max(image.height()) <= 4096, "{name}");
        }
        assert!(!plan().smokes.is_empty());
    }
}

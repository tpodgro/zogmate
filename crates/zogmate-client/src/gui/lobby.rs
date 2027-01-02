//! Le lobby : la bande autour du feu, dans le lieu du canal et à l'heure qu'il
//! est. Le décor est une image préparée d'avance ; les flammes, le feu et les
//! lueurs se dessinent par-dessus, au rythme des voix.

use super::flame::{self, Flame, Form, Gaze, Mood, Now, Pose};
use super::gum::Gum;
use super::i18n::tr;
use super::parlor::Slot;
use super::perch::Head;
use super::sea::Sea;
use super::startle::{self, Startle};
use super::theme::{self, INK, ORANGE, bold_font, mix};
use super::tools::Art;
use super::tour::{self, Spot};
use super::{
    Action, App, ChatTab, ServerView, Settings, form, icons, journey, look, pace, pick, profile,
    stand, user_menu,
};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, epaint::Vertex, pos2, vec2};
use fast_image_resize as fir;
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{LazyLock, OnceLock};
use std::time::{Duration, Instant};
use zogmate_client::audio;
use zogmate_proto::{ChannelId, ClientId, PLACES};
use zogmate_server::scenes;

pub mod behind;

/// Noms des lieux, dans l'ordre du protocole (le premier porte le numéro 1).
pub const NAMES: [(&str, &str); PLACES as usize] = [
    ("salon", "Salon"),
    ("toit", "Toit"),
    ("plage", "Plage"),
    ("chalet", "Chalet"),
    ("crete", "Crête"),
    ("arcade", "Arcade"),
    ("desert", "Désert"),
    ("jardin", "Jardin"),
    ("cabane", "Cabane"),
    ("orbite", "Orbite"),
    ("ocean", "Sous l'océan"),
];

/// Où sont les places et le feu, en parts de l'image.
#[derive(serde::Deserialize)]
struct Plan {
    #[serde(rename = "sieges")]
    seats: Vec<[f32; 3]>,
    /// Où vont les coussins quand le cercle s'agrandit, pour six puis dix-huit
    /// personnes autour de moi (`tools/gen-cercle.py`).
    #[serde(rename = "foule")]
    wide: [Vec<[f32; 3]>; 2],
    /// Pied du feu, et une unité de la scène à cet endroit.
    #[serde(rename = "feu")]
    fire: [f32; 3],
    /// Le rond du foyer autour de ce pied, en unités de la scène : sa demi-largeur,
    /// puis jusqu'où il va vers le fond et vers l'avant. Le feu le remplit.
    #[serde(rename = "foyer", default = "stones")]
    bed: [f32; 3],
    /// Taille de l'image par rapport au cadre : ce qui dépasse se découvre
    /// quand la vue bouge.
    #[serde(rename = "marge", default = "one")]
    margin: f32,
    /// Ampoules des guirlandes, et tasses qui fument.
    #[serde(rename = "ampoules", default)]
    bulbs: Vec<[f32; 2]>,
    #[serde(rename = "vapeurs", default)]
    steams: Vec<[f32; 2]>,
    /// Ce qui flotte dans l'air : neige, pétales, lucioles ou poussière.
    #[serde(rename = "air", default)]
    air: String,
    /// Un lieu dans l'espace n'a ni nuages ni oiseaux.
    #[serde(rename = "espace", default)]
    space: bool,
    /// Un lieu au fond de l'eau : ce qui nage derrière ses vitres.
    #[serde(rename = "mer", default)]
    sea: Option<Sea>,
    /// Cadre du lointain : gauche, haut, droite et bas.
    #[serde(rename = "loin", default)]
    far: [f32; 4],
    /// Une grille de proximités sur l'image, de 0 (au fond) à 1 (tout près).
    #[serde(rename = "grille", default)]
    grid: [usize; 2],
    #[serde(rename = "proche", default)]
    near: Vec<f32>,
    /// Où le banc cache les pieds de l'écran, de gauche à droite du cadre.
    #[serde(rename = "pied", default)]
    bench: Vec<f32>,
}

fn one() -> f32 {
    1.0
}

/// Le cercle de pierres de la plupart des lieux.
fn stones() -> [f32; 3] {
    [0.93, 0.42, 0.34]
}

impl Plan {
    /// Plus il y a de monde, plus le cercle s'agrandit : de 0, les places du
    /// décor, à 1 pour six personnes autour de moi, puis 2 quand le banc est
    /// plein. Dans une zone étroite, il s'arrête au bord. `shown` : la part du
    /// cadre qu'on voit en largeur. Même règle que `crowdOf` dans `lobby.js`.
    fn crowd(&self, others: usize, shown: f32) -> f32 {
        let others = others as f32;
        let part = |from: f32, over: f32| ((others - from) / over).clamp(0.0, 1.0);
        let (near, far) = (0.5 - self.seats[2][0], 0.5 - self.wide[0][2][0]);
        let room = (shown / 2.0 - 0.045 - near) / (far - near);
        (part(2.0, 4.0) + part(8.0, 10.0)) * room.clamp(0.0, 1.0)
    }

    /// Une place, dans un cercle agrandi de `crowd`.
    fn seat(&self, i: usize, crowd: f32) -> [f32; 3] {
        let base = self.seats[i];
        let (Some(one), Some(two)) = (self.wide[0].get(i), self.wide[1].get(i)) else {
            return base;
        };
        let (from, to, k) = match crowd < 1.0 {
            true => (&base, one, crowd),
            false => (one, two, crowd - 1.0),
        };
        std::array::from_fn(|n| egui::lerp(from[n]..=to[n], k))
    }

    /// Hauteur du banc à cet endroit du cadre, vu d'en face.
    fn bench(&self, x: f32) -> f32 {
        let Some(last) = self.bench.len().checked_sub(1).filter(|n| *n > 0) else {
            return 0.5;
        };
        let at = x.clamp(0.0, 0.9999) * last as f32;
        let (i, k) = (at as usize, at.fract());
        self.bench[i] * (1.0 - k) + self.bench[i + 1] * k
    }

    /// Proximité d'un point du cadre. Sans relevé, le bas est plus près.
    fn near(&self, x: f32, y: f32) -> f32 {
        let [w, h] = self.grid;
        if w == 0 || self.near.len() != (w + 1) * (h + 1) {
            return ((y - 0.2) / 0.8).clamp(0.0, 1.0);
        }
        let at = |v: f32, n: usize| {
            let v = ((v - 0.5) / self.margin + 0.5).clamp(0.0, 0.9999) * n as f32;
            (v as usize, v.fract())
        };
        let ((i, a), (j, b)) = (at(x, w), at(y, h));
        let v = |i: usize, j: usize| self.near[j * (w + 1) + i];
        let top = v(i, j) * (1.0 - a) + v(i + 1, j) * a;
        let low = v(i, j + 1) * (1.0 - a) + v(i + 1, j + 1) * a;
        top * (1.0 - b) + low * b
    }
}

fn plan(place: u8) -> &'static Plan {
    static PLANS: OnceLock<Vec<Plan>> = OnceLock::new();
    let all = PLANS.get_or_init(|| {
        let mut read: HashMap<String, Plan> =
            serde_json::from_str(scenes::PLAN).unwrap_or_default();
        NAMES.iter().filter_map(|(n, _)| read.remove(*n)).collect()
    });
    &all[usize::from(place.clamp(1, PLACES)) - 1]
}

/// Ma place, devant le feu et de dos.
const MINE: usize = 8;
/// Largeur sur hauteur des images.
const RATIO: f32 = 1.5;
/// Au plus une taille d'écran envoyée dans ce délai pendant qu'on tire un coin.
const PACE: Duration = Duration::from_millis(60);
/// Le temps que la dernière revienne du serveur, la mienne passe devant.
const HELD: Duration = Duration::from_secs(1);
/// Part de l'image toujours visible en hauteur : l'écran, et mon nom.
const TOP: f32 = 0.13;
const BOTTOM: f32 = 0.86;
/// Les deux images à mélanger pour cette heure, et la part de la seconde.
fn light(hour: f32) -> (usize, usize, f32) {
    const NIGHT: usize = 3;
    let steps = [
        (5.2, NIGHT),
        (7.2, 0),
        (10.5, 1),
        (16.5, 1),
        (19.8, 2),
        (21.5, NIGHT),
    ];
    for w in steps.windows(2) {
        let ((from, a), (to, b)) = (w[0], w[1]);
        if (from..to).contains(&hour) {
            // Par seizièmes : on ne refait pas l'image à chaque minute.
            let k = ((hour - from) / (to - from) * 16.0).round() / 16.0;
            return (a, b, if a == b { 0.0 } else { k });
        }
    }
    (NIGHT, NIGHT, 0.0)
}

/// Part de nuit, de 0 à 1.
fn darkness(hour: f32) -> f32 {
    const DARK: [f32; 4] = [0.45, 0.0, 0.55, 1.0];
    let (a, b, k) = light(hour);
    DARK[a] + (DARK[b] - DARK[a]) * k
}

/// Ce qu'il faut préparer : le lieu, sa lumière et la largeur utile.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Want {
    place: u8,
    light: (usize, usize, f32),
    width: u32,
}

struct Scene {
    want: Want,
    /// Couleur moyenne du décor autour de chaque place, de 0 à 1.
    tones: Vec<[f32; 3]>,
    ground: egui::TextureHandle,
    /// Les coussins, sans le vide autour, et la part de l'image qu'ils couvrent.
    seats: (egui::TextureHandle, Rect),
    /// Ce qu'on voit au loin, et la lumière du feu.
    far: Option<egui::TextureHandle>,
    glow: Option<egui::TextureHandle>,
    /// Les bêtes qui nagent autour, s'il y en a.
    beasts: Vec<egui::TextureHandle>,
    /// Ce qui passe devant l'écran : préparé au premier partage.
    front: Slot<egui::TextureHandle>,
}

/// Couleur moyenne de l'image autour d'une place : le dossier du siège, le sol
/// et ce qu'on voit derrière.
fn tone(image: &egui::ColorImage, [x, y, size]: [f32; 3]) -> [f32; 3] {
    let [w, h] = image.size;
    let (cx, cy) = (x * w as f32, (y - size * 0.6) * h as f32);
    let far = size * w as f32 * 1.1;
    let (mut sum, mut n) = ([0.0f32; 3], 0.0f32);
    for j in 0..12 {
        for i in 0..12 {
            let at = |k: i32| (k as f32 / 11.0 * 2.0 - 1.0) * far;
            let (px, py) = (cx + at(i), cy + at(j));
            if px < 0.0 || py < 0.0 || px >= w as f32 || py >= h as f32 {
                continue;
            }
            let c = image.pixels[py as usize * w + px as usize];
            for (s, v) in sum.iter_mut().zip([c.r(), c.g(), c.b()]) {
                *s += f32::from(v) / 255.0;
            }
            n += 1.0;
        }
    }
    sum.map(|s| if n > 0.0 { s / n } else { 0.6 })
}

/// Une image du lieu dans la lumière voulue, à la taille utile. `layer` : voir
/// `scenes::layer`.
fn picture(want: Want, layer: usize) -> Option<image::RgbaImage> {
    let place = usize::from(want.place.clamp(1, PLACES)) - 1;
    let (a, b, k) = want.light;
    let open = |hour: usize| {
        let all = image::load_from_memory(scenes::layer(place, hour, layer)?).ok()?;
        let all = all.into_rgba8();
        if layer < 2 && want.width < all.width() {
            return shrunk(&all, want.width, (want.width as f32 / RATIO) as u32);
        }
        Some(all)
    };
    let mut one = open(a)?;
    if k > 0.0 {
        let two = open(b)?;
        let part = (k * 256.0) as u32;
        for (x, y) in one.iter_mut().zip(two.iter()) {
            *x = ((u32::from(*x) * (256 - part) + u32::from(*y) * part) >> 8) as u8;
        }
    }
    Some(one)
}

/// Une image réduite à cette taille. Le vide ne déteint pas sur ce qu'il borde.
fn shrunk(all: &image::RgbaImage, wide: u32, high: u32) -> Option<image::RgbaImage> {
    let kind = fir::PixelType::U8x4;
    let from = fir::images::ImageRef::new(all.width(), all.height(), all.as_raw(), kind).ok()?;
    let mut to = fir::images::Image::new(wide, high, kind);
    let filter = fir::ResizeAlg::Convolution(fir::FilterType::Bilinear);
    let options = fir::ResizeOptions::new().resize_alg(filter);
    let mut resizer = fir::Resizer::new();
    resizer.resize(&from, &mut to, &options).ok()?;
    image::RgbaImage::from_raw(wide, high, to.into_vec())
}

fn size_of(all: &image::RgbaImage) -> [usize; 2] {
    [all.width() as usize, all.height() as usize]
}

/// L'image sans le vide qui l'entoure, et la part de l'image d'origine qui reste. Un
/// point de vide borde le tout : au-delà, on ne voit toujours rien.
fn trimmed(all: &image::RgbaImage) -> (egui::ColorImage, Rect) {
    let [wide, high] = size_of(all);
    let rows = || all.as_raw().as_chunks::<4>().0.chunks_exact(wide);
    let seen = |p: &[u8; 4]| p[3] > 0;
    let (mut left, mut right, mut top, mut bottom) = (wide, 0, high, 0);
    for (y, row) in rows().enumerate() {
        if let Some(x) = row.iter().position(seen) {
            left = left.min(x);
            right = right.max(row.iter().rposition(seen).unwrap_or(x) + 1);
            top = top.min(y);
            bottom = y + 1;
        }
    }
    if left >= right {
        (left, right, top, bottom) = (0, 1, 0, 1);
    }
    let (left, right) = (left.saturating_sub(1), (right + 1).min(wide));
    let (top, bottom) = (top.saturating_sub(1), (bottom + 1).min(high));
    let color = |[r, g, b, a]: &[u8; 4]| Color32::from_rgba_unmultiplied(*r, *g, *b, *a);
    let kept = rows().take(bottom).skip(top);
    let pixels = kept.flat_map(|row| row[left..right].iter().map(color));
    let image = egui::ColorImage::new([right - left, bottom - top], pixels.collect());
    let part = |x: usize, y: usize| pos2(x as f32 / wide as f32, y as f32 / high as f32);
    (
        image,
        Rect::from_min_max(part(left, top), part(right, bottom)),
    )
}

fn load(ctx: &egui::Context, image: egui::ColorImage) -> egui::TextureHandle {
    ctx.load_texture("lieu", image, egui::TextureOptions::LINEAR)
}

fn bake(ctx: &egui::Context, want: Want) -> Option<Scene> {
    let plan = plan(want.place);
    let whole = |layer: usize| {
        let all = picture(want, layer)?;
        Some(egui::ColorImage::from_rgba_unmultiplied(
            size_of(&all),
            &all,
        ))
    };
    let ground = whole(0)?;
    let inside = |v: f32| (v - 0.5) / plan.margin + 0.5;
    let seats = plan.seats.iter();
    let seats = seats.map(|[x, y, size]| [inside(*x), inside(*y), size / plan.margin]);
    let tones = seats.map(|s| tone(&ground, s)).collect();
    let ground = load(ctx, ground);
    let (seats, part) = trimmed(&picture(want, 1)?);
    let glow = picture(want, 3).map(|all| {
        // Une lumière s'ajoute à ce qu'elle éclaire : elle ne cache rien.
        let light =
            |p: &image::Rgba<u8>| Color32::from_rgba_premultiplied(p.0[0], p.0[1], p.0[2], 0);
        egui::ColorImage::new(size_of(&all), all.pixels().map(light).collect())
    });
    let beasts = plan.sea.as_ref().and_then(|sea| {
        let all = image::load_from_memory(scenes::beasts(want.place)?).ok()?;
        let pages = sea.tinted(all.into_rgba8(), want.light);
        Some(pages.into_iter().map(|page| load(ctx, page)).collect())
    });
    let beasts = beasts.unwrap_or_default();
    Some(Scene {
        want,
        tones,
        ground,
        seats: (load(ctx, seats), part),
        far: whole(2).map(|image| load(ctx, image)),
        glow: glow.map(|image| load(ctx, image)),
        beasts,
        front: Slot::Empty,
    })
}

/// Part de l'image que couvre le masque de ce qui passe devant l'écran.
const FRONT_OF: Rect = Rect {
    min: pos2(0.1, 0.28),
    max: pos2(0.9, 0.64),
};

/// Le banc, les coussins et les plantes, détourés dans le décor : ils se
/// repeignent par-dessus les pieds de l'écran.
fn front(want: Want) -> Option<egui::ColorImage> {
    let mask = image::load_from_memory(scenes::front(want.place)?).ok()?;
    let ground = picture(want, 0)?;
    let [w, h] = size_of(&ground).map(|v| v as f32);
    let (x0, y0) = ((FRONT_OF.left() * w) as u32, (FRONT_OF.top() * h) as u32);
    let size = [
        (FRONT_OF.width() * w) as usize,
        (FRONT_OF.height() * h) as usize,
    ];
    let filter = image::imageops::FilterType::Triangle;
    let mask = mask.resize_exact(size[0] as u32, size[1] as u32, filter);
    let mask = mask.to_luma8();
    let pixels = mask.enumerate_pixels().map(|(x, y, k)| {
        let [r, g, b, a] = ground.get_pixel(x0 + x, y0 + y).0;
        Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply_u8(k.0[0])
    });
    Some(egui::ColorImage::new(size, pixels.collect()))
}

/// Où se pose l'image dans la zone à remplir.
#[derive(Clone, Copy)]
struct View {
    /// Coin haut gauche et largeur du cadre, en points.
    origin: Pos2,
    width: f32,
    /// Où l'on regarde : ce que le fond, puis le tout premier plan, se
    /// déplacent en plus, en points.
    pan: egui::Vec2,
    plan: &'static Plan,
}

/// Part du déplacement que suivent le lointain, le fond de la pièce et ce qui
/// est tout près : la scène a ainsi de la profondeur.
const FAR: f32 = 0.35;
const BACK: f32 = 0.72;
const FRONT: f32 = 1.3;
/// Ce que la souris fait tourner la vue : à peine, pour ne pas gêner.
const SWAY: f32 = 0.06;

impl View {
    /// L'image couvre toute la zone, en gardant l'écran et le premier rang.
    /// `up` va de 0 à 1 quand on regarde un partage : la vue monte, pour lui
    /// laisser le plus de place possible au-dessus de la bande.
    /// `look` dit où l'on regarde, de -1 à 1 : la vue glisse de ce côté.
    /// `foot` : ce qu'il faut de place sous ma flamme.
    fn cover(area: Rect, foot: f32, up: f32, look: egui::Vec2, plan: &'static Plan) -> Self {
        let width = area.width().max(area.height() * RATIO);
        let size = vec2(width, width / RATIO);
        let hidden = size.y - area.height();
        let middle = (TOP + BOTTOM) / 2.0 * size.y - area.height() / 2.0;
        // Dans une fenêtre très large, mon nom passe avant le ciel.
        let low = plan.seats[MINE][1] / RATIO * width + foot - area.height();
        // Au besoin, on prend sur la marge de l'image.
        let more = size * (plan.margin - 1.0) / 2.0;
        let most = hidden.max(0.0) + more.y * 0.7;
        let top = (middle * (1.0 - up)).clamp(0.0, hidden.max(0.0));
        let top = top.max(low.min(most));
        let left = (size.x - area.width()) / 2.0;
        // Ce qu'on peut découvrir de chaque côté : ce que la fenêtre coupe, et
        // la marge de l'image. Tout près, on se déplace un peu plus vite.
        let room = |hidden: f32, more: f32, most: f32| {
            ((hidden + more) / FRONT - 0.5).clamp(0.0, most * width)
        };
        let x = -look.x * room(left, more.x, 0.13);
        let y = if look.y < 0.0 {
            -look.y * room(top, more.y, 0.06)
        } else {
            -look.y * room(hidden - top, more.y, 0.04)
        };
        Self {
            origin: area.min - vec2(left, top),
            width,
            pan: vec2(x, y),
            plan,
        }
    }

    /// Du haut de la scène au bas de l'écran : au-dessus des flammes du fond,
    /// et du banc.
    fn floor(&self) -> f32 {
        let crown = |[x, y, size]: &[f32; 3]| self.at(*x, *y).y - size * self.width * 0.86;
        let crowns = self.plan.seats[..MINE].iter().map(crown);
        let bench = self.at(0.5, self.plan.bench(0.5)).y;
        crowns.fold(bench, f32::min) - super::stand::FRAME
    }

    /// Un point du cadre, là où la vue le met.
    fn at(&self, x: f32, y: f32) -> Pos2 {
        let near = self.plan.near(x, y);
        self.flat(x, y) + self.pan * (BACK + (FRONT - BACK) * near)
    }

    fn flat(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y / RATIO) * self.width
    }

    /// Le point de l'image que montre ce point du cadre.
    fn uv(&self, x: f32, y: f32) -> Pos2 {
        let inside = |v: f32| (v - 0.5) / self.plan.margin + 0.5;
        pos2(inside(x), inside(y))
    }

    /// Ce qui passe devant l'écran, exactement à sa place dans le décor.
    fn front(&self, texture: egui::TextureId) -> Mesh {
        let mut mesh = self.ground(texture, Color32::WHITE);
        for v in &mut mesh.vertices {
            v.uv = ((v.uv - FRONT_OF.min) / FRONT_OF.size()).to_pos2();
        }
        mesh
    }

    /// L'image du décor, dont chaque plan glisse à sa vitesse.
    fn ground(&self, texture: egui::TextureId, tint: Color32) -> Mesh {
        self.ground_in(texture, tint, (36, 24))
    }

    /// La même, découpée en autant de cases qu'on veut.
    fn ground_in(&self, texture: egui::TextureId, tint: Color32, (wide, high): (u32, u32)) -> Mesh {
        let mut mesh = grid(texture, wide, high);
        let side = |i: u32, n: u32| (i as f32 / n as f32 - 0.5) * self.plan.margin + 0.5;
        for j in 0..=high {
            for i in 0..=wide {
                let (x, y) = (side(i, wide), side(j, high));
                mesh.vertices.push(Vertex {
                    pos: self.at(x, y),
                    uv: self.uv(x, y),
                    color: tint,
                });
            }
        }
        for j in 0..high {
            for i in 0..wide {
                let a = j * (wide + 1) + i;
                let b = a + wide + 1;
                mesh.add_triangle(a, a + 1, b);
                mesh.add_triangle(b, a + 1, b + 1);
            }
        }
        mesh
    }
}

/// Une personne du lobby, d'une image à l'autre.
struct Person {
    seat: usize,
    form: Form,
    shape: u8,
    skin: Vec<u8>,
    /// Est-elle encore là ? Sinon sa flamme s'éteint.
    gone: bool,
    life: f32,
    level: f32,
    smooth: f32,
    spoke: Option<Instant>,
    near: f32,
    pose: Pose,
    gaze: egui::Vec2,
    aim: f32,
    lean: f32,
    /// Prochain clignement, en secondes.
    blink: f32,
    /// Pour moi : de dos à 0, de face à 1.
    turn: f32,
    cry: Cry,
    gum: Gum,
    /// Sa place dans le décor, puis là où le cercle agrandi la met.
    base: Option<[f32; 3]>,
    at: Option<[f32; 3]>,
    /// Son nom : 0 sous elle, 1 au-dessus, 2 un cran plus haut. Où il va, et où
    /// il en est.
    up: Option<u8>,
    raise: f32,
    /// Dernier état connu, pour finir de la dessiner quand elle part.
    name: String,
    color: Color32,
    mood: Mood,
    /// On entend sa voix, quelle que soit son humeur.
    talking: bool,
    /// Lumière du lieu à sa place, d'une image à l'autre.
    tone: Option<[f32; 3]>,
    bubble: Option<Said>,
    /// Là où sa flamme vient d'être peinte.
    body: Option<Rect>,
}

/// Ce qu'on vient d'écrire, au-dessus de la flamme.
struct Said {
    text: String,
    at: Instant,
    /// Le numéro du message, pour y aller d'un clic.
    id: u64,
}

impl Person {
    /// Son dernier message, un instant au-dessus de la flamme. Rend sa place tant
    /// qu'il se montre, et son numéro. `lift` : ce que prend son nom, au-dessus.
    fn speech(
        &mut self,
        painter: &egui::Painter,
        area: Rect,
        foot: Pos2,
        size: f32,
        lift: f32,
    ) -> Option<(Rect, u64)> {
        self.bubble
            .take_if(|said| said.at.elapsed().as_secs_f32() > 4.5);
        let said = self.bubble.as_ref()?;
        let galley =
            painter.layout_no_wrap(said.text.clone(), egui::FontId::proportional(14.0), INK);
        let half = galley.size().x / 2.0 + 12.0;
        let x = within(foot.x, half + 8.0, area);
        let y = (foot.y - size * 1.05 - 20.0 - lift).max(area.top() + 24.0);
        let spot = Rect::from_center_size(pos2(x, y), vec2(half * 2.0, 30.0));
        painter.rect_filled(spot, 15.0, Color32::from_rgb(0xf4, 0xf4, 0xf6));
        painter.galley(spot.center() - galley.size() / 2.0, galley, INK);
        Some((spot, said.id))
    }
}

/// Reconnaît un cri : une voix très forte, ou bien plus forte que d'habitude
/// chez cette personne, car chacun a son micro et son volume.
struct Cry {
    /// Force habituelle de sa voix.
    usual: f32,
    /// Force lissée : un claquement de doigts n'est pas un cri.
    held: f32,
    /// Le cri, de 0 à 1.
    now: f32,
}

impl Default for Cry {
    fn default() -> Self {
        Self {
            usual: 0.58,
            held: 0.0,
            now: 0.0,
        }
    }
}

impl Cry {
    fn hear(&mut self, voice: Option<f32>, dt: f32) {
        ease(&mut self.held, voice.unwrap_or(0.0), 11.0, dt);
        let sure = (self.held - 0.82) / 0.07;
        let rare = ((self.held - self.usual - 0.18) / 0.10).min((self.held - 0.50) / 0.08);
        let goal = sure.max(rare).clamp(0.0, 1.0);
        let quick = if goal > self.now { 14.0 } else { 3.2 };
        ease(&mut self.now, goal, quick, dt);
        // L'habitude s'apprend lentement, et presque pas pendant un cri.
        if let Some(level) = voice.filter(|l| *l > 0.15) {
            let slow = 0.22 * (1.0 - 0.9 * goal);
            ease(&mut self.usual, level.clamp(0.2, 0.8), slow, dt);
        }
    }
}

/// Le lobby est plein : la personne n'a pas de place.
const NOWHERE: usize = usize::MAX;

/// Une place pour chacun, jamais deux personnes sur la même.
///
/// `before` donne la place de chacun à l'image d'avant, et s'il était déjà
/// parti. Qui est assis le reste ; un arrivant évite aussi, tant qu'il peut, la
/// place d'une flamme qui s'éteint.
fn seating(
    before: &HashMap<ClientId, (usize, bool)>,
    here: &[ClientId],
    me: ClientId,
    count: usize,
) -> HashMap<ClientId, usize> {
    let mut seats = HashMap::new();
    let mut taken = HashSet::from([MINE]);
    if here.contains(&me) {
        seats.insert(me, MINE);
    }
    // Ceux qui sont restés passent avant ceux qui reviennent.
    for back in [false, true] {
        for id in here {
            if let Some(&(seat, gone)) = before.get(id)
                && gone == back
                && seat < count
                && !seats.contains_key(id)
                && taken.insert(seat)
            {
                seats.insert(*id, seat);
            }
        }
    }
    let leaving = before.iter().filter(|(id, _)| !here.contains(id));
    let leaving: HashSet<usize> = leaving.map(|(_, (seat, _))| *seat).collect();
    for id in here {
        if seats.contains_key(id) {
            continue;
        }
        let free = |s: &usize| !taken.contains(s);
        let quiet = (0..count).find(|s| free(s) && !leaving.contains(s));
        let seat = quiet.or_else(|| (0..count).find(free)).unwrap_or(NOWHERE);
        taken.insert(seat);
        seats.insert(*id, seat);
    }
    seats
}

/// Le panneau de droite quand il montre les réglages de la scène.
pub const SCENE_TAB: u8 = 3;

#[derive(Default)]
pub struct Lobby {
    /// Images des lieux, dans les réglages de la scène.
    pub(super) minis: Option<Vec<Option<egui::TextureHandle>>>,
    /// Le lieu qu'on y choisit est pour tout le canal.
    for_all: bool,
    /// Taille montrée de l'écran, qui rejoint en douceur celle qu'il doit avoir.
    screen: Option<f32>,
    /// Quand j'ai tiré un coin de l'écran : ma taille passe alors avant celle
    /// qui revient du serveur.
    sized: Option<Instant>,
    /// Ce que j'en ai dit aux autres, et quand.
    told: Option<(u8, Instant)>,
    solids: super::solid::Solids,
    /// Où l'on regarde, de -1 à 1, et ce qu'on a tourné en faisant glisser.
    look: egui::Vec2,
    dragged: egui::Vec2,
    /// J'ai cliqué sur ma flamme : elle me fait face.
    facing: bool,
    channel: Option<ChannelId>,
    people: HashMap<ClientId, Person>,
    /// Qui s'est fait poker, et quand.
    /// Qui vient de se faire poker, avec quelle animation, et quand.
    poked: HashMap<ClientId, (u8, Instant)>,
    scene: Option<Scene>,
    before: Option<(Scene, Instant)>,
    coming: Option<(Want, Receiver<Option<Scene>>)>,
    fire: f32,
    /// De combien le cercle s'est agrandi.
    crowd: Option<f32>,
    quiet: f32,
    /// Qui l'on regarde, et depuis quand.
    heard: Option<(ClientId, Instant)>,
    /// Les alertes montrées au-dessus d'une flamme, à cette image.
    pub(super) perched: Vec<super::alerts::Key>,
    /// Heure choisie à la main, sinon celle de l'ordinateur.
    pub hour: Option<f32>,
    last: Option<Instant>,
}

/// Du pied d'une flamme au milieu de son nom : il passe sous ce qui pend de sa
/// tenue. Même règle que `plateDrop` dans `lobby.js`.
fn plate_drop(form: &Form, size: f32, sag: f32) -> f32 {
    21.0 + size * form.hang(sag).max(0.06)
}

/// Approche une valeur de son but ; `rate` par seconde, quelle que soit la
/// cadence des images.
fn ease(v: &mut f32, to: f32, rate: f32, dt: f32) {
    *v += (to - *v) * (1.0 - (-dt * rate).exp());
}

/// Hasard stable, de 0 à 1.
fn chance(seed: u32) -> f32 {
    let x = seed.wrapping_mul(2654435761) ^ 0x9e37_79b9;
    ((x ^ (x >> 15)).wrapping_mul(2246822519) >> 8) as f32 / (1 << 24) as f32
}

impl Lobby {
    /// Un message écrit dans ce canal passe un instant au-dessus de la flamme.
    pub fn say(&mut self, who: ClientId, text: &str, id: u64) {
        if let Some(p) = self.people.get_mut(&who) {
            let mut short: String = text.lines().next().unwrap_or("").chars().take(48).collect();
            if short.len() < text.trim_end().len() {
                short.push('…');
            }
            if !short.trim().is_empty() {
                p.bubble = Some(Said {
                    text: short,
                    at: Instant::now(),
                    id,
                });
            }
        }
    }

    /// Là où cette flamme vient d'être peinte.
    pub fn body_of(&self, who: ClientId) -> Option<Rect> {
        self.people.get(&who)?.body
    }

    /// Un poke : la flamme s'anime, dans la scène comme dans les listes.
    pub fn poke(&mut self, who: ClientId, style: u8) {
        (self.poked).retain(|_, (style, at)| at.elapsed() < startle::length(*style));
        self.poked.insert(who, (style, Instant::now()));
    }

    /// L'animation en cours de cette personne, s'il y en a une.
    pub fn startled(&self, who: ClientId) -> Option<Startle> {
        let (style, at) = self.poked.get(&who)?;
        Startle::since(*style, *at)
    }

    /// Qui est là, et avec quelle voix. Renvoie la force de toutes les voix.
    fn gather(
        &mut self,
        v: &super::ServerView,
        controls: &audio::Controls,
        calm: bool,
        seats: usize,
        dt: f32,
    ) -> f32 {
        let mine = v.my_channel();
        if self.channel != Some(mine) {
            // Ceux d'avant s'éteignent à leur place, les autres s'allument.
            self.heard = None;
            self.fire = 0.35;
            self.crowd = None;
            self.channel = Some(mine);
        }

        // Qui est là, et avec quelle voix.
        let levels = controls.levels.lock().map(|l| l.clone());
        let levels = levels.unwrap_or_default();
        let mut here: Vec<_> = v.humans_in(mine).collect();
        here.sort_by_key(|c| c.id);
        let ids: Vec<ClientId> = here.iter().map(|c| c.id).collect();
        let before = (self.people.iter()).map(|(id, p)| (*id, (p.seat, p.gone)));
        let places = seating(&before.collect(), &ids, v.me, seats);
        for (id, p) in &mut self.people {
            p.gone = true;
            if let Some(&seat) = places.get(id) {
                p.seat = seat;
            }
        }
        let mut sum = 0.0;
        for c in &here {
            let is_me = c.id == v.me;
            let shape = v.shapes.get(&c.identity).copied().unwrap_or(0);
            let skin = v.skin(&c.identity);
            let p = (self.people.entry(c.id)).or_insert_with(|| Person {
                seat: places.get(&c.id).copied().unwrap_or(NOWHERE),
                form: Form::new(&c.identity, shape).dressed(skin),
                shape,
                skin: skin.to_vec(),
                gone: false,
                life: if calm { 1.0 } else { 0.0 },
                level: 0.0,
                smooth: 0.0,
                spoke: None,
                near: 0.0,
                pose: Pose::of(Mood::Calm),
                gaze: egui::Vec2::ZERO,
                aim: 0.0,
                lean: 0.0,
                blink: 2.0 + chance(c.id) * 4.0,
                turn: if self.facing { 1.0 } else { 0.0 },
                cry: Cry::default(),
                gum: Gum::default(),
                base: None,
                at: None,
                up: None,
                raise: 0.0,
                name: String::new(),
                color: ORANGE,
                mood: Mood::Calm,
                talking: false,
                tone: None,
                bubble: None,
                body: None,
            });
            p.gone = false;
            if p.shape != shape || p.skin != skin {
                p.shape = shape;
                p.skin = skin.to_vec();
                p.form = Form::new(&c.identity, shape).dressed(skin);
            }
            p.name.clone_from(&c.nickname);
            p.color = look::badge_color(&c.nickname, v.look(&c.identity));
            let voice = if !is_me {
                levels.get(&c.id).copied()
            } else if controls.transmitting.load(Ordering::Relaxed) && !c.muted {
                let db = controls.input_level_db.load(Ordering::Relaxed);
                Some(audio::level_of(db as f32))
            } else {
                None
            };
            // Une voix ouverte se voit toujours un peu.
            let goal = voice.map_or(0.0, |l| 0.16 + 0.84 * l);
            ease(
                &mut p.level,
                goal,
                if voice.is_some() { 16.0 } else { 8.0 },
                dt,
            );
            p.cry.hear(voice, dt);
            if voice.is_some() {
                p.spoke = Some(Instant::now());
            }
            p.mood = mood_of(c, v.away(c, voice.is_some()), voice.is_some());
            p.talking = voice.is_some();
            p.gum.chew(p.mood == Mood::Talking, dt);
            sum += p.level;
        }
        sum
    }

    /// Libère le décor quand le lobby n'est plus affiché depuis un moment.
    pub fn sweep(&mut self) {
        if self
            .last
            .is_some_and(|t| t.elapsed() > Duration::from_secs(20))
        {
            *self = Self {
                hour: self.hour,
                // Ses programmes restent dans la carte graphique : on les garde
                // plutôt que d'en refaire à chaque retour.
                solids: self.solids.clone(),
                ..Self::default()
            };
        }
    }

    fn prepare(&mut self, ctx: &egui::Context, want: Want) {
        if let Some((_, rx)) = &self.coming
            && let Ok(ready) = rx.try_recv()
        {
            self.coming = None;
            if let Some(scene) = ready
                && let Some(old) = self.scene.replace(scene)
            {
                // Le feu s'emballe : c'est lui qui emporte.
                if self
                    .scene
                    .as_ref()
                    .is_some_and(|s| s.want.place != old.want.place)
                {
                    self.fire = 1.0;
                }
                self.before = Some((old, Instant::now()));
            }
        }
        // Un peu plus grand ou plus petit : on garde la même image.
        let good = |have: &Want| {
            let size = want.width as f32 / have.width as f32;
            (have.place, have.light) == (want.place, want.light) && (0.6..=1.15).contains(&size)
        };
        if self.scene.as_ref().is_some_and(|s| good(&s.want)) || self.coming.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.coming = Some((want, rx));
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(bake(&ctx, want));
            ctx.request_repaint();
        });
    }

    /// Tourne la vue : elle suit un peu la souris, et on la fait glisser pour
    /// voir plus loin. Vrai tant qu'elle bouge. `locked` : on tire un coin de
    /// l'écran, elle attend.
    fn turn(
        &mut self,
        ctx: &egui::Context,
        area: Rect,
        r: &egui::Response,
        calm: bool,
        locked: bool,
    ) -> bool {
        if locked {
            return false;
        }
        let half = (area.size() / 2.0).max(vec2(1.0, 1.0));
        if r.dragged() {
            self.dragged -= r.drag_delta() / half * 1.4;
            ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        } else if r.double_clicked() {
            self.dragged = egui::Vec2::ZERO;
        }
        let edge = vec2(1.0, 1.0);
        self.dragged = self.dragged.clamp(-edge, edge);
        let hover = ctx
            .pointer_hover_pos()
            .filter(|p| area.contains(*p) && !calm);
        let hover = hover.map_or(egui::Vec2::ZERO, |p| (p - area.center()) / half * SWAY);
        let goal = (self.dragged + hover).clamp(-edge, edge);
        let dt = pace::dt(ctx, 0.1);
        let rate = if calm || r.dragged() { 30.0 } else { 2.5 };
        ease(&mut self.look.x, goal.x, rate, dt);
        ease(&mut self.look.y, goal.y, rate, dt);
        // Arrivée à un centième de pixel près, la vue se pose.
        if (goal - self.look).length() < 0.00005 {
            self.look = goal;
        }
        (goal - self.look).length() > 0.002
    }
}

/// Lieu d'un canal : celui qu'on lui a donné, sinon selon ce qu'il est.
pub fn place_of(v: &ServerView, settings: &Settings, id: ChannelId) -> u8 {
    if (1..=PLACES).contains(&settings.lobby_place) && !place_locked(v, id) {
        return settings.lobby_place;
    }
    if let Some(p) = v.places.as_ref().and_then(|p| p.get(&id)) {
        return *p;
    }
    natural_place(v, id)
}

/// Le lieu de ce canal s'impose-t-il à tout le monde ?
pub fn place_locked(v: &ServerView, id: ChannelId) -> bool {
    v.locked_places.as_ref().is_some_and(|l| l.contains(&id))
}

/// Taille de l'écran du lobby : celle que le canal donne à tous, sauf si j'ai
/// choisi la mienne depuis.
fn screen_size(v: &ServerView, settings: &Settings, id: ChannelId) -> f32 {
    let shared = v.screen_sizes.as_ref().and_then(|s| s.get(&id));
    let size = match shared {
        Some(&s) if s != settings.screen_against => f32::from(s) / 100.0,
        _ => settings.screen_size,
    };
    size.clamp(stand::SMALLEST, 1.0)
}

/// Le premier canal est au salon, celui des absents au chalet ; les autres se
/// partagent le reste, sans deux voisins pareils.
pub fn natural_place(v: &ServerView, id: ChannelId) -> u8 {
    if v.afk.1 == Some(id) {
        return 4;
    }
    let mut rooms: Vec<_> = v.channels.values().filter(|c| !v.text_only(c.id)).collect();
    rooms.sort_by_key(|c| (c.parent.is_some(), c.position, c.id));
    match rooms.iter().position(|c| c.id == id) {
        Some(0) | None => 1,
        Some(i) => [8, 5, 6, 3, 2, 9, 7, 10, 4][(i - 1) % 9],
    }
}

/// Ce qui passe dans le ciel, derrière les vitres : des nuages qui dérivent,
/// des oiseaux le jour, une étoile filante de temps en temps la nuit.
fn sky(painter: &egui::Painter, rect: Rect, space: bool, hour: f32, t: f32) {
    // Au-dessus de l'atmosphère, il fait nuit à toute heure.
    let night = if space { 1.0 } else { darkness(hour) };
    let mut mesh = Mesh::default();
    let unit = rect.width();
    let at = |x: f32, y: f32| rect.min + vec2(x * unit, y * rect.height());
    let puff = mix(
        Color32::from_rgb(0xff, 0xf4, 0xe6),
        Color32::from_rgb(0x46, 0x50, 0x86),
        night,
    );
    for i in 0..if space { 0 } else { 9 } {
        let f = i as f32;
        // Un tour complet dure de quatre à sept minutes.
        let x = (f * 0.381 + t * (0.0024 + 0.0003 * (i % 4) as f32)).fract() * 1.3 - 0.15;
        let y = 0.10 + 0.035 * (i * 7 % 6) as f32;
        for (dx, dy, r) in [(0.0, 0.0, 1.0), (0.028, 0.012, 0.8), (-0.03, 0.014, 0.7)] {
            let size = vec2(0.062, 0.017) * unit * r;
            glow(
                &mut mesh,
                at(x + dx, y + dy),
                size,
                puff,
                0.30 - 0.16 * night,
            );
        }
    }
    if night > 0.7 {
        // Une étoile filante toutes les vingt secondes environ.
        let (turn, k) = ((t / 19.0).floor(), (t / 19.0).fract() * 24.0);
        if k < 1.0 {
            let x = 0.15 + 0.7 * (turn * 0.618).fract();
            for i in 0..12 {
                let back = k - i as f32 * 0.03;
                let spot = at(x + back * 0.10, 0.05 + back * 0.16);
                let light = (1.0 - i as f32 / 12.0) * (k * PI).sin();
                let size = egui::Vec2::splat(unit * 0.0028);
                glow(&mut mesh, spot, size, Color32::WHITE, light);
            }
        }
    }
    painter.add(mesh);
    if night < 0.3 {
        let ink = Color32::from_rgb(0x3a, 0x40, 0x52);
        for i in 0..5 {
            let f = i as f32;
            let x = (t * 0.011 + 0.3).fract() * 1.4 - 0.2 - 0.014 * f;
            let y = 0.17 + 0.012 * (f - 2.0).abs() + 0.006 * (t * 0.9 + f).sin();
            let flap = 0.4 + 0.6 * (t * 7.0 + f * 1.3).sin();
            let w = unit * 0.0052;
            let middle = at(x, y);
            for s in [-1.0, 1.0] {
                let tip = middle + vec2(s * w, -w * 0.8 * flap);
                painter.line_segment([middle, tip], egui::Stroke::new(unit * 0.0012, ink));
            }
        }
    }
}

/// Les petites lumières de la pièce : guirlandes qui scintillent, tasses qui
/// fument, poussières dans le jour.
fn small_lights(view: &View, hour: f32, t: f32) -> Mesh {
    let night = darkness(hour);
    let mut mesh = Mesh::default();
    let (plan, unit) = (view.plan, view.width);
    let bulb = Color32::from_rgb(0xff, 0xc0, 0x70);
    for (i, [x, y]) in plan.bulbs.iter().enumerate() {
        let f = i as f32;
        let slow = 0.5 + 0.5 * (t * (0.7 + 0.13 * (i % 5) as f32) + f * 2.4).sin();
        let strength = (0.10 + 0.30 * slow * slow) * (0.15 + 0.85 * night);
        let size = egui::Vec2::splat(unit * (0.016 + 0.008 * slow));
        glow(&mut mesh, view.at(*x, *y), size, bulb, strength);
    }
    let steam = Color32::from_rgb(0xff, 0xf0, 0xe0);
    for [x, y] in &plan.steams {
        for i in 0..5 {
            let k = (t * 0.16 + i as f32 / 5.0).fract();
            let sway = (k * 7.0 + t * 0.8).sin() * 0.004 * k;
            let spot = view.at(*x + sway, *y - k * 0.055);
            let size = vec2(0.005 + 0.008 * k, 0.008 + 0.010 * k) * unit;
            glow(&mut mesh, spot, size, steam, 0.16 * (k * PI).sin());
        }
    }
    if let Some(sea) = &plan.sea {
        // Le dôme laisse entrer un peu de la lumière de l'eau.
        let rect = Rect::from_min_max(view.at(0.0, -0.05), view.at(1.0, 0.95));
        sea.rays(&mut mesh, rect, light(hour), 4, 0.45, t);
    }
    drift(&mut mesh, view, night, t);
    mesh
}

/// Une petite image de chaque lieu, pour le choisir.
pub(super) fn minis(ctx: &egui::Context) -> Vec<Option<egui::TextureHandle>> {
    let open = |name: &&str| {
        let bytes = scenes::image(&format!("{name}-mini.webp"))?;
        let image = image::load_from_memory(bytes).ok()?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &image);
        Some(ctx.load_texture(*name, image, egui::TextureOptions::LINEAR))
    };
    scenes::NAMES.iter().map(open).collect()
}

/// Un lieu à choisir : son image, et son nom posé dessus. Vrai au clic.
pub(super) fn place_card(
    ui: &mut egui::Ui,
    name: &str,
    picture: Option<&egui::TextureHandle>,
    width: f32,
    on: bool,
) -> bool {
    let p = theme::pal();
    let size = vec2(width, (width * 0.6).round());
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
    let hot = r.hovered() || r.has_focus();
    let painter = ui.painter();
    painter.rect_filled(rect, 14.0, p.raised);
    if let Some(picture) = picture {
        let tint = if hot || on { 255 } else { 215 };
        egui::Image::new((picture.id(), size))
            .corner_radius(14)
            .tint(Color32::from_gray(tint))
            .paint_at(ui, rect);
    }
    let text = painter.layout_no_wrap(name.into(), bold_font(13.5), Color32::WHITE);
    let label = Rect::from_min_size(
        pos2(rect.left() + 7.0, rect.bottom() - 33.0),
        vec2(text.size().x + 18.0, 26.0),
    );
    painter.rect_filled(label, 13.0, INK.gamma_multiply(0.82));
    let at = label.center() - text.size() / 2.0;
    painter.galley(at, text, Color32::WHITE);
    if on {
        let line = egui::Stroke::new(3.0_f32, ORANGE);
        painter.rect_stroke(rect, 14.0, line, egui::StrokeKind::Inside);
        let at = rect.right_top() + vec2(-18.0, 18.0);
        painter.circle_filled(at, 11.0, ORANGE);
        icons::paint(painter, icons::CHECK, at, 15.0, INK);
    } else if hot {
        let line = egui::Stroke::new(2.0_f32, Color32::WHITE.gamma_multiply(0.6));
        painter.rect_stroke(rect, 14.0, line, egui::StrokeKind::Inside);
    }
    r.clicked()
}

/// Ce qui flotte dans l'air du lieu.
fn drift(mesh: &mut Mesh, view: &View, night: f32, t: f32) {
    let unit = view.width;
    match view.plan.air.as_str() {
        "neige" => {
            for i in 0..110 {
                let (f, near) = (i as f32, (i % 4) as f32);
                let y = (f * 0.377 + t * (0.022 + 0.008 * near)).fract() * 1.1 - 0.05;
                let sway = 0.012 * (t * 0.8 + f * 1.7).sin();
                let x = (f * 0.618 + t * 0.006).fract() * 1.1 - 0.05 + sway;
                let size = egui::Vec2::splat(unit * (0.0010 + 0.0004 * near));
                let white = Color32::WHITE.gamma_multiply(0.85 - 0.25 * night);
                petal(mesh, view.at(x, y), size, 0.0, white);
            }
        }
        "petales" => {
            let day = Color32::from_rgb(0xff, 0xc6, 0xd8);
            let color = mix(day, Color32::from_rgb(0xb0, 0x8c, 0xc4), night);
            for i in 0..36 {
                let f = i as f32;
                let k = (f * 0.377 + t * (0.016 + 0.004 * (i % 3) as f32)).fract();
                let sway = 0.03 * (t * 0.5 + f * 1.7).sin();
                let x = (f * 0.618 + k * 0.22).fract() * 1.1 - 0.05 + sway;
                // En tournant, un pétale se montre de face puis par la tranche.
                let face = 0.35 + 0.65 * (t * 1.3 + f).cos().abs();
                let size = vec2(0.0042, 0.0026 * face) * unit;
                let angle = t * (0.5 + 0.2 * (i % 3) as f32) + f;
                petal(mesh, view.at(x, k * 1.05 - 0.02), size, angle, color);
            }
        }
        "lucioles" if night > 0.2 => {
            let color = Color32::from_rgb(0xd8, 0xff, 0x7a);
            for i in 0..30 {
                let f = i as f32;
                let x = 0.5 + 0.47 * (f * 2.399 + t * 0.05).sin() + 0.02 * (t * 0.7 + f).sin();
                let y = 0.30 + 0.5 * (f * 0.377).fract() + 0.03 * (t * 0.45 + f * 2.1).sin();
                let blink = (0.5 + 0.5 * (t * 0.9 + f * 1.9).sin()).powi(3);
                let at = view.at(x, y);
                let halo = egui::Vec2::splat(unit * 0.008);
                glow(mesh, at, halo, color, 0.4 * blink * night);
                glow(mesh, at, halo * 0.3, color, blink * night);
            }
        }
        kind => {
            // Le vent du large et du désert porte plus de grains, et plus vite.
            let (many, wind) = if kind == "poussiere" {
                (40, 0.012)
            } else {
                (22, 0.0)
            };
            for i in 0..many {
                let f = i as f32;
                let x = 0.42 * (f * 2.399 + t * 0.03).sin() + t * wind * (1.0 + (i % 3) as f32);
                let x = (x + 0.5).rem_euclid(1.0);
                let y = 0.62 - 0.45 * (f * 0.377 + t * 0.008).fract();
                // Effacé aux bords, là où un grain sort et un autre entre.
                let edge = ((0.5 - (x - 0.5).abs()) * 12.0).min(1.0);
                let blink = (0.5 + 0.5 * (t * 0.6 + f * 1.9).sin()) * edge;
                let size = egui::Vec2::splat(unit * 0.0022);
                let dust = Color32::from_rgb(0xff, 0xe2, 0xb8);
                glow(mesh, view.at(x, y), size, dust, 0.35 * blink);
            }
        }
    }
}

/// Un flocon ou un pétale : une petite forme pleine au bord adouci.
fn petal(mesh: &mut Mesh, at: Pos2, size: egui::Vec2, angle: f32, color: Color32) {
    let first = mesh.vertices.len() as u32;
    let turn = egui::emath::Rot2::from_angle(angle);
    mesh.colored_vertex(at, color);
    const N: u32 = 10;
    for (r, part) in [(0.8, color), (1.25, Color32::TRANSPARENT)] {
        for i in 0..N {
            let (sin, cos) = (i as f32 / N as f32 * TAU).sin_cos();
            mesh.colored_vertex(at + turn * (vec2(cos * size.x, sin * size.y) * r), part);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a, b) = (first + 1 + i, first + 1 + j);
        mesh.add_triangle(first, a, b);
        mesh.add_triangle(a, a + N, b);
        mesh.add_triangle(b, a + N, b + N);
    }
}

/// Une lueur ronde qui s'ajoute à ce qu'il y a dessous.
pub(super) fn glow(mesh: &mut Mesh, at: Pos2, size: egui::Vec2, color: Color32, strength: f32) {
    let k = strength.clamp(0.0, 1.0);
    let add = |part: f32| {
        let f = |c: u8| (f32::from(c) * k * part) as u8;
        Color32::from_rgba_premultiplied(f(color.r()), f(color.g()), f(color.b()), 0)
    };
    // Éteinte, elle n'ajoute rien.
    let middle = add(1.0);
    if middle == Color32::TRANSPARENT {
        return;
    }
    // Le même cercle sert à chaque lueur : il y en a des dizaines par image.
    const N: u32 = 28;
    static CIRCLE: LazyLock<[egui::Vec2; N as usize]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let (sin, cos) = (i as f32 / N as f32 * TAU).sin_cos();
            vec2(cos, sin)
        })
    });
    let first = mesh.vertices.len() as u32;
    mesh.reserve_vertices(2 * N as usize + 1);
    mesh.reserve_triangles(3 * N as usize);
    mesh.colored_vertex(at, middle);
    // Deux couronnes : la lumière tombe vite puis s'étale.
    for (r, part) in [(0.4, 0.46), (1.0, 0.0)] {
        let color = add(part);
        for side in CIRCLE.iter() {
            mesh.colored_vertex(at + *side * size * r, color);
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a, b) = (first + 1 + i, first + 1 + j);
        mesh.add_triangle(first, a, b);
        mesh.add_triangle(a, a + N, b);
        mesh.add_triangle(b, a + N, b + N);
    }
}

/// Une ombre douce, posée à plat.
fn shadow(mesh: &mut Mesh, at: Pos2, size: egui::Vec2, strength: f32) {
    let dark = |part: f32| Color32::from_black_alpha((255.0 * strength * part) as u8);
    let first = mesh.vertices.len() as u32;
    mesh.colored_vertex(at, dark(1.0));
    const N: u32 = 24;
    for (r, part) in [(0.55, 0.72), (1.0, 0.0)] {
        for i in 0..N {
            let (sin, cos) = (i as f32 / N as f32 * TAU).sin_cos();
            mesh.colored_vertex(at + vec2(cos * size.x, sin * size.y) * r, dark(part));
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        let (a, b) = (first + 1 + i, first + 1 + j);
        mesh.add_triangle(first, a, b);
        mesh.add_triangle(a, a + N, b);
        mesh.add_triangle(b, a + N, b + N);
    }
}

/// Une langue du feu, dont le pied est à l'origine.
fn tongue(w: f32, h: f32, t: f32, q: f32) -> Vec<Pos2> {
    let s = |k: f32| (t * k + q).sin() * w * 0.13;
    let a = 1.0 + (t * 5.3 + q).sin() * 0.06;
    let left = [
        -w * 0.62 + s(3.1),
        -h * 0.6 * (1.0 + (t * 4.1 + q).sin() * 0.12),
    ];
    let top = [s(2.3), -h * a];
    let right = [
        w * 0.6 + s(3.7),
        -h * 0.66 * (1.0 + (t * 4.7 + q + 2.0).sin() * 0.12),
    ];
    let mut out = vec![pos2(0.0, 4.0)];
    let mut from = [0.0, 4.0];
    let mut cubic = |out: &mut Vec<Pos2>, a: [f32; 2], b: [f32; 2], to: [f32; 2]| {
        for i in 1..=6 {
            let t = i as f32 / 6.0;
            let u = 1.0 - t;
            let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            let at = |i: usize| from[i] * k[0] + a[i] * k[1] + b[i] * k[2] + to[i] * k[3];
            out.push(pos2(at(0), at(1)));
        }
        from = to;
    };
    // Une courbe à un seul point de contrôle, écrite avec deux.
    let mut last = [-w * 0.86, -h * 0.34];
    cubic(&mut out, [-w * 0.8, 4.0], [-w * 1.05, -h * 0.18], last);
    for (c, to) in [
        ([-w * 0.7, -h * 0.46], left),
        ([-w * 0.36, -h * 0.5], [-w * 0.32, -h * 0.42]),
        ([-w * 0.2, -h * 0.7], top),
        ([w * 0.3, -h * 0.72], [w * 0.3, -h * 0.46]),
        ([w * 0.46, -h * 0.5], right),
        ([w * 0.8, -h * 0.44], [w * 0.9, -h * 0.3]),
    ] {
        let near = |p: [f32; 2]| [0, 1].map(|i| p[i] + (c[i] - p[i]) * 2.0 / 3.0);
        cubic(&mut out, near(last), near(to), to);
        last = to;
    }
    cubic(&mut out, [w * 1.04, -h * 0.14], [w * 0.8, 4.0], [0.0, 4.0]);
    out.pop();
    out
}

/// Les langues du feu, du fond vers l'avant : leur pied dans le rond du foyer (de -1 à 1),
/// et leur taille en parts du rond et du feu. Les mêmes que dans `feu.glsl`.
const LICKS: [[f32; 4]; 7] = [
    [-0.46, 0.52, 0.46, 0.62],
    [0.48, 0.50, 0.46, 0.66],
    [0.0, 0.22, 0.62, 1.0],
    [-0.72, -0.02, 0.36, 0.46],
    [0.73, -0.04, 0.36, 0.42],
    [-0.34, -0.40, 0.46, 0.56],
    [0.36, -0.44, 0.44, 0.50],
];

/// `bed` : le rond à remplir, comme `Plan::bed` ; `None`, un feu étroit posé sur ses
/// bûches. `solid` : où dessiner et avec quoi quand la carte graphique calcule le feu.
/// Mêmes règles que `paintFire` dans `lobby.js`.
#[expect(clippy::too_many_arguments)]
fn paint_fire(
    mesh: &mut Mesh,
    at: Pos2,
    unit: f32,
    fire: f32,
    t: f32,
    pixel: f32,
    bed: Option<[f32; 3]>,
    solid: Option<(&egui::Painter, &super::solid::Solids)>,
) {
    let k = unit / 75.0;
    let (h, w) = (fire * 170.0, 20.0 + fire * 44.0);
    let warm = Color32::from_rgb(0xff, 0x7a, 0x34);
    let flicker = 1.0 + 0.05 * (t * 9.0).sin() + 0.04 * (t * 5.7).sin();
    let middle = at - vec2(0.0, h * k * 0.3);
    let size = vec2(3.4, 2.5) * unit * (0.55 + fire * 0.6) * flicker;
    glow(mesh, middle, size, warm, 0.1 + fire * 0.34);
    // Ce que les braises dessinées ici gardent de leur éclat.
    let mut embers = 1.0;
    if let Some((bed, (painter, solids))) = bed.zip(solid).filter(|_| fire > 0.09) {
        let force = ((fire - 0.09) * 12.0).clamp(0.0, 1.0);
        painter.add(std::mem::take(mesh));
        painter.add(solids.fire(at, unit, bed, 0.7 + 2.3 * fire, t, force));
        embers -= force;
    } else if fire > 0.09 {
        let tongues = [
            (1.0, 1.0, ORANGE),
            (0.68, 0.68, Color32::from_rgb(0xff, 0x8f, 0x3f)),
            (0.36, 0.38, Color32::from_rgb(0xff, 0xd9, 0x8a)),
        ];
        let mut lick = |foot: Pos2, w: f32, h: f32, seed: f32| {
            for (a, c, color) in tongues {
                let shape = tongue(w * a, h * c, t * (1.0 + a / 9.0), a * 5.0 + seed);
                let shape: Vec<Pos2> = shape.iter().map(|p| foot + p.to_vec2() * k).collect();
                flame::fill(mesh, &shape, color, pixel * 0.5);
            }
        };
        match bed {
            // À plat aussi, le feu va d'un bord à l'autre.
            Some([wide, back, front]) => {
                let (mid, deep) = ((back - front) / 2.0, (back + front) / 2.0);
                for (i, [x, y, w, h]) in LICKS.into_iter().enumerate() {
                    let foot = at + vec2(x * wide, -mid - y * deep) * unit;
                    let high = h * (0.7 + 2.3 * fire) * 68.0;
                    lick(foot, w * wide * 56.0, high, i as f32 * 1.7);
                }
            }
            None => lick(at, w, h, 0.0),
        }
    }
    // Étincelles, puis braises quand le feu dort.
    let (sparks, coals) = bed.map_or((1.0, vec2(1.0, 1.0)), |[wide, back, front]| {
        (wide * 1.8, vec2(wide * 1.35, (back + front) * 3.6))
    });
    for i in 0..14 {
        let f = i as f32;
        let life = (t * (0.24 + 0.05 * (i % 4) as f32) + f / 14.0).fract();
        let x = ((i * 37 % 60) as f32 - 30.0) * sparks + (t * 1.7 + f).sin() * 12.0 * life;
        let y = -h * 0.3 - life * (60.0 + fire * 190.0);
        let strength = fire.min(0.8) * (life * PI).sin();
        let r = (1.0 - life) * 3.6 * k.max(0.4) * strength;
        if r > 0.2 {
            let at = at + vec2(x, y) * k;
            glow(
                mesh,
                at,
                egui::Vec2::splat(r * 2.6),
                Color32::from_rgb(0xff, 0xb0, 0x66),
                0.9,
            );
        }
        if i < 9 && embers > 0.0 {
            let beat = 0.5 + 0.5 * (t * 1.3 + f * 2.1).sin();
            let spot = vec2((i as f32 - 4.0) * 11.0, ((i * 5 % 4) as f32 - 1.0) * 4.0);
            let spot = at + spot * coals * k;
            glow(
                mesh,
                spot,
                egui::Vec2::splat(9.0 * k),
                ORANGE,
                (0.25 + 0.45 * beat) * embers,
            );
        }
    }
}

/// Quelqu'un assis ailleurs qu'au lobby, à une table de jeu par exemple.
pub struct Sitter<'a> {
    pub form: &'a Form,
    pub color: Color32,
    pub mood: Mood,
    /// Sa voix, de 0 à 1.
    pub level: f32,
    /// Ce qu'il regarde, et d'où vient la lumière la plus chaude.
    pub looks: Pos2,
    pub fire: Pos2,
    /// De quoi le faire cligner des yeux à son rythme.
    pub seed: u32,
}

impl Lobby {
    /// Une flamme en volume, comme au coin du feu. `foot` : là où elle est assise.
    pub fn sit(&self, p: &egui::Painter, who: &Sitter, foot: Pos2, size: f32, solid: bool) {
        let calm = super::motion::calm();
        let time = pace::clock(p.ctx());
        let t = if calm { 0.0 } else { time };
        let middle = foot - vec2(0.0, size * 0.4);
        let to = (who.looks - middle).normalized();
        let rhythm = 3.0 + chance(who.seed) * 3.0;
        let flame = Flame {
            form: who.form,
            now: Now {
                t: t + chance(who.seed ^ 7) * 9.0,
                level: if calm { 0.0 } else { who.level },
                pose: Pose::of(who.mood),
                life: 1.0,
                lean: 0.0,
                shock: 0.0,
                shout: 0.0,
                gum: Gum::follow(p.ctx(), egui::Id::new(who.seed), who.mood),
            },
            mood: who.mood,
            color: who.color,
            gaze: Gaze {
                x: to.x,
                y: to.y,
                aim: 0.0,
                blink: !calm && (t + chance(who.seed) * 5.0) % rhythm < 0.15,
            },
            back: false,
            spin: 0.0,
            light: None,
        };
        let light = flame::Light {
            sky: [1.12, 0.97, 0.90],
            day: 0.55,
            fire: (who.fire - middle).normalized(),
            behind: who.fire.y > middle.y,
            warm: 0.45,
            own: 0.25 + 0.4 * who.level.min(1.0),
        };
        let mut art = Art::new(p.ctx());
        shadow(&mut art.mesh, foot, vec2(0.50, 0.15) * size, 0.45);
        art.paint(p);
        if !(solid && self.stand(p, &flame, light, foot, size)) {
            let pixel = 1.0 / p.ctx().pixels_per_point();
            let mut art = Art::new(p.ctx());
            let light = Some(light);
            Flame { light, ..flame }.mesh(&mut art, foot, size, pixel);
            art.paint(p);
        }
    }

    /// Une flamme en volume, posée en `foot`. Faux si cette carte graphique n'en veut
    /// pas : rien n'est peint.
    pub fn stand(
        &self,
        p: &egui::Painter,
        flame: &Flame,
        light: flame::Light,
        foot: Pos2,
        size: f32,
    ) -> bool {
        if self.solids.broken() {
            return false;
        }
        let pixel = 1.0 / p.ctx().pixels_per_point();
        let mut art = Art::new(p.ctx());
        flame.behind(&mut art, foot, size, pixel);
        std::mem::replace(&mut art, Art::new(p.ctx())).paint(p);
        p.add((self.solids).flame(flame.volume(foot, size), light, 1.0));
        flame.over(&mut art, foot, size, pixel);
        art.paint(p);
        true
    }
}

/// Un feu dans une cheminée. `unit` : une unité de la scène, à cet endroit.
pub fn chimney(p: &egui::Painter, at: Pos2, unit: f32, fire: f32, t: f32) {
    let mut mesh = Mesh::default();
    let pixel = 1.0 / p.ctx().pixels_per_point();
    paint_fire(&mut mesh, at, unit, fire, t, pixel, None, None);
    p.add(mesh);
}

/// Une lueur ronde.
pub fn halo(p: &egui::Painter, at: Pos2, size: egui::Vec2, color: Color32, strength: f32) {
    let mut mesh = Mesh::default();
    glow(&mut mesh, at, size, color, strength);
    p.add(mesh);
}

/// Le petit feu d'un serveur : éteint, il ne reste que les bûches.
pub fn hearth(ui: &egui::Ui, rect: Rect, fire: f32) {
    let unit = rect.width() / 100.0;
    let pixel = 1.0 / ui.ctx().pixels_per_point();
    let at = |x: f32, y: f32| rect.min + vec2(x, y) * unit;
    if fire > 0.0 {
        let t = pace::clock(ui.ctx());
        let mut mesh = Mesh::default();
        // Un feu entier fait les deux tiers du cadre.
        let scale = 75.0 * 66.0 * unit / (0.8 * 170.0);
        paint_fire(&mut mesh, at(50.0, 82.0), scale, fire, t, pixel, None, None);
        ui.painter().add(mesh);
        pace::animate(ui.ctx(), pace::REST);
    }
    for (slope, color) in [(-5.4, 0x5a4238), (5.4, 0x785747)] {
        let (a, b) = (at(19.0, 84.0 - slope), at(81.0, 84.0 + slope));
        let color = super::look::rgb(color);
        let line = egui::Stroke::new(12.0 * unit, color);
        ui.painter().line_segment([a, b], line);
        ui.painter().circle_filled(a, 6.0 * unit, color);
        ui.painter().circle_filled(b, 6.0 * unit, color);
    }
}

/// De quoi recevoir une image découpée en autant de cases, d'un seul coup.
fn grid(texture: egui::TextureId, wide: u32, high: u32) -> Mesh {
    let mut mesh = Mesh::with_texture(texture);
    mesh.reserve_vertices(((wide + 1) * (high + 1)) as usize);
    mesh.reserve_triangles((2 * wide * high) as usize);
    mesh
}

/// Une image à plat, découpée en cases.
fn sheet(texture: egui::TextureId, rect: Rect, tint: Color32, (wide, high): (u32, u32)) -> Mesh {
    let mut mesh = grid(texture, wide, high);
    for j in 0..=high {
        for i in 0..=wide {
            let k = vec2(i as f32 / wide as f32, j as f32 / high as f32);
            mesh.vertices.push(Vertex {
                pos: rect.min + k * rect.size(),
                uv: k.to_pos2(),
                color: tint,
            });
        }
    }
    for j in 0..high {
        for i in 0..wide {
            let a = j * (wide + 1) + i;
            let b = a + wide + 1;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    }
    mesh
}

/// Coussins et ombres : autour du feu, chaque secteur suit la présence de celui
/// qui s'y assoit.
///
/// Chaque secteur se déplace avec son coussin quand le cercle s'agrandit.
fn seats_mesh(
    scene: &Scene,
    view: &View,
    plan: &Plan,
    life: &[f32],
    crowd: f32,
    fade: f32,
) -> Mesh {
    let [fx, fy, _] = plan.fire;
    let center = vec2(fx, fy / RATIO);
    let mut order: Vec<(f32, usize)> = (0..=MINE)
        .map(|i| {
            let [x, y, _] = plan.seats[i];
            let d = vec2(x, y / RATIO) - center;
            (d.y.atan2(d.x), i)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let n = order.len();
    let edge = |i: usize| {
        let (a, b) = (order[i].0, order[(i + 1) % n].0);
        let b = if b < a { b + TAU } else { b };
        (a + b) / 2.0
    };
    const STEPS: u32 = 8;
    const RINGS: u32 = 9;
    let far = 0.66;
    let soft = 0.03;
    let (seats, part) = &scene.seats;
    let mut mesh = Mesh::with_texture(seats.id());
    for (k, &(_, i)) in order.iter().enumerate() {
        let shown = life[i] * fade;
        if shown <= 0.0 {
            continue;
        }
        let from = edge((k + n - 1) % n);
        let mut to = edge(k);
        let from = if from > to { from - TAU } else { from };
        if to - from > TAU {
            to -= TAU;
        }
        // Les bords du secteur s'effacent là où commence le voisin.
        let inner = (0..=STEPS).map(|s| {
            let k = s as f32 / STEPS as f32;
            (egui::lerp(from + soft..=to - soft, k), shown)
        });
        let rays = [(from - soft, 0.0)].into_iter().chain(inner);
        let rays = rays.chain([(to + soft, 0.0)]);
        let ([x0, y0, size], [x1, y1, wide]) = (plan.seats[i], plan.seat(i, crowd));
        let grow = wide / size;
        let first = mesh.vertices.len() as u32;
        for (angle, strength) in rays {
            let color = Color32::WHITE.gamma_multiply(strength);
            let (sin, cos) = angle.sin_cos();
            for r in 0..=RINGS {
                let at = center + vec2(cos, sin) * far * (r as f32 / RINGS as f32);
                let (x, y) = (at.x, at.y * RATIO);
                mesh.vertices.push(Vertex {
                    pos: view.at(x1 + (x - x0) * grow, y1 + (y - y0) * grow),
                    uv: ((view.uv(x, y) - part.min) / part.size()).to_pos2(),
                    color,
                });
            }
        }
        for ray in 0..STEPS + 2 {
            let a = first + ray * (RINGS + 1);
            let b = a + RINGS + 1;
            for r in 0..RINGS {
                mesh.add_triangle(a + r, a + r + 1, b + r + 1);
                mesh.add_triangle(a + r, b + r + 1, b + r);
            }
        }
    }
    mesh
}

/// Humeur du visage d'après l'état de la personne.
/// Force de la voix de quelqu'un en ce moment, de 0 à 1.
pub fn level(controls: &audio::Controls, id: ClientId, me: bool) -> f32 {
    if me {
        let db = controls.input_level_db.load(Ordering::Relaxed);
        return audio::level_of(db as f32).max(0.12);
    }
    let levels = controls.levels.lock();
    let level = levels.ok().and_then(|l| l.get(&id).copied());
    level.unwrap_or_default().max(0.12)
}

pub fn mood_of(c: &zogmate_proto::ClientInfo, away: bool, talking: bool) -> Mood {
    if away {
        Mood::Away
    } else if c.deafened {
        Mood::Deaf
    } else if c.muted {
        Mood::Mute
    } else if talking {
        Mood::Talking
    } else {
        Mood::Calm
    }
}

/// Heure de l'ordinateur, de 0 à 24.
fn clock() -> f32 {
    use chrono::Timelike;
    let now = chrono::Local::now();
    now.hour() as f32 + now.minute() as f32 / 60.0
}

/// Les lieux qu'on peut choisir chez soi, dans l'ordre du réglage.
pub(super) fn place_names() -> Vec<&'static str> {
    let all = NAMES.iter().map(|(_, name)| tr(name));
    std::iter::once(tr("Celui du serveur")).chain(all).collect()
}

impl App {
    /// La scène, sur toute la place disponible.
    pub(super) fn ui_lobby(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let (area, scenery) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        tour::mark(ui.ctx(), Spot::Scene, area);
        let Some(v) = &self.view else { return };
        let ctx = ui.ctx().clone();
        let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
        painter.rect_filled(area, 0.0, Color32::from_rgb(0x2b, 0x23, 0x21));
        let mine = v.my_channel();
        let wish = place_of(v, &self.settings, mine);
        // Tant que le nouveau lieu se prépare, on reste dans l'ancien.
        let place = self.lobby.scene.as_ref().map_or(wish, |s| s.want.place);
        let plan = plan(place);
        let hour = match self.settings.lobby_light {
            1 => 14.0,
            2 => 23.0,
            _ => self.lobby.hour.unwrap_or_else(clock),
        };
        // Le partage se regarde ici même : la vue lui fait de la place.
        // Elle monte d'un coup, quelle que soit la taille de l'écran : le décor ne
        // bouge pas quand on tire un coin.
        let head = area.top() + if area.width() < 700.0 { 60.0 } else { 20.0 };
        let shape = self.scene_screen_shape();
        let grown = shape.is_some_and(|(_, on)| on);
        let grow = ctx.animate_bool_with_time(ui.id().with("ecran-lobby"), grown, 0.25);
        // Mon nom garde sa place en bas ; en plein écran, mes commandes y flottent
        // aussi.
        let me = self.lobby.people.get(&v.me);
        let mine_wide = plan.seats[MINE][2] * area.width().max(area.height() * RATIO);
        let foot = if self.whole { 96.0 } else { 18.0 }
            + me.map_or(22.0, |p| plate_drop(&p.form, mine_wide, 0.0));
        let high = View::cover(area, foot, 1.0, egui::Vec2::ZERO, plan).floor();
        let tick = pace::dt(&ctx, 0.1);
        let held = |t: Instant| t.elapsed() < HELD;
        let pulling = self.lobby.sized.is_some_and(held);
        let goal = if pulling {
            self.settings.screen_size
        } else {
            screen_size(v, &self.settings, mine)
        };
        let wanted = self.lobby.screen.get_or_insert(goal);
        // Mon coin suit la souris ; chez les autres, l'écran le rejoint.
        let dragging = pulling && ctx.input(|i| i.pointer.any_down());
        if self.settings.still() || dragging {
            *wanted = goal;
        } else if (goal - *wanted).abs() > 0.0005 {
            ease(wanted, goal, 12.0, tick);
            ctx.request_repaint();
        }
        let wanted = *wanted;
        // Tant qu'on ne regarde rien, l'écran reste petit et laisse le décor.
        let size = egui::lerp(wanted.min(0.5)..=wanted, grow);
        let ratio = shape.map_or(16.0 / 9.0, |(ratio, _)| ratio);
        let full = (area.width() - 48.0).min((high - head).max(110.0) * ratio);
        let calm = self.settings.still();
        let pixel = 1.0 / ctx.pixels_per_point();
        let lobby = &mut self.lobby;
        let turning = lobby.turn(&ctx, area, &scenery, calm, dragging);
        let view = View::cover(area, foot, grow, lobby.look, plan);
        let mut useful = (view.width / pixel / 160.0).ceil() as u32 * 160;
        if self.settings.saving().memory {
            useful = useful.min(1280);
        }
        lobby.prepare(
            &ctx,
            Want {
                place: wish,
                light: light(hour),
                width: (useful as f32 * self::plan(wish).margin) as u32,
            },
        );

        let t = pace::clock(ui.ctx());
        let time = if calm { 0.0 } else { t };
        let dt = lobby
            .last
            .map_or(0.0, |l| l.elapsed().as_secs_f32().min(0.1));
        lobby.last = Some(Instant::now());
        let whispering = self.controls.whispering.load(Ordering::Relaxed);
        let sum = lobby.gather(v, &self.controls, calm, plan.seats.len(), dt);

        // Le cercle s'agrandit avec le monde.
        let others = lobby.people.values().filter(|p| !p.gone).count();
        let wider = plan.crowd(others.saturating_sub(1), area.width() / view.width);
        let crowd = lobby.crowd.get_or_insert(wider);
        let spreading = !calm && (wider - *crowd).abs() > 0.003;
        if spreading {
            ease(crowd, wider, 3.5, dt);
        } else {
            *crowd = wider;
        }
        let crowd = *crowd;

        lobby.quiet = if sum > 0.1 { 0.0 } else { lobby.quiet + dt };
        let want = if lobby.people.values().all(|p| p.gone) {
            0.0
        } else if lobby.quiet > 5.0 {
            0.16
        } else {
            (0.34 + sum * 0.24).min(1.0)
        };
        ease(&mut lobby.fire, want, 2.2, dt);
        let loudest = lobby
            .people
            .iter()
            .filter(|(_, p)| p.talking && !p.gone)
            .max_by(|a, b| a.1.level.total_cmp(&b.1.level))
            .map(|(id, _)| *id);
        match (loudest, lobby.heard) {
            (Some(id), Some((old, _))) if id == old => {}
            (Some(id), at) if at.is_none_or(|(_, at)| at.elapsed().as_secs_f32() > 0.5) => {
                lobby.heard = Some((id, Instant::now()));
            }
            (None, Some((_, at))) if at.elapsed().as_secs_f32() > 1.5 => lobby.heard = None,
            _ => {}
        }

        // Décor. La lumière change en fondu ; d'un lieu à l'autre, on voyage.
        let [fx, fy, _] = plan.fire;
        let since = lobby
            .before
            .as_ref()
            .map(|(old, at)| (old.want.place, at.elapsed().as_secs_f32()));
        let journey = since
            .filter(|(from, _)| *from != place && !calm)
            .map(|(_, since)| journey::Journey::new(view.at(fx, fy), area, view.width, since));
        let fade = match (&journey, since) {
            (Some(j), _) => f32::from(u8::from(j.done())),
            (None, Some((_, since))) => (since / 0.6).min(1.0),
            _ => 1.0,
        };
        if fade >= 1.0 {
            lobby.before = None;
        }
        let journey = journey.filter(|j| !j.done());
        // Le nouveau lieu n'est pas encore là : ses gens attendent.
        let awaited = lobby.scene.as_ref().is_some_and(|s| s.want.place != wish);
        let mut life = vec![0.0f32; plan.seats.len()];
        for p in lobby.people.values() {
            if let Some(l) = life.get_mut(p.seat) {
                *l = l.max(p.life.min(1.0));
            }
        }
        let (travelling, left) = (journey.is_some(), 1.0 - fade);
        let old = lobby.before.iter().map(|(s, _)| (s, true));
        let layers: Vec<_> = old.chain(lobby.scene.iter().map(|s| (s, false))).collect();
        // En fondu, les deux lointains passent avant les deux décors : sinon le
        // nouveau couvre l'ancien décor, et son bord se voit. En voyage, un lieu
        // entier passe devant l'autre.
        let order: Vec<_> = if journey.is_some() {
            layers.iter().map(|l| (l, true, true)).collect()
        } else {
            let far = layers.iter().map(|l| (l, true, false));
            far.chain(layers.iter().map(|l| (l, false, true))).collect()
        };
        for ((scene, old), distant, close) in order {
            let (fade, journey) = match (old, journey) {
                (true, _) => (1.0, None),
                (false, Some(j)) => (1.0, Some(j)),
                (false, None) => (fade, None),
            };
            // Chacun avec son plan : les lieux n'ont pas les mêmes places.
            let plan = self::plan(scene.want.place);
            let view = View::cover(area, foot, grow, lobby.look, plan);
            let paint = |mut mesh: Mesh| {
                if let Some(j) = &journey {
                    j.reveal(&mut mesh);
                }
                painter.add(mesh);
            };
            // Le lointain glisse d'un bloc, et le décor aussi quand la vue est de face :
            // un seul rectangle donne alors la même image.
            let cut = |flat: bool| match (&journey, flat) {
                (Some(_), _) => (150, 96),
                (None, true) => (1, 1),
                (None, false) => (36, 24),
            };
            let still = view.pan == egui::Vec2::ZERO;
            let tint = Color32::WHITE.gamma_multiply(fade);
            if let Some(far) = scene.far.as_ref().filter(|_| distant) {
                let [x0, y0, x1, y1] = plan.far;
                let slide = view.pan * FAR;
                let rect = Rect::from_min_max(view.flat(x0, y0), view.flat(x1, y1));
                paint(sheet(far.id(), rect.translate(slide), tint, cut(true)));
                // Un seul ciel : celui de l'ancien lieu en voyage, sinon le nouveau.
                let rect = rect.translate(slide);
                match &plan.sea {
                    _ if *old != travelling => {}
                    Some(sea) => {
                        sea.paint(&painter, &scene.beasts, rect, light(hour), time);
                    }
                    None => sky(&painter, rect, plan.space, hour, time),
                }
            }
            if !close {
                continue;
            }
            paint(view.ground_in(scene.ground.id(), tint, cut(still)));
            paint(seats_mesh(scene, &view, plan, &life, crowd, fade));
            // Deux lumières s'ajoutent : l'une baisse quand l'autre monte.
            let shine = if *old && !travelling { left } else { fade };
            if let Some(glow) = &scene.glow {
                // Le feu éclaire toute la pièce, et vacille.
                let flicker = 0.90
                    + 0.06 * (time * 9.1).sin() * (time * 3.3).sin()
                    + 0.05 * (time * 5.7 + 1.0).sin();
                let k = (0.25 + 1.1 * lobby.fire) * flicker * shine;
                let tint = Color32::WHITE.gamma_multiply(k.min(1.0));
                paint(view.ground_in(glow.id(), tint, cut(still)));
            }
        }
        if let Some(j) = &journey {
            painter.add(j.burn(area));
            let mut mesh = Mesh::default();
            for (at, size, strength) in j.sparks() {
                let ember = Color32::from_rgb(0xff, 0xb0, 0x5a);
                glow(&mut mesh, at, vec2(size, size), ember, strength);
            }
            painter.add(mesh);
        } else {
            painter.add(small_lights(&view, hour, time));
        }

        // L'écran du lieu, debout derrière le banc.
        let night = darkness(hour);
        let floor = view.floor();
        let light = self.scene_light();
        let mut gaze_at = None;
        let mut stand = None;
        if shape.is_some() && !grown && floor - head < 120.0 {
            let room = Rect::from_min_max(
                pos2(area.left() + 24.0, head),
                pos2(area.right() - 24.0, head + 110.0),
            );
            self.ui_scene_buttons(ui, room);
        } else if shape.is_some() {
            let foot = pos2(view.at(0.5, plan.bench(0.5)).x, floor);
            let screen = stand::place(area, foot, full, size, ratio);
            stand = Some(screen.expand(stand::FRAME));
            let front = self.lobby.scene.as_mut().and_then(|s| {
                let want = s.want;
                (s.front).get(&ctx, move |ctx| front(want).map(|image| load(ctx, image)))
            });
            for x in stand::legs(screen) {
                let at = (x - view.origin.x - view.pan.x * BACK) / view.width;
                let foot = pos2(x, view.at(at, plan.bench(at)).y + 6.0);
                stand::paint_leg(&painter, screen, foot, place, night);
                if let Some(front) = &front {
                    let wide = stand::leg_width(screen) / 2.0 + 1.0;
                    let top = screen.bottom() + stand::FRAME;
                    let leg = Rect::from_x_y_ranges(x - wide..=x + wide, top..=foot.y + 1.0);
                    if leg.is_positive() {
                        let painter = painter.with_clip_rect(leg.intersect(painter.clip_rect()));
                        painter.add(view.front(front.id()));
                    }
                }
            }
            // Ce que l'image éclaire : le banc devant elle, puis le tapis. Le cadre
            // se pose dessus : une lumière coupée net ferait un trait dans le décor.
            let mut mesh = Mesh::default();
            let k = grow * (0.10 + 0.22 * night);
            let wide = screen.width();
            let under = pos2(screen.center().x, floor + view.width * 0.03);
            glow(
                &mut mesh,
                under,
                vec2(wide * 0.8, view.width * 0.07),
                light,
                k,
            );
            let rug = under + vec2(0.0, view.width * 0.10);
            glow(
                &mut mesh,
                rug,
                vec2(wide * 0.6, view.width * 0.08),
                light,
                k * 0.7,
            );
            painter.add(mesh);
            stand::paint_frame(&painter, screen, place, night, light, grow);
            gaze_at = ui
                .scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    ui.set_clip_rect(area.intersect(ui.clip_rect()));
                    self.ui_scene_screen(ui, screen, full)
                })
                .inner;
        }
        let Some(v) = &self.view else { return };
        let lobby = &mut self.lobby;

        // Le feu, et la lumière que les voix jettent autour d'elles.
        let night = darkness(hour);
        let [fx, fy, unit] = plan.fire;
        let hearth = view.at(fx, fy);
        let unit = unit * view.width;
        let mut mesh = Mesh::default();
        for p in lobby.people.values() {
            if let Some([x, y, size]) = p.at {
                let at = view.at(x, y);
                let size = size * view.width;
                let strength = p.near * (0.12 + 0.3 * p.smooth) * (0.45 + 0.55 * night);
                if strength > 0.01 {
                    glow(&mut mesh, at, vec2(1.5, 0.6) * size, p.color, strength);
                    let up = at - vec2(0.0, size * 0.35);
                    glow(
                        &mut mesh,
                        up,
                        vec2(1.15, 1.1) * size,
                        p.color,
                        strength * 0.7,
                    );
                }
            }
        }
        painter.add(std::mem::take(&mut mesh));

        // Les personnes, du fond vers l'avant, le feu parmi elles.
        let speaker = lobby.heard.and_then(|(id, _)| {
            let [x, y, size] = lobby.people.get(&id)?.at?;
            Some((id, view.at(x, y - size * 0.4 * RATIO)))
        });
        let mut order: Vec<ClientId> = lobby.people.keys().copied().collect();
        let depth = |p: &Person| p.at.map_or(0.0, |a| a[1]);
        order.sort_by(|a, b| {
            let (a, b) = (&lobby.people[a], &lobby.people[b]);
            depth(a).total_cmp(&depth(b))
        });
        let solids = lobby.solids.clone();
        let solid = self.settings.solid() && !solids.broken();
        let own_fire = solid.then_some((&painter, &solids));
        let mut fire_done = false;
        let mut names: Vec<(ClientId, Pos2, f32)> = Vec::new();
        let mut moving = turning || spreading || lobby.before.is_some() || lobby.coming.is_some();
        for id in order {
            let startled = lobby.startled(id);
            let Some(p) = lobby.people.get_mut(&id) else {
                continue;
            };
            let Some(&seat) = plan.seats.get(p.seat) else {
                continue;
            };
            let is_me = id == v.me;
            // Un arrivant s'allume quand le nouveau lieu atteint sa place.
            let ready = !awaited
                && (journey.as_ref()).is_none_or(|j| j.shown(view.at(seat[0], seat[1])) > 0.5);
            if p.gone || ready || p.life > 0.5 {
                let (goal, rate) = if p.gone { (0.0, 5.5) } else { (1.0, 3.8) };
                ease(&mut p.life, goal, rate, dt);
            }
            if calm {
                p.life = if p.gone { 0.0 } else { 1.0 };
            }
            moving |= p.life < 0.98 || startled.is_some();
            let base = p.base.get_or_insert(seat);
            for (v, to) in base.iter_mut().zip(seat) {
                ease(v, to, 4.5, dt);
            }
            let spread = plan.seat(p.seat, crowd);
            let at = std::array::from_fn(|i| base[i] + spread[i] - seat[i]);
            p.at = Some(at);
            let [x, y, size] = at;
            if !fire_done && y > fy {
                fire_done = true;
                paint_fire(
                    &mut mesh,
                    hearth,
                    unit,
                    lobby.fire,
                    time,
                    pixel,
                    Some(plan.bed),
                    own_fire,
                );
                // Tout de suite : ceux qui sont devant le feu se peignent par-dessus.
                painter.add(std::mem::take(&mut mesh));
            }
            let (foot, size) = (view.at(x, y), size * view.width);
            let rate = if p.level > p.smooth { 14.0 } else { 6.0 };
            ease(&mut p.smooth, p.level, rate, dt);
            let near = p.spoke.is_some_and(|s| s.elapsed().as_secs_f32() < 1.2);
            ease(&mut p.near, if near { 1.0 } else { 0.0 }, 5.0, dt);
            // Le volume que je laisse à cette personne raccourcit ses mèches.
            let volume = if is_me {
                1.0
            } else {
                self.controls.user_volume(id)
            };
            let goal = Pose::of(p.mood).lowered((1.0 - volume).max(0.0) * 0.6);
            p.pose = p.pose.toward(goal, 1.0 - (-dt * 5.0).exp());
            let startle = startled.unwrap_or_default();
            ease(&mut p.lean, startle.lean, 16.0, dt);
            let screen = gaze_at.filter(|_| !is_me);
            let other = speaker.filter(|(s, _)| *s != id).map(|(_, at)| at);
            let target = screen.or(other).unwrap_or(hearth);
            let mut to = (target - (foot - vec2(0.0, size * 0.4))).normalized();
            // Un demi-tour, avec un petit saut.
            let (mut back, mut spin, mut hop) = (false, 0.0, 0.0);
            if is_me {
                let goal = if lobby.facing { 1.0 } else { 0.0 };
                let step = if calm { 1.0 } else { dt / 0.55 };
                p.turn += (goal - p.turn).clamp(-step, step);
                moving |= p.turn != goal;
                let k = p.turn * p.turn * (3.0 - 2.0 * p.turn);
                back = k < 0.5;
                spin = PI * if back { k } else { k - 1.0 };
                hop = (k * PI).sin() * size * 0.07;
                if lobby.facing {
                    to = vec2(0.0, 0.1);
                }
            }
            ease(&mut p.gaze.x, to.x, 7.0, dt);
            ease(&mut p.gaze.y, to.y, 7.0, dt);
            ease(
                &mut p.aim,
                if screen.is_some() { 1.0 } else { 0.0 },
                6.0,
                dt,
            );
            p.blink -= dt;
            if p.blink < -0.15 {
                p.blink = 2.2 + chance(id ^ t.to_bits()) * 4.5;
            }
            let body = Rect::from_center_size(
                foot - vec2(0.0, size * 0.42),
                vec2(size * 0.78, size * 0.95),
            );
            p.body = Some(body);
            if !is_me && !p.gone {
                tour::mark(&ctx, Spot::Someone, body);
            }
            let r = ui.interact(
                body,
                ui.id().with(("flamme", id)),
                if p.gone {
                    egui::Sense::hover()
                } else {
                    egui::Sense::click()
                },
            );
            let mut color = p.color;
            if r.hovered() {
                color = mix(color, Color32::WHITE, 0.12);
            }
            if whispering && !is_me {
                color = color.gamma_multiply(0.75);
            }
            // La lumière du lieu à sa place, et le feu, plus fort la nuit.
            let around = (lobby.scene.as_ref()).and_then(|s| s.tones.get(p.seat).copied());
            let tone = p.tone.get_or_insert(around.unwrap_or([0.6; 3]));
            for (v, to) in tone.iter_mut().zip(around.unwrap_or([0.6; 3])) {
                ease(v, to, 3.0, dt);
            }
            let [red, green, blue] = *tone;
            let mean = (0.3 * red + 0.55 * green + 0.15 * blue).max(0.02);
            let far = hearth - (foot - vec2(0.0, size * 0.35));
            let near = (1.0 - far.length() / (view.width * 0.42)).clamp(0.35, 1.0);
            let light = flame::Light {
                sky: tone.map(|c| (c / mean).clamp(0.55, 1.6)),
                day: ((mean - 0.12) / 0.45).clamp(0.0, 1.0),
                fire: far.normalized(),
                behind: y > fy,
                warm: near * (0.35 + 0.65 * lobby.fire) * (0.35 + 0.65 * night),
                own: (p.near * (0.5 + 0.5 * p.smooth)).max(if solid { 0.30 * night } else { 0.0 }),
            };
            // Son ombre, sur le siège, du côté opposé au feu. Elle rétrécit sous un bond.
            let away = -far.normalized() * size * vec2(0.10, 0.05);
            let spread = vec2(0.50, 0.15) * size * (1.0 - 0.35 * startle.hop.min(1.6));
            let mut art = Art::new(&ctx);
            shadow(&mut art.mesh, foot + away, spread, 0.42 * p.life.min(1.0));
            let ground = foot;
            let foot = foot - vec2(0.0, hop);
            let mut flame = Flame {
                form: &p.form,
                now: Now {
                    t: time,
                    level: if calm { 0.0 } else { p.smooth },
                    pose: p.pose,
                    life: p.life,
                    lean: p.lean,
                    shock: startle.shock,
                    shout: if calm { 0.0 } else { p.cry.now },
                    gum: if calm { Gum::default() } else { p.gum },
                },
                mood: p.mood,
                color,
                gaze: Gaze {
                    x: p.gaze.x,
                    y: p.gaze.y,
                    aim: p.aim,
                    blink: p.blink < 0.0 && !calm,
                },
                back,
                spin,
                light: Some(light),
            };
            startle.turn(&mut flame);
            // L'ombre reste au sol.
            std::mem::replace(&mut art, Art::new(&ctx)).paint(&painter);
            if solid {
                flame.behind(&mut art, foot, size, pixel);
                startle.bend(&mut art, foot, size);
                std::mem::replace(&mut art, Art::new(&ctx)).paint(&painter);
                let shown = (p.life * 9.0).clamp(0.0, 1.0);
                let mut volume = flame.volume(foot, size);
                startle.bend_volume(&mut volume, foot, size);
                painter.add(solids.flame(volume, light, shown));
                flame.over(&mut art, foot, size, pixel);
            } else {
                flame.mesh(&mut art, foot, size, pixel);
            }
            startle.bend(&mut art, foot, size);
            art.paint(&painter);
            startle.paint(&painter, foot, size);
            names.push((id, ground, size));
            if is_me && !p.gone {
                let tip = tr("Te retourner");
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
                let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                let r = r.on_hover_text(tip);
                if v.my().is_some_and(|me| pick::clicked(&r, v, me, actions)) {
                    continue;
                }
                if r.clicked() {
                    lobby.facing = !lobby.facing;
                    ctx.request_repaint();
                }
                continue;
            }
            let Some(c) = v.clients.get(&id).filter(|_| !is_me && !p.gone) else {
                continue;
            };
            r.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &c.nickname)
            });
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if pick::clicked(&r, v, c, actions) {
                // Choisie, ou retirée du groupe.
            } else if r.double_clicked() {
                actions.push(Action::OpenDm(id));
            } else if r.clicked() {
                actions.push(Action::Card(profile::Card {
                    identity: c.identity.clone(),
                    name: c.nickname.clone(),
                    anchor: body,
                }));
            }
            let friends: HashSet<String> =
                HashSet::from_iter((self.settings.friends.iter()).map(|f| f.identity.clone()));
            user_menu(&r, v, c, &self.controls, &friends, actions);
        }
        if !fire_done {
            paint_fire(
                &mut mesh,
                hearth,
                unit,
                lobby.fire,
                time,
                pixel,
                Some(plan.bed),
                own_fire,
            );
        }
        painter.add(mesh);
        lobby.people.retain(|_, p| !p.gone || p.life > 0.02);

        // Noms et bulles, jamais cachés par un voisin.
        let aside = self.controls.aside(v.me);
        let mut heads = Vec::new();
        let mut plates = Vec::new();
        for (id, foot, size) in names {
            let Some(p) = lobby.people.get(&id) else {
                continue;
            };
            let name = if id == v.me { tr("Toi") } else { &p.name };
            let tag = Tag {
                mood: p.mood,
                talking: p.talking,
                muzzled: v.muzzled.contains(&id),
                aside: aside.contains(&id),
                eye: v.eye_of(id),
                show: p.life.min(1.0),
            };
            let plate = NamePlate::new(&painter, area, name, tag);
            let spot = Named {
                foot,
                size,
                x: within(foot.x, plate.half + plate.gap, area),
                half: plate.half,
                low: foot.y + plate_drop(&p.form, size, p.pose.sag),
                high: foot.y - size - 14.0,
                up: p.up,
            };
            plates.push((id, plate, spot));
        }
        let spots: Vec<Named> = plates.iter().map(|(_, _, spot)| *spot).collect();
        let raised = raised(&spots, area, stand);
        for ((id, plate, spot), up) in plates.into_iter().zip(raised) {
            let Some(p) = lobby.people.get_mut(&id) else {
                continue;
            };
            let (foot, size) = (spot.foot, spot.size);
            // Il change de côté d'un glissement ; à l'arrivée, il y est déjà.
            let goal = f32::from(up);
            if calm || p.up.is_none() || (goal - p.raise).abs() < 0.01 {
                p.raise = goal;
            } else {
                ease(&mut p.raise, goal, 12.0, dt);
                moving = true;
            }
            p.up = Some(up);
            let y = egui::lerp(spot.low..=spot.high, p.raise.min(1.0))
                - NAME_STEP * (p.raise - 1.0).max(0.0);
            plate.paint(&painter, area, pos2(foot.x, y), p.smooth, t);
            if v.picked.contains(&id) {
                let up = vec2(size * 0.42, -size * 0.8);
                pick::badge(&painter, foot + up, 11.0);
            }
            let lift = NAME_STEP * p.raise;
            let said = p.speech(&painter, area, foot, size, lift);
            let speaks = said.is_some();
            moving |= speaks;
            // Un clic mène au message, dans le tchat.
            if let Some((spot, message)) = said.filter(|(_, message)| *message != 0) {
                let tip = tr("Voir le message");
                let r = ui
                    .interact(spot, ui.id().with(("dit", id)), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
                // Sous la souris, elle ne part pas toute seule.
                if let Some(said) = p.bubble.as_mut().filter(|_| r.hovered()) {
                    said.at = (said.at + Duration::from_secs_f32(dt)).min(Instant::now());
                }
                if r.clicked() {
                    p.bubble = None;
                    actions.push(Action::GoTo(message));
                }
            }
            if !p.gone {
                // Ce qu'elle dit dans le canal reste lisible, juste en dessous.
                let up = size * 1.05 + lift + if speaks { 38.0 } else { 0.0 };
                heads.push(Head {
                    who: id,
                    at: foot - vec2(0.0, up),
                });
            }
        }
        self.ui_perched(ui, area, &heads);
        if !self.whole {
            self.ui_scene_button(ui, area, hour);
            self.ui_scene_corner(ui, area);
        }
        if !calm {
            let busy = sum > 0.02 || moving || self.lobby.fire > 0.3;
            pace::animate(&ctx, if busy { pace::LIVELY } else { pace::REST });
        }
    }

    /// L'heure et les réglages de la scène, en haut à droite.
    fn ui_scene_button(&mut self, ui: &mut egui::Ui, area: Rect, hour: f32) {
        let time = format!("{:02}:{:02}", hour as u32, (hour.fract() * 60.0) as u32);
        let painter = ui.painter().clone();
        let time = painter.layout_no_wrap(time, bold_font(14.0), Color32::WHITE);
        let size = vec2(time.size().x + 78.0, 36.0);
        let min = pos2(area.right() - size.x - 14.0, area.top() + 14.0);
        let spot = Rect::from_min_size(min, size);
        let r = ui.interact(spot, ui.id().with("lieu"), egui::Sense::click());
        let tip = tr("Réglages de la scène");
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        let open = self.side_open() && self.side_tab() == SCENE_TAB;
        let hot = r.hovered() || r.has_focus();
        let fill = if hot || open {
            Color32::from_rgb(0x2d, 0x2e, 0x34)
        } else {
            INK.gamma_multiply(0.82)
        };
        painter.rect_filled(spot, 18.0, fill);
        let y = spot.center().y;
        let dim = Color32::from_rgb(0xc5, 0xc7, 0xcf);
        let glyph = if darkness(hour) > 0.5 {
            icons::MOON
        } else {
            icons::SUN
        };
        icons::paint(&painter, glyph, pos2(spot.left() + 18.0, y), 17.0, dim);
        let at = pos2(spot.left() + 32.0, y - time.size().y / 2.0);
        painter.galley(at, time, Color32::WHITE);
        let ink = match (open, hot) {
            (true, _) => Color32::from_rgb(0xff, 0x8a, 0x5c),
            (_, true) => Color32::WHITE,
            _ => dim,
        };
        let at = pos2(spot.right() - 20.0, y);
        icons::paint(&painter, icons::SETTINGS, at, 19.0, ink);
        if r.on_hover_text(tip).clicked() {
            self.settings.side_tab = SCENE_TAB;
            self.set_side_open(!open);
            self.settings.save();
        }
    }

    /// Le panneau des réglages de la scène : la lumière, le lieu et les flammes.
    pub(super) fn ui_scene(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let channel = v.my_channel();
        let may = v.places.is_some() && v.manages(channel);
        let shared = (v.places.as_ref())
            .and_then(|p| p.get(&channel))
            .copied()
            .unwrap_or(0);
        let locked = place_locked(v, channel);
        let can_lock = may && v.locked_places.is_some();
        let (mut saved, mut hid) = (false, false);
        let mut send = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(theme::bold(tr("Réglages de la scène"), 17.0));
                ui.add_space(8.0);
                let s = &mut self.settings;
                let hint = tr(
                    "Seulement chez toi : le tchat prend toute la place, les membres à sa droite",
                );
                if form::toggle(ui, &mut s.scene_hidden, tr("Masquer la scène"), hint) {
                    saved = true;
                    hid = s.scene_hidden;
                }
                ui.add_space(12.0);
                ui.label(theme::title(tr("Lumière")));
                let lights = [(0, tr("Ton heure")), (1, tr("Jour")), (2, tr("Nuit"))];
                saved |= form::segments(ui, &mut s.lobby_light, &lights);
                ui.add_space(12.0);
                ui.label(theme::title(tr("Lieu")));
                if locked && !may {
                    form::note(ui, tr("Un admin a choisi ce lieu pour tout le canal."));
                }
                if may && !locked {
                    let whom = [(false, tr("Pour moi")), (true, tr("Pour tout le canal"))];
                    form::segments(ui, &mut self.lobby.for_all, &whom);
                }
                let for_all = may && (locked || self.lobby.for_all);
                let now = if for_all { shared } else { s.lobby_place };
                let (auto, hint) = if for_all {
                    (tr("Automatique"), tr("Zogmate choisit d'après le canal"))
                } else {
                    (tr("Celui du canal"), tr("Le même lieu que les autres"))
                };
                if for_all && can_lock {
                    let mut on = locked;
                    let hint = if locked {
                        tr("Tout le monde voit le lieu choisi ici")
                    } else {
                        tr("Tout le monde verra ce lieu, même ceux qui en ont choisi un autre")
                    };
                    if form::toggle(ui, &mut on, tr("Verrouiller la scène"), hint) {
                        // Déverrouillé, on reste sur le choix pour tout le canal.
                        self.lobby.for_all = true;
                        send = Some(zogmate_proto::ClientMsg::LockPlace {
                            channel,
                            locked: on,
                        });
                    }
                    ui.add_space(4.0);
                }
                let mut chosen = None;
                let free = may || !locked;
                if free && form::choice(ui, icons::PLACE, auto, hint, Some(now == 0)) {
                    chosen = Some(0);
                }
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let width = ((ui.available_width() - 8.0) / 2.0).floor();
                let ctx = ui.ctx().clone();
                let minis = self.lobby.minis.get_or_insert_with(|| minis(&ctx));
                let places = egui::Grid::new("lieux").spacing([8.0, 8.0]);
                let pick = |ui: &mut egui::Ui| {
                    for (i, (_, name)) in NAMES.iter().enumerate() {
                        let n = i as u8 + 1;
                        let picture = minis.get(i).and_then(Option::as_ref);
                        if place_card(ui, tr(name), picture, width, now == n) {
                            chosen = Some(n);
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                };
                if free {
                    places.show(ui, pick);
                }
                if let Some(place) = chosen.filter(|n| *n != now) {
                    if for_all {
                        send = Some(zogmate_proto::ClientMsg::SetPlace { channel, place });
                    } else {
                        s.lobby_place = place;
                        saved = true;
                    }
                }
                ui.add_space(12.0);
                ui.label(theme::title(tr("Animation")));
                let hint = super::weak::hint(s.solid_flames);
                if form::toggle(ui, &mut s.solid_flames, tr("Flammes en 3D"), hint) {
                    if s.solid_flames {
                        super::weak::insist_on_solid();
                    }
                    saved = true;
                }
                let hint = super::weak::calm_hint(s.calm);
                if form::toggle(ui, &mut s.calm, tr("Réduire les animations"), hint) {
                    if !s.calm {
                        super::weak::insist_on_motion();
                    }
                    saved = true;
                }
                ui.add_space(10.0);
            });
        if hid {
            self.leave_scene();
        }
        if saved {
            self.settings.save();
        }
        if let Some(msg) = send {
            self.send(msg);
        }
    }

    /// J'ai tiré un coin de l'écran. Un admin du canal change la taille chez tout
    /// le monde, au fil du geste ; les autres ne changent que la leur.
    pub(super) fn set_screen_size(&mut self, size: f32, done: bool) {
        let Some(v) = &mut self.view else { return };
        let channel = v.my_channel();
        let now = Instant::now();
        let percent = (size * 100.0).round() as u8;
        let mut tell = false;
        let may = v.manages(channel);
        let shared = v.screen_sizes.as_mut();
        if let Some(sizes) = shared.filter(|_| may) {
            let news = |(p, at): (u8, Instant)| p != percent && now - at > PACE;
            tell = done || self.lobby.told.is_none_or(news);
            sizes.insert(channel, percent);
            self.settings.screen_against = 0;
        } else {
            let sizes = v.screen_sizes.as_ref();
            let shared = sizes.and_then(|s| s.get(&channel)).copied();
            self.settings.screen_against = shared.unwrap_or(0);
        }
        self.settings.screen_size = size;
        self.lobby.sized = Some(now);
        if done {
            self.settings.save();
        }
        if tell {
            self.lobby.told = Some((percent, now));
            self.send(zogmate_proto::ClientMsg::SetScreenSize {
                channel,
                size: percent,
                moving: !done,
            });
        }
    }

    /// La bande en une ligne, sous un partage regardé.
    pub(super) fn ui_band(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let Some(v) = &self.view else { return };
        let area = ui.max_rect();
        let mine = v.my_channel();
        let levels = self.controls.levels.lock().map(|l| l.clone());
        let levels = levels.unwrap_or_default();
        let mut here: Vec<_> = v.humans_in(mine).collect();
        here.sort_by_key(|c| (c.id == v.me, c.nickname.to_lowercase()));
        let aside = self.controls.aside(v.me);
        let step = (area.width() / here.len().max(1) as f32).min(104.0);
        let left = area.center().x - step * here.len() as f32 / 2.0;
        let t = pace::clock(ui.ctx());
        for (i, c) in here.iter().enumerate() {
            let is_me = c.id == v.me;
            let voice = if is_me {
                let db = self.controls.input_level_db.load(Ordering::Relaxed) as f32;
                let on = self.controls.transmitting.load(Ordering::Relaxed);
                on.then(|| audio::level_of(db))
            } else {
                levels.get(&c.id).copied()
            };
            let mood = mood_of(c, v.away(c, voice.is_some()), voice.is_some());
            let id = ui.id().with(("bande", c.id));
            let level = ui
                .ctx()
                .animate_value_with_time(id, voice.unwrap_or(0.0), 0.12);
            let x = left + step * (i as f32 + 0.5);
            let spot =
                Rect::from_min_size(pos2(x - step / 2.0, area.top()), vec2(step, area.height()));
            let r = ui.interact(spot, id.with("clic"), egui::Sense::click());
            let center = pos2(x, area.top() + 36.0);
            let shown = if voice.is_some() {
                level.max(0.08)
            } else {
                0.0
            };
            let face = v.face(&c.identity);
            let startle = self.lobby.startled(c.id);
            let place = (center, 27.0);
            let moves = shown > 0.0 || startle.is_some();
            let stir = look::Stir::default().startled(startle);
            let voice = moves.then_some(shown);
            look::paint_with(ui, place, &c.nickname, face, mood, voice, stir);
            let name = if is_me { tr("Toi") } else { &c.nickname };
            // Sous ce qui pend de sa tenue.
            let at = pos2(x, area.top() + 86.0);
            let muzzled = v.muzzled.contains(&c.id);
            let tag = Tag {
                mood,
                talking: voice.is_some(),
                muzzled,
                aside: aside.contains(&c.id),
                eye: v.eye_of(c.id),
                show: 1.0,
            };
            NamePlate::new(ui.painter(), spot, name, tag).paint(ui.painter(), spot, at, level, t);
            if v.picked.contains(&c.id) {
                pick::badge(ui.painter(), center + vec2(19.0, -17.0), 9.0);
            }
            if !pick::clicked(&r, v, c, actions) && r.clicked() {
                actions.push(Action::Card(profile::Card {
                    identity: c.identity.clone(),
                    name: c.nickname.clone(),
                    anchor: spot,
                }));
            }
        }
    }

    /// Scène masquée et rien d'autre à montrer : le tchat occupe le centre, et le
    /// panneau de droite montre les membres à sa place.
    pub(super) fn chat_fills(&self) -> bool {
        self.settings.scene_hidden && self.view.is_some() && !self.lobby_open()
    }

    /// Ce que montre le panneau de droite.
    pub(super) fn side_tab(&self) -> u8 {
        let tab = match self.settings.side_tab {
            // Une scène masquée n'a rien à régler.
            SCENE_TAB if self.settings.scene_hidden => 0,
            tab => tab,
        };
        match tab {
            0 if self.chat_fills() => 1,
            tab => tab,
        }
    }

    /// On vient de masquer la scène : le tchat au centre, les membres à droite.
    pub(super) fn leave_scene(&mut self) {
        self.chat.centered = false;
        self.settings.side_tab = 0;
        self.settings.show_people = true;
        self.narrow_side = false;
        self.settings.save();
    }

    /// Remet la scène au centre, et le tchat dans le panneau.
    pub(super) fn show_scene(&mut self) {
        self.settings.scene_hidden = false;
        self.show_chat();
        self.settings.save();
    }

    /// Le lobby a-t-il sa place au centre ? Un canal textuel ne l'y remplace que
    /// si on l'a demandé.
    pub(super) fn lobby_open(&self) -> bool {
        if self.settings.scene_hidden {
            // Sans la scène, seuls un partage ou un jeu prennent la place du tchat.
            return self.view.is_some() && (self.stage_open() || self.game_shown());
        }
        self.view.as_ref().is_some_and(|v| {
            !self.chat.centered
                || !matches!(v.tab, ChatTab::Channel(c) if v.text_only(c))
                || self.stage_open()
        })
    }
}

/// Un nom de la scène, et ses deux milieux possibles : sous la flamme ou au-dessus.
#[derive(Clone, Copy)]
struct Named {
    foot: Pos2,
    size: f32,
    x: f32,
    half: f32,
    low: f32,
    high: f32,
    /// Où il est déjà, pour ne pas hésiter.
    up: Option<u8>,
}

/// Ce que monte un nom pour passer par-dessus un autre.
const NAME_STEP: f32 = 28.0;

/// Sous sa flamme, un nom peut couvrir quelqu'un : il passe alors au-dessus d'elle.
///
/// `names` va du fond vers l'avant. Rend 0 en dessous, 1 au-dessus, 2 un cran plus
/// haut encore. `screen` : l'écran du lieu, à ne pas cacher. Même règle que
/// `raisedNames` dans `lobby.js`.
fn raised(names: &[Named], area: Rect, screen: Option<Rect>) -> Vec<u8> {
    let common = |a: Rect, b: Rect| {
        let both = a.intersect(b);
        both.width().max(0.0) * both.height().max(0.0)
    };
    let body = |n: &Named, high: f32| {
        let half = n.size * 0.34;
        let top = n.foot.y - n.size * high;
        Rect::from_x_y_ranges(n.foot.x - half..=n.foot.x + half, top..=n.foot.y)
    };
    let mut taken: Vec<Rect> = Vec::new();
    let mut found = vec![0; names.len()];
    // Ceux de devant choisent d'abord.
    for (i, n) in names.iter().enumerate().rev() {
        let low = n.low.min(area.bottom() - 18.0);
        let mut best = (f32::INFINITY, 0, Rect::NOTHING);
        for (up, y) in [(0, low), (1, n.high), (2, n.high - NAME_STEP)] {
            let plate = Rect::from_center_size(pos2(n.x, y), vec2(n.half * 2.0, 26.0));
            if up > 0 && plate.top() < area.top() + 4.0 {
                continue;
            }
            let others = names.iter().enumerate().filter(|(j, _)| *j != i);
            // Juste au-dessus de quelqu'un du fond, on le prendrait pour le sien.
            let high = |o: &Named| if o.foot.y < n.foot.y { 1.2 } else { 0.78 };
            let bodies: f32 = others.map(|(_, o)| common(plate, body(o, high(o)))).sum();
            let plates: f32 = taken.iter().map(|r| common(plate, *r)).sum();
            let hidden = screen.map_or(0.0, |r| common(plate, r));
            let habit = if n.up == Some(up) { 0.1 } else { 0.0 };
            let cost = bodies
                + 2.0 * plates
                + 4.0 * hidden
                + plate.area() * (0.12 * f32::from(up) - habit);
            if cost < best.0 {
                best = (cost, up, plate);
            }
        }
        taken.push(best.2);
        found[i] = best.1;
    }
    found
}

/// Ce qu'un nom dit de la personne.
#[derive(Clone, Copy)]
struct Tag {
    mood: Mood,
    talking: bool,
    muzzled: bool,
    /// Elle et moi nous chuchotons : tout le cartouche passe à l'orange.
    aside: bool,
    eye: Option<bool>,
    show: f32,
}

/// Nom d'une personne près de sa flamme, avec ses braises quand elle parle.
struct NamePlate {
    tag: Tag,
    galley: std::sync::Arc<egui::Galley>,
    marks: Vec<&'static str>,
    glow: bool,
    pad: f32,
    gap: f32,
    /// La moitié de sa largeur.
    half: f32,
}

impl NamePlate {
    fn new(painter: &egui::Painter, area: Rect, name: &str, tag: Tag) -> Self {
        let ink = if tag.aside { INK } else { Color32::WHITE }.gamma_multiply(tag.show);
        let mut short: String = name.chars().take(18).collect();
        if short.len() < name.len() {
            short.push('…');
        }
        // Dans une bande serrée, le contour suffit à dire qui parle.
        let tight = area.width() < 100.0;
        let mut marks = Vec::new();
        match tag.mood {
            Mood::Mute => marks.push(icons::MIC_OFF),
            // Il n'entend personne ; ses braises disent si on l'entend, lui.
            Mood::Deaf => marks.push(icons::HEADSET_OFF),
            Mood::Away => marks.push(icons::MOON),
            _ if tag.muzzled => marks.push(icons::MIC_OFF),
            _ => {}
        }
        if tag.aside {
            marks.insert(0, icons::WHISPER);
        }
        // Il regarde un stream : en couleur si c'est le mien.
        if tag.eye.is_some() {
            marks.push(icons::EYE);
        }
        if tight {
            marks.truncate(1);
        }
        let glow = tag.talking && !tight && !tag.aside;
        let extra = marks.len() as f32 * 20.0 + if glow { 24.0 } else { 0.0 };
        let pad = if tight { 8.0 } else { 12.0 };
        let gap = if tight { 2.0 } else { 6.0 };
        let mut job = egui::text::LayoutJob::simple_singleline(short, bold_font(14.0), ink);
        let room = area.width() - 2.0 * (pad + gap) - extra;
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(16.0));
        let galley = painter.layout_job(job);
        let half = (galley.size().x + 2.0 * pad + extra) / 2.0;
        Self {
            tag,
            galley,
            marks,
            glow,
            pad,
            gap,
            half,
        }
    }

    /// `at` : son milieu.
    fn paint(self, painter: &egui::Painter, area: Rect, at: Pos2, level: f32, t: f32) {
        let Tag {
            aside, eye, show, ..
        } = self.tag;
        let ink = if aside { INK } else { Color32::WHITE }.gamma_multiply(show);
        let x = within(at.x, self.half + self.gap, area);
        let y = at.y.min(area.bottom() - 18.0);
        let plate = Rect::from_center_size(pos2(x, y), vec2(self.half * 2.0, 26.0));
        let fill = if aside {
            ORANGE.gamma_multiply(show)
        } else {
            INK.gamma_multiply(0.92 * show)
        };
        painter.rect_filled(plate, 13.0, fill);
        if self.tag.talking {
            let line = egui::Stroke::new(2.0_f32, ORANGE.gamma_multiply(show));
            painter.rect_stroke(plate, 13.0, line, egui::StrokeKind::Outside);
        }
        let mut left = plate.left() + self.pad;
        let size = self.galley.size();
        painter.galley(pos2(left, y - size.y / 2.0), self.galley, ink);
        left += size.x + 6.0;
        if self.glow {
            let spot = Rect::from_min_size(pos2(left, y - 8.0), vec2(16.0, 16.0));
            let off = Color32::from_rgb(0x3b, 0x3c, 0x44);
            flame::embers(painter, spot, (4, 4), t, level, off);
            left += 24.0;
        }
        for m in self.marks {
            let tint = if aside {
                INK
            } else if m == icons::MOON {
                Color32::from_rgb(0x8f, 0xa3, 0xd9)
            } else if m == icons::EYE {
                match eye {
                    Some(true) => ORANGE,
                    _ => Color32::from_gray(200),
                }
            } else {
                Color32::from_rgb(0xff, 0xa8, 0xb8)
            };
            let at = pos2(left + 7.0, y);
            icons::paint(painter, m, at, 15.0, tint.gamma_multiply(show));
            left += 20.0;
        }
    }
}

/// Milieu d'une étiquette posée en `x` sans sortir de `area`. `half` : la moitié de
/// sa largeur, marge comprise. Trop large pour la place, elle part du bord gauche.
fn within(x: f32, half: f32, area: Rect) -> f32 {
    let least = area.left() + half;
    x.clamp(least, (area.right() - half).max(least))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le nom d'une flamme endormie ou debout passe sous sa cravate et sa barbe.
    #[test]
    fn a_name_clears_what_hangs() {
        use zogmate_proto::skin as slots;
        let drop = |slot: usize, item: u8, sag: f32| {
            let mut skin = [0; 10];
            skin[slot] = item;
            plate_drop(&Form::new("a", 0).dressed(&skin), 200.0, sag)
        };
        let bare = drop(slots::TRIM, 0, 0.0);
        // Le bas de la cravate est 56 points sous le pied, pour une flamme de 400.
        let tie = drop(slots::TRIM, 16, 0.0);
        assert!(tie - 13.0 > 28.0 && tie > bare, "{tie} {bare}");
        assert!(drop(slots::TRIM, 16, 0.13) > tie);
        assert!(drop(slots::BEARD, 21, 0.0) > tie);
    }

    #[test]
    fn a_label_wider_than_the_scene_still_has_a_place() {
        let area = Rect::from_min_size(pos2(100.0, 0.0), vec2(300.0, 200.0));
        assert_eq!(within(120.0, 50.0, area), 150.0);
        assert_eq!(within(390.0, 50.0, area), 350.0);
        assert_eq!(within(250.0, 210.0, area), 310.0);
    }

    /// Chaque lieu a ses places et s'ouvre à toute heure.
    #[test]
    fn a_shout_stands_out_from_a_voice() {
        // (habitude, cri attendu, force)
        let hear = |cry: &mut Cry, level: f32, seconds: f32| {
            for i in 0..(seconds * 50.0) as i32 {
                // Une voix monte et descend à chaque syllabe.
                let beat = 0.88 + 0.12 * (i as f32 * 0.5).sin();
                cry.hear(Some(level * beat), 0.02);
            }
            cry.now
        };
        for usual in [0.45, 0.6, 0.75] {
            let mut cry = Cry::default();
            assert!(hear(&mut cry, usual, 20.0) < 0.05, "parle : {usual}");
            assert!(hear(&mut cry, 1.0, 0.8) > 0.6, "crie : {usual}");
            for _ in 0..100 {
                cry.hear(None, 0.02);
            }
            assert!(cry.now < 0.05, "se tait : {usual}");
        }
        // Un micro faible n'atteint jamais le haut de l'échelle.
        let mut cry = Cry::default();
        assert!(hear(&mut cry, 0.3, 20.0) < 0.05);
        assert!(hear(&mut cry, 0.68, 0.8) > 0.6);
    }

    /// Avec du monde, chacun a sa place à l'écran, dans tous les lieux.
    #[test]
    fn a_crowd_spreads_the_circle() {
        for place in 1..=PLACES {
            let plan = plan(place);
            assert_eq!(plan.crowd(2, 1.0), 0.0);
            assert_eq!(plan.crowd(6, 1.0), 1.0);
            assert_eq!(plan.crowd(18, 1.0), 2.0);
            // Dans une fenêtre étroite, personne ne sort du cadre.
            assert_eq!(plan.crowd(18, 0.4), 0.0);
            for seat in 0..plan.seats.len() {
                assert_eq!(plan.seat(seat, 0.0), plan.seats[seat]);
            }
            // Les corps des deux qui se cachaient, à gauche, ne se touchent plus.
            let apart = |crowd: f32| {
                let ([x, _, a], [far, _, b]) = (plan.seat(6, crowd), plan.seat(2, crowd));
                (x - far).abs() - 0.39 * (a + b)
            };
            assert!(apart(0.0) < -0.05 && apart(1.0) > 0.0, "lieu {place}");
        }
    }

    #[test]
    fn a_name_moves_off_a_neighbour() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let named = |x: f32, y: f32, up| Named {
            foot: pos2(x, y),
            size: 100.0,
            x,
            half: 40.0,
            low: y + 25.0,
            high: y - 114.0,
            up,
        };
        // Seul, le nom reste dessous ; devant quelqu'un d'autre, il monte.
        assert_eq!(raised(&[named(300.0, 300.0, None)], area, None), [0]);
        let two = [named(300.0, 300.0, None), named(310.0, 380.0, None)];
        assert_eq!(raised(&two, area, None), [1, 0]);
        // Pas de place en haut : il reste dessous.
        let high = [named(300.0, 110.0, None), named(310.0, 190.0, None)];
        assert_eq!(raised(&high, area, None), [0, 0]);
        // Entre deux côtés qui se valent presque, il ne bouge pas.
        let edge = |up| [named(300.0, 300.0, up), named(372.0, 380.0, None)];
        assert_eq!(raised(&edge(Some(1)), area, None)[0], 1);
    }

    #[test]
    fn nobody_shares_a_seat() {
        let me = 50;
        let (mut before, mut state) = (HashMap::new(), 7u32);
        for round in 0..4000 {
            // Des gens de tous numéros vont et viennent, parfois à la chaîne.
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let crowd = (state >> 9).wrapping_mul(0x9E37_79B9);
            let ids = (40..64).filter(|id| *id == me || (crowd >> (id - 40)) & 1 == 1);
            let ids: Vec<ClientId> = ids.collect();
            let seats = seating(&before, &ids, me, 19);
            assert_eq!(seats.len(), ids.len());
            assert_eq!(seats[&me], MINE);
            let real: Vec<usize> = seats.values().copied().filter(|s| *s < 19).collect();
            let unique: HashSet<usize> = real.iter().copied().collect();
            assert_eq!(unique.len(), real.len(), "tour {round}");
            assert_eq!(real.len(), ids.len().min(19), "tour {round}");
            for (id, (seat, gone)) in &before {
                if !gone && *seat < 19 && ids.contains(id) {
                    assert_eq!(seats[id], *seat, "déjà assis, tour {round}");
                }
            }
            // Un parti reste une image ou deux, le temps de s'éteindre.
            before.retain(|id, (_, gone)| ids.contains(id) || !std::mem::replace(gone, true));
            before.extend(seats.iter().map(|(id, seat)| (*id, (*seat, false))));
        }
    }

    #[test]
    fn a_newcomer_with_a_smaller_number_finds_a_free_seat() {
        let before = HashMap::from([(9, (0, false)), (12, (1, false)), (5, (MINE, false))]);
        let seats = seating(&before, &[3, 5, 9, 12], 5, 19);
        assert_eq!((seats[&9], seats[&12], seats[&3]), (0, 1, 2));
    }

    /// Le vide autour des coussins ne va pas dans la carte graphique, et ce qui reste
    /// garde sa place dans le décor.
    #[test]
    fn the_seats_come_without_the_void_around() {
        let mut all = image::RgbaImage::new(40, 20);
        all.put_pixel(10, 5, image::Rgba([255, 0, 0, 255]));
        all.put_pixel(29, 19, image::Rgba([0, 255, 0, 255]));
        let (kept, part) = trimmed(&all);
        // Un point de vide autour, sauf au bord de l'image.
        assert_eq!(kept.size, [22, 16]);
        assert_eq!(kept.pixels[22 + 1], Color32::RED);
        assert_eq!(kept.pixels[15 * 22 + 20], Color32::GREEN);
        assert_eq!(part.min, pos2(9.0 / 40.0, 4.0 / 20.0));
        assert_eq!(part.max, pos2(31.0 / 40.0, 1.0));
        assert_eq!(trimmed(&image::RgbaImage::new(4, 4)).0.size, [2, 2]);
    }

    #[test]
    fn every_place_is_complete() {
        let ctx = egui::Context::default();
        for place in 1..=PLACES {
            let plan = plan(place);
            assert!(plan.seats.len() > MINE + 8);
            for hour in 0..4 {
                let want = Want {
                    place,
                    light: (hour, hour, 0.0),
                    width: 160,
                };
                assert!(bake(&ctx, want).is_some(), "{place} {hour}");
            }
        }
    }

    /// La lumière change sans saut, d'un bout à l'autre de la journée.
    #[test]
    fn the_light_follows_the_day() {
        assert_eq!(light(2.0), (3, 3, 0.0));
        assert_eq!(light(14.0), (1, 1, 0.0));
        let mut last = darkness(0.0);
        for i in 0..24 * 60 {
            let now = darkness(i as f32 / 60.0);
            assert!((now - last).abs() < 0.08, "saut à {i} min");
            last = now;
        }
        assert_eq!(last, 1.0);
    }

    /// Quelle que soit la fenêtre, l'image la remplit et mon nom reste visible.
    #[test]
    fn the_scene_fills_the_window() {
        let sizes = [vec2(400.0, 700.0), vec2(844.0, 660.0), vec2(1500.0, 620.0)];
        for (size, foot) in sizes
            .into_iter()
            .flat_map(|s| [(s, 40.0), (s, 75.0), (s, 153.0)])
        {
            let area = Rect::from_min_size(pos2(66.0, 60.0), size);
            // Où qu'on regarde, et quel que soit le lieu.
            for (place, look) in (1..=PLACES).flat_map(|p| (0..25).map(move |i| (p, i))) {
                let look = vec2((look % 5) as f32 / 2.0 - 1.0, (look / 5) as f32 / 2.0 - 1.0);
                let plan = plan(place);
                let view = View::cover(area, foot, 0.0, look, plan);
                let most = plan.margin / 2.0;
                let covers = |k: f32| {
                    let k = 0.5 + k * plan.margin;
                    let (left, right) = (view.at(0.5 - most, k), view.at(0.5 + most, k));
                    let (top, low) = (view.at(k, 0.5 - most), view.at(k, 0.5 + most));
                    let (a, b) = (area.min + vec2(0.1, 0.1), area.max - vec2(0.1, 0.1));
                    left.x <= a.x && right.x >= b.x && top.y <= a.y && low.y >= b.y
                };
                let all = (-10..=10).all(|i| covers(i as f32 / 20.0));
                assert!(all, "{place} {size:?} {look:?} {:?}", view.pan);
            }
            let view = View::cover(area, foot, 0.0, egui::Vec2::ZERO, plan(1));
            let me = plan(1).seats[MINE];
            assert!(view.at(me[0], me[1]).y + 30.0 < area.bottom(), "{size:?}");
        }
    }
}

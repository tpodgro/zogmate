//! De quoi dessiner les mini-jeux du refuge : un plateau de 480 sur 320, des objets
//! rendus d'avance par `tools/gen-corvees.py`, et des formes simples.

use super::{lobby, parlor, theme};
use eframe::egui::{
    self, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};
use zogmate_proto::refuge::Place;

pub const WIDE: f32 = 480.0;
pub const HIGH: f32 = 320.0;
pub const GREEN: Color32 = rgb(0x7ed069);
pub const RED: Color32 = rgb(0xff5a52);
pub const GOLD: Color32 = rgb(0xffb45c);
pub const INK: Color32 = rgb(0x2a1c26);
pub const CREAM: Color32 = rgb(0xf8ead0);
pub const DULL: Color32 = rgb(0x5b4654);
pub const PLATE: Color32 = Color32::from_rgba_premultiplied(20, 12, 18, 209);
/// Les cinq couleurs des cloches et des fils.
pub const TINTS: [Color32; 5] = [
    rgb(0xff5a35),
    rgb(0xf4bb45),
    rgb(0x35ad93),
    rgb(0x6cb8ff),
    rgb(0xf08fc0),
];

pub const fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub type P = (f32, f32);

pub fn apart(a: P, b: P) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Le doigt ou la souris, en points du plateau.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Hand {
    /// Où il est, s'il est sur le plateau.
    pub at: Option<P>,
    pub down: bool,
    /// Il vient d'appuyer.
    pub pressed: bool,
    /// Le chemin fait depuis l'image d'avant.
    pub moved: f32,
}

impl Hand {
    /// Loin de tout quand il n'est pas là.
    pub fn spot(&self) -> P {
        self.at.unwrap_or((-999.0, -999.0))
    }

    pub fn over(&self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let (px, py) = self.spot();
        (px - x).abs() <= w / 2.0 && (py - y).abs() <= h / 2.0
    }
}

/// Le plateau à l'écran.
pub struct Easel<'a> {
    pub p: &'a Painter,
    pub area: Rect,
}

impl Easel<'_> {
    pub fn k(&self) -> f32 {
        self.area.width() / WIDE
    }

    pub fn at(&self, (x, y): P) -> Pos2 {
        self.area.min + vec2(x, y) * self.k()
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.at((x, y)), vec2(w, h) * self.k())
    }

    /// Le fond du plateau.
    pub fn ground(&self, name: &'static str) {
        let name = match name {
            "etabli" => "corvee-etabli.webp",
            "pierre" => "corvee-pierre.webp",
            "nappe" => "corvee-nappe.webp",
            "metal" => "corvee-metal.webp",
            "bureau" => "corvee-bureau.webp",
            "nuit" => "corvee-nuit.webp",
            _ => "corvee-jardin.webp",
        };
        self.p.rect_filled(self.area, 16.0, INK);
        if let Some(t) = parlor::ground(self.p.ctx(), name) {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let shape = egui::epaint::RectShape::filled(self.area, 16.0, Color32::WHITE);
            self.p.add(shape.with_texture(t.id(), uv));
        }
    }

    /// Un objet, centré là.
    pub fn put(&self, name: &str, x: f32, y: f32) {
        self.put_as(name, (x, y), 1.0, 0.0, 1.0);
    }

    /// Un objet agrandi, tourné (dans le sens des aiguilles d'une montre) et plus ou
    /// moins transparent.
    pub fn put_as(&self, name: &str, at: P, k: f32, turn: f32, alpha: f32) {
        self.squeeze(name, at, (k, k), turn, alpha);
    }

    pub fn squeeze(&self, name: &str, at: P, k: P, turn: f32, alpha: f32) {
        #[cfg(test)]
        assert!(parlor::has_thing(name), "« {name} » n'est pas dessiné");
        let Some(kit) = parlor::things(self.p.ctx()) else {
            return;
        };
        let Some((uv, size)) = kit.find(name) else {
            return;
        };
        let size = vec2(size.x * k.0, size.y * k.1) * self.k();
        let c = self.at(at);
        let mut mesh = Mesh::with_texture(kit.sheet.id());
        let ink = Color32::WHITE.gamma_multiply(alpha);
        mesh.add_rect_with_uv(Rect::from_center_size(c, size), uv, ink);
        mesh.rotate(egui::emath::Rot2::from_angle(turn), c);
        self.p.add(mesh);
    }

    /// Un carré de la carte (coin et côté, en cases), dans ce carré du plateau.
    pub fn piece(&self, place: Place, from: P, side: f32, at: P, size: f32) {
        let Some(t) = parlor::chart(self.p.ctx(), place) else {
            return;
        };
        let (w, h) = zogmate_server::games::chart::chart(place).size;
        let uv = |x: f32, y: f32| pos2(x / w as f32, y / h as f32);
        let uv = Rect::from_min_max(uv(from.0, from.1), uv(from.0 + side, from.1 + side));
        let to = Rect::from_center_size(self.at(at), egui::Vec2::splat(size * self.k()));
        self.p.image(t.id(), to, uv, Color32::WHITE);
    }

    pub fn slab(&self, x: f32, y: f32, w: f32, h: f32, round: f32, ink: Color32) {
        let r = self.rect(x, y, w, h);
        self.p.rect_filled(r, round * self.k(), ink);
    }

    pub fn frame(&self, x: f32, y: f32, w: f32, h: f32, round: f32, ink: Color32) {
        let r = self.rect(x, y, w, h);
        let line = Stroke::new(3.0 * self.k(), ink);
        self.p
            .rect_stroke(r, round * self.k(), line, StrokeKind::Middle);
    }

    pub fn disc(&self, at: P, r: f32, ink: Color32) {
        self.p
            .circle_filled(self.at(at), (r * self.k()).max(0.0), ink);
    }

    pub fn hoop(&self, at: P, r: f32, w: f32, ink: Color32) {
        let line = Stroke::new(w * self.k(), ink);
        self.p.circle_stroke(self.at(at), r * self.k(), line);
    }

    /// Tout le plateau, sauf ce cercle.
    pub fn outside(&self, at: P, r: f32, ink: Color32) {
        const N: u32 = 64;
        let mut mesh = Mesh::default();
        for n in 0..N {
            let a = n as f32 / N as f32 * std::f32::consts::TAU;
            for far in [r, WIDE + HIGH] {
                let spot = (at.0 + a.cos() * far, at.1 + a.sin() * far);
                mesh.colored_vertex(self.at(spot), ink);
            }
        }
        for n in 0..N {
            let (a, b) = (n * 2, (n + 1) % N * 2);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
        self.p.add(mesh);
    }

    /// Un trait aux bouts ronds.
    pub fn wire(&self, points: &[P], w: f32, ink: Color32) {
        if points.len() < 2 {
            return;
        }
        let line: Vec<Pos2> = points.iter().map(|q| self.at(*q)).collect();
        // Des bouts ronds se verraient à travers un trait transparent.
        if ink.a() == 255 && w > 2.0 {
            for end in [line[0], line[line.len() - 1]] {
                self.p.circle_filled(end, w * self.k() / 2.0, ink);
            }
        }
        self.p
            .add(Shape::line(line, Stroke::new(w * self.k(), ink)));
    }

    pub fn shape(&self, points: &[P], ink: Color32) {
        let points = points.iter().map(|q| self.at(*q)).collect();
        self.p.add(Shape::convex_polygon(points, ink, Stroke::NONE));
    }

    pub fn text(&self, text: impl ToString, at: P, size: f32, ink: Color32) {
        let font = theme::title_font(size * self.k());
        self.p
            .text(self.at(at), Align2::CENTER_CENTER, text, font, ink);
    }

    pub fn left(&self, text: impl ToString, at: P, size: f32, ink: Color32) {
        let font = theme::title_font(size * self.k());
        self.p
            .text(self.at(at), Align2::LEFT_CENTER, text, font, ink);
    }

    pub fn glow(&self, at: P, rx: f32, ry: f32, ink: Color32, strength: f32) {
        let size = vec2(rx, ry) * self.k();
        lobby::halo(self.p, self.at(at), size, ink, strength.clamp(0.0, 1.0));
    }

    /// Une plaque sombre pour ce qui s'écrit.
    pub fn plate(&self, x: f32, y: f32, w: f32, h: f32) {
        self.slab(x - w / 2.0, y - h / 2.0, w, h, 14f32.min(h / 2.0), PLATE);
    }

    /// Où l'on en est, un point par étape.
    pub fn pips(&self, x: f32, y: f32, done: usize, all: usize) {
        self.plate(x, y, all as f32 * 20.0 + 14.0, 22.0);
        for n in 0..all {
            let at = (x + (n as f32 - (all as f32 - 1.0) / 2.0) * 20.0, y);
            self.disc(at, 6.5, if n < done { GREEN } else { DULL });
        }
    }

    pub fn gauge(&self, x: f32, y: f32, w: f32, part: f32) {
        self.plate(x, y, w + 10.0, 20.0);
        if part > 0.01 {
            let full = (w * part.min(1.0)).max(10.0);
            self.slab(x - w / 2.0, y - 5.0, full, 10.0, 5.0, GREEN);
        }
    }

    /// Neuf signes, chacun sa forme et sa couleur.
    pub fn sign(&self, n: usize, at: P, r: f32, tint: Option<Color32>, alpha: f32) {
        const INKS: [u32; 9] = [
            0xff502b, 0xd99a1e, 0x2f9c86, 0x3f86d9, 0xd95a9c, 0x8a5fd0, 0x57a83f, 0xe0483a,
            0x4a6a8a,
        ];
        let ink = tint.unwrap_or(rgb(INKS[n])).gamma_multiply(alpha);
        let (x, y) = at;
        let to = |(a, b): P| (x + a * r, y + b * r);
        let bar = |a: f32, b: f32, w: f32, h: f32, round: f32| {
            self.slab(x + a * r, y + b * r, w * r, h * r, round * r, ink);
        };
        match n {
            0 => self.disc(at, r * 0.95, ink),
            1 => {
                // Une étoile n'est pas convexe : un cœur, et cinq branches.
                let spike = |i: usize, d: f32| {
                    let a = i as f32 / 10.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    to((a.cos() * d, a.sin() * d))
                };
                let heart: Vec<P> = (0..5).map(|i| spike(i * 2 + 1, 0.5)).collect();
                self.shape(&heart, ink);
                for i in 0..5 {
                    let sides = [
                        spike(i * 2 + 9, 0.5),
                        spike(i * 2, 1.12),
                        spike(i * 2 + 1, 0.5),
                    ];
                    self.shape(&sides, ink);
                }
            }
            2 => self.shape(&[(0.0, -1.05), (1.05, 0.85), (-1.05, 0.85)].map(to), ink),
            3 => bar(-0.88, -0.88, 1.76, 1.76, 0.2),
            4 => self.shape(
                &[(0.0, -1.15), (0.95, 0.0), (0.0, 1.15), (-0.95, 0.0)].map(to),
                ink,
            ),
            5 => self.hoop(at, r * 0.72, r * 0.42, ink),
            6 => {
                bar(-0.26, -1.0, 0.52, 2.0, 0.12);
                bar(-1.0, -0.26, 2.0, 0.52, 0.12);
            }
            7 => {
                for d in [-0.68, 0.0, 0.68] {
                    bar(-0.95, d - 0.2, 1.9, 0.4, 0.15);
                }
            }
            _ => {
                self.shape(&[(-0.95, -0.95), (0.95, -0.95), (0.0, 0.0)].map(to), ink);
                self.shape(&[(0.0, 0.0), (0.95, 0.95), (-0.95, 0.95)].map(to), ink);
            }
        }
    }
}

//! Ce qui vit derrière le dôme de « Sous l'océan » : des poissons, des requins, des
//! pieuvres, des tortues, des raies, des méduses et une baleine, des bulles et des rayons de
//! lumière. Les bêtes sont modélisées d'avance par `tools/gen-mer.py` ; leurs
//! chemins viennent de `places.json`, et la page web lit les mêmes.

use super::lobby::glow;
use super::theme::mix;
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, emath::Rot2, epaint::Vertex, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

#[derive(serde::Deserialize)]
pub struct Sea {
    /// Taille de l'image qui porte toutes les bêtes.
    #[serde(rename = "feuille")]
    sheet: [f32; 2],
    #[serde(rename = "betes")]
    beasts: HashMap<String, Beast>,
    #[serde(rename = "passants")]
    passers: Vec<Passer>,
    #[serde(rename = "montants")]
    risers: Vec<Riser>,
    /// D'où montent les bulles, en parts du lointain.
    #[serde(rename = "bulles")]
    springs: Vec<f32>,
    /// Couleur de l'eau et de la lumière qui y descend, aux quatre heures.
    #[serde(rename = "eau")]
    water: [[u8; 3]; 4],
    #[serde(rename = "lueur")]
    shine: [[u8; 3]; 4],
    /// Ce qu'il reste du jour sur les bêtes, aux quatre heures.
    #[serde(rename = "clarte")]
    bright: [f32; 4],
}

/// Une espèce : ses images dans la feuille, et sa nage.
#[derive(serde::Deserialize)]
struct Beast {
    #[serde(rename = "y")]
    top: f32,
    #[serde(rename = "taille")]
    size: [f32; 2],
    #[serde(rename = "images")]
    frames: usize,
    #[serde(rename = "rang")]
    row: usize,
    /// Battements par seconde.
    #[serde(rename = "rythme")]
    pace: f32,
    /// Part de l'eau qui la voile.
    #[serde(rename = "voile")]
    haze: f32,
    /// Ce que chaque battement la pousse en avant.
    #[serde(rename = "elan")]
    surge: f32,
    /// Elle fait sa propre lumière.
    #[serde(rename = "luit")]
    glows: bool,
}

/// Qui traverse : espèce, largeur, hauteur, montée, secondes, départ, sens, combien,
/// et leur écart.
#[derive(serde::Deserialize)]
struct Passer(String, f32, f32, f32, f32, f32, f32, u32, f32);
/// Qui monte du fond : espèce, largeur, abscisse, secondes et départ.
#[derive(serde::Deserialize)]
struct Riser(String, f32, f32, f32, f32);

/// La feuille est coupée en pages de cette hauteur : une petite carte graphique ne
/// prend pas plus grand. Aucune espèce n'est à cheval sur deux.
const PAGE: f32 = 2048.0;
/// D'un passage au suivant, en temps de traversée.
const CYCLE: f32 = 1.7;

/// La lumière d'une heure : deux des quatre, et la part de la seconde.
type Light = (usize, usize, f32);

fn color(of: &[[u8; 3]; 4], (a, b, k): Light) -> Color32 {
    let one = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
    mix(one(of[a]), one(of[b]), k)
}

impl Sea {
    /// La feuille des bêtes dans l'eau de cette heure : les plus lointaines s'y perdent.
    pub fn tinted(&self, mut all: image::RgbaImage, light: Light) -> Vec<egui::ColorImage> {
        let water = color(&self.water, light);
        let (a, b, k) = light;
        let day = self.bright[a] + (self.bright[b] - self.bright[a]) * k;
        let size = [all.width() as usize, all.height() as usize];
        for beast in self.beasts.values() {
            let rows = beast.frames.div_ceil(beast.row) * beast.size[1] as usize;
            let from = (beast.top as usize * size[0] * 4).min(all.len());
            let to = (from + rows * size[0] * 4).min(all.len());
            let day = if beast.glows { 1.0 } else { day };
            // Chaque couleur a sa table : l'image compte des millions de points.
            let table = [water.r(), water.g(), water.b()].map(|w| {
                std::array::from_fn::<u8, 256, _>(|v| {
                    let v = v as f32 * day;
                    (v + (f32::from(w) - v) * beast.haze) as u8
                })
            });
            let bytes: &mut [u8] = &mut all;
            for p in bytes[from..to].as_chunks_mut::<4>().0 {
                for (v, table) in p.iter_mut().zip(&table) {
                    *v = table[usize::from(*v)];
                }
            }
        }
        let pages = all.chunks(PAGE as usize * size[0] * 4);
        let page = |p: &[u8]| {
            egui::ColorImage::from_rgba_unmultiplied([size[0], p.len() / size[0] / 4], p)
        };
        pages.map(page).collect()
    }

    /// Tout ce qui bouge dans l'eau, dans le cadre du lointain.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        beasts: &[egui::TextureHandle],
        rect: Rect,
        light: Light,
        t: f32,
    ) {
        let mut behind = Mesh::default();
        self.rays(&mut behind, rect, light, 7, 1.0, t);
        painter.add(behind);
        // Du plus loin au plus près, chacune avec la page qui porte son espèce.
        let swim = |kind: &String, draw: &dyn Fn(&mut Mesh)| {
            let page = self.beasts.get(kind).map(|b| (b.top / PAGE) as usize);
            if let Some(texture) = page.and_then(|p| beasts.get(p)) {
                let mut mesh = Mesh::with_texture(texture.id());
                draw(&mut mesh);
                painter.add(mesh);
            }
        };
        for p in &self.passers {
            swim(&p.0, &|mesh| self.pass(mesh, rect, p, t));
        }
        for r in &self.risers {
            swim(&r.0, &|mesh| self.rise(mesh, rect, r, t));
        }
        let mut front = Mesh::default();
        self.bubbles(&mut front, rect, color(&self.shine, light), t);
        painter.add(front);
    }

    /// Des rayons qui descendent de la surface et balancent avec la houle.
    pub fn rays(&self, mesh: &mut Mesh, rect: Rect, light: Light, many: u32, force: f32, t: f32) {
        const ROWS: u32 = 8;
        let shine = color(&self.shine, light);
        for i in 0..many {
            let f = i as f32;
            let top = 0.06 + 0.88 * (f + 0.5) / many as f32 + 0.025 * (t * 0.07 + f * 1.9).sin();
            let lean = 0.10 + 0.035 * (t * 0.05 + f).sin();
            let wide = 0.016 + 0.016 * (f * 0.618).fract();
            let pulse = 0.5 + 0.5 * (t * 0.23 + f * 2.4).sin();
            let strength = (0.05 + 0.20 * pulse * pulse) * force;
            let first = mesh.vertices.len() as u32;
            for j in 0..=ROWS {
                let v = j as f32 / ROWS as f32;
                let (x, half) = (top + lean * v, wide * (1.0 + 2.4 * v));
                let k = strength * (1.0 - v).powf(1.3);
                let part = |c: u8| (f32::from(c) * k) as u8;
                let lit = Color32::from_rgba_premultiplied(
                    part(shine.r()),
                    part(shine.g()),
                    part(shine.b()),
                    0,
                );
                for (side, c) in [
                    (-1.0, Color32::TRANSPARENT),
                    (0.0, lit),
                    (1.0, Color32::TRANSPARENT),
                ] {
                    mesh.colored_vertex(at(rect, x + side * half, v * 0.9 - 0.01), c);
                }
            }
            for j in 0..ROWS {
                for s in 0..2 {
                    let a = first + j * 3 + s;
                    mesh.add_triangle(a, a + 1, a + 3);
                    mesh.add_triangle(a + 3, a + 1, a + 4);
                }
            }
        }
    }

    fn pass(&self, mesh: &mut Mesh, rect: Rect, p: &Passer, t: f32) {
        let Passer(kind, wide, high, climb, secs, start, way, many, gap) = p;
        let Some(beast) = self.beasts.get(kind) else {
            return;
        };
        // Une fois passée, la bête reste un moment hors de vue.
        let k = (start + t / (secs * CYCLE)).fract() * CYCLE;
        if k > 1.0 {
            return;
        }
        for i in 0..*many {
            let f = i as f32;
            let beat = beat(
                beast,
                t * (1.0 + 0.06 * (i % 5) as f32),
                start * 5.0 + f * 0.37,
            );
            let (mut dx, mut dy) = (0.0, 0.0);
            if *many > 1 {
                dx = ((f * 0.755 + 0.5).fract() - 0.5) * gap + 0.006 * (t * 0.5 + f * 2.1).sin();
                dy = ((f * 0.57 + 0.5).fract() - 0.5) * gap * 0.9
                    + 0.006 * (t * 0.7 + f * 1.3).sin();
            }
            let x = 1.5 * k - 0.25 + dx + push(beast, beat);
            let x = if *way < 0.0 { 1.0 - x } else { x };
            let y = high + climb * (k - 0.5) + 0.008 * (t * 0.35 + start * 20.0).sin() + dy;
            let tilt = (climb * rect.height() / (1.5 * rect.width())).atan() * 2.5 * way;
            self.put(
                mesh,
                beast,
                at(rect, x, y),
                wide * rect.width(),
                *way,
                tilt,
                beat,
            );
        }
    }

    fn rise(&self, mesh: &mut Mesh, rect: Rect, r: &Riser, t: f32) {
        let Riser(kind, wide, x, secs, start) = r;
        let Some(beast) = self.beasts.get(kind) else {
            return;
        };
        let beat = beat(beast, t, start * 5.0);
        let y = 1.05 - 1.3 * (start + t / secs).fract() - push(beast, beat);
        let sway = (t * 0.11 + start * 20.0).sin();
        let spot = at(rect, x + 0.02 * sway, y);
        self.put(
            mesh,
            beast,
            spot,
            wide * rect.width(),
            1.0,
            0.10 * sway,
            beat,
        );
    }

    /// Une bête, au milieu de `spot`. Entre deux images, la suivante se fond sur la
    /// première : une nage lente reste souple.
    #[allow(clippy::too_many_arguments)]
    fn put(
        &self,
        mesh: &mut Mesh,
        beast: &Beast,
        spot: Pos2,
        wide: f32,
        way: f32,
        tilt: f32,
        beat: f32,
    ) {
        let [w, h] = beast.size;
        let half = vec2(wide, wide * h / w) / 2.0;
        let step = beat * beast.frames as f32;
        let one = step as usize % beast.frames;
        let turn = Rot2::from_angle(tilt);
        let page = (beast.top / PAGE).floor() * PAGE;
        let tall = (self.sheet[1] - page).min(PAGE);
        for (frame, part) in [(one, 1.0), ((one + 1) % beast.frames, step.fract())] {
            let (col, row) = (frame % beast.row, frame / beast.row);
            let left = pos2(col as f32 * w, beast.top - page + row as f32 * h);
            let first = mesh.vertices.len() as u32;
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                // Un demi-point en dedans : la voisine ne déborde pas.
                let from = left
                    + vec2(
                        (x + 1.0) / 2.0 * (w - 1.0) + 0.5,
                        (y + 1.0) / 2.0 * (h - 1.0) + 0.5,
                    );
                mesh.vertices.push(Vertex {
                    pos: spot + turn * vec2(x * half.x * way.signum(), y * half.y),
                    uv: pos2(from.x / self.sheet[0], from.y / tall),
                    color: Color32::WHITE.gamma_multiply(part),
                });
            }
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first + 2, first + 1, first + 3);
        }
    }

    fn bubbles(&self, mesh: &mut Mesh, rect: Rect, shine: Color32, t: f32) {
        for (s, spring) in self.springs.iter().enumerate() {
            for i in 0..8 {
                let f = i as f32;
                let k =
                    (f * 0.618 + s as f32 * 0.23 + t * (0.045 + 0.006 * (i % 3) as f32)).fract();
                let x = spring
                    + 0.016 * ((f * 0.377).fract() - 0.5)
                    + 0.005 * (k * 26.0 + f * 2.0).sin();
                let r = rect.width() * (0.0013 + 0.0026 * (f * 0.73).fract()) * (0.7 + 0.6 * k);
                let spot = at(rect, x, 0.82 - 0.86 * k);
                bubble(mesh, spot, r, shine, 0.6 * (k * PI).sin().max(0.0).sqrt());
            }
        }
    }
}

fn at(rect: Rect, x: f32, y: f32) -> Pos2 {
    rect.min + vec2(x * rect.width(), y * rect.height())
}

/// Où en est son battement, de 0 à 1.
fn beat(beast: &Beast, t: f32, shift: f32) -> f32 {
    (t * beast.pace + shift).fract()
}

/// Une pieuvre ou une méduse avance par à-coups, quand elle se referme.
fn push(beast: &Beast, beat: f32) -> f32 {
    beast.surge * ((beat - 0.3) * TAU).sin()
}

/// Une bulle : un bord clair, presque rien au milieu, et un reflet.
fn bubble(mesh: &mut Mesh, at: Pos2, r: f32, shine: Color32, strength: f32) {
    const N: u32 = 14;
    let first = mesh.vertices.len() as u32;
    let rings = [(0.0, 0.10), (0.72, 0.14), (0.92, 0.75), (1.12, 0.0)];
    for (part, k) in rings {
        let c = shine.gamma_multiply(k * strength);
        for i in 0..N {
            let (sin, cos) = (i as f32 / N as f32 * TAU).sin_cos();
            mesh.colored_vertex(at + vec2(cos, sin) * r * part, c);
        }
    }
    for ring in 0..rings.len() as u32 - 1 {
        for i in 0..N {
            let (a, b) = (first + ring * N + i, first + ring * N + (i + 1) % N);
            mesh.add_triangle(a, a + N, b);
            mesh.add_triangle(b, a + N, b + N);
        }
    }
    let size = egui::Vec2::splat(r * 0.42);
    glow(mesh, at - vec2(r, r) * 0.36, size, Color32::WHITE, strength);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea() -> Sea {
        let mut all: serde_json::Value =
            serde_json::from_str(zogmate_server::scenes::PLAN).unwrap();
        serde_json::from_value(all["ocean"]["mer"].take()).unwrap()
    }

    /// Chaque bête citée existe, et ses images tiennent dans la feuille.
    #[test]
    fn every_beast_is_on_the_sheet() {
        let sea = sea();
        let sheet = zogmate_server::scenes::image("ocean-betes.webp").unwrap();
        let sheet = image::load_from_memory(sheet).unwrap().into_rgba8();
        assert_eq!(sea.sheet, [sheet.width() as f32, sheet.height() as f32]);
        for b in sea.beasts.values() {
            let rows = b.frames.div_ceil(b.row) as f32;
            assert!(b.row as f32 * b.size[0] <= sea.sheet[0]);
            assert!(b.top + rows * b.size[1] <= sea.sheet[1]);
            assert!(b.top % PAGE + rows * b.size[1] <= PAGE);
        }
        let kinds = sea.passers.iter().map(|p| &p.0);
        for kind in kinds.chain(sea.risers.iter().map(|r| &r.0)) {
            assert!(sea.beasts.contains_key(kind), "{kind}");
        }
        let pages = sea.tinted(sheet, (3, 0, 0.5));
        let tall: usize = pages.iter().map(|p| p.size[1]).sum();
        assert_eq!(tall as f32, sea.sheet[1]);
    }

    /// Une bête n'apparaît ni ne disparaît jamais en pleine vue.
    #[test]
    fn beasts_come_and_go_out_of_sight() {
        let sea = sea();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 745.0));
        for p in &sea.passers {
            let start = (1.0 - p.5) * p.4 * CYCLE;
            for edge in [start + 0.02, start + p.4 - 0.02] {
                let mut mesh = Mesh::default();
                sea.pass(&mut mesh, rect, p, edge);
                assert!(!mesh.is_empty());
                for quad in mesh.vertices.chunks(4) {
                    let (left, right) = quad.iter().fold((f32::MAX, f32::MIN), |(a, b), v| {
                        (a.min(v.pos.x), b.max(v.pos.x))
                    });
                    assert!(right < 0.0 || left > 1000.0, "{} {left} {right}", p.0);
                }
            }
        }
    }
}

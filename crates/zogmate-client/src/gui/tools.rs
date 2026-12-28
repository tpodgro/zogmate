//! Les outils que tiennent les flammes : des images en 3D rendues d'avance, en
//! boucle (voir `tools/gen-outils.py`), et de quoi peindre une flamme avec elles.

use super::parlor::Slot;
use super::raster;
use super::skin::{self, Frame, Sheet};
use eframe::egui::{self, Color32, Mesh, Pos2, Rect, TextureHandle, Vec2, pos2, vec2};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use zogmate_server::scenes;

/// Passé ce temps sans les voir, en secondes, les images d'un outil sont oubliées :
/// chacune pèse quelques mégaoctets.
const SEEN: f64 = 5.0;

/// Sous cette taille, en pixels, une flamme se contente de la première image.
const FINE: f32 = 90.0;

/// Un dessin plus grand, en pixels de côté, garde ses formes : le peindre à l'avance
/// prendrait plus de temps et de place que de le renvoyer.
const SMALL: f32 = 240.0;

/// Les images déjà ouvertes.
#[derive(Default)]
struct Store {
    /// La première image de tous les outils, en petit, et quand on l'a vue.
    first: Option<(TextureHandle, f64)>,
    /// La boucle de chacun, et quand on l'a vue.
    loops: HashMap<u8, (Slot<Loop>, Shown, f64)>,
    /// Compte les images de l'application.
    pass: u64,
}

/// La boucle d'un outil. Ses images sont surtout du vide : de chaque ligne, on ne
/// garde que du premier au dernier point peint.
struct Loop {
    size: [usize; 2],
    rows: Vec<Row>,
    pixels: Vec<Color32>,
}

/// Où commence une ligne dans les points gardés, puis dans l'image.
struct Row {
    from: u32,
    left: u16,
}

impl Loop {
    /// Range les images d'une planche, dans l'ordre.
    fn new(sheet: &image::RgbaImage, columns: usize, count: usize) -> Self {
        let wide = sheet.width() as usize;
        let size = [wide / columns, sheet.height() as usize * columns / count];
        let mut rows = Vec::with_capacity(count * size[1] + 1);
        let mut pixels = Vec::new();
        for n in 0..count {
            for y in 0..size[1] {
                let at = (n / columns * size[1] + y) * wide + n % columns * size[0];
                let row = &sheet.as_raw()[at * 4..][..size[0] * 4];
                let row = row.as_chunks::<4>().0;
                let seen = |p: &[u8; 4]| p[3] > 0;
                let left = row.iter().position(seen).unwrap_or(0);
                let right = row.iter().rposition(seen).map_or(left, |x| x + 1);
                rows.push(Row {
                    from: pixels.len() as u32,
                    left: left as u16,
                });
                let color =
                    |[r, g, b, a]: &[u8; 4]| Color32::from_rgba_unmultiplied(*r, *g, *b, *a);
                pixels.extend(row[left..right].iter().map(color));
            }
        }
        rows.push(Row {
            from: pixels.len() as u32,
            left: 0,
        });
        pixels.shrink_to_fit();
        Self { size, rows, pixels }
    }

    /// Une image entière, prête pour la carte graphique.
    fn image(&self, n: usize) -> egui::ColorImage {
        let mut image = egui::ColorImage::filled(self.size, Color32::TRANSPARENT);
        let rows = &self.rows[n * self.size[1]..][..=self.size[1]];
        let lines = image.pixels.chunks_exact_mut(self.size[0]);
        for (line, row) in lines.zip(rows.windows(2)) {
            let kept = &self.pixels[row[0].from as usize..row[1].from as usize];
            line[usize::from(row[0].left)..][..kept.len()].copy_from_slice(kept);
        }
        image
    }
}

/// Les images d'une boucle que la carte graphique tient : celles du moment.
#[derive(Default)]
struct Shown(Vec<Card>);

/// Le rang d'une image, et la dernière image de l'application qui l'a peinte.
struct Card {
    n: usize,
    texture: TextureHandle,
    pass: u64,
}

impl Shown {
    /// L'image de ce rang. Elle prend la place d'une autre qui ne sert plus.
    fn get(&mut self, ctx: &egui::Context, all: &Loop, n: usize, pass: u64) -> TextureHandle {
        if let Some(card) = self.0.iter_mut().find(|c| c.n == n) {
            card.pass = pass;
            return card.texture.clone();
        }
        if let Some(card) = self.0.iter_mut().find(|c| c.pass + 1 < pass) {
            card.texture.set(all.image(n), FINER);
            (card.n, card.pass) = (n, pass);
            return card.texture.clone();
        }
        let texture = ctx.load_texture("outil", all.image(n), FINER);
        self.0.push(Card {
            n,
            texture: texture.clone(),
            pass,
        });
        texture
    }
}

fn store(ctx: &egui::Context) -> Arc<Mutex<Store>> {
    ctx.data_mut(|d| {
        let id = egui::Id::new("outils des flammes");
        d.get_temp_mut_or_default::<Arc<Mutex<Store>>>(id).clone()
    })
}

/// Rend la mémoire des outils qu'on ne voit plus. À appeler à chaque image.
pub fn tidy(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    if let Ok(mut s) = store(ctx).lock() {
        s.pass += 1;
        s.loops.retain(|_, (_, _, seen)| now - *seen < SEEN);
        s.first.take_if(|(_, seen)| now - *seen > SEEN);
    }
}

/// Un outil se voit souvent plus petit que son dessin.
const FINER: egui::TextureOptions = egui::TextureOptions {
    mipmap_mode: Some(egui::TextureFilter::Linear),
    ..egui::TextureOptions::LINEAR
};

fn read(name: &str) -> Option<image::RgbaImage> {
    let one = image::load_from_memory(scenes::tool(name)?).ok()?;
    Some(one.into_rgba8())
}

fn open(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let one = read(name)?;
    let size = [one.width() as usize, one.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &one);
    Some(ctx.load_texture("outil", image, FINER))
}

/// Une flamme et sa tenue, prêtes à peindre : des formes pleines et des images, dans
/// l'ordre.
#[derive(Clone, Default)]
pub struct Art {
    /// Les formes en cours, au-dessus de tout le reste.
    pub mesh: Mesh,
    under: Vec<Mesh>,
    /// Les images dont il se sert, gardées tant qu'il existe.
    held: Vec<TextureHandle>,
    /// Sans lui, les images ne sont que des cadres.
    ctx: Option<egui::Context>,
}

impl Art {
    pub fn new(ctx: &egui::Context) -> Self {
        Self {
            ctx: Some(ctx.clone()),
            ..Default::default()
        }
    }

    pub fn paint(self, painter: &egui::Painter) {
        let all = self.under.into_iter().chain([self.mesh]);
        painter.extend(all.filter(|m| !m.is_empty()).map(egui::Shape::mesh));
    }

    pub fn translate(&mut self, by: Vec2) {
        self.mesh.translate(by);
        self.under.iter_mut().for_each(|m| m.translate(by));
    }

    /// Déplace chacun de ses points.
    pub fn map(&mut self, to: impl Fn(Pos2) -> Pos2) {
        let all = self.under.iter_mut().chain([&mut self.mesh]);
        all.flat_map(|m| &mut m.vertices)
            .for_each(|v| v.pos = to(v.pos));
    }

    /// Le même dessin, ses formes peintes une fois pour toutes. Une petite flamme
    /// habillée compte des milliers de points, à renvoyer sinon à chaque image : la
    /// garde-robe en montre trente. `pixel` : sa taille, en points. Se déplace
    /// ensuite d'un nombre entier de pixels.
    pub fn painted(mut self, pixel: f32) -> Self {
        let Some(ctx) = self.ctx.clone() else {
            return self;
        };
        if !self.mesh.is_empty() {
            self.under.push(std::mem::take(&mut self.mesh));
        }
        for mesh in &mut self.under {
            let bounds = mesh.calc_bounds();
            let plain = mesh.texture_id == egui::TextureId::default();
            if !plain || !bounds.is_positive() || bounds.size().max_elem() > SMALL * pixel {
                mesh.vertices.shrink_to_fit();
                mesh.indices.shrink_to_fit();
                continue;
            }
            let area = Rect::from_min_max(
                (bounds.min / pixel).floor() * pixel,
                (bounds.max / pixel).ceil() * pixel,
            );
            let image = raster::flat(std::mem::take(mesh), area, 1.0 / pixel);
            let texture = ctx.load_texture("flamme", image, egui::TextureOptions::LINEAR);
            mesh.texture_id = texture.id();
            let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            mesh.add_rect_with_uv(area, whole, Color32::WHITE);
            self.held.push(texture);
        }
        self
    }

    #[cfg(test)]
    pub fn vertices(&self) -> impl Iterator<Item = &egui::epaint::Vertex> {
        let all = self.under.iter().chain([&self.mesh]);
        all.flat_map(|m| &m.vertices)
    }

    /// Pose l'image d'un outil sur ces quatre coins. `size` : largeur du cadre de la
    /// flamme, en points.
    pub fn image(&mut self, frame: Frame, corners: [Pos2; 4], color: Color32, size: f32) {
        let Some((sheet, first)) = skin::sheet(frame.tool) else {
            return;
        };
        let Some(ctx) = self.ctx.clone() else {
            self.quad(egui::TextureId::default(), Rect::ZERO, corners, color);
            return;
        };
        let store = store(&ctx);
        let Ok(mut s) = store.lock() else { return };
        let now = ctx.input(|i| i.time);
        let Sheet(_, _, [columns, count, _], [x, y, w, h]) = sheet;
        if let Some(at) = frame.at
            && size * ctx.pixels_per_point() >= FINE
        {
            let pass = s.pass;
            let new = || (Slot::Empty, Shown::default(), now);
            let (slot, shown, seen) = s.loops.entry(frame.tool).or_insert_with(new);
            *seen = now;
            let tool = frame.tool;
            let (columns, count) = (*columns as usize, *count as usize);
            let ready = slot.get(&ctx, move |_| {
                Some(Loop::new(&read(&format!("{tool}.webp"))?, columns, count))
            });
            if let Some(all) = ready {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                // Une image se fond dans la suivante : la boucle reste douce.
                let (from, k) = (at as usize % count, at.fract());
                let mut put = |n: usize, color: Color32| {
                    let texture = shown.get(&ctx, &all, n, pass);
                    self.quad(texture.id(), whole, corners, color);
                    self.held.push(texture);
                };
                put(from, color.gamma_multiply(1.0 - k.powi(4)));
                if k > 0.02 {
                    put((from + 1) % count, color.gamma_multiply(k));
                }
                return;
            }
        }
        // Au repos, en petit, ou en attendant la boucle.
        if s.first.is_none() {
            s.first = open(&ctx, "repos.webp").map(|t| (t, now));
        }
        let Some((texture, seen)) = &mut s.first else {
            return;
        };
        *seen = now;
        let cell = Rect::from_min_size(
            pos2(x / first[0], y / first[1]),
            vec2(w / first[0], h / first[1]),
        );
        self.quad(texture.id(), cell, corners, color);
        self.held.push(texture.clone());
    }

    fn quad(&mut self, texture: egui::TextureId, uv: Rect, corners: [Pos2; 4], color: Color32) {
        if !self.mesh.is_empty() {
            self.under.push(std::mem::take(&mut self.mesh));
        }
        let mut mesh = Mesh::with_texture(texture);
        let places = [
            uv.left_top(),
            uv.right_top(),
            uv.right_bottom(),
            uv.left_bottom(),
        ];
        for (pos, uv) in corners.into_iter().zip(places) {
            mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        self.under.push(mesh);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::skin::{TOOL, count};

    /// Chaque outil a sa boucle et sa première image, là où le catalogue les annonce.
    #[test]
    fn every_tool_has_its_pictures() {
        let size = |name: &str| {
            let one = image::load_from_memory(scenes::tool(name).expect(name)).expect(name);
            [one.width() as f32, one.height() as f32]
        };
        let small = size("repos.webp");
        for tool in 1..=count(TOOL) {
            let (Sheet(_, place, [columns, frames, rate], [x, y, w, h]), first) =
                skin::sheet(tool).unwrap();
            assert_eq!(small, first);
            assert!(x + w <= small[0] && y + h <= small[1], "{tool}");
            let [wide, high] = size(&format!("{tool}.webp"));
            assert_eq!(
                [wide % columns, high % (frames / columns)],
                [0.0; 2],
                "{tool}"
            );
            // Une image a les proportions de sa place, au pixel près.
            let drawn = (wide / columns) / (high * columns / frames);
            assert!((drawn / (place[2] / place[3]) - 1.0).abs() < 0.02, "{tool}");
            assert!(*rate > 0.0);
        }
    }

    /// Sans le vide, une boucle rend toujours les images de sa planche.
    #[test]
    fn a_loop_gives_back_its_pictures() {
        for tool in [1, 15] {
            let (Sheet(_, _, [columns, count, _], _), _) = skin::sheet(tool).unwrap();
            let (columns, count) = (*columns as usize, *count as usize);
            let sheet = read(&format!("{tool}.webp")).unwrap();
            let all = Loop::new(&sheet, columns, count);
            let [wide, high] = all.size;
            assert!(all.pixels.len() < wide * high * count * 3 / 4);
            for n in [0, 1, columns, count - 1] {
                let image = all.image(n);
                let (x, y) = (n % columns * wide, n / columns * high);
                for (i, seen) in image.pixels.iter().enumerate() {
                    let at = (x + i % wide, y + i / wide);
                    let [r, g, b, a] = sheet.get_pixel(at.0 as u32, at.1 as u32).0;
                    assert_eq!(*seen, Color32::from_rgba_unmultiplied(r, g, b, a));
                }
            }
        }
    }

    /// La carte graphique ne tient que les images du moment, même quand deux flammes
    /// montrent le même outil à deux moments de sa boucle.
    #[test]
    fn few_pictures_wait_on_the_card() {
        let ctx = egui::Context::default();
        let all = Loop {
            size: [2, 1],
            rows: (0..49).map(|from| Row { from, left: 1 }).collect(),
            pixels: vec![Color32::RED; 48],
        };
        let mut shown = Shown::default();
        for pass in 1..500 {
            for ahead in [0, 7] {
                let n = pass as usize / 3 + ahead;
                let one = shown.get(&ctx, &all, n % 48, pass);
                let two = shown.get(&ctx, &all, (n + 1) % 48, pass);
                assert_ne!(one.id(), two.id());
            }
        }
        assert!(shown.0.len() <= 6, "{}", shown.0.len());
        assert_eq!(all.image(5).pixels, [Color32::TRANSPARENT, Color32::RED]);
    }

    /// Peinte d'avance, une petite flamme habillée est la même, à toutes les échelles
    /// de Windows, et ne coûte presque plus rien à renvoyer.
    #[test]
    fn a_small_flame_painted_ahead_looks_the_same() {
        use crate::flame::{Flame, Form, Gaze, Mood, Now};
        for ppp in [1.0f32, 1.25, 1.5] {
            let ctx = egui::Context::default();
            // Un pack : chapeau, barbe, parure, sans outil à charger.
            let form = Form::new("quelqu'un", 2).dressed(&[1, 1, 2, 3, 4]);
            let flame = Flame {
                form: &form,
                now: Now::default(),
                mood: Mood::Calm,
                color: Color32::from_rgb(0xff, 0x50, 0x20),
                gaze: Gaze::default(),
                back: false,
                spin: 0.0,
                light: None,
            };
            let mut art = Art::new(&ctx);
            let out = ctx.run(egui::RawInput::default(), |_| {});
            let mut raster = raster::Raster::default();
            raster.update(&out.textures_delta);
            flame.mesh(&mut art, Pos2::ZERO, 60.0, 1.0 / ppp);
            let ahead = art.clone().painted(1.0 / ppp);
            let out = ctx.run(egui::RawInput::default(), |_| {});
            raster.update(&out.textures_delta);
            assert!(art.vertices().count() > 300);
            assert_eq!(ahead.vertices().count(), 4);
            let area = Rect::from_center_size(pos2(0.0, -16.0), vec2(160.0, 160.0));
            let look = |art: Art| {
                let all = art.under.into_iter().chain([art.mesh]);
                let shapes = all.map(|mesh| egui::ClippedPrimitive {
                    clip_rect: area,
                    primitive: egui::epaint::Primitive::Mesh(mesh),
                });
                raster.paint(&shapes.collect::<Vec<_>>(), area, ppp).pixels
            };
            let (now, then) = (look(ahead), look(art));
            assert!(now.iter().filter(|p| p[3] > 200).count() > 500);
            for (a, b) in now.iter().flatten().zip(then.iter().flatten()) {
                assert!(a.abs_diff(*b) <= 2, "{ppp} {a} {b}");
            }
        }
    }

    /// Une boucle qu'on ne voit plus rend sa mémoire ; celle qu'on voit reste.
    #[test]
    fn unseen_tools_are_forgotten() {
        let ctx = egui::Context::default();
        let show = |time: f64, tool: Option<u8>| {
            let input = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                tidy(ctx);
                if let Some(tool) = tool {
                    let at = Some(1.5);
                    let corners = [Pos2::ZERO; 4];
                    Art::new(ctx).image(Frame { tool, at }, corners, Color32::WHITE, 400.0);
                }
            });
            store(&ctx).lock().unwrap().loops.len()
        };
        assert_eq!(show(0.0, Some(1)), 1);
        assert_eq!(show(1.0, Some(2)), 2);
        assert_eq!(show(5.5, Some(2)), 1);
        assert_eq!(show(20.0, None), 0);
        assert!(store(&ctx).lock().unwrap().first.is_none());
    }
}

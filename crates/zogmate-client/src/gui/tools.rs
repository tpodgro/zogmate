//! Les outils que tiennent les flammes : des images en 3D rendues d'avance, en
//! boucle (voir `tools/gen-outils.py`), et de quoi peindre une flamme avec elles.

use super::parlor::Slot;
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

/// Les images déjà ouvertes.
#[derive(Default)]
struct Store {
    /// La première image de tous les outils, en petit, et quand on l'a vue.
    first: Option<(TextureHandle, f64)>,
    /// La boucle de chacun.
    loops: HashMap<u8, (Slot<TextureHandle>, f64)>,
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
        s.loops.retain(|_, (_, seen)| now - *seen < SEEN);
        s.first.take_if(|(_, seen)| now - *seen > SEEN);
    }
}

fn open(ctx: &egui::Context, name: &str) -> Option<TextureHandle> {
    let one = image::load_from_memory(scenes::tool(name)?).ok()?;
    let one = one.to_rgba8();
    let size = [one.width() as usize, one.height() as usize];
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &one);
    // Un outil se voit souvent plus petit que son dessin.
    let fine = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    Some(ctx.load_texture("outil", image, fine))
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

    pub fn shrink_to_fit(&mut self) {
        for mesh in self.under.iter_mut().chain([&mut self.mesh]) {
            mesh.vertices.shrink_to_fit();
            mesh.indices.shrink_to_fit();
        }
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
            let (slot, seen) = s.loops.entry(frame.tool).or_insert((Slot::Empty, now));
            *seen = now;
            let tool = frame.tool;
            let ready = slot.get(&ctx, move |ctx| open(ctx, &format!("{tool}.webp")));
            if let Some(texture) = ready {
                let cell = vec2(1.0 / columns, columns / count);
                let place = |i: f32| {
                    let to = vec2(i % columns, (i / columns).floor()) * cell;
                    Rect::from_min_size(to.to_pos2(), cell)
                };
                // Une image se fond dans la suivante : la boucle reste douce.
                let (from, k) = (at.floor(), at.fract());
                let next = (from + 1.0) % count;
                let shown = color.gamma_multiply(1.0 - k.powi(4));
                self.quad(texture.id(), place(from), corners, shown);
                if k > 0.02 {
                    self.quad(texture.id(), place(next), corners, color.gamma_multiply(k));
                }
                self.held.push((*texture).clone());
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

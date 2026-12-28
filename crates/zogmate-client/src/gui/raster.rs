//! Peint ce qu'egui dessine dans une image en mémoire, sans carte graphique :
//! l'overlay est petit et ne change que rarement.

use eframe::egui::{self, ImageData, TextureId, epaint};
use std::collections::HashMap;

/// Image aux couleurs prémultipliées (rouge, vert, bleu, opacité).
#[derive(Default, Clone, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, egui::ColorImage>,
}

impl Raster {
    pub fn update(&mut self, delta: &egui::TexturesDelta) {
        for (id, delta) in &delta.set {
            let ImageData::Color(image) = &delta.image;
            match delta.pos {
                None => {
                    self.textures.insert(*id, (**image).clone());
                }
                Some([x, y]) => {
                    let Some(whole) = self.textures.get_mut(id) else {
                        continue;
                    };
                    let [w, h] = image.size;
                    for row in 0..h {
                        let to = (y + row) * whole.size[0] + x;
                        whole.pixels[to..to + w]
                            .copy_from_slice(&image.pixels[row * w..(row + 1) * w]);
                    }
                }
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    /// Peint la zone `area` (en points) de ce qu'egui a dessiné.
    pub fn paint(
        &self,
        shapes: &[egui::ClippedPrimitive],
        area: egui::Rect,
        pixels_per_point: f32,
    ) -> Image {
        let width = (area.width() * pixels_per_point).ceil().max(0.0) as usize;
        let height = (area.height() * pixels_per_point).ceil().max(0.0) as usize;
        let mut out = Image {
            width,
            height,
            pixels: vec![[0; 4]; width * height],
        };
        let origin = area.min.to_vec2() * pixels_per_point;
        for shape in shapes {
            let epaint::Primitive::Mesh(mesh) = &shape.primitive else {
                continue;
            };
            let Some(texture) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = shape.clip_rect * pixels_per_point;
            let clip = clip.translate(-origin).intersect(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width as f32, height as f32),
            ));
            for three in mesh.indices.as_chunks::<3>().0 {
                let corner = |i: usize| {
                    let v = &mesh.vertices[three[i] as usize];
                    let at = v.pos.to_vec2() * pixels_per_point - origin;
                    let c = v.color.to_array().map(f32::from);
                    (at, v.uv.to_vec2(), c)
                };
                triangle(&mut out, texture, clip, [corner(0), corner(1), corner(2)]);
            }
        }
        out
    }
}

/// Des formes pleines, sans image, telles que la carte graphique les peindrait dans
/// cette zone, faite de pixels entiers.
pub fn flat(mesh: egui::Mesh, mut area: egui::Rect, pixels_per_point: f32) -> egui::ColorImage {
    // Une erreur d'arrondi n'ajoute pas un pixel.
    area.max -= egui::Vec2::splat(0.01 / pixels_per_point);
    let white = egui::ColorImage::filled([1, 1], egui::Color32::WHITE);
    let raster = Raster {
        textures: [(mesh.texture_id, white)].into(),
    };
    let shape = egui::ClippedPrimitive {
        clip_rect: area.expand(1.0),
        primitive: epaint::Primitive::Mesh(mesh),
    };
    let all = raster.paint(&[shape], area, pixels_per_point);
    let color = |[r, g, b, a]: [u8; 4]| egui::Color32::from_rgba_premultiplied(r, g, b, a);
    let pixels = all.pixels.into_iter().map(color).collect();
    egui::ColorImage::new([all.width, all.height], pixels)
}

/// Position, place dans la texture et couleur.
type Corner = (egui::Vec2, egui::Vec2, [f32; 4]);

fn cross(a: egui::Vec2, b: egui::Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}

fn triangle(out: &mut Image, texture: &egui::ColorImage, clip: egui::Rect, mut t: [Corner; 3]) {
    let area = cross(t[1].0 - t[0].0, t[2].0 - t[0].0);
    if area == 0.0 || !area.is_finite() {
        return;
    }
    if area < 0.0 {
        t.swap(1, 2);
    }
    let area = area.abs();
    let (min, max) = t
        .iter()
        .fold((t[0].0, t[0].0), |(lo, hi), c| (lo.min(c.0), hi.max(c.0)));
    // Un pixel est peint si son centre est dans le triangle.
    let first = |v: f32| (v - 0.5).ceil().max(0.0) as usize;
    let last = |v: f32| (v - 0.5).ceil().max(0.0) as usize;
    let (x0, x1) = (
        first(min.x.max(clip.left())),
        last(max.x.min(clip.right()) + 1.0),
    );
    let (y0, y1) = (
        first(min.y.max(clip.top())),
        last(max.y.min(clip.bottom()) + 1.0),
    );
    // Un bord partagé par deux triangles n'est peint que par l'un des deux.
    let edges = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| {
        let d = t[b].0 - t[a].0;
        (t[a].0, d, d.y < 0.0 || (d.y == 0.0 && d.x > 0.0))
    });
    for y in y0..y1.min(out.height) {
        for x in x0..x1.min(out.width) {
            let p = egui::vec2(x as f32 + 0.5, y as f32 + 0.5);
            if p.x < clip.left() || p.x >= clip.right() || p.y < clip.top() || p.y >= clip.bottom()
            {
                continue;
            }
            let mut w = [0.0; 3];
            let mut inside = true;
            for (w, (from, d, owns)) in w.iter_mut().zip(&edges) {
                let v = cross(*d, p - *from);
                inside &= v > 0.0 || (v == 0.0 && *owns);
                *w = v / area;
            }
            if !inside {
                continue;
            }
            let uv = t[0].1 * w[0] + t[1].1 * w[1] + t[2].1 * w[2];
            let ink = sample(texture, uv);
            let mut src = [0.0; 4];
            for (i, s) in src.iter_mut().enumerate() {
                let c = t[0].2[i] * w[0] + t[1].2[i] * w[1] + t[2].2[i] * w[2];
                *s = c * ink[i] / 255.0;
            }
            let px = &mut out.pixels[y * out.width + x];
            let left = 1.0 - src[3] / 255.0;
            for (d, s) in px.iter_mut().zip(src) {
                *d = (s + *d as f32 * left).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Couleur de la texture en `uv`, lissée entre les quatre pixels voisins.
fn sample(texture: &egui::ColorImage, uv: egui::Vec2) -> [f32; 4] {
    let [w, h] = texture.size;
    let x = (uv.x * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (uv.y * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| texture.pixels[y * w + x].to_array().map(f32::from);
    if fx < 0.001 && fy < 0.001 {
        return at(x0, y0);
    }
    let corners = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
    let parts = [
        (1.0 - fx) * (1.0 - fy),
        fx * (1.0 - fy),
        (1.0 - fx) * fy,
        fx * fy,
    ];
    std::array::from_fn(|i| corners.iter().zip(parts).map(|(c, p)| c[i] * p).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Color32;

    /// Peint avec egui dans une image de 40 points de côté.
    fn draw(ppp: f32, paint: impl Fn(&egui::Painter)) -> Image {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(40.0, 40.0),
            )),
            ..Default::default()
        };
        ctx.set_pixels_per_point(ppp);
        let mut raster = Raster::default();
        // Le facteur d'agrandissement ne vaut qu'à l'image suivante.
        raster.update(&ctx.run(input.clone(), |_| {}).textures_delta);
        let full = ctx.run(input, |ctx| {
            paint(&ctx.layer_painter(egui::LayerId::background()));
        });
        raster.update(&full.textures_delta);
        let shapes = ctx.tessellate(full.shapes, ppp);
        let area = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(20.0, 20.0));
        raster.paint(&shapes, area, ppp)
    }

    #[test]
    fn shapes_are_filled_once_and_the_rest_stays_clear() {
        for ppp in [1.0, 1.25, 2.0] {
            let half = Color32::from_rgba_unmultiplied(255, 0, 0, 128);
            let image = draw(ppp, |p| {
                p.rect_filled(
                    egui::Rect::from_center_size(egui::pos2(20.0, 20.0), egui::vec2(12.0, 12.0)),
                    4.0,
                    half,
                );
            });
            assert_eq!(image.width, (20.0 * ppp) as usize);
            let at = |x: f32, y: f32| {
                image.pixels[(y * ppp) as usize * image.width + (x * ppp) as usize]
            };
            assert_eq!(at(1.0, 1.0), [0; 4]);
            // Aucun trait plus sombre là où deux triangles se touchent.
            for y in (8..12).map(|y| y as f32) {
                for x in 6..14 {
                    assert_eq!(at(x as f32, y), half.to_array(), "{x} {y} ×{ppp}");
                }
            }
        }
    }

    #[test]
    fn text_is_drawn() {
        let image = draw(1.0, |p| {
            p.text(
                egui::pos2(20.0, 20.0),
                egui::Align2::CENTER_CENTER,
                "M",
                egui::FontId::proportional(16.0),
                Color32::WHITE,
            );
        });
        assert!(image.pixels.iter().any(|p| p[3] > 200));
        assert!(image.pixels.iter().filter(|p| p[3] == 0).count() > 200);
    }
}

//! Un lieu du lobby derrière sa webcam : le même décor, avec sa neige, ses bêtes et
//! ses guirlandes. Le fil de la webcam le dessine lui-même, sans la carte graphique.

use super::*;
use egui::epaint::{ClippedPrimitive, Primitive};
use egui::{TextureId, ViewportId};
use zogmate_client::camera::effects::{Place, Scenery};

/// Ce que voit la webcam, du haut de l'image jusqu'au-dessus du feu, en parts du cadre.
const ABOVE: f32 = -0.07;
const FIRE_GAP: f32 = 0.045;
/// La lumière du feu, quand personne ne l'attise.
const FIRE: f32 = 0.6;
/// L'arcade et la station, qui ont leurs propres lumières.
const ARCADE: u8 = 6;

pub struct Behind {
    size: (usize, usize),
    /// Le décor, en BGRA, et la part de chaque point où l'on voit au loin.
    base: Vec<u8>,
    open: Vec<u8>,
    /// Ce que le feu ajoute, en BGRA.
    fire: Vec<u8>,
    out: Vec<u8>,
    place: u8,
    hour: f32,
    view: View,
    far: Rect,
    /// De quoi préparer les formes, sans fenêtre.
    ctx: egui::Context,
    beasts: Vec<egui::TextureHandle>,
    pages: HashMap<TextureId, std::sync::Arc<egui::ColorImage>>,
}

/// Prépare ce lieu à cette taille. `None` : il n'existe pas.
pub fn open(want: Place, w: usize, h: usize) -> Option<Box<dyn Scenery>> {
    Some(Box::new(Behind::new(want, w, h)?))
}

impl Behind {
    fn new(want: Place, w: usize, h: usize) -> Option<Self> {
        let place = want.place;
        if !(1..=PLACES).contains(&place) || want.hour > 3 || w < 2 || h < 2 {
            return None;
        }
        let plan = plan(place);
        let hour = [7.2, 12.0, 19.8, 23.0][want.hour];
        let light = (want.hour, want.hour, 0.0);
        // La plus grande vue de cette forme qui tient au-dessus du feu et dans l'image.
        let (fw, fh) = (w as f32, h as f32);
        let high = plan.fire[1] - FIRE_GAP - ABOVE;
        let wide = (high / RATIO * fw / fh).min(plan.margin * 0.98);
        let high = wide * RATIO * fh / fw;
        let low = plan.fire[1] - FIRE_GAP;
        let unit = fw / wide;
        let view = View {
            origin: pos2(-(0.5 - wide / 2.0) * unit, -(low - high) * unit / RATIO),
            width: unit,
            pan: egui::Vec2::ZERO,
            plan,
        };
        let [x0, y0, x1, y1] = plan.far;
        let far = Rect::from_min_max(view.flat(x0, y0), view.flat(x1, y1));
        let m = (plan.margin - 1.0) / 2.0;
        let all = Rect::from_min_max(view.flat(-m, -m), view.flat(1.0 + m, 1.0 + m));

        let want = Want {
            place,
            light,
            width: u32::MAX,
        };
        let mut base = vec![0; w * h * 4];
        let distant = framed(&picture(want, 2)?, far, w, h)?;
        base[..distant.len()].copy_from_slice(&distant);
        let ground = framed(&picture(want, 0)?, all, w, h)?;
        let mut open = vec![0; w * h];
        let points = base.as_chunks_mut::<4>().0.iter_mut();
        for ((to, px), open) in points.zip(ground.as_chunks::<4>().0).zip(&mut open) {
            let a = px[3] as u32;
            let over =
                |near: u8, far: u8| ((near as u32 * a + far as u32 * (255 - a) + 127) / 255) as u8;
            // Du rouge d'abord au bleu d'abord.
            let [b, g, r] = [2, 1, 0].map(|c| over(px[c], to[c]));
            *to = [b, g, r, 255];
            *open = 255 - px[3];
        }
        let mut fire = framed(&picture(want, 3)?, all, w, h)?;
        for px in fire.as_chunks_mut::<4>().0 {
            *px = [px[2], px[1], px[0], 0];
        }
        let ctx = egui::Context::default();
        let beasts = plan.sea.as_ref().and_then(|sea| {
            let all = image::load_from_memory(scenes::beasts(place)?).ok()?;
            let pages = sea.tinted(all.into_rgba8(), light);
            Some(pages.into_iter().map(|page| load(&ctx, page)).collect())
        });
        Some(Self {
            size: (w, h),
            base,
            open,
            fire,
            out: Vec::new(),
            place,
            hour,
            view,
            far,
            ctx,
            beasts: beasts.unwrap_or_default(),
            pages: HashMap::new(),
        })
    }

    /// Ce que dessine `draw`, en triangles.
    fn shapes(&mut self, draw: impl Fn(&Self, &egui::Painter)) -> Vec<ClippedPrimitive> {
        let (w, h) = self.size;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32));
        let mut input = egui::RawInput {
            screen_rect: Some(screen),
            max_texture_side: Some(4096),
            ..Default::default()
        };
        if let Some(window) = input.viewports.get_mut(&ViewportId::ROOT) {
            window.native_pixels_per_point = Some(1.0);
        }
        let ctx = self.ctx.clone();
        let out = ctx.run(input, |ctx| {
            draw(self, &ctx.layer_painter(egui::LayerId::background()));
        });
        for (id, delta) in out.textures_delta.set {
            // Les lettres ne servent pas ici.
            if id != TextureId::default() {
                let egui::ImageData::Color(image) = delta.image;
                self.pages.insert(id, image);
            }
        }
        ctx.tessellate(out.shapes, 1.0)
    }
}

impl Scenery for Behind {
    fn paint(&mut self, t: f32) {
        // Les premières secondes, tout part du même bord.
        let t = t + 47.0;
        let flicker =
            0.90 + 0.06 * (t * 9.1).sin() * (t * 3.3).sin() + 0.05 * (t * 5.7 + 1.0).sin();
        let k = ((0.25 + 1.1 * FIRE) * flicker * 256.0).clamp(0.0, 256.0) as u16;
        let mut out = std::mem::take(&mut self.out);
        out.resize(self.base.len(), 0);
        fast(|| {
            for ((to, base), fire) in out.iter_mut().zip(&self.base).zip(&self.fire) {
                *to = base.saturating_add(((*fire as u16 * k) >> 8) as u8);
            }
        });
        let plan = self.view.plan;
        let distant = self.shapes(|s, painter| match &plan.sea {
            Some(sea) => sea.paint(painter, &s.beasts, s.far, light(s.hour), t),
            None => {
                sky(painter, s.far, plan.space, s.hour, t);
                if plan.space {
                    painter.add(stars(s.far, t));
                }
            }
        });
        let close = self.shapes(|s, painter| {
            painter.add(small_lights(&s.view, s.hour, t));
            if s.place == ARCADE {
                painter.add(spots(&s.view, t));
            }
        });
        for (all, open) in [(distant, Some(&self.open[..])), (close, None)] {
            for p in all {
                let Primitive::Mesh(mesh) = p.primitive else {
                    continue;
                };
                let page = self.pages.get(&mesh.texture_id).map(|p| &**p);
                fast(|| fill(&mut out, self.size, &mesh, page, open));
            }
        }
        self.out = out;
    }

    fn picture(&self) -> &[u8] {
        &self.out
    }

    fn freeze(&mut self) {
        self.base = Vec::new();
        self.fire = Vec::new();
        self.open = Vec::new();
        self.beasts.clear();
        self.pages.clear();
        self.ctx = egui::Context::default();
    }
}

/// Ce qu'on voit, dans une image de `w` × `h`, de `all` posée sur `rect`. Les lignes
/// sous l'image manquent.
fn framed(all: &image::RgbaImage, rect: Rect, w: usize, h: usize) -> Option<Vec<u8>> {
    let (iw, ih) = (f64::from(all.width()), f64::from(all.height()));
    let (sx, sy) = (iw / f64::from(rect.width()), ih / f64::from(rect.height()));
    let high = h.min(rect.bottom().floor().max(1.0) as usize);
    let left = (f64::from(-rect.left()) * sx).clamp(0.0, iw - 1.0);
    let top = (f64::from(-rect.top()) * sy).clamp(0.0, ih - 1.0);
    let wide = (w as f64 * sx).min(iw - left);
    let tall = (high as f64 * sy).min(ih - top);
    let kind = fir::PixelType::U8x4;
    let from = fir::images::ImageRef::new(all.width(), all.height(), all.as_raw(), kind).ok()?;
    let mut to = fir::images::Image::new(w as u32, high as u32, kind);
    let options = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
        .crop(left, top, wide, tall);
    fir::Resizer::new().resize(&from, &mut to, &options).ok()?;
    Some(to.into_vec())
}

/// Des étoiles qui scintillent derrière la verrière.
fn stars(rect: Rect, t: f32) -> Mesh {
    let mut mesh = Mesh::default();
    for i in 0..70 {
        let f = i as f32;
        let at = vec2((f * 0.618).fract(), (f * 0.377).fract().powf(1.4) * 0.75);
        let blink = (0.5 + 0.5 * (t * (0.5 + 0.12 * (i % 7) as f32) + f * 2.4).sin()).powi(2);
        let size = egui::Vec2::splat(rect.width() * (0.0012 + 0.0005 * (i % 4) as f32));
        let spot = rect.min + at * rect.size();
        glow(&mut mesh, spot, size, Color32::WHITE, 0.15 + 0.75 * blink);
    }
    mesh
}

/// Les projecteurs de l'arcade, qui balaient les murs et le sol.
fn spots(view: &View, t: f32) -> Mesh {
    const COLORS: [Color32; 3] = [
        Color32::from_rgb(0xff, 0x3d, 0xc8),
        Color32::from_rgb(0x2f, 0xd8, 0xff),
        Color32::from_rgb(0x9a, 0x5c, 0xff),
    ];
    let mut mesh = Mesh::default();
    for i in 0..6 {
        let f = i as f32;
        let x = 0.5 + 0.36 * (t * (0.23 + 0.03 * f) + f * 2.1).sin();
        let y = 0.24 + 0.17 * (t * (0.17 + 0.02 * f) + f * 1.3).cos();
        let size = vec2(0.075, 0.055) * view.width;
        let strength = 0.20 + 0.08 * (t * 1.1 + f).sin();
        glow(&mut mesh, view.at(x, y), size, COLORS[i % 3], strength);
    }
    mesh
}

/// Fait ce calcul avec les instructions d'après 2013, s'il y en a.
fn fast(work: impl FnOnce()) {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2,fma")]
        fn wide(work: impl FnOnce()) {
            work();
        }
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY : ce processeur a ces instructions, on vient de le vérifier.
            return unsafe { wide(work) };
        }
    }
    work();
}

/// Remplit les triangles de `mesh` dans une image BGRA, comme le ferait la carte
/// graphique. `open` : la part de chaque point où l'on peut peindre.
#[inline(always)]
fn fill(
    out: &mut [u8],
    (w, h): (usize, usize),
    mesh: &Mesh,
    page: Option<&egui::ColorImage>,
    open: Option<&[u8]>,
) {
    for three in mesh.indices.as_chunks::<3>().0 {
        let v = three.map(|i| &mesh.vertices[i as usize]);
        if v.iter().all(|v| v.color == Color32::TRANSPARENT) {
            continue;
        }
        let p = v.map(|v| v.pos);
        let (a, b) = (p[1] - p[0], p[2] - p[0]);
        let area = a.x * b.y - a.y * b.x;
        let (top, low) = (
            p[0].y.min(p[1].y).min(p[2].y),
            p[0].y.max(p[1].y).max(p[2].y),
        );
        if area.abs() < 1e-4 || !area.is_finite() || low <= 0.0 || top >= h as f32 {
            continue;
        }
        // Chaque valeur va tout droit d'un coin à l'autre : couleurs, puis texture.
        let values = v.map(|v| {
            let [r, g, b, a] = v.color.to_array().map(f32::from);
            [b, g, r, a, v.uv.x, v.uv.y]
        });
        let step = |i: usize| {
            let (da, db) = (values[1][i] - values[0][i], values[2][i] - values[0][i]);
            ((da * b.y - db * a.y) / area, (db * a.x - da * b.x) / area)
        };
        let steps: [(f32, f32); 6] = std::array::from_fn(step);
        // Le milieu d'un point compte : deux triangles voisins ne le peignent pas deux fois.
        let first = (top - 0.5).ceil().max(0.0) as usize;
        let last = ((low - 0.5).ceil().max(0.0) as usize).min(h);
        for y in first..last {
            let mid = y as f32 + 0.5;
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                // Toujours dans le même sens, pour que deux voisins trouvent pareil.
                let (u, l) = if (p[i].y, p[i].x) <= (p[j].y, p[j].x) {
                    (p[i], p[j])
                } else {
                    (p[j], p[i])
                };
                if u.y <= mid && mid < l.y {
                    let x = u.x + (mid - u.y) * (l.x - u.x) / (l.y - u.y);
                    (left, right) = (left.min(x), right.max(x));
                }
            }
            if left >= right {
                continue;
            }
            let from = (left - 0.5).ceil().max(0.0) as usize;
            let to = ((right - 0.5).ceil().max(0.0) as usize).min(w);
            if from >= to {
                continue;
            }
            let (dx, dy) = (from as f32 + 0.5 - p[0].x, mid - p[0].y);
            let at = |i: usize| values[0][i] + dx * steps[i].0 + dy * steps[i].1;
            let mut color: [f32; 4] = std::array::from_fn(at);
            let more: [f32; 4] = std::array::from_fn(|i| steps[i].0);
            let (mut u, mut v) = (at(4), at(5));
            let line = &mut out[(y * w + from) * 4..(y * w + to) * 4];
            for (i, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let part = match open {
                    Some(open) => f32::from(open[y * w + from + i]) / 255.0,
                    None => 1.0,
                };
                let seen = match page {
                    _ if part == 0.0 => None,
                    Some(page) => sample(page, u, v).map(|s| s.map(|s| s * (part / 255.0))),
                    None => Some([part; 4]),
                };
                if let Some(seen) = seen {
                    let add: [f32; 4] = std::array::from_fn(|c| color[c].max(0.0) * seen[c]);
                    let keep = (1.0 - add[3] / 255.0).max(0.0);
                    let new: [f32; 4] = std::array::from_fn(|c| {
                        (f32::from(px[c]) * keep + add[c] + 0.5).min(255.0)
                    });
                    // SAFETY : entre 0 et 255, `max` et `min` viennent d'y veiller.
                    *px = new.map(|v| unsafe { v.to_int_unchecked::<i32>() } as u8);
                }
                for (c, more) in color.iter_mut().zip(&more) {
                    *c += more;
                }
                u += steps[4].0;
                v += steps[5].0;
            }
        }
    }
}

/// La couleur de l'image à cet endroit, en BGRA, adoucie entre ses points. `None` : rien.
#[inline(always)]
fn sample(page: &egui::ColorImage, u: f32, v: f32) -> Option<[f32; 4]> {
    let [w, h] = page.size;
    let (x, y) = (
        (u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0),
        (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0),
    );
    let (i, j) = (x as usize, y as usize);
    let (a, b) = (x - i as f32, y - j as f32);
    let (i2, j2) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
    let near = [j * w + i, j * w + i2, j2 * w + i, j2 * w + i2].map(|at| page.pixels[at]);
    // Autour d'une bête, l'image est surtout vide.
    if near == [Color32::TRANSPARENT; 4] {
        return None;
    }
    let parts = [(1.0 - a) * (1.0 - b), a * (1.0 - b), (1.0 - a) * b, a * b];
    let mut sum = [0.0; 4];
    for (c, part) in near.iter().zip(parts) {
        for (s, v) in sum.iter_mut().zip([c.b(), c.g(), c.r(), c.a()]) {
            *s += f32::from(v) * part;
        }
    }
    Some(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(place: u8, hour: usize) -> Place {
        Place { place, hour }
    }

    /// Chaque lieu couvre toute l'image, à toute forme, et bouge.
    #[test]
    fn every_place_fills_the_picture_and_moves() {
        for n in 1..=PLACES {
            for (w, h) in [(320, 180), (180, 240)] {
                let mut s = Behind::new(place(n, usize::from(n) % 4), w, h).unwrap();
                s.paint(0.0);
                let before = s.picture().to_vec();
                assert_eq!(before.len(), w * h * 4);
                // Là où rien n'est peint, il resterait du noir pur.
                for y in [0, h / 2, h - 1] {
                    for x in [0, w / 2, w - 1] {
                        let i = (y * w + x) * 4;
                        assert!(before[i..i + 3] != [0, 0, 0], "lieu {n} : {x} {y}");
                    }
                }
                s.paint(1.5);
                let moved = before.iter().zip(s.picture()).filter(|(a, b)| a != b);
                assert!(moved.count() > 200, "lieu {n}");
            }
        }
        // À la plage, en plein jour, le ciel est bleu.
        let s = Behind::new(place(3, 1), 320, 180).unwrap();
        let sky = &s.base[(4 * 320 + 160) * 4..][..3];
        assert!(sky[0] > sky[2], "{sky:?}");
        assert!(Behind::new(place(0, 0), 320, 180).is_none());
        assert!(Behind::new(place(PLACES + 1, 0), 320, 180).is_none());
    }

    /// Un carré en deux triangles : chaque point est peint une fois, et une seule.
    #[test]
    fn neighbours_share_their_edge() {
        let mut mesh = Mesh::default();
        let half = Color32::from_rgba_premultiplied(60, 60, 60, 0);
        for at in [(1.0, 1.0), (7.3, 1.0), (1.0, 7.5), (7.3, 7.5)] {
            mesh.colored_vertex(pos2(at.0, at.1), half);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(2, 1, 3);
        let mut out = vec![10; 10 * 10 * 4];
        fill(&mut out, (10, 10), &mesh, None, None);
        for (i, px) in out.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % 10, i / 10);
            let inside = (1..7).contains(&x) && (1..7).contains(&y);
            assert_eq!(px[0], if inside { 70 } else { 10 }, "{x} {y}");
        }
    }

    /// Mesure, et images à regarder dans `ZOGMATE_TEST_OUT`.
    #[test]
    #[ignore]
    fn speed() {
        for n in 1..=PLACES {
            let t = Instant::now();
            let mut s = Behind::new(place(n, 3), 1280, 720).unwrap();
            let ready = t.elapsed();
            s.paint(0.0);
            let t = Instant::now();
            for i in 0..20 {
                s.paint(i as f32 / 15.0);
            }
            println!(
                "{} : prêt en {ready:?}, {:?} par image",
                NAMES[usize::from(n) - 1].1,
                t.elapsed() / 20
            );
            if let Ok(dir) = std::env::var("ZOGMATE_TEST_OUT") {
                for hour in [1, 3] {
                    let mut s = Behind::new(place(n, hour), 1280, 720).unwrap();
                    s.paint(3.0);
                    let mut rgba = s.picture().to_vec();
                    for px in rgba.as_chunks_mut::<4>().0 {
                        *px = [px[2], px[1], px[0], 255];
                    }
                    let image = image::RgbaImage::from_raw(1280, 720, rgba).unwrap();
                    image.save(format!("{dir}/lieu-{n:02}-{hour}.png")).unwrap();
                }
            }
        }
    }
}

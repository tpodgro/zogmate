//! Ce qu'on change à l'image de sa webcam avant que quiconque la voie : cadrage,
//! couleurs, arrière-plan. Tout se fait sur le fil de la webcam, pas sur celui du
//! partage. Sans réglage, l'image passe telle quelle et rien n'est chargé.

use super::cutout::{Cutout, HEIGHT, WIDTH};
use crate::screen::Frame;
use anyhow::{Result, ensure};
use fast_image_resize as fir;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Filter {
    #[default]
    None,
    Warm,
    Cold,
    Vivid,
    Sepia,
    Gray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shape {
    #[default]
    Whole,
    Square,
    Tall,
}

impl Shape {
    /// Largeur sur hauteur, si elle change.
    pub fn ratio(self) -> Option<f32> {
        match self {
            Self::Whole => None,
            Self::Square => Some(1.0),
            Self::Tall => Some(3.0 / 4.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Behind {
    #[default]
    Real,
    Blurred,
    /// On n'y reconnaît plus rien.
    Hidden,
    /// Un lieu de Zogmate.
    Scene,
}

/// La lumière du lieu mis derrière moi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Moment {
    /// Celle de l'heure qu'il est.
    #[default]
    Now,
    Morning,
    Day,
    Sunset,
    Night,
}

impl Moment {
    /// Le numéro de ses images, de 0 (le matin) à 3 (la nuit).
    fn hour(self) -> usize {
        use chrono::Timelike;
        match self {
            Self::Morning => 0,
            Self::Day => 1,
            Self::Sunset => 2,
            Self::Night => 3,
            Self::Now => match chrono::Local::now().hour() {
                6..9 => 0,
                9..18 => 1,
                18..21 => 2,
                _ => 3,
            },
        }
    }
}

/// Un lieu à préparer : son numéro, à partir de 1, et celui de son heure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub place: u8,
    pub hour: usize,
}

/// Un lieu prêt à se mettre derrière quelqu'un.
pub trait Scenery: Send {
    /// Dessine ce qu'on y voit après `t` secondes.
    fn paint(&mut self, t: f32);
    /// Le dernier dessin, en BGRA.
    fn picture(&self) -> &[u8];
    /// Il ne bougera plus : ne garde que son dernier dessin.
    fn freeze(&mut self);
}

type Open = fn(Place, usize, usize) -> Option<Box<dyn Scenery>>;
static PLACES: OnceLock<Open> = OnceLock::new();

/// Qui dessine les lieux : l'application, qui les montre déjà dans ses canaux.
pub fn set_places(open: Open) {
    let _ = PLACES.set(open);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub filter: Filter,
    /// De -50 à 50.
    pub light: i32,
    pub contrast: i32,
    /// Comme dans un miroir, pour tout le monde.
    pub mirror: bool,
    pub shape: Shape,
    /// Agrandissement, de 100 à 300 %.
    pub zoom: u32,
    /// Ce qui est montré de l'image agrandie, une fois inversée : sa part, en
    /// dix-millièmes, de la place qui reste à gauche et en haut.
    pub at: (u32, u32),
    pub behind: Behind,
    /// Le lieu mis derrière moi, avec [`Behind::Scene`], sa lumière, et s'il bouge.
    pub place: u8,
    pub moment: Moment,
    pub moving: bool,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            filter: Filter::None,
            light: 0,
            contrast: 0,
            mirror: false,
            shape: Shape::Whole,
            zoom: 100,
            at: (5000, 5000),
            behind: Behind::Real,
            place: 1,
            moment: Moment::Now,
            moving: true,
        }
    }
}

impl Look {
    /// L'image sort telle que la webcam la donne.
    pub fn plain(&self) -> bool {
        self.behind == Behind::Real && !self.mirror && !self.cropped() && self.colors().is_none()
    }

    /// Inverse l'image, et garde le même morceau de la pièce en vue.
    pub fn flip(&mut self) {
        self.mirror = !self.mirror;
        self.at.0 = 10_000 - self.at.0.min(10_000);
    }

    pub fn cropped(&self) -> bool {
        self.shape != Shape::Whole || self.zoom > 100
    }

    /// Taille montrée d'une image de `w` × `h`.
    pub fn view(&self, w: usize, h: usize) -> (usize, usize) {
        let (fw, fh) = (w as f32, h as f32);
        let ratio = self.shape.ratio().unwrap_or(fw / fh);
        let (cw, ch) = match fw / fh > ratio {
            true => (fh * ratio, fh),
            false => (fw, fw / ratio),
        };
        let zoom = self.zoom.clamp(100, 300) as f32 / 100.0;
        let side = |v: f32, most: usize| ((v / zoom).round() as usize & !1).clamp(2, most);
        (side(cw, w), side(ch, h))
    }

    /// Le morceau montré : x, y, largeur et hauteur.
    fn crop(&self, w: usize, h: usize) -> (usize, usize, usize, usize) {
        let (cw, ch) = self.view(w, h);
        let at = |room: usize, part: u32| room * part.min(10_000) as usize / 10_000;
        (at(w - cw, self.at.0), at(h - ch, self.at.1), cw, ch)
    }

    /// Chaque couleur de sortie (rouge, vert, bleu) : la part de chaque couleur
    /// d'entrée, puis ce qu'on ajoute. En 256ᵉ.
    fn colors(&self) -> Option<[[i32; 4]; 3]> {
        if self.filter == Filter::None && self.light == 0 && self.contrast == 0 {
            return None;
        }
        let vivid = |c: usize| {
            let gray = [0.3, 0.59, 0.11].map(|v: f32| v * -0.4);
            let mut row = [gray[0], gray[1], gray[2], 0.0];
            row[c] += 1.4;
            row
        };
        let rows: [[f32; 4]; 3] = match self.filter {
            Filter::None => [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ],
            Filter::Warm => [
                [1.08, 0.03, 0.0, 6.0],
                [0.0, 1.0, 0.0, 2.0],
                [0.0, 0.0, 0.82, 0.0],
            ],
            Filter::Cold => [
                [0.86, 0.0, 0.0, 0.0],
                [0.0, 0.98, 0.02, 1.0],
                [0.0, 0.05, 1.08, 6.0],
            ],
            Filter::Vivid => [vivid(0), vivid(1), vivid(2)],
            Filter::Sepia => [
                [0.393, 0.769, 0.189, 0.0],
                [0.349, 0.686, 0.168, 0.0],
                [0.272, 0.534, 0.131, 0.0],
            ],
            Filter::Gray => [[0.3, 0.59, 0.11, 0.0]; 3],
        };
        let gain = 1.0 + self.contrast.clamp(-50, 50) as f32 / 100.0;
        let more = self.light.clamp(-50, 50) as f32 * 1.6 + 128.0 * (1.0 - gain);
        Some(rows.map(|[r, g, b, plus]| {
            [r * gain, g * gain, b * gain, plus * gain + more].map(|v| (v * 256.0).round() as i32)
        }))
    }
}

/// La personne détourée, d'une image à l'autre.
struct Person {
    cutout: Cutout,
    rgb: Vec<f32>,
    /// Lissée dans le temps, pour que le contour ne tremble pas.
    mask: Vec<f32>,
    /// La même, prête à mélanger : de 0 à 255.
    sharp: Vec<u8>,
    /// Une image sur deux suffit, et coûte deux fois moins.
    skip: bool,
    /// L'image était inversée : son contour ne vaut plus rien dans l'autre sens.
    mirror: bool,
}

/// Le lieu de derrière, à la taille où il sert. `None` : il n'a pas pu être dessiné.
struct Backdrop {
    place: Place,
    size: (usize, usize),
    moving: bool,
    scenery: Option<Box<dyn Scenery>>,
    born: Instant,
}

#[derive(Default)]
pub struct Effects {
    person: Option<Person>,
    backdrop: Option<Backdrop>,
}

impl Effects {
    pub fn apply(&mut self, look: &Look, mut frame: Frame) -> Result<Frame> {
        if look.plain() {
            *self = Self::default();
            return Ok(frame);
        }
        let (w, h) = (frame.width as usize, frame.height as usize);
        ensure!(
            w >= 2 && h >= 2 && frame.bgra.len() == w * h * 4,
            "image de webcam invalide"
        );
        // D'abord : le lieu mis derrière, lui, reste à l'endroit.
        if look.mirror {
            for line in frame.bgra.chunks_exact_mut(w * 4) {
                line.as_chunks_mut::<4>().0.reverse();
            }
        }
        if self
            .person
            .as_ref()
            .is_some_and(|p| p.mirror != look.mirror)
        {
            self.person = None;
        }
        let area = look.crop(w, h);
        let (x0, y0, cw, ch) = area;
        let mut mask = None;
        if look.behind == Behind::Real {
            self.person = None;
        } else {
            mask = Some(self.mask(&frame, area, look.mirror)?);
        }
        if look.behind != Behind::Scene {
            self.backdrop = None;
        }
        let mut out = match (cw, ch) == (w, h) {
            true => frame.bgra,
            false => {
                let lines = frame.bgra.chunks_exact(w * 4).skip(y0).take(ch);
                lines
                    .flat_map(|l| &l[x0 * 4..(x0 + cw) * 4])
                    .copied()
                    .collect()
            }
        };
        if let Some(mask) = mask {
            let scene = match look.behind {
                Behind::Scene => self.scene(look, cw, ch),
                _ => None,
            };
            // Sans lieu, la pièce reste cachée.
            let blurred;
            let behind = match scene {
                Some(p) => p,
                None => {
                    let reach = if look.behind == Behind::Blurred { 1 } else { 4 };
                    blurred = blur(&out, &mask, cw, ch, reach)?;
                    &blurred
                }
            };
            blend(&mut out, behind, &mask);
        }
        if let Some(rows) = look.colors() {
            tint(&mut out, &rows);
        }
        Ok(Frame {
            width: cw as u32,
            height: ch as u32,
            bgra: out,
            shape: frame.shape.filter(|_| !look.cropped()),
        })
    }

    /// La part de la personne dans chaque point du morceau montré.
    fn mask(
        &mut self,
        frame: &Frame,
        area: (usize, usize, usize, usize),
        mirror: bool,
    ) -> Result<Vec<u8>> {
        let person = match &mut self.person {
            Some(p) => p,
            None => self.person.insert(Person {
                cutout: Cutout::new()?,
                rgb: vec![0.0; WIDTH * HEIGHT * 3],
                mask: Vec::new(),
                sharp: Vec::new(),
                skip: false,
                mirror,
            }),
        };
        if !person.skip {
            let (fw, fh) = (frame.width, frame.height);
            let small = resize(&frame.bgra, (fw, fh), None, (WIDTH, HEIGHT), U8X4)?;
            let points = person.rgb.as_chunks_mut::<3>().0.iter_mut();
            for (to, px) in points.zip(small.as_chunks::<4>().0) {
                *to = [px[2], px[1], px[0]].map(|v| v as f32 / 255.0);
            }
            let new = person.cutout.run(&person.rgb);
            if person.mask.is_empty() {
                person.mask = new.to_vec();
            } else {
                for (old, new) in person.mask.iter_mut().zip(new) {
                    *old += (new - *old) * 0.65;
                }
            }
            person.sharp.clear();
            person.sharp.extend(person.mask.iter().map(|m| {
                let t = ((m - 0.45) / 0.45).clamp(0.0, 1.0);
                (t * t * (3.0 - 2.0 * t) * 255.0) as u8
            }));
        }
        person.skip = !person.skip;
        let (x, y, w, h) = area;
        let (sx, sy) = (
            WIDTH as f64 / frame.width as f64,
            HEIGHT as f64 / frame.height as f64,
        );
        let part = [x as f64 * sx, y as f64 * sy, w as f64 * sx, h as f64 * sy];
        let from = (WIDTH as u32, HEIGHT as u32);
        resize(&person.sharp, from, Some(part), (w, h), fir::PixelType::U8)
    }

    /// Le lieu choisi, qui bouge une image sur deux : jamais en même temps que le
    /// détourage, pour que chaque image coûte à peu près autant.
    fn scene(&mut self, look: &Look, w: usize, h: usize) -> Option<&[u8]> {
        let place = Place {
            place: look.place,
            hour: look.moment.hour(),
        };
        let same = |b: &&mut Backdrop| (b.place, b.size, b.moving) == (place, (w, h), look.moving);
        if let Some(b) = self.backdrop.as_mut().filter(same) {
            let busy = self.person.as_ref().is_some_and(|p| p.skip);
            if let Some(s) = b.scenery.as_mut().filter(|_| b.moving && !busy) {
                s.paint(b.born.elapsed().as_secs_f32());
            }
        } else {
            // L'ancien rend sa mémoire avant que le nouveau prenne la sienne.
            self.backdrop = None;
            let mut scenery = PLACES.get().and_then(|open| open(place, w, h));
            if let Some(s) = &mut scenery {
                s.paint(0.0);
                if !look.moving {
                    s.freeze();
                }
            }
            self.backdrop = Some(Backdrop {
                place,
                size: (w, h),
                moving: look.moving,
                scenery,
                born: Instant::now(),
            });
        }
        let picture = self.backdrop.as_ref()?.scenery.as_ref()?.picture();
        (picture.len() == w * h * 4).then_some(picture)
    }
}

const U8X4: fir::PixelType = fir::PixelType::U8x4;

/// `part` : le morceau pris, x, y, largeur et hauteur.
fn resize(
    data: &[u8],
    (w, h): (u32, u32),
    part: Option<[f64; 4]>,
    to: (usize, usize),
    kind: fir::PixelType,
) -> Result<Vec<u8>> {
    let mut out = vec![0; to.0 * to.1 * kind.size()];
    let src = fir::images::ImageRef::new(w, h, data, kind)?;
    let mut dst = fir::images::Image::from_slice_u8(to.0 as u32, to.1 as u32, &mut out, kind)?;
    let mut opts = fir::ResizeOptions::new()
        .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
        .use_alpha(false);
    if let Some([x, y, pw, ph]) = part {
        // Un arrondi ne doit pas faire sortir de l'image.
        let (x, y) = (x.max(0.0), y.max(0.0));
        opts = opts.crop(x, y, pw.min(w as f64 - x), ph.min(h as f64 - y));
    }
    fir::Resizer::new().resize(&src, &mut dst, &opts)?;
    drop(dst);
    Ok(out)
}

/// Applique `$body` avec les instructions d'après 2013, s'il y en a : le compilateur
/// y traite quatre fois plus de points d'un coup.
macro_rules! fast {
    ($name:ident, $body:ident, $($arg:ident: $t:ty),*) => {
        fn $name($($arg: $t),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                fn wide($($arg: $t),*) {
                    $body($($arg),*);
                }
                if is_x86_feature_detected!("avx2") {
                    // SAFETY : ce processeur a ces instructions, on vient de le vérifier.
                    return unsafe { wide($($arg),*) };
                }
            }
            $body($($arg),*);
        }
    };
}
fast!(blend, blend_any, front: &mut [u8], back: &[u8], mask: &[u8]);
fast!(tint, tint_any, pixels: &mut [u8], rows: &[[i32; 4]; 3]);

/// Pose `front` sur `back`, là où `mask` le dit.
#[inline(always)]
fn blend_any(front: &mut [u8], back: &[u8], mask: &[u8]) {
    let points = front.as_chunks_mut::<4>().0.iter_mut();
    for ((px, back), m) in points.zip(back.as_chunks::<4>().0).zip(mask) {
        let m = *m as u16 + (*m >> 7) as u16;
        for (p, b) in px.iter_mut().zip(back) {
            // 255 × 256 tient tout juste.
            *p = ((*p as u16 * m + *b as u16 * (256 - m)) >> 8) as u8;
        }
    }
}

#[inline(always)]
fn tint_any(pixels: &mut [u8], [red, green, blue]: &[[i32; 4]; 3]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        let [b, g, r] = [px[0] as i32, px[1] as i32, px[2] as i32];
        let mix =
            |k: &[i32; 4]| ((k[0] * r + k[1] * g + k[2] * b + k[3] + 128) >> 8).clamp(0, 255) as u8;
        *px = [mix(blue), mix(green), mix(red), 255];
    }
}

/// Le fond flouté. La personne n'y entre pas, sinon elle y laisserait un halo.
fn blur(bgra: &[u8], mask: &[u8], w: usize, h: usize, reach: usize) -> Result<Vec<u8>> {
    // Flouter une petite image coûte peu, et l'agrandir la floute encore.
    let scale = 160.0 / w.max(h) as f32;
    let small = |v: usize| ((v as f32 * scale) as usize).max(2);
    let (sw, sh) = (small(w), small(h));
    let from = (w as u32, h as u32);
    let pixels = resize(bgra, from, None, (sw, sh), U8X4)?;
    let mask = resize(mask, from, None, (sw, sh), fir::PixelType::U8)?;
    let points = pixels.as_chunks::<4>().0.iter().zip(&mask);
    let mut now: Vec<[f32; 4]> = points
        .map(|(px, m)| {
            // Un peu d'elle quand même : il faut une couleur là où tout est caché.
            let part = (1.0 - *m as f32 / 255.0).powi(2) + 0.0005;
            [px[0], px[1], px[2], 1].map(|v| v as f32 * part)
        })
        .collect();
    // Trois moyennes de suite valent un vrai flou.
    for _ in 0..3 {
        now = across(&now, sw, sh, reach);
        now = across(&now, sh, sw, reach);
    }
    let small: Vec<u8> = now
        .iter()
        .flat_map(|p| [p[0] / p[3], p[1] / p[3], p[2] / p[3], 255.0].map(|v| v as u8))
        .collect();
    resize(&small, (sw as u32, sh as u32), None, (w, h), U8X4)
}

/// Moyenne de chaque ligne sur `reach` points de chaque côté. Le résultat est
/// tourné : les colonnes sont devenues les lignes.
fn across(from: &[[f32; 4]], w: usize, h: usize, reach: usize) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; w * h];
    for (y, line) in from.chunks_exact(w).enumerate() {
        for x in 0..w {
            let near = &line[x.saturating_sub(reach)..(x + reach + 1).min(w)];
            let mut sum = [0.0; 4];
            for px in near {
                for (s, v) in sum.iter_mut().zip(px) {
                    *s += v;
                }
            }
            out[x * h + y] = sum.map(|s| s / near.len() as f32);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Portrait officiel d'une astronaute de la NASA, dans le domaine public.
    fn portrait() -> Frame {
        let jpeg = include_bytes!("../../assets/webcam/essai.jpg");
        let image = image::load_from_memory(jpeg).unwrap().to_rgba8();
        let (width, height) = image.dimensions();
        let mut bgra = image.into_raw();
        for px in bgra.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
        }
        Frame {
            width,
            height,
            bgra,
            shape: None,
        }
    }

    fn at(f: &Frame, x: f32, y: f32) -> [u8; 3] {
        let (x, y) = (x * f.width as f32, y * f.height as f32);
        let i = (y as usize * f.width as usize + x as usize) * 4;
        [f.bgra[i], f.bgra[i + 1], f.bgra[i + 2]]
    }

    fn close(a: [u8; 3], b: [u8; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 8)
    }

    /// Les endroits où l'on est sûr de voir son visage, puis le décor.
    const FACE: [(f32, f32); 3] = [(0.44, 0.35), (0.42, 0.45), (0.45, 0.2)];
    const ROOM: [(f32, f32); 4] = [(0.05, 0.2), (0.83, 0.3), (0.65, 0.1), (0.2, 0.3)];

    #[test]
    fn nothing_changes_nor_loads_by_default() {
        let frame = portrait();
        let mut fx = Effects::default();
        let out = fx.apply(&Look::default(), frame.clone()).unwrap();
        assert!(out.bgra == frame.bgra && fx.person.is_none());
        // Éteint, l'arrière-plan rend sa mémoire.
        let hidden = Look {
            behind: Behind::Hidden,
            ..Default::default()
        };
        fx.apply(&hidden, frame.clone()).unwrap();
        assert!(fx.person.is_some());
        fx.apply(&Look::default(), frame).unwrap();
        assert!(fx.person.is_none());
    }

    /// Un lieu tout vert ; le numéro 2 n'existe pas.
    struct Green(Vec<u8>, u32);

    impl Scenery for Green {
        fn paint(&mut self, _: f32) {
            self.1 += 1;
            let drawn = self.1.min(255) as u8;
            self.0.as_chunks_mut::<4>().0.fill([drawn, 255, 0, 255]);
        }
        fn picture(&self) -> &[u8] {
            &self.0
        }
        fn freeze(&mut self) {}
    }

    #[test]
    fn a_place_replaces_the_room_and_not_the_person() {
        set_places(|p, w, h| {
            (p.place == 1).then(|| Box::new(Green(vec![0; w * h * 4], 0)) as Box<dyn Scenery>)
        });
        let mut look = Look {
            behind: Behind::Scene,
            ..Default::default()
        };
        let frame = portrait();
        let mut fx = Effects::default();
        let out = fx.apply(&look, frame.clone()).unwrap();
        for (x, y) in FACE {
            assert!(close(at(&out, x, y), at(&frame, x, y)), "visage {x} {y}");
        }
        for (x, y) in ROOM {
            assert!(close(at(&out, x, y), [1, 255, 0]), "décor {x} {y}");
        }
        // Il bouge une image sur deux ; figé, plus du tout.
        for _ in 0..4 {
            fx.apply(&look, frame.clone()).unwrap();
        }
        let drawn = |fx: &Effects| {
            let b = fx.backdrop.as_ref().unwrap();
            b.scenery.as_ref().unwrap().picture()[0]
        };
        assert_eq!(drawn(&fx), 3);
        look.moving = false;
        for _ in 0..4 {
            fx.apply(&look, frame.clone()).unwrap();
        }
        assert_eq!(drawn(&fx), 1);
        // Le lieu manque : la pièce ne se montre pas pour autant.
        look.place = 2;
        let out = Effects::default().apply(&look, frame.clone()).unwrap();
        let moved = ROOM
            .iter()
            .filter(|(x, y)| at(&out, *x, *y) != at(&frame, *x, *y));
        assert!(moved.count() >= 3 && out.bgra != frame.bgra);
    }

    #[test]
    fn framing_stays_inside_the_picture() {
        for (shape, zoom) in [
            (Shape::Square, 100),
            (Shape::Tall, 130),
            (Shape::Whole, 300),
        ] {
            for at in [(0, 0), (10_000, 10_000), (5000, 99_999)] {
                let look = Look {
                    shape,
                    zoom,
                    at,
                    behind: Behind::Blurred,
                    filter: Filter::Warm,
                    ..Default::default()
                };
                for (w, h) in [(640u32, 360u32), (480, 640), (2, 2), (641, 359)] {
                    let frame = Frame {
                        width: w,
                        height: h,
                        bgra: vec![90; (w * h * 4) as usize],
                        shape: None,
                    };
                    let out = Effects::default().apply(&look, frame).unwrap();
                    assert!(out.width <= w && out.height <= h);
                    assert_eq!(out.bgra.len(), (out.width * out.height * 4) as usize);
                }
            }
        }
        let square = Look {
            shape: Shape::Square,
            ..Default::default()
        };
        assert_eq!(square.view(1280, 720), (720, 720));
    }

    #[test]
    fn mirrored_left_becomes_right() {
        let frame = portrait();
        let w = frame.width as usize;
        let same_flipped = |a: &Frame, b: &Frame| {
            let lines = a.bgra.chunks_exact(a.width as usize * 4);
            lines
                .zip(b.bgra.chunks_exact(a.width as usize * 4))
                .all(|(a, b)| {
                    let (a, b) = (a.as_chunks::<4>().0, b.as_chunks::<4>().0);
                    a.iter().eq(b.iter().rev())
                })
        };
        let mut look = Look::default();
        look.flip();
        assert!(!look.plain());
        let out = Effects::default().apply(&look, frame.clone()).unwrap();
        assert!(out.width as usize == w && same_flipped(&out, &frame));
        // Cadré sur un côté, on y reste.
        let mut look = Look {
            shape: Shape::Square,
            at: (0, 5000),
            ..Default::default()
        };
        let before = Effects::default().apply(&look, frame.clone()).unwrap();
        look.flip();
        let after = Effects::default().apply(&look, frame.clone()).unwrap();
        assert!(same_flipped(&before, &after));
        // Inversée en plein partage, la pièce reste cachée dès la première image.
        let mut look = Look {
            behind: Behind::Hidden,
            ..Default::default()
        };
        let mut fx = Effects::default();
        fx.apply(&look, frame.clone()).unwrap();
        look.flip();
        let live = fx.apply(&look, frame.clone()).unwrap();
        let fresh = Effects::default().apply(&look, frame).unwrap();
        assert!(live.bgra == fresh.bgra);
    }

    #[test]
    fn filters_change_the_colors() {
        let frame = portrait();
        let with = |filter, light| {
            let look = Look {
                filter,
                light,
                ..Default::default()
            };
            at(
                &Effects::default().apply(&look, frame.clone()).unwrap(),
                0.15,
                0.9,
            )
        };
        let [b, g, r] = with(Filter::Gray, 0);
        assert!(b == g && g == r);
        let real = with(Filter::None, 0);
        assert!(with(Filter::Warm, 0)[0] <= real[0]);
        assert!(with(Filter::None, 30)[1] > real[1]);
    }

    /// Mesure : `cargo test --release -p zogmate-client effects::tests::speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speed() {
        let frame = portrait();
        for behind in [Behind::Real, Behind::Blurred, Behind::Hidden] {
            let look = Look {
                behind,
                filter: Filter::Warm,
                ..Default::default()
            };
            let mut fx = Effects::default();
            let t = std::time::Instant::now();
            for _ in 0..60 {
                fx.apply(&look, frame.clone()).unwrap();
            }
            println!("{behind:?} : {:?} par image", t.elapsed() / 60);
        }
        if let Ok(dir) = std::env::var("ZOGMATE_TEST_OUT") {
            for (i, look) in [
                Look {
                    behind: Behind::Blurred,
                    ..Default::default()
                },
                Look {
                    behind: Behind::Hidden,
                    filter: Filter::Warm,
                    ..Default::default()
                },
                Look {
                    shape: Shape::Square,
                    zoom: 130,
                    at: (3000, 2000),
                    filter: Filter::Gray,
                    ..Default::default()
                },
            ]
            .iter()
            .enumerate()
            {
                let out = Effects::default().apply(look, frame.clone()).unwrap();
                let mut rgba = out.bgra;
                for px in rgba.as_chunks_mut::<4>().0 {
                    px.swap(0, 2);
                }
                image::RgbaImage::from_raw(out.width, out.height, rgba)
                    .unwrap()
                    .save(format!("{dir}/fx{i}.png"))
                    .unwrap();
            }
        }
    }
}

//! Le lieu mis derrière ma caméra : le téléphone le dessine, une fois, et le
//! détourage le pose derrière moi.

use anyhow::{Result, ensure};
use fast_image_resize as fir;
use std::sync::{Arc, Mutex, MutexGuard, Once};
use zogmate_client::camera::effects::{self, Place, Scenery};

struct Picture {
    w: u32,
    h: u32,
    bgra: Vec<u8>,
}

static LAST: Mutex<Option<Arc<Picture>>> = Mutex::new(None);
static READY: Once = Once::new();

fn last() -> MutexGuard<'static, Option<Arc<Picture>>> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

struct Still(Vec<u8>);

impl Scenery for Still {
    fn paint(&mut self, _: f32) {}

    fn picture(&self) -> &[u8] {
        &self.0
    }

    fn freeze(&mut self) {}
}

/// Le lieu, recadré au milieu pour remplir `w` × `h`.
fn open(_: Place, w: usize, h: usize) -> Option<Box<dyn Scenery>> {
    let p = last().clone()?;
    let (pw, ph) = (f64::from(p.w), f64::from(p.h));
    let k = (pw / w as f64).min(ph / h as f64);
    let (cw, ch) = (w as f64 * k, h as f64 * k);
    let kind = fir::PixelType::U8x4;
    let src = fir::images::ImageRef::new(p.w, p.h, &p.bgra, kind).ok()?;
    let mut dst = fir::images::Image::new(w as u32, h as u32, kind);
    let way = fir::ResizeAlg::Convolution(fir::FilterType::Bilinear);
    let options = fir::ResizeOptions::new()
        .resize_alg(way)
        .use_alpha(false)
        .crop((pw - cw) / 2.0, (ph - ch) / 2.0, cw, ch);
    fir::Resizer::new().resize(&src, &mut dst, &options).ok()?;
    Some(Box::new(Still(dst.into_vec())))
}

/// Retient ce lieu, en RGBA, pour la prochaine fois qu'on en demande un.
pub fn set(rgba: &[u8], w: usize, h: usize) -> Result<()> {
    let sides = 2..=4096;
    ensure!(
        sides.contains(&w) && sides.contains(&h) && rgba.len() >= w * h * 4,
        "décor invalide"
    );
    let points = rgba[..w * h * 4].as_chunks::<4>().0;
    let bgra = points.iter().flat_map(|p| [p[2], p[1], p[0], 255]);
    *last() = Some(Arc::new(Picture {
        w: w as u32,
        h: h as u32,
        bgra: bgra.collect(),
    }));
    READY.call_once(|| effects::set_places(open));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_fills_the_picture() {
        assert!(set(&[0; 8], 2, 2).is_err());
        // Rouge à gauche et à droite, bleu au milieu.
        let line = [
            [255, 0, 0, 0],
            [0, 0, 255, 0],
            [0, 0, 255, 0],
            [255, 0, 0, 0],
        ];
        set([line, line].concat().as_flattened(), 4, 2).unwrap();
        let place = Place { place: 1, hour: 0 };
        let p = open(place, 20, 20).unwrap();
        assert_eq!(p.picture().len(), 1600);
        let middle = &p.picture()[(10 * 20 + 10) * 4..][..4];
        assert_eq!(middle, [255, 0, 0, 255], "bleu d'abord, et le milieu gardé");
    }
}

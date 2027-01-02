//! Images fournies par l'application qui nous porte : sur un téléphone, seul le
//! système peut lire l'écran et la caméra.

use crate::camera::{self, effects::Effects};
use crate::screen::Frame;
use anyhow::{Result, bail};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

/// Numéro de la dernière image, et l'image.
type Last = (u64, Option<Arc<Frame>>);
static LAST: Mutex<Last> = Mutex::new((0, None));
static NEW: Condvar = Condvar::new();
/// Ce que je change à l'image de la caméra, et sa taille d'avant.
static EFFECTS: LazyLock<Mutex<Effects>> = LazyLock::new(Mutex::default);
static RAW: Mutex<(u32, u32)> = Mutex::new((0, 0));

/// Un écran immobile ne donne plus d'image : on renvoie la dernière, pour
/// qui vient d'arriver.
const STILL: Duration = Duration::from_millis(200);
/// Sans première image après ce temps, le partage s'arrête.
const NEVER: Duration = Duration::from_secs(20);

fn last() -> MutexGuard<'static, Last> {
    LAST.lock().unwrap_or_else(|e| e.into_inner())
}

fn push(frame: Frame) {
    let mut l = last();
    l.0 += 1;
    l.1 = Some(Arc::new(frame));
    drop(l);
    NEW.notify_all();
}

/// Oublie l'image d'avant : un nouveau partage ne commence pas par elle.
pub fn clear() {
    last().1 = None;
    // Le détourage prend de la place : il se recharge s'il ressert.
    *EFFECTS.lock().unwrap_or_else(|e| e.into_inner()) = Effects::default();
}

/// Taille que donne la caméra, avant le cadrage.
pub fn raw() -> (u32, u32) {
    *RAW.lock().unwrap_or_else(|e| e.into_inner())
}

/// La dernière image, réduite pour un aperçu, si elle est plus récente que `seen`.
pub fn peek(seen: u64) -> Option<(u64, [usize; 2], Vec<u8>)> {
    const WIDE: usize = 640;
    let (n, frame) = {
        let l = last();
        (l.0, l.1.clone()?)
    };
    if n == seen {
        return None;
    }
    let (w, h) = (frame.width as usize, frame.height as usize);
    let step = w.max(h).div_ceil(WIDE).max(1);
    let (sw, sh) = (w / step, h / step);
    let points = frame.bgra.as_chunks::<4>().0;
    let mut rgba = Vec::with_capacity(sw * sh * 4);
    for y in 0..sh {
        let line = &points[y * step * w..][..w];
        for p in line.iter().step_by(step).take(sw) {
            rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    Some((n, [sw, sh], rgba))
}

/// L'image suivant `seen`, ou la même si rien n'a bougé.
pub fn wait(seen: u64) -> Result<(u64, Arc<Frame>)> {
    let l = last();
    let patience = if l.1.is_some() { STILL } else { NEVER };
    let (l, _) = NEW
        .wait_timeout_while(l, patience, |l| l.1.is_none() || l.0 == seen)
        .unwrap_or_else(|e| e.into_inner());
    match &l.1 {
        Some(f) => Ok((l.0, f.clone())),
        None => bail!("le téléphone ne donne pas d'image"),
    }
}

/// Au-delà, ce n'est pas un écran ni une caméra.
const MOST: usize = 8192;

/// Une image en RGBA, dont chaque ligne prend `stride` octets.
pub fn rgba(data: &[u8], width: usize, height: usize, stride: usize) -> Result<()> {
    let line = width * 4;
    if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) || stride < line {
        bail!("image de taille impossible");
    }
    // La dernière ligne peut s'arrêter avant la fin de sa place.
    if data.len() < stride * (height - 1) + line {
        bail!("image incomplète");
    }
    let mut bgra = Vec::with_capacity(line * height);
    for row in data.chunks(stride).take(height) {
        for p in row[..line].as_chunks::<4>().0 {
            bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
        }
    }
    push(Frame {
        width: width as u32,
        height: height as u32,
        bgra,
        shape: None,
    });
    Ok(())
}

/// Une composante d'une image de caméra : ses octets, l'écart entre deux lignes et
/// entre deux points.
pub struct Plane<'a> {
    pub data: &'a [u8],
    pub row: usize,
    pub pixel: usize,
}

impl Plane<'_> {
    fn at(&self, x: usize, y: usize) -> i32 {
        let i = y * self.row + x * self.pixel;
        i32::from(self.data.get(i).copied().unwrap_or(128))
    }
}

/// Une image de caméra (YUV 4:2:0), à tourner de `turn` quarts de tour vers la
/// droite pour être droite.
pub fn yuv(planes: [Plane; 3], width: usize, height: usize, turn: u8) -> Result<()> {
    if !(1..=MOST).contains(&width) || !(1..=MOST).contains(&height) {
        bail!("image de taille impossible");
    }
    let [luma, blue, red] = planes;
    let turn = turn % 4;
    let (w, h) = if turn.is_multiple_of(2) {
        (width, height)
    } else {
        (height, width)
    };
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = match turn {
                0 => (x, y),
                1 => (y, height - 1 - x),
                2 => (width - 1 - x, height - 1 - y),
                _ => (width - 1 - y, x),
            };
            let l = (luma.at(sx, sy) - 16).max(0) * 298;
            let u = blue.at(sx / 2, sy / 2) - 128;
            let v = red.at(sx / 2, sy / 2) - 128;
            let tone = |n: i32| ((n + 128) >> 8).clamp(0, 255) as u8;
            bgra.extend_from_slice(&[
                tone(l + 516 * u),
                tone(l - 100 * u - 208 * v),
                tone(l + 409 * v),
                255,
            ]);
        }
    }
    let frame = Frame {
        width: w as u32,
        height: h as u32,
        bgra,
        shape: None,
    };
    *RAW.lock().unwrap_or_else(|e| e.into_inner()) = (frame.width, frame.height);
    if let Some(frame) = camera::dressed(&EFFECTS, frame) {
        push(frame);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un seul essai : la dernière image est la même pour tous.
    #[test]
    fn frames_come_upright_and_stay() {
        clear();
        // Deux lignes de deux points, avec quatre octets perdus entre elles.
        let mut data = vec![1, 2, 3, 0, 4, 5, 6, 0, 9, 9, 9, 9];
        data.extend([7, 8, 9, 0, 10, 11, 12, 0]);
        assert!(rgba(&data, 2, 3, 12).is_err());
        assert!(rgba(&data, 2, 2, 7).is_err());
        rgba(&data, 2, 2, 12).unwrap();
        let (n, f) = wait(0).unwrap();
        assert_eq!((f.width, f.height), (2, 2));
        assert_eq!(f.bgra[..8], [3, 2, 1, 255, 6, 5, 4, 255]);
        assert_eq!(f.bgra[8..12], [9, 8, 7, 255]);
        // Rien de neuf : la même revient.
        assert_eq!(wait(n).unwrap().0, n);

        // Un point clair en haut à gauche de quatre points par deux.
        let mut luma = [16u8; 8];
        luma[0] = 235;
        let gray = [128u8; 4];
        let look = |turn| {
            let flat = |data, pixel| Plane {
                data,
                row: 4,
                pixel,
            };
            let planes = [flat(&luma, 1), flat(&gray, 2), flat(&gray, 2)];
            yuv(planes, 4, 2, turn).unwrap();
            let f = wait(0).unwrap().1;
            let at = f.bgra.chunks(4).position(|p| p[0] > 200).unwrap();
            let w = f.width as usize;
            (f.width, f.height, at % w, at / w)
        };
        assert_eq!(look(0), (4, 2, 0, 0));
        assert_eq!(look(1), (2, 4, 1, 0));
        assert_eq!(look(2), (4, 2, 3, 1));
        assert_eq!(look(3), (2, 4, 0, 3));
        assert_eq!(raw(), (2, 4));
        let (n, size, seen) = peek(0).unwrap();
        assert_eq!((size, seen.len()), ([2, 4], 32));
        assert!(peek(n).is_none());
    }
}

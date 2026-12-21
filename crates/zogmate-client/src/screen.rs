//! Partage d'écran : capture, détection des zones modifiées, encodage JPEG
//! par rectangles, et décodage côté spectateur.
//!
//! Le principe est volontairement simple et léger : on ne renvoie que les
//! tuiles qui ont changé depuis l'image précédente. Un bureau immobile ne
//! coûte presque rien ; une vidéo plein écran coûte plus cher qu'avec un
//! codec vidéo (H.264/AV1), ce qui est la prochaine évolution prévue.

use anyhow::{Result, anyhow, bail};
use fast_image_resize as fir;
use zogmate_proto::{ScreenFrame, ScreenRect};

/// Image capturée, en BGRA 8 bits (ordre natif de Windows et de X11).
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareOptions {
    /// Hauteur maximale envoyée (0 = résolution native).
    pub max_height: u32,
    pub fps: u32,
    /// Qualité JPEG (1-100).
    pub quality: u8,
    /// Mire animée au lieu de l'écran (tests).
    pub test_pattern: bool,
}

impl Default for ShareOptions {
    fn default() -> Self {
        Self {
            max_height: 1080,
            fps: 15,
            quality: 70,
            test_pattern: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

pub enum Capturer {
    Native(Box<platform::Native>),
    Pattern { t: u32 },
}

impl Capturer {
    pub fn new(test_pattern: bool) -> Result<Self> {
        if test_pattern {
            Ok(Self::Pattern { t: 0 })
        } else {
            Ok(Self::Native(Box::new(platform::Native::new()?)))
        }
    }

    pub fn frame(&mut self) -> Result<Frame> {
        match self {
            Self::Native(n) => n.frame(),
            Self::Pattern { t } => {
                *t += 1;
                Ok(test_pattern(640, 360, *t))
            }
        }
    }
}

/// Fond dégradé fixe + carré qui se déplace.
pub fn test_pattern(w: u32, h: u32, t: u32) -> Frame {
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            bgra[i] = (x * 255 / w) as u8;
            bgra[i + 1] = (y * 255 / h) as u8;
            bgra[i + 2] = 80;
            bgra[i + 3] = 255;
        }
    }
    let bx = (t * 16) % (w - 64);
    let by = h / 2 - 32;
    for y in by..by + 64 {
        for x in bx..bx + 64 {
            let i = ((y * w + x) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
        }
    }
    Frame {
        width: w,
        height: h,
        bgra,
    }
}

#[cfg(windows)]
mod platform {
    use super::Frame;
    use anyhow::{Result, bail};
    use std::ptr::null_mut;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Capture de l'écran principal par GDI (aucune dépendance, fonctionne sur
    /// toutes les versions de Windows).
    pub struct Native {
        screen_dc: HDC,
        mem_dc: HDC,
        bitmap: HBITMAP,
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    // Les handles GDI ne sont utilisés que par le thread de capture.
    unsafe impl Send for Native {}

    impl Native {
        pub fn new() -> Result<Self> {
            unsafe {
                let w = GetSystemMetrics(SM_CXSCREEN);
                let h = GetSystemMetrics(SM_CYSCREEN);
                if w <= 0 || h <= 0 {
                    bail!("taille d'écran inconnue");
                }
                let screen_dc = GetDC(null_mut());
                if screen_dc.is_null() {
                    bail!("accès à l'écran refusé");
                }
                let mem_dc = CreateCompatibleDC(screen_dc);
                let mut bi: BITMAPINFO = std::mem::zeroed();
                bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bi.bmiHeader.biWidth = w;
                bi.bmiHeader.biHeight = -h; // lignes de haut en bas
                bi.bmiHeader.biPlanes = 1;
                bi.bmiHeader.biBitCount = 32;
                bi.bmiHeader.biCompression = BI_RGB;
                let mut bits: *mut core::ffi::c_void = null_mut();
                let bitmap =
                    CreateDIBSection(screen_dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bitmap.is_null() || bits.is_null() || mem_dc.is_null() {
                    ReleaseDC(null_mut(), screen_dc);
                    bail!("impossible de préparer la capture d'écran");
                }
                SelectObject(mem_dc, bitmap as HGDIOBJ);
                Ok(Self {
                    screen_dc,
                    mem_dc,
                    bitmap,
                    bits: bits as *mut u8,
                    w,
                    h,
                })
            }
        }

        pub fn frame(&mut self) -> Result<Frame> {
            unsafe {
                if BitBlt(
                    self.mem_dc,
                    0,
                    0,
                    self.w,
                    self.h,
                    self.screen_dc,
                    0,
                    0,
                    SRCCOPY | CAPTUREBLT,
                ) == 0
                {
                    bail!("la capture d'écran a échoué");
                }
                // BitBlt ne copie pas le curseur : on le dessine par-dessus.
                let mut ci: CURSORINFO = std::mem::zeroed();
                ci.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
                if GetCursorInfo(&mut ci) != 0 && ci.flags & CURSOR_SHOWING != 0 {
                    let mut ii: ICONINFO = std::mem::zeroed();
                    if GetIconInfo(ci.hCursor, &mut ii) != 0 {
                        DrawIconEx(
                            self.mem_dc,
                            ci.ptScreenPos.x - ii.xHotspot as i32,
                            ci.ptScreenPos.y - ii.yHotspot as i32,
                            ci.hCursor,
                            0,
                            0,
                            0,
                            null_mut(),
                            DI_NORMAL,
                        );
                        if !ii.hbmMask.is_null() {
                            DeleteObject(ii.hbmMask as HGDIOBJ);
                        }
                        if !ii.hbmColor.is_null() {
                            DeleteObject(ii.hbmColor as HGDIOBJ);
                        }
                    }
                }
                GdiFlush();
                let len = (self.w * self.h * 4) as usize;
                let bgra = std::slice::from_raw_parts(self.bits, len).to_vec();
                Ok(Frame {
                    width: self.w as u32,
                    height: self.h as u32,
                    bgra,
                })
            }
        }
    }

    impl Drop for Native {
        fn drop(&mut self) {
            unsafe {
                DeleteDC(self.mem_dc);
                DeleteObject(self.bitmap as HGDIOBJ);
                ReleaseDC(null_mut(), self.screen_dc);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::Frame;
    use anyhow::{Context, Result, bail};
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};

    /// Capture X11 (fonctionne aussi sous XWayland pour les fenêtres X11).
    pub struct Native {
        conn: x11rb::rust_connection::RustConnection,
        root: u32,
        w: u16,
        h: u16,
    }

    impl Native {
        pub fn new() -> Result<Self> {
            let (conn, screen_num) = x11rb::connect(None)
                .context("capture d'écran indisponible (serveur X11 introuvable ; Wayland pur n'est pas encore géré)")?;
            let screen = &conn.setup().roots[screen_num];
            let (root, w, h) = (screen.root, screen.width_in_pixels, screen.height_in_pixels);
            Ok(Self { conn, root, w, h })
        }

        pub fn frame(&mut self) -> Result<Frame> {
            let img = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, self.w, self.h, !0)?
                .reply()
                .context("capture X11")?;
            let expected = self.w as usize * self.h as usize * 4;
            if img.data.len() != expected {
                bail!("format d'écran X11 non géré (profondeur {})", img.depth);
            }
            let mut bgra = img.data;
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            Ok(Frame {
                width: self.w as u32,
                height: self.h as u32,
                bgra,
            })
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::Frame;
    use anyhow::{Result, bail};

    pub struct Native;

    impl Native {
        pub fn new() -> Result<Self> {
            bail!("le partage d'écran n'est pas encore disponible sur ce système")
        }
        pub fn frame(&mut self) -> Result<Frame> {
            bail!("non disponible")
        }
    }
}

// ---------------------------------------------------------------------------
// Encodage
// ---------------------------------------------------------------------------

const TILE: usize = 64;

pub struct Encoder {
    opts: ShareOptions,
    prev: Vec<u8>,
    width: usize,
    height: usize,
    resizer: fir::Resizer,
    scaled: Vec<u8>,
    scratch: Vec<u8>,
}

impl Encoder {
    pub fn new(opts: ShareOptions) -> Self {
        Self {
            opts,
            prev: Vec::new(),
            width: 0,
            height: 0,
            resizer: fir::Resizer::new(),
            scaled: Vec::new(),
            scratch: Vec::new(),
        }
    }

    /// Encode une image. Renvoie `None` si rien n'a changé.
    /// Le booléen indique une image clé (complète).
    pub fn encode(
        &mut self,
        mut frame: Frame,
        force_key: bool,
    ) -> Result<Option<(ScreenFrame, bool)>> {
        if frame.width == 0
            || frame.height == 0
            || frame.bgra.len() != (frame.width * frame.height * 4) as usize
        {
            bail!("image capturée invalide");
        }
        // Réduction éventuelle (toujours à des dimensions paires, ≤ 65535).
        let (mut w, mut h) = (frame.width, frame.height);
        let max_h = if self.opts.max_height == 0 {
            4320
        } else {
            self.opts.max_height
        };
        if h > max_h {
            w = (w as u64 * max_h as u64 / h as u64) as u32;
            h = max_h;
        }
        w = (w & !1).clamp(2, 16384);
        h = (h & !1).clamp(2, 16384);
        let pixels: &[u8] = if (w, h) != (frame.width, frame.height) {
            self.scaled.resize((w * h * 4) as usize, 0);
            let src = fir::images::Image::from_slice_u8(
                frame.width,
                frame.height,
                &mut frame.bgra,
                fir::PixelType::U8x4,
            )
            .map_err(|e| anyhow!("redimensionnement : {e}"))?;
            let mut dst =
                fir::images::Image::from_slice_u8(w, h, &mut self.scaled, fir::PixelType::U8x4)
                    .map_err(|e| anyhow!("redimensionnement : {e}"))?;
            let opts = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
                .use_alpha(false);
            self.resizer
                .resize(&src, &mut dst, &opts)
                .map_err(|e| anyhow!("redimensionnement : {e}"))?;
            &self.scaled
        } else {
            &frame.bgra
        };
        let (w, h) = (w as usize, h as usize);

        let key =
            force_key || self.width != w || self.height != h || self.prev.len() != pixels.len();
        let rects: Vec<(usize, usize, usize, usize)> = if key {
            // Image clé : bandes horizontales (limite la taille de chaque JPEG).
            (0..h)
                .step_by(TILE * 4)
                .map(|y| (0, y, w, (TILE * 4).min(h - y)))
                .collect()
        } else {
            dirty_rects(&self.prev, pixels, w, h)
        };
        if rects.is_empty() {
            return Ok(None);
        }

        let mut out = Vec::with_capacity(rects.len());
        for (x, y, rw, rh) in rects {
            self.scratch.clear();
            for row in y..y + rh {
                let start = (row * w + x) * 4;
                self.scratch
                    .extend_from_slice(&pixels[start..start + rw * 4]);
            }
            let mut jpeg = Vec::with_capacity(rw * rh / 4);
            let mut enc = jpeg_encoder::Encoder::new(&mut jpeg, self.opts.quality.clamp(1, 100));
            // Pas de sous-échantillonnage de la couleur : le texte reste net.
            enc.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_4_4);
            enc.encode(
                &self.scratch,
                rw as u16,
                rh as u16,
                jpeg_encoder::ColorType::Bgra,
            )
            .map_err(|e| anyhow!("encodage JPEG : {e}"))?;
            out.push(ScreenRect {
                x: x as u16,
                y: y as u16,
                w: rw as u16,
                h: rh as u16,
                jpeg,
            });
        }

        self.prev.clear();
        self.prev.extend_from_slice(pixels);
        self.width = w;
        self.height = h;
        Ok(Some((
            ScreenFrame {
                width: w as u16,
                height: h as u16,
                rects: out,
            },
            key,
        )))
    }
}

impl Encoder {
    /// Vignette de la dernière image envoyée (pour l'aperçu de son propre
    /// partage), réduite à `max_w` pixels de large au plus.
    pub fn preview_into(&self, view: &mut ScreenView, max_w: usize) {
        if self.width == 0 || self.prev.len() != self.width * self.height * 4 {
            return;
        }
        let step = self.width.div_ceil(max_w.max(1)).max(1);
        let (w, h) = (self.width / step, self.height / step);
        if w == 0 || h == 0 {
            return;
        }
        view.width = w;
        view.height = h;
        view.rgba.resize(w * h * 4, 255);
        for y in 0..h {
            let row = y * step * self.width * 4;
            for x in 0..w {
                let s = row + x * step * 4;
                let d = (y * w + x) * 4;
                view.rgba[d] = self.prev[s + 2];
                view.rgba[d + 1] = self.prev[s + 1];
                view.rgba[d + 2] = self.prev[s];
                view.rgba[d + 3] = 255;
            }
        }
        view.version += 1;
    }
}

/// Rectangles couvrant les tuiles modifiées, fusionnés horizontalement puis
/// verticalement.
fn dirty_rects(prev: &[u8], cur: &[u8], w: usize, h: usize) -> Vec<(usize, usize, usize, usize)> {
    let cols = w.div_ceil(TILE);
    let mut open: Vec<(usize, usize, usize, usize)> = Vec::new(); // bandes de la rangée précédente
    let mut done = Vec::new();
    for ty in (0..h).step_by(TILE) {
        let th = TILE.min(h - ty);
        // Tuiles modifiées de cette rangée.
        let mut dirty = vec![false; cols];
        for (c, d) in dirty.iter_mut().enumerate() {
            let x = c * TILE;
            let tw = TILE.min(w - x);
            *d = (ty..ty + th).any(|row| {
                let s = (row * w + x) * 4;
                prev[s..s + tw * 4] != cur[s..s + tw * 4]
            });
        }
        // Suites horizontales.
        let mut runs = Vec::new();
        let mut c = 0;
        while c < cols {
            if dirty[c] {
                let start = c;
                while c < cols && dirty[c] {
                    c += 1;
                }
                let x = start * TILE;
                runs.push((x, ty, (c * TILE).min(w) - x, th));
            } else {
                c += 1;
            }
        }
        // Fusion verticale avec les bandes de la rangée précédente.
        let mut next_open = Vec::new();
        for run in runs {
            if let Some(pos) = open
                .iter()
                .position(|o| o.0 == run.0 && o.2 == run.2 && o.3 < TILE * 8)
            {
                let mut o = open.swap_remove(pos);
                o.3 += run.3;
                next_open.push(o);
            } else {
                next_open.push(run);
            }
        }
        done.append(&mut open);
        open = next_open;
    }
    done.append(&mut open);
    done
}

// ---------------------------------------------------------------------------
// Décodage (spectateur)
// ---------------------------------------------------------------------------

/// Image reconstituée d'un partage, en RGBA.
#[derive(Default)]
pub struct ScreenView {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// Incrémenté à chaque mise à jour (pour savoir quand redessiner).
    pub version: u64,
}

/// Rectangles décodés, prêts à être appliqués.
pub struct Decoded {
    width: usize,
    height: usize,
    rects: Vec<(usize, usize, usize, usize, Vec<u8>)>,
}

/// Décode les JPEG d'une image (coûteux : à appeler hors du thread réseau).
pub fn decode(frame: &ScreenFrame) -> Result<Decoded> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        bail!("dimensions invalides");
    }
    let mut rects = Vec::with_capacity(frame.rects.len());
    for r in &frame.rects {
        let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        if w == 0 || h == 0 || x + w > width || y + h > height {
            bail!("rectangle hors de l'image");
        }
        let img =
            image::load_from_memory_with_format(&r.jpeg, image::ImageFormat::Jpeg)?.to_rgba8();
        if img.width() as usize != w || img.height() as usize != h {
            bail!("taille de rectangle incohérente");
        }
        rects.push((x, y, w, h, img.into_raw()));
    }
    Ok(Decoded {
        width,
        height,
        rects,
    })
}

impl ScreenView {
    pub fn apply(&mut self, d: Decoded) {
        if self.width != d.width || self.height != d.height {
            self.width = d.width;
            self.height = d.height;
            self.rgba = vec![0; d.width * d.height * 4];
        }
        for (x, y, w, h, data) in d.rects {
            for row in 0..h {
                let dst = ((y + row) * self.width + x) * 4;
                self.rgba[dst..dst + w * 4].copy_from_slice(&data[row * w * 4..(row + 1) * w * 4]);
            }
        }
        self.version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyframe_then_delta() {
        let mut enc = Encoder::new(ShareOptions {
            max_height: 0,
            fps: 10,
            quality: 90,
            test_pattern: true,
        });
        let mut view = ScreenView::default();

        let (f1, key) = enc
            .encode(test_pattern(640, 360, 1), false)
            .unwrap()
            .unwrap();
        assert!(key);
        view.apply(decode(&f1).unwrap());
        assert_eq!((view.width, view.height), (640, 360));

        // Même image : rien à envoyer.
        assert!(
            enc.encode(test_pattern(640, 360, 1), false)
                .unwrap()
                .is_none()
        );

        // Le carré bouge : seules quelques tuiles partent.
        let (f2, key) = enc
            .encode(test_pattern(640, 360, 2), false)
            .unwrap()
            .unwrap();
        assert!(!key);
        let key_bytes: usize = f1.rects.iter().map(|r| r.jpeg.len()).sum();
        let delta_bytes: usize = f2.rects.iter().map(|r| r.jpeg.len()).sum();
        assert!(
            delta_bytes * 4 < key_bytes,
            "delta {delta_bytes} vs clé {key_bytes}"
        );
        view.apply(decode(&f2).unwrap());

        // L'image reconstruite ressemble à l'originale (JPEG = pertes légères).
        let orig = test_pattern(640, 360, 2);
        let mut err = 0u64;
        for (o, v) in orig
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .zip(view.rgba.as_chunks::<4>().0)
        {
            err += (o[2] as i64 - v[0] as i64).unsigned_abs()
                + (o[1] as i64 - v[1] as i64).unsigned_abs()
                + (o[0] as i64 - v[2] as i64).unsigned_abs();
        }
        let mean = err as f64 / (640.0 * 360.0 * 3.0);
        assert!(mean < 4.0, "erreur moyenne {mean}");
    }

    #[test]
    fn downscale() {
        let mut enc = Encoder::new(ShareOptions {
            max_height: 180,
            fps: 10,
            quality: 70,
            test_pattern: true,
        });
        let (f, _) = enc
            .encode(test_pattern(640, 360, 1), false)
            .unwrap()
            .unwrap();
        assert_eq!((f.width, f.height), (320, 180));
    }

    #[test]
    fn rejects_bad_rect() {
        let f = ScreenFrame {
            width: 10,
            height: 10,
            rects: vec![ScreenRect {
                x: 8,
                y: 0,
                w: 8,
                h: 8,
                jpeg: vec![],
            }],
        };
        assert!(decode(&f).is_err());
    }
}

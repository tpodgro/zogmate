//! Images d'un partage d'écran en H.264 (OpenH264, compilé avec l'application).
//!
//! Une image ne porte que ce qui a bougé depuis la précédente : un jeu ou une
//! vidéo pèse dix fois moins qu'en JPEG. L'encodage se fait sur le processeur.

use anyhow::{Result, anyhow, bail};
use fast_image_resize as fir;
use openh264::OpenH264API;
use openh264::decoder::{DecodedYUV, Decoder, DecoderConfig, Flush};
use openh264::encoder::{
    self, BitRate, EncoderConfig, FrameRate, FrameType, Profile, QpRange, RateControlMode,
    UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use std::time::Instant;

/// Débit visé pour chaque pixel d'une seconde de vidéo, à la meilleure qualité :
/// environ 6 Mbit/s en 1080p à 30 images par seconde.
const BITS_PER_PIXEL: f64 = 0.1;
/// Un partage peu fluide ou petit garde de quoi rester lisible.
const MIN_BITRATE: f64 = 800_000.0;
const MAX_BITRATE: f64 = 20_000_000.0;
/// Le même débit pour une vidéo qu'on enregistre : 3 Mbit/s en 1080p à 30 images par
/// seconde, au plus.
const SAVED_BITS_PER_PIXEL: f64 = 0.048;
/// En dessous de ce niveau de compression, l'œil ne voit plus la différence, mais le
/// fichier grossit : une vidéo enregistrée s'arrête là, même s'il lui reste du débit.
const SAVED_QP: u8 = 26;

/// L'encodeur ne va pas au-delà de la 4K.
pub fn fits(w: usize, h: usize) -> bool {
    let (long, short) = (w.max(h), w.min(h));
    long <= 3840 && (16..=2160).contains(&short)
}

/// Image en luminosité et couleurs séparées, comme la veut le codec.
#[derive(Default)]
pub(crate) struct Planes {
    w: usize,
    h: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl YUVSource for Planes {
    fn dimensions(&self) -> (usize, usize) {
        (self.w, self.h)
    }
    fn strides(&self) -> (usize, usize, usize) {
        (self.w, self.w / 2, self.w / 2)
    }
    fn y(&self) -> &[u8] {
        &self.y
    }
    fn u(&self) -> &[u8] {
        &self.u
    }
    fn v(&self) -> &[u8] {
        &self.v
    }
}

impl Planes {
    pub(crate) fn size(&self) -> (usize, usize) {
        (self.w, self.h)
    }

    /// La même image à cette taille, paire.
    pub(crate) fn resize(
        &self,
        resizer: &mut fir::Resizer,
        (w, h): (usize, usize),
        to: &mut Planes,
    ) -> Result<()> {
        (to.w, to.h) = (w, h);
        let opts = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear));
        for (from, to, part) in [
            (&self.y, &mut to.y, 1),
            (&self.u, &mut to.u, 2),
            (&self.v, &mut to.v, 2),
        ] {
            let size = |v: usize| (v / part) as u32;
            to.resize(w / part * (h / part), 0);
            let kind = fir::PixelType::U8;
            let from = fir::images::ImageRef::new(size(self.w), size(self.h), from, kind)?;
            let mut to = fir::images::Image::from_slice_u8(size(w), size(h), to, kind)?;
            resizer.resize(&from, &mut to, &opts)?;
        }
        Ok(())
    }

    /// Recopie une image décodée, sans les marges du décodeur.
    fn copy(&mut self, from: &impl YUVSource) {
        let ((w, h), (sy, su, sv)) = (from.dimensions(), from.strides());
        (self.w, self.h) = (w, h);
        for (to, from, stride, w, h) in [
            (&mut self.y, from.y(), sy, w, h),
            (&mut self.u, from.u(), su, w / 2, h / 2),
            (&mut self.v, from.v(), sv, w / 2, h / 2),
        ] {
            to.clear();
            for line in from.chunks(stride).take(h) {
                to.extend_from_slice(&line[..w]);
            }
        }
    }

    /// Convertit une image BGRA aux dimensions paires (BT.601, plage réduite).
    fn fill(&mut self, bgra: &[u8], w: usize, h: usize) {
        (self.w, self.h) = (w, h);
        self.y.resize(w * h, 0);
        self.u.resize(w * h / 4, 0);
        self.v.resize(w * h / 4, 0);
        // Deux moitiés d'image, deux cœurs. Une moitié tombe sur une ligne paire.
        let top = h / 4 * 2;
        let (y0, y1) = self.y.split_at_mut(top * w);
        let (u0, u1) = self.u.split_at_mut(top * w / 4);
        let (v0, v1) = self.v.split_at_mut(top * w / 4);
        let (from0, from1) = bgra.split_at(top * w * 4);
        std::thread::scope(|scope| {
            scope.spawn(|| convert(from0, w, y0, u0, v0));
            convert(from1, w, y1, u1, v1);
        });
    }
}

fn convert(bgra: &[u8], w: usize, y: &mut [u8], u: &mut [u8], v: &mut [u8]) {
    let pairs = bgra.chunks_exact(w * 8).zip(y.chunks_exact_mut(w * 2));
    let colors = u.chunks_exact_mut(w / 2).zip(v.chunks_exact_mut(w / 2));
    for ((two, luma), (u, v)) in pairs.zip(colors) {
        for (px, y) in two.as_chunks::<4>().0.iter().zip(luma) {
            let (b, g, r) = (px[0] as i32, px[1] as i32, px[2] as i32);
            *y = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
        }
        // Une couleur pour quatre pixels : leur moyenne.
        let (above, below) = two.split_at(w * 4);
        let squares = above
            .as_chunks::<8>()
            .0
            .iter()
            .zip(below.as_chunks::<8>().0);
        for (((a, c), u), v) in squares.zip(u).zip(v) {
            let sum = |i: usize| a[i] as i32 + a[i + 4] as i32 + c[i] as i32 + c[i + 4] as i32;
            let (b, g, r) = (sum(0), sum(1), sum(2));
            *u = (((-38 * r - 74 * g + 112 * b + 512) >> 10) + 128) as u8;
            *v = (((112 * r - 94 * g - 18 * b + 512) >> 10) + 128) as u8;
        }
    }
}

pub struct Coder {
    encoder: encoder::Encoder,
    planes: Planes,
    fps: u32,
    /// Débit réglé dans l'encodeur, et la taille d'image pour laquelle il l'est.
    bitrate: u32,
    size: (usize, usize),
    started: Instant,
}

/// Débit pour cette taille d'image. `share` : part de la pleine qualité (0 à 1).
fn bitrate(w: usize, h: usize, fps: u32, share: f64) -> u32 {
    // Deux fois plus d'images ne coûtent pas deux fois plus : elles se ressemblent.
    let rate = 30.0 * (fps.max(1) as f64 / 30.0).powf(0.6);
    let full = (w * h) as f64 * rate * BITS_PER_PIXEL;
    (full.clamp(MIN_BITRATE, MAX_BITRATE) * share.clamp(0.15, 1.0)) as u32
}

/// Débit le plus haut d'une vidéo enregistrée, pour cette taille d'image.
pub fn saved_bitrate(w: usize, h: usize, fps: u32) -> u32 {
    let rate = 30.0 * (fps.max(1) as f64 / 30.0).powf(0.4);
    ((w * h) as f64 * rate * SAVED_BITS_PER_PIXEL).max(MIN_BITRATE) as u32
}

impl Coder {
    /// Pour un direct : une image doit partir vite, et se lire partout.
    pub fn new(w: usize, h: usize, fps: u32, share: f64) -> Result<Self> {
        Self::open(w, h, fps, bitrate(w, h, fps, share), QpRange::new(12, 42))
    }

    /// Pour une vidéo enregistrée : bien plus légère, à l'œil la même.
    pub fn saved(w: usize, h: usize, fps: u32) -> Result<Self> {
        let qp = QpRange::new(SAVED_QP, 42);
        let mut coder = Self::open(w, h, fps, saved_bitrate(w, h, fps), qp)?;
        coder.pack_tighter()?;
        Ok(coder)
    }

    /// Passe au profil « Main » et à son codage CABAC : un sixième de moins, pour la
    /// même image. L'encodeur n'offre ce réglage qu'une fois en route : une image
    /// grise le lance, puis il repart de zéro.
    fn pack_tighter(&mut self) -> Result<()> {
        let (w, h) = self.size;
        self.encode_at(&vec![128; w * h * 4], true, 0)?;
        let mut params = openh264_sys2::SEncParamExt::default();
        let option = openh264_sys2::ENCODER_OPTION_SVC_ENCODE_PARAM_EXT;
        // SAFETY : l'option attend ce type, que l'encodeur remplit puis recopie aussitôt.
        let failed = unsafe {
            let raw = self.encoder.raw_api();
            let got = raw.get_option(option, std::ptr::from_mut(&mut params).cast());
            params.iEntropyCodingModeFlag = 1;
            params.sSpatialLayers[0].uiProfileIdc = openh264_sys2::PRO_MAIN;
            got | raw.set_option(option, std::ptr::from_mut(&mut params).cast())
        };
        if failed != 0 {
            bail!("réglages H.264 refusés ({failed})");
        }
        self.encoder.force_intra_frame();
        Ok(())
    }

    fn open(w: usize, h: usize, fps: u32, bitrate: u32, qp: QpRange) -> Result<Self> {
        if !fits(w, h) {
            bail!("image trop grande pour le H.264");
        }
        let config = EncoderConfig::new()
            .usage_type(UsageType::CameraVideoRealTime)
            .rate_control_mode(RateControlMode::Bitrate)
            .bitrate(BitRate::from_bps(bitrate))
            .max_frame_rate(FrameRate::from_hz(fps.clamp(1, 60) as f32))
            .complexity(encoder::Complexity::Low)
            .profile(Profile::Baseline)
            .skip_frames(false)
            .qp(qp)
            .scene_change_detect(true)
            .background_detection(false)
            .adaptive_quantization(false)
            .num_threads(1)
            .vui(VuiConfig::bt601());
        let encoder = encoder::Encoder::with_api_config(OpenH264API::from_source(), config)
            .map_err(|e| anyhow!("encodeur H.264 : {e}"))?;
        Ok(Self {
            encoder,
            planes: Planes::default(),
            fps,
            bitrate,
            size: (w, h),
            started: Instant::now(),
        })
    }

    pub fn size(&self) -> (usize, usize) {
        self.size
    }

    /// Change le débit en cours de route (`share` : voir [`bitrate`]).
    pub fn set_share(&mut self, share: f64) {
        let wanted = bitrate(self.size.0, self.size.1, self.fps, share);
        if wanted == self.bitrate {
            return;
        }
        self.bitrate = wanted;
        let mut info = openh264_sys2::SBitrateInfo {
            iLayer: openh264_sys2::SPATIAL_LAYER_ALL,
            iBitrate: wanted as i32,
        };
        // SAFETY : l'option attend ce type, que l'encodeur recopie aussitôt.
        unsafe {
            let raw = self.encoder.raw_api();
            for option in [
                openh264_sys2::ENCODER_OPTION_MAX_BITRATE,
                openh264_sys2::ENCODER_OPTION_BITRATE,
            ] {
                raw.set_option(option, std::ptr::from_mut(&mut info).cast());
            }
        }
    }

    /// Encode une image BGRA. Renvoie ses octets (Annexe B) et si elle se suffit à
    /// elle-même. `None` : l'encodeur n'a rien à envoyer.
    pub fn encode(&mut self, bgra: &[u8], key: bool) -> Result<Option<(Vec<u8>, bool)>> {
        self.encode_at(bgra, key, self.started.elapsed().as_millis() as u64)
    }

    /// Comme [`encode`](Self::encode), pour une image dont l'heure (en
    /// millisecondes) n'est pas celle d'aujourd'hui.
    pub fn encode_at(
        &mut self,
        bgra: &[u8],
        key: bool,
        millis: u64,
    ) -> Result<Option<(Vec<u8>, bool)>> {
        let (w, h) = self.size;
        let mut planes = std::mem::take(&mut self.planes);
        planes.fill(bgra, w, h);
        let out = self.encode_planes(&planes, key, millis);
        self.planes = planes;
        out
    }

    /// Comme [`encode_at`](Self::encode_at), pour une image déjà aux couleurs du
    /// codec (voir [`Reader::decode_planes`]), de la taille de la vidéo.
    pub(crate) fn encode_planes(
        &mut self,
        planes: &Planes,
        key: bool,
        millis: u64,
    ) -> Result<Option<(Vec<u8>, bool)>> {
        if key {
            self.encoder.force_intra_frame();
        }
        let at = openh264::Timestamp::from_millis(millis);
        let out = self
            .encoder
            .encode_at(planes, at)
            .map_err(|e| anyhow!("encodage H.264 : {e}"))?;
        let key = matches!(out.frame_type(), FrameType::IDR);
        let data = out.to_vec();
        Ok((!data.is_empty()).then_some((data, key)))
    }
}

/// Lit les images d'un partage, dans l'ordre.
pub struct Reader {
    decoder: Decoder,
    /// Comment les couleurs sont écrites, d'après l'en-tête du flux.
    tint: Option<Tint>,
}

/// Façon d'écrire les couleurs : chaque encodeur a la sienne, et la dit dans
/// l'en-tête du flux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Tint {
    /// BT.709 (navigateurs, haute définition) plutôt que BT.601.
    hd: bool,
    /// Valeurs de 0 à 255 plutôt que de 16 à 235.
    full: bool,
}

/// Lit les bits d'un en-tête H.264.
struct Bits {
    bytes: Vec<u8>,
    at: usize,
}

impl Bits {
    fn take(&mut self, n: usize) -> Option<u32> {
        let mut out = 0;
        for _ in 0..n {
            let byte = self.bytes.get(self.at / 8)?;
            out = out << 1 | (byte >> (7 - self.at % 8) & 1) as u32;
            self.at += 1;
        }
        Some(out)
    }
    fn flag(&mut self) -> Option<bool> {
        self.take(1).map(|b| b == 1)
    }
    /// Entier de longueur variable (Exp-Golomb).
    fn number(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while !self.flag()? {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some(((1u64 << zeros) - 1) as u32 + self.take(zeros)?)
    }
}

/// Couleurs annoncées par l'en-tête (SPS) d'une image complète. `None` : pas
/// d'en-tête ici, ou il n'en dit rien.
fn tint_of(data: &[u8]) -> Option<Tint> {
    let start = data
        .windows(4)
        .position(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 7)?;
    // Un 3 glissé après deux zéros n'est pas une donnée.
    let mut bytes = Vec::new();
    for &b in data[start + 4..].iter().take(256) {
        if b == 3 && bytes.ends_with(&[0, 0]) {
            continue;
        }
        bytes.push(b);
    }
    let mut b = Bits { bytes, at: 0 };
    let profile = b.take(8)?;
    b.take(16)?;
    b.number()?;
    if [100, 110, 122, 244, 44, 83, 86, 118, 128].contains(&profile) {
        if b.number()? == 3 {
            b.flag()?;
        }
        b.number()?;
        b.number()?;
        b.flag()?;
        if b.flag()? {
            return None;
        }
    }
    b.number()?;
    match b.number()? {
        0 => {
            b.number()?;
        }
        1 => return None,
        _ => {}
    }
    b.number()?;
    b.flag()?;
    b.number()?;
    b.number()?;
    if !b.flag()? {
        b.flag()?;
    }
    b.flag()?;
    if b.flag()? {
        for _ in 0..4 {
            b.number()?;
        }
    }
    if !b.flag()? {
        return None;
    }
    if b.flag()? && b.take(8)? == 255 {
        b.take(32)?;
    }
    if b.flag()? {
        b.flag()?;
    }
    if !b.flag()? {
        return None;
    }
    b.take(3)?;
    let full = b.flag()?;
    if !b.flag()? {
        return None;
    }
    b.take(16)?;
    match b.take(8)? {
        1 => Some(Tint { hd: true, full }),
        4..=6 => Some(Tint { hd: false, full }),
        _ => None,
    }
}

/// Ce que chaque valeur du flux ajoute au rouge, au vert et au bleu, en 1/64.
struct Palette {
    luma: [i16; 256],
    v_red: [i16; 256],
    u_green: [i16; 256],
    v_green: [i16; 256],
    u_blue: [i16; 256],
}

impl Palette {
    fn new(tint: Tint) -> Self {
        let (black, light, tone) = if tint.full {
            (0.0, 1.0, 1.0)
        } else {
            (16.0, 255.0 / 219.0, 255.0 / 224.0)
        };
        let (red, blue) = if tint.hd {
            (0.2126, 0.0722)
        } else {
            (0.299, 0.114)
        };
        let green = 1.0 - red - blue;
        let table = |zero: f32, k: f32, plus: f32| {
            std::array::from_fn(|i| (((i as f32 - zero) * k + plus) * 64.0).round() as i16)
        };
        let (r, b) = (2.0 * tone * (1.0 - red), 2.0 * tone * (1.0 - blue));
        Self {
            luma: table(black, light, 0.5),
            v_red: table(128.0, r, 0.0),
            u_green: table(128.0, -b * blue / green, 0.0),
            v_green: table(128.0, -r * red / green, 0.0),
            u_blue: table(128.0, b, 0.0),
        }
    }

    /// Remet des lignes d'image en RGBA. La première est paire, la largeur aussi.
    fn rgba(&self, yuv: &impl YUVSource, rows: std::ops::Range<usize>, out: &mut [u8]) {
        let (w, _) = yuv.dimensions();
        let (sy, su, sv) = yuv.strides();
        let mut colors = vec![[0i16; 3]; w / 2];
        for (y, line) in rows.zip(out.chunks_exact_mut(w * 4)) {
            if y % 2 == 0 {
                let (u, v) = (&yuv.u()[y / 2 * su..], &yuv.v()[y / 2 * sv..]);
                for ((c, &u), &v) in colors.iter_mut().zip(u).zip(v) {
                    let (u, v) = (u as usize, v as usize);
                    let green = self.u_green[u] + self.v_green[v];
                    *c = [self.v_red[v], green, self.u_blue[u]];
                }
            }
            let luma = yuv.y()[y * sy..][..w].as_chunks::<2>().0;
            let pairs = line.as_chunks_mut::<8>().0.iter_mut().zip(luma);
            for ((px, l), c) in pairs.zip(&colors) {
                let paint = |l: u8| {
                    let l = self.luma[l as usize];
                    c.map(|c| (l.saturating_add(c) >> 6).clamp(0, 255) as u8)
                };
                let ([r, g, b], [r2, g2, b2]) = (paint(l[0]), paint(l[1]));
                *px = [r, g, b, 255, r2, g2, b2, 255];
            }
        }
    }
}

impl Reader {
    pub fn new() -> Result<Self> {
        let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
        let decoder = Decoder::with_api_config(OpenH264API::from_source(), config)
            .map_err(|e| anyhow!("décodeur H.264 : {e}"))?;
        Ok(Self {
            decoder,
            tint: None,
        })
    }

    /// Décode une image que personne ne verra, pour pouvoir décoder les suivantes.
    pub fn skip(&mut self, data: &[u8]) -> Result<()> {
        if let Some(tint) = tint_of(data) {
            self.tint = Some(tint);
        }
        let image = self.decoder.decode(data);
        image.map_err(|e| anyhow!("décodage H.264 : {e}"))?;
        Ok(())
    }

    /// Vrai si cette image a les couleurs qu'écrit [`Coder`] : la réencoder n'oblige
    /// pas à repasser par du RGB.
    pub(crate) fn has_our_colors(&mut self, data: &[u8]) -> bool {
        self.tint = tint_of(data).or(self.tint);
        self.tint
            == Some(Tint {
                hd: false,
                full: false,
            })
    }

    /// Décode une image sans toucher à ses couleurs. Faux : elle n'est pas encore là.
    pub(crate) fn decode_planes(&mut self, data: &[u8], to: &mut Planes) -> Result<bool> {
        self.tint = tint_of(data).or(self.tint);
        let image = self.decoder.decode(data);
        let image = image.map_err(|e| anyhow!("décodage H.264 : {e}"))?;
        if let Some(image) = &image {
            to.copy(image);
        }
        Ok(image.is_some())
    }

    /// Décode une image en RGBA, avec sa taille.
    pub fn decode(&mut self, data: &[u8]) -> Result<Option<(usize, usize, Vec<u8>)>> {
        let tint = tint_of(data);
        if tint.is_some() {
            self.tint = tint;
        }
        let image = self
            .decoder
            .decode(data)
            .map_err(|e| anyhow!("décodage H.264 : {e}"))?;
        Ok(image.map(|yuv| paint(&yuv, self.tint)))
    }

    /// L'image que le décodeur garde encore, à la fin d'une vidéo enregistrée.
    #[cfg(test)]
    pub fn last(&mut self) -> Option<(usize, usize, Vec<u8>)> {
        let rest = self.decoder.flush_remaining().ok()?;
        rest.last().map(|yuv| paint(yuv, self.tint))
    }
}

/// Remet une image décodée en RGBA, avec sa taille.
fn paint(yuv: &DecodedYUV<'_>, tint: Option<Tint>) -> (usize, usize, Vec<u8>) {
    let (w, h) = yuv.dimensions();
    // Sans précision, la haute définition est en BT.709.
    let tint = tint.unwrap_or(Tint {
        hd: h > 576,
        full: false,
    });
    let mut rgba = vec![0u8; w * h * 4];
    let palette = Palette::new(tint);
    // Deux moitiés d'image, deux cœurs.
    let top = h / 4 * 2;
    let (above, below) = rgba.split_at_mut(top * w * 4);
    std::thread::scope(|scope| {
        scope.spawn(|| palette.rgba(yuv, 0..top, above));
        palette.rgba(yuv, top..h, below);
    });
    (w, h, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::test_pattern;

    #[test]
    #[ignore = "mesure de vitesse"]
    fn speed() {
        for (w, h, fps) in [(1280, 720, 30), (1920, 1080, 30), (1920, 1080, 60)] {
            let mut coder = Coder::new(w, h, fps, 1.0).unwrap();
            let mut reader = Reader::new().unwrap();
            // Texture de photo qui défile, plus dure à encoder qu'une mire.
            let frames: Vec<_> = (0..60).map(|i| noise(w, h, i * 6)).collect();
            let (mut bytes, mut enc, mut dec, mut worst) = (0, 0.0, 0.0, 0.0f64);
            let mut psnr = 0.0;
            for f in &frames {
                let t = Instant::now();
                let (data, _) = coder.encode(f, false).unwrap().unwrap();
                let took = t.elapsed().as_secs_f64() * 1000.0;
                enc += took;
                worst = worst.max(took);
                bytes += data.len();
                let t = Instant::now();
                let (_, _, rgba) = reader.decode(&data).unwrap().unwrap();
                dec += t.elapsed().as_secs_f64() * 1000.0;
                psnr += quality(f, &rgba);
            }
            let n = frames.len() as f64;
            let mbps = bytes as f64 * 8.0 * fps as f64 / n / 1e6;
            println!(
                "{w}x{h}@{fps} : {mbps:.1} Mbit/s, encodage {:.1} ms (max {worst:.1}), décodage {:.1} ms, PSNR {:.1}",
                enc / n,
                dec / n,
                psnr / n
            );
        }
    }

    fn quality(bgra: &[u8], rgba: &[u8]) -> f64 {
        let sum: f64 = (bgra.as_chunks::<4>().0.iter())
            .zip(rgba.as_chunks::<4>().0)
            .map(|(a, b)| {
                (0..3)
                    .map(|i| (a[2 - i] as f64 - b[i] as f64).powi(2))
                    .sum::<f64>()
            })
            .sum();
        10.0 * (255.0f64.powi(2) / (sum / (bgra.len() / 4 * 3) as f64)).log10()
    }

    fn noise(w: usize, h: usize, shift: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let (a, b) = ((x + shift) as f32, y as f32);
                let v = (a * 0.031).sin() * 60.0
                    + (b * 0.047 + a * 0.011).cos() * 50.0
                    + ((a * 0.9).sin() * (b * 0.7).cos()) * 25.0;
                let c = |k: f32| (128.0 + v * k).clamp(0.0, 255.0) as u8;
                out.extend([c(0.6), c(1.0), c(-0.8), 255]);
            }
        }
        out
    }

    #[test]
    fn images_survive_the_trip() {
        let (w, h) = (640, 360);
        let mut coder = Coder::new(w, h, 30, 1.0).unwrap();
        let mut reader = Reader::new().unwrap();
        for i in 0..20 {
            let f = test_pattern(w as u32, h as u32, i);
            let (data, key) = coder.encode(&f.bgra, i == 10).unwrap().unwrap();
            assert_eq!(key, i == 0 || i == 10, "image {i}");
            let (dw, dh, rgba) = reader.decode(&data).unwrap().unwrap();
            assert_eq!((dw, dh), (w, h));
            let psnr = quality(&f.bgra, &rgba);
            assert!(psnr > 24.0, "image {i} : {psnr}");
        }
    }

    /// Une vidéo enregistrée pèse moins que le direct, se relit, et ne se voit pas.
    #[test]
    fn saved_images_are_lighter() {
        let (w, h) = (1280, 720);
        let weigh = |mut coder: Coder| {
            let mut reader = Reader::new().unwrap();
            let (mut bytes, mut out) = (0, Vec::new());
            for i in 0..30 {
                let at = i as u64 * 33;
                let encoded = coder.encode_at(&noise(w, h, i * 6), false, at);
                let (data, key) = encoded.unwrap().unwrap();
                assert_eq!(key, i == 0, "image {i}");
                assert!(reader.has_our_colors(&data));
                out.extend(reader.decode(&data).unwrap());
                bytes += data.len();
            }
            out.extend(reader.last());
            assert_eq!(out.len(), 30);
            let seen = out.iter().enumerate();
            let seen = seen.map(|(i, (_, _, rgba))| quality(&noise(w, h, i * 6), rgba));
            (bytes, seen.fold(f64::MAX, f64::min))
        };
        let (live, _) = weigh(Coder::new(w, h, 30, 1.0).unwrap());
        let (saved, worst) = weigh(Coder::saved(w, h, 30).unwrap());
        assert!(saved * 5 < live * 3, "{saved} contre {live}");
        assert!(worst > 28.0, "{worst}");
    }

    /// Les navigateurs n'écrivent pas les couleurs comme l'application : leur
    /// en-tête le dit.
    #[test]
    fn colors_follow_the_header() {
        // En-tête produit par Chrome, puis celui de l'application.
        let chrome = [
            0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x1f, 0x8c, 0x68, 0x05, 0x00, 0x5b, 0xa6, 0xe0, 0x21,
            0xa0, 0x20, 0xf0, 0x88, 0x46, 0xa0,
        ];
        let hd = Tint {
            hd: true,
            full: false,
        };
        assert_eq!(tint_of(&chrome), Some(Tint { full: true, ..hd }));
        let f = test_pattern(640, 360, 0);
        let mut coder = Coder::new(640, 360, 30, 1.0).unwrap();
        let (data, _) = coder.encode(&f.bgra, true).unwrap().unwrap();
        assert_eq!(tint_of(&data), Some(Tint { hd: false, ..hd }));
        assert_eq!(tint_of(&[0, 0, 1, 0x67, 0x42]), None);

        // Le même vert, calculé à la main selon BT.709.
        let planes = Planes {
            w: 2,
            h: 2,
            y: vec![133; 4],
            u: vec![81; 1],
            v: vec![59; 1],
        };
        let mut out = [0; 16];
        Palette::new(hd).rgba(&planes, 0..2, &mut out);
        let [r, g, b] = [out[0], out[1], out[2]];
        assert_eq!([r, g, b], [13, 183, 37]);
    }

    /// Le débit suit ce que la connexion permet.
    #[test]
    fn a_slow_connection_gets_lighter_images() {
        let (w, h) = (1280, 720);
        let mut coder = Coder::new(w, h, 30, 1.0).unwrap();
        let weigh = |coder: &mut Coder, from: usize| -> usize {
            (from..from + 30)
                .map(|i| {
                    let image = noise(w, h, i * 6);
                    coder.encode(&image, false).unwrap().unwrap().0.len()
                })
                .sum()
        };
        let full = weigh(&mut coder, 0);
        coder.set_share(0.2);
        // Le temps que le débit s'ajuste.
        weigh(&mut coder, 30);
        let low = weigh(&mut coder, 60);
        assert!(low * 2 < full, "{low} contre {full}");
    }
}

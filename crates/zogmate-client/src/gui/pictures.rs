//! Images du tchat, bannières et images de profil.
//!
//! Une image n'occupe la mémoire que tant qu'on la voit : elle est décodée en
//! arrière-plan, réduite à la taille utile, puis oubliée quand elle sort de
//! l'écran (le fichier reste dans le cache du disque). D'un GIF, on ne garde
//! que l'image affichée et la suivante, jamais toute l'animation.

use super::vault::Vault;
use eframe::egui;
use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader};
use std::cell::RefCell;
use std::io::{BufRead, Cursor, Seek};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Côté le plus long d'une image gardée en mémoire.
const MAX_SIDE: u32 = 1280;
/// Le même, pour une image agrandie par-dessus l'application.
const MAX_LARGE: u32 = 4096;
/// Côté le plus long d'une image animée.
const MAX_ANIMATED: u32 = 640;
/// Le même quand il faut économiser la mémoire.
const SMALL_SIDE: u32 = 800;
/// Une image qu'on ne voit plus depuis ce temps est oubliée.
const KEEP: Duration = Duration::from_secs(12);
/// Une animation qu'on ne voit plus s'arrête plus vite.
const KEEP_MOVING: Duration = Duration::from_secs(2);

#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Bytes(Arc<[u8]>),
    /// Image chiffrée d'une conversation privée gardée.
    Sealed(Arc<Vault>, String),
}

trait Data: BufRead + Seek + Send {}
impl<T: BufRead + Seek + Send> Data for T {}

impl Source {
    /// Le fichier tel quel.
    pub fn bytes(&self) -> std::io::Result<Vec<u8>> {
        match self {
            Source::File(path) => std::fs::read(path),
            Source::Bytes(bytes) => Ok(bytes.to_vec()),
            Source::Sealed(vault, id) => vault.image(id),
        }
    }

    pub fn copy_to(&self, dest: &Path) -> std::io::Result<()> {
        match self {
            Source::File(path) => std::fs::copy(path, dest).map(|_| ()),
            _ => std::fs::write(dest, self.bytes()?),
        }
    }

    fn open(&self) -> std::io::Result<ImageReader<Box<dyn Data>>> {
        let data: Box<dyn Data> = match self {
            Source::File(path) => Box::new(std::io::BufReader::new(std::fs::File::open(path)?)),
            Source::Bytes(bytes) => Box::new(Cursor::new(bytes.clone())),
            Source::Sealed(vault, id) => Box::new(Cursor::new(vault.image(id)?)),
        };
        ImageReader::new(data).with_guessed_format()
    }
}

/// Une image et le temps où elle reste affichée.
type Frame = (egui::ColorImage, Duration);

#[derive(Default)]
struct Shown {
    texture: Option<egui::TextureHandle>,
    /// Images en préparation dans un autre fil d'exécution.
    frames: Option<Receiver<Frame>>,
    next: Option<Frame>,
    due: Option<Instant>,
    used: Option<Instant>,
    /// Plus rien à attendre : image fixe déjà là, ou illisible.
    done: bool,
}

pub struct Picture {
    source: Source,
    animated: bool,
    /// Côté le plus long gardé en mémoire.
    max: u32,
    /// Taille d'origine, en pixels.
    pub size: egui::Vec2,
    /// Version réduite : l'originale n'est plus là.
    pub reduced: bool,
    shown: RefCell<Shown>,
    /// Version floue, pour un contenu caché.
    blurred: RefCell<Blurred>,
}

#[derive(Default)]
enum Blurred {
    #[default]
    None,
    Coming(Receiver<egui::ColorImage>),
    Ready(egui::TextureHandle),
}

impl Picture {
    pub fn from_file(path: &Path) -> Option<Self> {
        Self::new(Source::File(path.to_path_buf()))
    }

    /// Pour la voir en grand, dans tous ses détails.
    pub fn large(source: Source) -> Option<Self> {
        let mut picture = Self::open(source)?;
        picture.max = if picture.animated {
            MAX_SIDE
        } else {
            MAX_LARGE
        };
        Some(picture)
    }

    pub fn from_bytes(bytes: Arc<[u8]>) -> Option<Self> {
        Self::new(Source::Bytes(bytes))
    }

    /// Ne lit que l'en-tête, même d'une image chiffrée.
    pub fn open(source: Source) -> Option<Self> {
        let Source::Sealed(vault, id) = &source else {
            return Self::new(source);
        };
        let head = vault.head(id)?;
        let size = egui::vec2(head.width, head.height);
        Some(Self {
            reduced: head.reduced,
            ..Self::build(source, head.animated, size)
        })
    }

    pub fn animated(&self) -> bool {
        self.animated
    }

    fn build(source: Source, animated: bool, size: egui::Vec2) -> Self {
        Self {
            source,
            animated,
            max: match animated {
                true => MAX_ANIMATED,
                false if zogmate_client::saver::memory() => SMALL_SIDE,
                false => MAX_SIDE,
            },
            size,
            reduced: false,
            shown: RefCell::default(),
            blurred: RefCell::default(),
        }
    }

    fn new(source: Source) -> Option<Self> {
        let reader = source.open().ok()?;
        let animated = match reader.format()? {
            ImageFormat::Gif => true,
            ImageFormat::WebP => image::codecs::webp::WebPDecoder::new(reader.into_inner())
                .ok()?
                .has_animation(),
            _ => false,
        };
        let mut decoder = source.open().ok()?.into_decoder().ok()?;
        let (mut w, mut h) = decoder.dimensions();
        // Une photo de téléphone est souvent rangée couchée.
        use image::metadata::Orientation::*;
        if matches!(
            decoder.orientation(),
            Ok(Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH)
        ) {
            (w, h) = (h, w);
        }
        fits(w, h).then(|| Self::build(source, animated, egui::vec2(w as f32, h as f32)))
    }

    /// La texture à peindre maintenant. À n'appeler que si l'image est
    /// visible : c'est ce qui la garde en mémoire.
    pub fn texture(&self, ctx: &egui::Context) -> Option<egui::TextureId> {
        let mut s = self.shown.borrow_mut();
        let now = Instant::now();
        s.used = Some(now);
        // En arrière-plan, l'animation attend : rien à redessiner.
        if self.animated
            && let Some(t) = &s.texture
            && !ctx.input(|i| i.focused)
        {
            return Some(t.id());
        }
        if s.frames.is_none() && !s.done {
            let (tx, rx) = sync_channel(1);
            let (source, animated, ctx) = (self.source.clone(), self.animated, ctx.clone());
            let max = self.max.min(ctx.input(|i| i.max_texture_side) as u32);
            std::thread::spawn(move || {
                if animated {
                    play(&source, max, &tx, &ctx);
                } else if let Some(img) = decode(&source, max) {
                    let _ = tx.send((img, Duration::ZERO));
                }
                drop(tx);
                ctx.request_repaint();
            });
            s.frames = Some(rx);
        }
        if s.next.is_none()
            && let Some(rx) = &s.frames
        {
            match rx.try_recv() {
                Ok(frame) => s.next = Some(frame),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    s.frames = None;
                    s.done = true;
                }
            }
        }
        let ready = s.due.is_none_or(|due| due <= now);
        if let Some((img, delay)) = s.next.take_if(|_| ready) {
            // Sans chercher à rattraper un retard.
            let from = s.due.filter(|due| now - *due < delay).unwrap_or(now);
            s.due = Some(from + delay);
            match &mut s.texture {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => {
                    s.texture = Some(ctx.load_texture("image", img, egui::TextureOptions::LINEAR));
                }
            }
        }
        if self.animated && !s.done {
            let wait = s.due.map_or(Duration::ZERO, |due| {
                due.saturating_duration_since(Instant::now())
            });
            ctx.request_repaint_after(wait.max(Duration::from_millis(8)));
        }
        s.texture.as_ref().map(|t| t.id())
    }

    /// Oublie ce qui n'est plus affiché. À appeler de temps en temps.
    pub fn sweep(&self) {
        let mut s = self.shown.borrow_mut();
        let Some(idle) = s.used.map(|t| t.elapsed()) else {
            return;
        };
        if idle > KEEP {
            *s = Shown::default();
        } else if self.animated && idle > KEEP_MOVING && s.frames.is_some() {
            // L'image affichée reste, l'animation reprendra du début.
            s.frames = None;
            s.next = None;
            s.due = None;
        }
    }

    /// Peint l'image dans `rect`, coupée au centre pour tout couvrir. Faux si
    /// elle n'est pas encore prête.
    pub fn cover(&self, ui: &egui::Ui, rect: egui::Rect, radius: u8) -> bool {
        if !ui.is_rect_visible(rect) {
            return true;
        }
        let Some(texture) = self.texture(ui.ctx()) else {
            return false;
        };
        let scale = (rect.width() / self.size.x).max(rect.height() / self.size.y);
        let seen = rect.size() / (self.size * scale);
        egui::Image::new((texture, rect.size()))
            .uv(egui::Rect::from_center_size(egui::pos2(0.5, 0.5), seen))
            .maintain_aspect_ratio(false)
            .corner_radius(radius)
            .paint_at(ui, rect);
        true
    }

    /// Taille d'affichage pour tenir dans `max`.
    pub fn fit(&self, max: egui::Vec2) -> egui::Vec2 {
        self.size * (max.x / self.size.x).min(max.y / self.size.y)
    }

    /// Peint une version de l'image où rien ne se reconnaît. Elle est calculée
    /// à part : la vraie n'est jamais envoyée à la carte graphique.
    pub fn paint_blurred(&self, ui: &egui::Ui, rect: egui::Rect, radius: u8) {
        if !ui.is_rect_visible(rect) {
            return;
        }
        let mut b = self.blurred.borrow_mut();
        if matches!(*b, Blurred::None) {
            let (tx, rx) = sync_channel(1);
            let (source, ctx) = (self.source.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                if let Some(img) = blur(&source) {
                    let _ = tx.send(img);
                    ctx.request_repaint();
                }
            });
            *b = Blurred::Coming(rx);
        }
        if let Blurred::Coming(rx) = &*b
            && let Ok(img) = rx.try_recv()
        {
            let options = egui::TextureOptions::LINEAR;
            *b = Blurred::Ready(ui.ctx().load_texture("flou", img, options));
        }
        if let Blurred::Ready(t) = &*b {
            egui::Image::new((t.id(), rect.size()))
                .maintain_aspect_ratio(false)
                .corner_radius(radius)
                .paint_at(ui, rect);
        }
    }

    /// Peint l'image entière dans `rect`.
    pub fn paint(&self, ui: &egui::Ui, rect: egui::Rect, radius: u8) -> bool {
        if !ui.is_rect_visible(rect) {
            return true;
        }
        let Some(texture) = self.texture(ui.ctx()) else {
            return false;
        };
        egui::Image::new((texture, rect.size()))
            .maintain_aspect_ratio(false)
            .corner_radius(radius)
            .paint_at(ui, rect);
        true
    }
}

fn to_egui(img: image::RgbaImage, max: u32) -> egui::ColorImage {
    let (w, h) = img.dimensions();
    let img = if w.max(h) > max {
        let k = max as f32 / w.max(h) as f32;
        let (w, h) = (
            (w as f32 * k).round().max(1.0),
            (h as f32 * k).round().max(1.0),
        );
        image::imageops::thumbnail(&img, w as u32, h as u32)
    } else {
        img
    };
    let size = [img.width() as usize, img.height() as usize];
    egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw())
}

/// Une à la fois : une photo de téléphone occupe 40 Mo le temps du décodage.
static TURN: Mutex<()> = Mutex::new(());

fn decode(source: &Source, max: u32) -> Option<egui::ColorImage> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    Some(to_egui(upright(source, max)?.into_rgba8(), max))
}

/// Quelques taches de couleur : une image de 64 points de côté au plus, étalée.
fn blur(source: &Source) -> Option<egui::ColorImage> {
    let small = upright(source, 64)?.into_rgba8();
    let sigma = small.width().max(small.height()) as f32 / 14.0;
    Some(to_egui(image::imageops::blur(&small, sigma.max(1.0)), 64))
}

/// L'image dans le bon sens, réduite à `max` de côté.
/// Un fichier de quelques octets peut annoncer une image immense, qui
/// remplirait la mémoire une fois décodée.
fn fits(w: u32, h: u32) -> bool {
    w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 100_000_000
}

fn upright(source: &Source, max: u32) -> Option<image::DynamicImage> {
    let mut decoder = source.open().ok()?.into_decoder().ok()?;
    let (w, h) = decoder.dimensions();
    if !fits(w, h) {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut img = image::DynamicImage::from_decoder(decoder).ok()?;
    if img.width().max(img.height()) > max {
        img = img.thumbnail(max, max);
    }
    if let Some(o) = orientation {
        img.apply_orientation(o);
    }
    Some(img)
}

/// Une image dans le bon sens, réduite à `max` de côté. Une à la fois, comme
/// pour l'affichage.
pub fn reduced(source: &Source, max: u32) -> Option<image::DynamicImage> {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    upright(source, max)
}

/// Joue une animation en boucle, une image d'avance, jusqu'à ce que plus
/// personne ne la regarde.
fn play(source: &Source, max: u32, tx: &SyncSender<Frame>, ctx: &egui::Context) {
    loop {
        let Some(reader) = source.open().ok() else {
            return;
        };
        let frames = match reader.format() {
            Some(ImageFormat::Gif) => image::codecs::gif::GifDecoder::new(reader.into_inner())
                .map(AnimationDecoder::into_frames),
            _ => image::codecs::webp::WebPDecoder::new(reader.into_inner())
                .map(AnimationDecoder::into_frames),
        };
        let Ok(frames) = frames else { return };
        let mut count = 0;
        for frame in frames {
            let Ok(frame) = frame else { break };
            let (num, den) = frame.delay().numer_denom_ms();
            let ms = num as u64 / den.max(1) as u64;
            // Comme les navigateurs : un délai absent vaut un dixième de seconde.
            let delay = Duration::from_millis(if ms <= 10 { 100 } else { ms });
            if tx.send((to_egui(frame.into_buffer(), max), delay)).is_err() {
                return;
            }
            count += 1;
            if count == 1 {
                ctx.request_repaint();
            }
        }
        if count <= 1 {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gif(frames: u32) -> Arc<[u8]> {
        let mut out = Vec::new();
        {
            let mut e = image::codecs::gif::GifEncoder::new(&mut out);
            for i in 0..frames {
                let img = image::RgbaImage::from_pixel(60, 40, image::Rgba([i as u8, 0, 0, 255]));
                let delay = image::Delay::from_numer_denom_ms(20, 1);
                e.encode_frame(image::Frame::from_parts(img, 0, 0, delay))
                    .unwrap();
            }
        }
        out.into()
    }

    #[test]
    fn a_picture_is_loaded_when_seen_and_forgotten_after() {
        let ctx = egui::Context::default();
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::new(3000, 1500)
            .write_to(&mut png, ImageFormat::Png)
            .unwrap();
        let p = Picture::from_bytes(png.into_inner().into()).unwrap();
        assert_eq!(p.size, egui::vec2(3000.0, 1500.0));
        let start = Instant::now();
        while p.texture(&ctx).is_none() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        let size = p.shown.borrow().texture.as_ref().unwrap().size();
        assert_eq!(size, [1280, 640]);
        p.sweep();
        assert!(p.shown.borrow().texture.is_some());
        p.shown.borrow_mut().used = Instant::now().checked_sub(KEEP * 2);
        p.sweep();
        assert!(p.shown.borrow().texture.is_none());
    }

    #[test]
    fn animations_loop_and_stop_when_unseen() {
        let ctx = egui::Context::default();
        // Fenêtre au premier plan : sinon l'animation attend.
        let front = egui::RawInput {
            focused: true,
            ..Default::default()
        };
        let _ = ctx.run(front, |_| {});
        let p = Picture::from_bytes(gif(3)).unwrap();
        assert!(p.animated);
        let start = Instant::now();
        let mut changes = 0;
        // Plus d'images que le fichier n'en contient : l'animation boucle.
        while changes < 8 {
            let due = p.shown.borrow().due;
            p.texture(&ctx);
            changes += (p.shown.borrow().due != due) as u32;
            assert!(start.elapsed() < Duration::from_secs(20), "{changes}");
            std::thread::sleep(Duration::from_millis(2));
        }
        p.shown.borrow_mut().used = Instant::now().checked_sub(KEEP_MOVING * 2);
        p.sweep();
        assert!(p.shown.borrow().frames.is_none());
        assert!(p.shown.borrow().texture.is_some());
    }
}

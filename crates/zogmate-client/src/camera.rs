//! Webcams : liste, et images de celle qu'on partage. Une même webcam ne
//! s'ouvre qu'une fois, même si le partage change pendant qu'elle filme. Elle
//! s'éteint dès que plus personne ne s'en sert.

use crate::screen::Frame;
use anyhow::{Result, anyhow, bail};
use effects::{Effects, Look};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

mod cutout;
#[cfg(windows)]
#[allow(non_snake_case)] // noms des méthodes COM
mod directshow;
pub mod effects;

/// Une webcam branchée, ou une webcam virtuelle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameraInfo {
    /// Tiré de son chemin système : le même d'un lancement à l'autre.
    pub id: u64,
    pub name: String,
}

/// Début du message quand Windows refuse la webcam à Zogmate.
pub const REFUSED: &str = "Windows bloque la webcam";

/// Un autre logiciel s'en sert.
const TAKEN: &str = "la webcam est déjà utilisée par une autre application";

/// Allumée, mais rien n'en sort.
pub const SILENT: &str = "la webcam n'envoie pas d'image";

/// Webcam d'essai, quand la mire de test est demandée.
const TEST: u64 = 1;
/// Et une autre, toujours prise ailleurs.
const TEST_BUSY: u64 = 2;

fn testing() -> bool {
    std::env::var_os("ZOGMATE_TEST_PATTERN").is_some()
}

/// Webcams branchées. Peut prendre quelques dixièmes de seconde, et n'en
/// allume aucune.
pub fn list() -> Vec<CameraInfo> {
    let mut all = platform::list().unwrap_or_else(|e| {
        tracing::warn!("webcams : {e:#}");
        Vec::new()
    });
    if testing() {
        let test = [(TEST, "Webcam de test"), (TEST_BUSY, "Webcam occupée")];
        all.extend(test.map(|(id, name)| CameraInfo {
            id,
            name: name.into(),
        }));
    }
    all
}

#[derive(Default)]
struct State {
    seq: u64,
    frame: Option<Arc<Frame>>,
    /// Taille donnée par la webcam, avant le cadrage.
    size: (u32, u32),
    error: Option<String>,
}

/// Les images d'une webcam ouverte.
#[derive(Default)]
pub struct Feed {
    state: Mutex<State>,
    news: Condvar,
    effects: Mutex<Effects>,
}

/// Ce qu'on change à l'image de toutes mes webcams.
static LOOK: Mutex<Option<Arc<Look>>> = Mutex::new(None);

/// Change l'image de mes webcams, dès la prochaine, partage en cours compris.
pub fn set_look(look: &Look) {
    *LOOK.lock().unwrap() = (!look.plain()).then(|| Arc::new(look.clone()));
}

/// L'image telle qu'on la montre. `None` : mieux vaut en sauter une que montrer ce
/// qui devait être caché.
pub(crate) fn dressed(effects: &Mutex<Effects>, frame: Frame) -> Option<Frame> {
    let look = LOOK.lock().unwrap().clone().unwrap_or_default();
    let changed = effects.lock().unwrap().apply(&look, frame);
    changed
        .inspect_err(|e| tracing::debug!("effets de la webcam : {e:#}"))
        .ok()
}

impl Feed {
    /// Dernière image, et son numéro.
    pub fn latest(&self) -> Option<(u64, Arc<Frame>)> {
        let s = self.state.lock().unwrap();
        s.frame.clone().map(|f| (s.seq, f))
    }

    /// Taille donnée par la webcam, avant le cadrage.
    pub fn size(&self) -> (u32, u32) {
        self.state.lock().unwrap().size
    }

    pub fn error(&self) -> Option<String> {
        self.state.lock().unwrap().error.clone()
    }

    /// Attend une image plus récente que `seen`. Une webcam met parfois
    /// plusieurs secondes à démarrer.
    pub fn wait(&self, seen: u64) -> Result<(u64, Arc<Frame>)> {
        let until = Instant::now() + Duration::from_secs(10);
        let mut s = self.state.lock().unwrap();
        loop {
            if let Some(e) = &s.error {
                bail!("{e}");
            }
            if s.seq != seen
                && let Some(f) = &s.frame
            {
                return Ok((s.seq, f.clone()));
            }
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                bail!("{SILENT}");
            }
            s = self.news.wait_timeout(s, left).unwrap().0;
        }
    }

    pub(crate) fn push(&self, frame: Frame) {
        let size = (frame.width, frame.height);
        let Some(frame) = dressed(&self.effects, frame) else {
            return;
        };
        let mut s = self.state.lock().unwrap();
        s.size = size;
        s.seq += 1;
        s.frame = Some(Arc::new(frame));
        self.news.notify_all();
    }

    fn fail(&self, error: String) {
        self.state.lock().unwrap().error = Some(error);
        self.news.notify_all();
    }
}

/// Les images d'une webcam, et le verrou que son fil tient tant qu'il filme.
type Opened = (Weak<Feed>, Arc<Mutex<()>>);

/// Webcams ouvertes en ce moment, ou en train de s'éteindre.
static OPEN: Mutex<Option<HashMap<u64, Opened>>> = Mutex::new(None);

/// Ouvre une webcam, ou rejoint celle qui filme déjà.
pub fn open(id: u64) -> Result<Arc<Feed>> {
    let mut slot = OPEN.lock().unwrap();
    let all = slot.get_or_insert_default();
    all.retain(|_, (feed, busy)| feed.strong_count() > 0 || Arc::strong_count(busy) > 1);
    if let Some(feed) = all.get(&id).and_then(|(feed, _)| feed.upgrade())
        && feed.error().is_none()
    {
        return Ok(feed);
    }
    let feed = Arc::new(Feed::default());
    let weak = Arc::downgrade(&feed);
    let busy = all.get(&id).map(|(_, b)| b.clone()).unwrap_or_default();
    all.insert(id, (weak.clone(), busy.clone()));
    std::thread::Builder::new()
        .name("zog-webcam".into())
        .spawn(move || {
            // Rouverte aussitôt fermée, elle se dirait prise par une autre
            // application : on attend qu'elle soit vraiment éteinte.
            let _filming = busy.lock().unwrap_or_else(PoisonError::into_inner);
            if weak.strong_count() == 0 {
                return;
            }
            // Faux dès que plus personne ne regarde : la webcam s'éteint.
            let push = |frame| weak.upgrade().map(|f| f.push(frame)).is_some();
            let result = if id == TEST && testing() {
                test_camera(push)
            } else if id == TEST_BUSY && testing() {
                Err(anyhow!("{TAKEN}"))
            } else {
                platform::run(id, || weak.strong_count() > 0, push)
            };
            if let Err(e) = result
                && let Some(feed) = weak.upgrade()
            {
                feed.fail(format!("{e:#}"));
            }
        })?;
    Ok(feed)
}

/// Garde une webcam allumée le temps qu'un partage la reprenne : elle
/// s'éteindrait sinon pour se rallumer aussitôt.
pub fn hand_over(feed: Arc<Feed>) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(2));
        drop(feed);
    });
}

/// Un visage rond qui se balance.
fn test_camera(push: impl Fn(Frame) -> bool) -> Result<()> {
    let (w, h) = (640i32, 360i32);
    for t in 0.. {
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        let cx = w / 2 + ((t as f32 / 12.0).sin() * 70.0) as i32;
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x - cx, y - h / 2);
                let eye = (dx.abs() - 38).pow(2) + (dy + 25).pow(2) < 150;
                let mouth = (48..56).contains(&dy) && dx.abs() < 42;
                bgra.extend(match dx * dx + dy * dy {
                    _ if eye || mouth => [40, 30, 30, 255],
                    d if d < 115 * 115 => [120, 190, 240, 255],
                    _ => [150, 90, (x * 90 / w) as u8, 255],
                });
            }
        }
        let frame = Frame {
            width: w as u32,
            height: h as u32,
            bgra,
            shape: None,
        };
        if !push(frame) {
            break;
        }
        std::thread::sleep(Duration::from_millis(33));
    }
    Ok(())
}

/// Image NV12 (un plan de luminosité, un plan de couleur deux fois plus petit)
/// vers BGRA. `None` si le tampon est trop court.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn nv12_to_bgra(data: &[u8], w: usize, h: usize, stride: usize) -> Option<Vec<u8>> {
    if stride < w || w == 0 || h == 0 {
        return None;
    }
    // Certains pilotes ajoutent des lignes entre les deux plans.
    let rows = (data.len() * 2 / 3 / stride).max(h);
    let (luma, chroma) = data.split_at_checked(rows * stride)?;
    if chroma.len() < (h.div_ceil(2) - 1) * stride + w.next_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let line = &luma[y * stride..y * stride + w];
        let color = &chroma[y / 2 * stride..];
        for (x, l) in line.iter().enumerate() {
            out.extend(yuv(*l, color[x & !1], color[x | 1]));
        }
    }
    Some(out)
}

/// Façons d'écrire une image que savent donner les webcams virtuelles.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pixels {
    Nv12,
    Yuy2,
    I420,
    Rgb24,
    Rgb32,
    Jpeg,
}

/// N'importe laquelle vers BGRA. `up` : une image RVB commence par le bas.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn to_bgra(data: &[u8], w: usize, h: usize, up: bool, pixels: Pixels) -> Option<Frame> {
    let bgra = match pixels {
        Pixels::Nv12 => nv12_to_bgra(data, w, h, w)?,
        Pixels::I420 => {
            // Les deux plans de couleur, entrelacés comme en NV12.
            let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
            let (luma, color) = data.split_at_checked(w * h)?;
            let (u, v) = color.get(..2 * cw * ch)?.split_at(cw * ch);
            let mut all = luma.to_vec();
            for (u, v) in u.chunks(cw).zip(v.chunks(cw)) {
                let pairs = u.iter().zip(v).flat_map(|(u, v)| [*u, *v]);
                all.extend(pairs.take(w.next_multiple_of(2)));
            }
            if w % 2 == 1 {
                return None;
            }
            nv12_to_bgra(&all, w, h, w)?
        }
        Pixels::Yuy2 => {
            let line = w.next_multiple_of(2) * 2;
            let data = data.get(..line * h)?;
            let mut out = Vec::with_capacity(w * h * 4);
            for row in data.chunks_exact(line) {
                for x in 0..w {
                    let pair = &row[x / 2 * 4..][..4];
                    out.extend(yuv(pair[x % 2 * 2], pair[1], pair[3]));
                }
            }
            out
        }
        Pixels::Rgb24 | Pixels::Rgb32 => {
            let step = if pixels == Pixels::Rgb24 { 3 } else { 4 };
            let line = (w * step).next_multiple_of(4);
            let data = data.get(..line * h)?;
            let mut out = Vec::with_capacity(w * h * 4);
            for y in 0..h {
                let from = if up { h - 1 - y } else { y } * line;
                for px in data[from..from + w * step].chunks_exact(step) {
                    out.extend([px[0], px[1], px[2], 255]);
                }
            }
            out
        }
        Pixels::Jpeg => {
            let img = image::load_from_memory_with_format(data, image::ImageFormat::Jpeg).ok()?;
            if (img.width() as usize, img.height() as usize) != (w, h) {
                return None;
            }
            let mut out = img.to_rgba8().into_raw();
            for px in out.as_chunks_mut::<4>().0 {
                px.swap(0, 2);
            }
            out
        }
    };
    Some(Frame {
        width: w as u32,
        height: h as u32,
        bgra,
        shape: None,
    })
}

/// Un point vidéo (BT.601) vers BGRA.
fn yuv(y: u8, u: u8, v: u8) -> [u8; 4] {
    let c = 298 * (y as i32 - 16) + 128;
    let (u, v) = (u as i32 - 128, v as i32 - 128);
    let byte = |n: i32| (n >> 8).clamp(0, 255) as u8;
    [
        byte(c + 516 * u),
        byte(c - 100 * u - 208 * v),
        byte(c + 409 * v),
        255,
    ]
}

/// Toujours le même numéro pour la même webcam (FNV-1a).
#[cfg_attr(not(windows), allow(dead_code))]
fn id_from(link: &str) -> u64 {
    let id = link.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3)
    });
    // Le fichier des réglages ne garde que des entiers signés.
    id & i64::MAX as u64
}

/// Note d'un format proposé par la webcam : le plus proche de 1280 × 720 à 30
/// images par seconde. Plus petit est mieux.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn format_rank(w: u32, h: u32, fps: f32) -> u64 {
    let slow = ((24.0 - fps).max(0.0) * 100_000.0) as u64;
    let off = (w as i64 * h as i64 - 1280 * 720).unsigned_abs();
    slow + off + (fps - 30.0).max(0.0) as u64
}

#[cfg(windows)]
mod platform {
    //! Media Foundation, chargée au besoin : les éditions « N » de Windows ne
    //! l'ont pas, et Zogmate doit s'y lancer quand même.

    use super::{
        CameraInfo, Frame, REFUSED, TAKEN, directshow, format_rank, id_from, nv12_to_bgra,
    };
    use anyhow::{Context, Result, anyhow, bail};
    use std::ffi::c_void;
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{
        COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::core::{GUID, HRESULT, Interface, PWSTR};
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExA,
    };

    type Raw = *mut c_void;

    type Startup = unsafe extern "system" fn(u32, u32) -> HRESULT;
    type Shutdown = unsafe extern "system" fn() -> HRESULT;
    type NewAttributes = unsafe extern "system" fn(*mut Raw, u32) -> HRESULT;
    type NewMediaType = unsafe extern "system" fn(*mut Raw) -> HRESULT;
    type Devices =
        unsafe extern "system" fn(Raw, *mut *mut Option<IMFActivate>, *mut u32) -> HRESULT;
    type NewReader = unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT;

    /// Les quelques fonctions dont on a besoin.
    struct Api {
        startup: Startup,
        shutdown: Shutdown,
        attributes: NewAttributes,
        media_type: NewMediaType,
        devices: Devices,
        reader: NewReader,
    }

    /// Ouvre une fonction d'une bibliothèque du système.
    macro_rules! import {
        ($dll:literal, $name:literal, $f:ty) => {{
            // SAFETY : noms constants terminés par zéro ; la signature déclarée
            // ci-dessus est celle de la documentation de Media Foundation.
            unsafe {
                let dll = LoadLibraryExA(
                    concat!($dll, "\0").as_ptr(),
                    std::ptr::null_mut(),
                    LOAD_LIBRARY_SEARCH_SYSTEM32,
                );
                let f = if dll.is_null() {
                    None
                } else {
                    GetProcAddress(dll, concat!($name, "\0").as_ptr())
                };
                let f = f.context(
                    "cette édition de Windows n'a pas les fonctions multimédias. Installe le « \
                     Media Feature Pack » de Microsoft",
                )?;
                std::mem::transmute::<unsafe extern "system" fn() -> isize, $f>(f)
            }
        }};
    }

    /// COM et Media Foundation, prêts tant que cette valeur existe.
    struct Media {
        api: Api,
    }

    impl Media {
        fn start() -> Result<Self> {
            let api = Api {
                startup: import!("mfplat.dll", "MFStartup", Startup),
                shutdown: import!("mfplat.dll", "MFShutdown", Shutdown),
                attributes: import!("mfplat.dll", "MFCreateAttributes", NewAttributes),
                media_type: import!("mfplat.dll", "MFCreateMediaType", NewMediaType),
                devices: import!("mf.dll", "MFEnumDeviceSources", Devices),
                reader: import!(
                    "mfreadwrite.dll",
                    "MFCreateSourceReaderFromMediaSource",
                    NewReader
                ),
            };
            // SAFETY : appelée sur un thread à nous, fermée dans `drop`.
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
                if let Err(e) = (api.startup)(MF_VERSION, MFSTARTUP_LITE).ok() {
                    CoUninitialize();
                    return Err(e.into());
                }
            }
            Ok(Self { api })
        }

        fn attributes(&self) -> Result<IMFAttributes> {
            let mut raw = std::ptr::null_mut();
            // SAFETY : `raw` reçoit une interface dont on devient propriétaire.
            unsafe {
                (self.api.attributes)(&mut raw, 2).ok()?;
                Ok(IMFAttributes::from_raw(raw))
            }
        }

        fn devices(&self) -> Result<Vec<IMFActivate>> {
            let wanted = self.attributes()?;
            let (mut list, mut count) = (std::ptr::null_mut(), 0);
            // SAFETY : le tableau rendu contient `count` interfaces, qu'on
            // reprend une par une avant de libérer le tableau lui-même.
            unsafe {
                wanted.SetGUID(
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
                    &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
                )?;
                (self.api.devices)(wanted.as_raw(), &mut list, &mut count).ok()?;
                let all = (0..count as usize)
                    .filter_map(|i| std::ptr::read(list.add(i)))
                    .collect();
                CoTaskMemFree(Some(list as *const c_void));
                Ok(all)
            }
        }
    }

    impl Drop for Media {
        fn drop(&mut self) {
            // SAFETY : fait pendant à `start`, sur le même thread.
            unsafe {
                let _ = (self.api.shutdown)();
                CoUninitialize();
            }
        }
    }

    fn text(device: &IMFActivate, key: &GUID) -> Option<String> {
        let (mut p, mut len) = (PWSTR::null(), 0);
        // SAFETY : la chaîne rendue est à nous, et libérée une fois copiée.
        unsafe {
            device.GetAllocatedString(key, &mut p, &mut len).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const c_void));
            s
        }
    }

    fn id_of(device: &IMFActivate) -> u64 {
        let link = text(
            device,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
        );
        id_from(&link.unwrap_or_default())
    }

    /// Les webcams branchées, puis les virtuelles.
    pub fn list() -> Result<Vec<CameraInfo>> {
        let real = plugged();
        let mut all = match &real {
            Ok(all) => all.clone(),
            Err(e) => {
                tracing::warn!("webcams : {e:#}");
                Vec::new()
            }
        };
        match directshow::list() {
            // DirectShow répète les vraies, sous le même nom.
            Ok(more) => {
                let known = all.clone();
                let new = |c: &CameraInfo| known.iter().all(|k| k.name != c.name);
                all.extend(more.into_iter().filter(new));
            }
            Err(e) => tracing::warn!("webcams virtuelles : {e:#}"),
        }
        if all.is_empty() { real } else { Ok(all) }
    }

    fn plugged() -> Result<Vec<CameraInfo>> {
        // Sur un thread à part : celui de l'appelant garde ses réglages COM.
        std::thread::spawn(|| {
            let media = Media::start()?;
            let all = media.devices()?;
            let info = |d: &IMFActivate| CameraInfo {
                id: id_of(d),
                name: text(d, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                    .unwrap_or_else(|| "Webcam".into()),
            };
            Ok(all.iter().map(info).collect())
        })
        .join()
        .map_err(|_| anyhow!("la recherche a échoué"))?
    }

    /// Une raison compréhensible quand la webcam refuse.
    fn explain(e: windows::core::Error) -> anyhow::Error {
        match e.code().0 as u32 {
            0x8007_0005 => anyhow!(
                "{REFUSED}. Autorise-la dans Paramètres, Confidentialité et sécurité, Appareil photo"
            ),
            0xC00D_3704 | 0xC00D_3E85 | 0x8007_0020 | 0x8007_001F => {
                anyhow!("{TAKEN}")
            }
            0xC00D_3EA2 => anyhow!("la webcam a été débranchée"),
            _ => anyhow!("la webcam ne répond pas ({e})"),
        }
    }

    const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    fn pair(t: &IMFMediaType, key: &GUID) -> Option<(u32, u32)> {
        // SAFETY : simple lecture d'un attribut.
        let v = unsafe { t.GetUINT64(key) }.ok()?;
        Some(((v >> 32) as u32, v as u32))
    }

    /// Ferme la webcam quand on n'en veut plus.
    struct Device(IMFMediaSource);
    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY : éteint la webcam, qui ne sert plus ensuite.
            let _ = unsafe { self.0.Shutdown() };
        }
    }

    /// Filme jusqu'à ce que `wanted` ou `push` réponde faux.
    pub fn run(id: u64, wanted: impl Fn() -> bool, push: impl Fn(Frame) -> bool) -> Result<()> {
        if directshow::list().is_ok_and(|all| all.iter().any(|c| c.id == id)) {
            return directshow::run(id, wanted, push);
        }
        film(id, wanted, push)
    }

    fn film(id: u64, wanted: impl Fn() -> bool, push: impl Fn(Frame) -> bool) -> Result<()> {
        // Déclarée d'abord : fermée en dernier.
        let media = Media::start()?;
        let device = media
            .devices()?
            .into_iter()
            .find(|d| id_of(d) == id)
            .context("cette webcam n'est plus branchée")?;
        // SAFETY : appels COM sur le thread qui a créé ces objets ; les
        // pointeurs passés vivent le temps de chaque appel.
        unsafe {
            let source = Device(device.ActivateObject::<IMFMediaSource>().map_err(explain)?);
            let options = media.attributes()?;
            // Windows décode et convertit : la plupart des webcams donnent du
            // MJPEG ou du YUY2.
            options.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let mut raw = std::ptr::null_mut();
            (media.api.reader)(source.0.as_raw(), options.as_raw(), &mut raw)
                .ok()
                .map_err(explain)?;
            let reader = IMFSourceReader::from_raw(raw);

            let mut best: Option<(u64, IMFMediaType)> = None;
            for i in 0.. {
                let Ok(t) = reader.GetNativeMediaType(VIDEO, i) else {
                    break;
                };
                let Some((w, h)) = pair(&t, &MF_MT_FRAME_SIZE) else {
                    continue;
                };
                let (n, d) = pair(&t, &MF_MT_FRAME_RATE).unwrap_or((30, 1));
                let rank = format_rank(w, h, n as f32 / d.max(1) as f32);
                if best.as_ref().is_none_or(|(b, _)| rank < *b) {
                    best = Some((rank, t));
                }
            }
            let (_, native) = best.context("cette webcam ne propose aucun format vidéo")?;
            reader
                .SetCurrentMediaType(VIDEO, None, &native)
                .map_err(explain)?;
            let mut raw = std::ptr::null_mut();
            (media.api.media_type)(&mut raw).ok()?;
            let output = IMFMediaType::from_raw(raw);
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            reader
                .SetCurrentMediaType(VIDEO, None, &output)
                .map_err(explain)?;

            let mut shape = None;
            while wanted() {
                let (mut flags, mut sample) = (0u32, None);
                reader
                    .ReadSample(VIDEO, 0, None, Some(&mut flags), None, Some(&mut sample))
                    .map_err(explain)?;
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    bail!("la webcam a été débranchée");
                }
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    shape = None;
                }
                let Some(sample) = sample else { continue };
                let (w, h, stride) = match shape {
                    Some(s) => s,
                    None => {
                        let t = reader.GetCurrentMediaType(VIDEO)?;
                        let (w, h) =
                            pair(&t, &MF_MT_FRAME_SIZE).context("taille d'image inconnue")?;
                        let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(w);
                        *shape.insert((w, h, stride))
                    }
                };
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut p, mut len) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut p, None, Some(&mut len))?;
                let data = std::slice::from_raw_parts(p, len as usize);
                let bgra = nv12_to_bgra(data, w as usize, h as usize, stride as usize);
                buffer.Unlock()?;
                let bgra = bgra.context("image de webcam illisible")?;
                let frame = Frame {
                    width: w,
                    height: h,
                    bgra,
                    shape: None,
                };
                if !push(frame) {
                    break;
                }
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{CameraInfo, Frame};
    use anyhow::{Result, bail};

    pub fn list() -> Result<Vec<CameraInfo>> {
        Ok(Vec::new())
    }

    pub fn run(_id: u64, _wanted: impl Fn() -> bool, _push: impl Fn(Frame) -> bool) -> Result<()> {
        bail!("la webcam n'est pas encore gérée sur ce système")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_format_gives_the_same_picture() {
        // 2 × 2, rouge en haut et noir en bas.
        let red = |f: &Frame| {
            let ok = f.bgra[2] > 250 && f.bgra[0] < 8 && f.bgra[1] < 8;
            ok && f.bgra[8..11] == [0, 0, 0]
        };
        let yuy2 = [81, 90, 81, 240, 16, 128, 16, 128];
        assert!(red(&to_bgra(&yuy2, 2, 2, true, Pixels::Yuy2).unwrap()));
        let rgb24 = [0, 0, 0, 0, 0, 0, 9, 9, 0, 0, 255, 0, 0, 255, 9, 9];
        assert!(red(&to_bgra(&rgb24, 2, 2, true, Pixels::Rgb24).unwrap()));
        let rgb32 = [0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(red(&to_bgra(&rgb32, 2, 2, false, Pixels::Rgb32).unwrap()));
        let same = |a: &[u8], b| to_bgra(a, 2, 2, true, b).unwrap().bgra;
        let i420 = same(&[81, 81, 81, 81, 90, 240], Pixels::I420);
        assert_eq!(i420, same(&[81, 81, 81, 81, 90, 240], Pixels::Nv12));
        // Une image plus courte qu'annoncé est refusée.
        for p in [Pixels::Nv12, Pixels::I420, Pixels::Yuy2, Pixels::Rgb32] {
            assert!(to_bgra(&[0; 5], 2, 2, true, p).is_none());
        }
        assert!(to_bgra(&[0; 5], 2, 2, true, Pixels::Jpeg).is_none());
    }

    #[test]
    fn nv12_colors_and_padding() {
        // 2 × 2 dans des lignes de 4 octets : blanc en haut, noir en bas.
        let data = [235, 235, 0, 0, 16, 16, 0, 0, 128, 128, 0, 0];
        let out = nv12_to_bgra(&data, 2, 2, 4).unwrap();
        assert_eq!(&out[..4], [255, 255, 255, 255]);
        assert_eq!(&out[8..12], [0, 0, 0, 255]);
        // Rouge pur.
        let out = nv12_to_bgra(&[81, 81, 81, 81, 90, 240], 2, 2, 2).unwrap();
        assert!(out[2] > 250 && out[0] < 5 && out[1] < 5, "{out:?}");
        assert!(nv12_to_bgra(&data[..6], 2, 2, 4).is_none());
        assert!(nv12_to_bgra(&data, 8, 2, 4).is_none());
    }

    #[test]
    fn the_best_format_is_smooth_and_close_to_720p() {
        let best = |list: &[(u32, u32, f32)]| {
            *list
                .iter()
                .min_by_key(|(w, h, f)| format_rank(*w, *h, *f))
                .unwrap()
        };
        let all = [
            (640, 480, 30.0),
            (1280, 720, 10.0),
            (1280, 720, 30.0),
            (1920, 1080, 30.0),
        ];
        assert_eq!(best(&all), (1280, 720, 30.0));
        assert_eq!(best(&all[..2]), (640, 480, 30.0));
        assert_eq!(best(&all[1..2]), (1280, 720, 10.0));
    }

    #[test]
    fn a_camera_reopens_only_once_it_is_off() {
        let first = open(43).unwrap();
        assert!(first.wait(0).is_err());
        drop(first);
        // Le fil d'avant n'a pas fini de l'éteindre.
        let busy = Arc::new(Mutex::new(()));
        let filming = busy.lock().unwrap();
        let old = (Weak::new(), busy.clone());
        OPEN.lock().unwrap().get_or_insert_default().insert(43, old);
        let again = open(43).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert!(again.error().is_none());
        drop(filming);
        assert!(again.wait(0).is_err());
        assert!(again.error().is_some());
    }

    #[test]
    fn a_missing_camera_says_so() {
        let feed = open(42).unwrap();
        assert!(feed.wait(0).is_err());
        assert!(feed.error().is_some());
    }
}

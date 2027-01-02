//! Partage d'écran : capture, encodage, et décodage côté spectateur.
//!
//! Les images partent en H.264 (voir `h264`) dès que tous ceux qui regardent
//! savent le lire. Sinon, en JPEG : seules les tuiles qui ont changé depuis
//! l'image précédente sont renvoyées. Un bureau immobile ne coûte presque rien ;
//! une vidéo en plein écran coûte dix fois plus cher qu'en H.264.

use crate::camera::{self, Feed};
use crate::h264;
use anyhow::{Result, anyhow, bail};
use fast_image_resize as fir;
use std::borrow::Cow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use zogmate_proto::{CameraPane, ChannelId, Reach, ScreenFrame, ScreenRect};

/// Image capturée, en BGRA 8 bits (ordre natif de Windows et de X11).
#[derive(Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    /// Les proportions sous lesquelles elle est vue, si l'écran l'étire (jeu en
    /// 4/3 étiré).
    pub shape: Option<(u32, u32)>,
}

/// Ce qui est partagé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// Un écran entier (0 = écran principal).
    #[default]
    Primary,
    Screen(u32),
    /// Une seule fenêtre, désignée par son identifiant système.
    Window(u64),
    /// Une webcam, désignée par `camera::list`.
    Camera(u64),
    /// Les images que donne l'application qui nous porte (voir `fed`).
    Fed,
    /// Mire animée (tests).
    Pattern,
}

/// Webcam jointe à un écran ou à une fenêtre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CameraOptions {
    pub id: u64,
    pub place: CameraPlace,
    pub size: CameraSize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraPlace {
    TopLeft,
    TopRight,
    BottomLeft,
    #[default]
    BottomRight,
    /// À part : chacun la place où il veut, ou la masque.
    Apart,
    /// Là où je l'ai glissée : sa part, en dix-millièmes, de la place qui reste en
    /// largeur et en hauteur. Elle ne sort donc jamais de l'image.
    Free(u16, u16),
}

impl CameraPlace {
    const WHOLE: f32 = 10_000.0;

    /// Son coin en haut à gauche, dans une image qui lui laisse `room` en largeur
    /// et en hauteur. `gap` : la marge des coins.
    pub fn spot(self, room: (f32, f32), gap: f32) -> (f32, f32) {
        let (w, h) = (room.0.max(0.0), room.1.max(0.0));
        let (left, top) = (gap.min(w), gap.min(h));
        match self {
            Self::TopLeft => (left, top),
            Self::TopRight => (w - left, top),
            Self::BottomLeft => (left, h - top),
            Self::BottomRight | Self::Apart => (w - left, h - top),
            Self::Free(x, y) => {
                let part = |v: u16| (v as f32 / Self::WHOLE).min(1.0);
                (w * part(x), h * part(y))
            }
        }
    }

    /// La place libre qui met ce coin en `at`, ou au plus près.
    pub fn free(at: (f32, f32), room: (f32, f32)) -> Self {
        let part = |v: f32, room: f32| {
            let share = if room > 0.0 { v / room } else { 0.0 };
            (share.clamp(0.0, 1.0) * Self::WHOLE).round() as u16
        };
        Self::Free(part(at.0, room.0), part(at.1, room.1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CameraSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl CameraSize {
    /// Part de la largeur de l'écran, une fois superposée.
    pub fn part(self) -> f32 {
        match self {
            Self::Small => 0.15,
            Self::Medium => 0.22,
            Self::Large => 0.32,
        }
    }

    /// Hauteur envoyée quand elle est à part.
    fn height(self) -> u32 {
        match self {
            Self::Small => 240,
            Self::Medium => 360,
            Self::Large => 540,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShareOptions {
    pub source: Source,
    /// Partager aussi le son (tout l'ordinateur pour un écran, l'application
    /// seule pour une fenêtre).
    pub audio: bool,
    /// Tout le son de l'ordinateur, même pour une fenêtre.
    pub all_sound: bool,
    /// Hauteur maximale envoyée (0 = résolution native).
    pub max_height: u32,
    /// Mode étiré : une image plus étroite que le 16/9 est élargie, sans bandes.
    pub stretch: bool,
    pub fps: u32,
    /// Qualité JPEG (1-100).
    pub quality: u8,
    pub camera: Option<CameraOptions>,
    /// À qui le montrer, et le canal où ce choix a été fait. Rien : le serveur
    /// ne connaît pas ce choix.
    pub reach: Option<(Reach, ChannelId)>,
}

impl ShareOptions {
    pub fn place_camera(&mut self, place: CameraPlace) {
        if let Some(camera) = &mut self.camera {
            camera.place = place;
        }
    }

    /// Les proportions du mode étiré, si cette image en a besoin. Une webcam ou
    /// une fenêtre plus haute que large gardent les leurs.
    fn widened(&self, w: u32, h: u32) -> Option<(u32, u32)> {
        let camera = matches!(self.source, Source::Camera(_));
        (self.stretch && !camera && w > h && w * 9 < h * 16).then_some((16, 9))
    }
}

impl Default for ShareOptions {
    fn default() -> Self {
        Self {
            source: Source::Primary,
            audio: false,
            all_sound: false,
            max_height: 1080,
            stretch: false,
            fps: 15,
            quality: 70,
            camera: None,
            reach: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Sources disponibles
// ---------------------------------------------------------------------------

/// Un écran ou une fenêtre que l'on peut partager.
pub struct SourceInfo {
    pub source: Source,
    pub title: String,
    /// Précision affichée sous le titre (taille de l'écran, nom du programme).
    pub detail: String,
    /// Processus propriétaire d'une fenêtre (0 pour un écran).
    pub pid: u32,
    /// Fenêtre réduite : son image ne viendra qu'à son retour. Un jeu en plein
    /// écran exclusif se réduit dès qu'on passe à Zogmate.
    pub minimized: bool,
    /// Vignette de ce qui serait partagé.
    pub thumb: Option<Frame>,
}

/// Écrans puis fenêtres partageables, avec une vignette de chacun.
/// Peut prendre quelques dixièmes de seconde : à appeler hors de l'interface.
pub fn list_sources() -> Vec<SourceInfo> {
    let mut list = platform::list();
    for s in list.iter_mut().filter(|s| !s.minimized) {
        s.thumb = Capturer::new(s.source)
            .and_then(|mut c| c.frame())
            .ok()
            .map(|f| thumbnail(&f, 320));
    }
    // Une fenêtre dont on ne peut pas obtenir d'image ne se partage pas.
    list.retain(|s| s.thumb.is_some() || s.minimized || !matches!(s.source, Source::Window(_)));
    list
}

/// Processus à écouter pour le son d'une fenêtre partagée.
pub fn source_pid(source: Source) -> Option<u32> {
    match source {
        Source::Window(id) => platform::window_pid(id),
        _ => None,
    }
}

/// Réduction rapide (sans filtrage) à `max_w` pixels de large au plus.
pub fn thumbnail(f: &Frame, max_w: u32) -> Frame {
    let step = f.width.div_ceil(max_w.max(1)).max(1) as usize;
    let (fw, fh) = (f.width as usize, f.height as usize);
    let (w, h) = ((fw / step).max(1), (fh / step).max(1));
    let mut bgra = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = (y * step).min(fh - 1) * fw;
        for x in 0..w {
            let s = (row + (x * step).min(fw - 1)) * 4;
            bgra.extend_from_slice(&[f.bgra[s], f.bgra[s + 1], f.bgra[s + 2], 255]);
        }
    }
    Frame {
        width: w as u32,
        height: h as u32,
        bgra,
        shape: f.shape,
    }
}

// ---------------------------------------------------------------------------
// Capture
// ---------------------------------------------------------------------------

/// La source partagée a disparu pour de bon : inutile de réessayer.
#[derive(Debug)]
pub struct Gone(&'static str);

impl std::fmt::Display for Gone {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Gone {}

/// Empêche l'ordinateur de se mettre en veille tant que ce thread existe :
/// jouer à la manette ou montrer un film ne compte pas comme une activité, et
/// la veille coupe la connexion.
pub fn stay_awake() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Power::*;
        // SAFETY : ne touche que ce thread ; Windows l'oublie quand il finit.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED)
        };
    }
}

/// Ce que coûte chaque image de mon partage, en moyenne, pour le rapport.
#[derive(Clone, Copy, Default)]
pub struct Cost {
    /// Taille de l'image capturée.
    pub size: (u32, u32),
    /// Copiée par la carte graphique, plutôt que par GDI.
    pub gpu: bool,
    /// Millisecondes passées à capturer, puis à encoder.
    pub capture: f64,
    pub encode: f64,
}

static COST: std::sync::Mutex<Cost> = std::sync::Mutex::new(Cost {
    size: (0, 0),
    gpu: false,
    capture: 0.0,
    encode: 0.0,
});

/// Les dernières images pèsent le plus. La première donne le départ.
fn blend(mean: &mut f64, spent: Duration) {
    let ms = spent.as_secs_f64() * 1e3;
    *mean = if *mean == 0.0 {
        ms
    } else {
        *mean * 0.95 + ms * 0.05
    };
}

pub fn cost() -> Cost {
    *COST.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un partage commence, ou change de source.
pub(crate) fn forget_cost() {
    *COST.lock().unwrap_or_else(|e| e.into_inner()) = Cost::default();
}

pub(crate) fn captured(frame: &Frame, gpu: bool, spent: Duration) {
    let mut cost = COST.lock().unwrap_or_else(|e| e.into_inner());
    (cost.size, cost.gpu) = ((frame.width, frame.height), gpu);
    blend(&mut cost.capture, spent);
}

pub(crate) fn encoded(spent: Duration) {
    blend(
        &mut COST.lock().unwrap_or_else(|e| e.into_inner()).encode,
        spent,
    );
}

pub enum Capturer {
    Native(Box<platform::Native>),
    /// Le flux, sa webcam, et la dernière image vue.
    Camera(Arc<Feed>, u64, u64),
    /// La dernière image vue.
    Fed(u64),
    Pattern {
        t: u32,
    },
}

impl Capturer {
    pub fn new(source: Source) -> Result<Self> {
        match source {
            Source::Pattern => Ok(Self::Pattern { t: 0 }),
            Source::Camera(id) => Ok(Self::Camera(camera::open(id)?, id, 0)),
            Source::Fed => Ok(Self::Fed(0)),
            other => Ok(Self::Native(Box::new(platform::Native::new(other)?))),
        }
    }

    /// La carte graphique copie-t-elle l'écran en ce moment ?
    pub fn by_gpu(&self) -> bool {
        #[cfg(windows)]
        if let Self::Native(n) = self {
            return n.by_gpu();
        }
        false
    }

    /// Repart de zéro sur la même source, après un échec.
    pub fn reopen(&mut self) -> Result<()> {
        match self {
            Self::Native(n) => n.reopen()?,
            Self::Camera(feed, id, seen) => {
                *feed = camera::open(*id)?;
                *seen = 0;
            }
            Self::Fed(_) | Self::Pattern { .. } => {}
        }
        Ok(())
    }

    /// Combien de temps attendre qu'elle remarche. `None` : tant que dure le
    /// partage (session verrouillée, demande d'administrateur…).
    pub fn patience(&self) -> Option<Duration> {
        matches!(self, Self::Camera(..) | Self::Fed(_)).then_some(Duration::from_secs(20))
    }

    pub fn frame(&mut self) -> Result<Frame> {
        match self {
            Self::Native(n) => n.frame(),
            Self::Camera(feed, _, seen) => {
                let (at, frame) = feed.wait(*seen)?;
                *seen = at;
                Ok((*frame).clone())
            }
            Self::Fed(seen) => {
                let (at, frame) = crate::fed::wait(*seen)?;
                *seen = at;
                Ok((*frame).clone())
            }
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
        shape: None,
    }
}

#[cfg(windows)]
mod platform {
    use super::{Frame, Gone, Source, SourceInfo};
    use crate::duplicate::Duplicate;
    use crate::{front, panel};
    use anyhow::{Context, Result, bail};
    use std::ptr::null_mut;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM, POINT, RECT};
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::Storage::Xps::{PW_CLIENTONLY, PrintWindow};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Demande à PrintWindow le contenu réellement affiché (fenêtres
    /// accélérées par la carte graphique : navigateurs, jeux fenêtrés…).
    const PW_RENDERFULLCONTENT: u32 = 2;

    /// Nom que Windows donne à un écran (« \\\\.\\DISPLAY1 »).
    type ScreenName = [u16; 32];

    /// Écrans, le principal d'abord puis de gauche à droite.
    fn monitors() -> Vec<(RECT, ScreenName)> {
        unsafe extern "system" fn each(
            monitor: HMONITOR,
            _dc: HDC,
            _rect: *mut RECT,
            out: LPARAM,
        ) -> BOOL {
            unsafe {
                let out = &mut *(out as *mut Vec<(bool, RECT, ScreenName)>);
                let mut info: MONITORINFOEXW = std::mem::zeroed();
                info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
                if GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO) != 0 {
                    let (name, info) = (info.szDevice, info.monitorInfo);
                    // MONITORINFOF_PRIMARY
                    out.push((info.dwFlags & 1 != 0, info.rcMonitor, name));
                }
            }
            1
        }
        let mut found: Vec<(bool, RECT, ScreenName)> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                std::ptr::null(),
                Some(each),
                &mut found as *mut _ as LPARAM,
            );
        }
        found.sort_by_key(|(primary, r, _)| (!*primary, r.left, r.top));
        found.into_iter().map(|(_, r, name)| (r, name)).collect()
    }

    fn window_title(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn owner(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        pid
    }

    fn class_name(hwnd: HWND) -> String {
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
        String::from_utf16_lossy(&name[..len.max(0) as usize])
    }

    /// Programme à qui appartient une fenêtre. Celles des applications du
    /// Microsoft Store sont tenues par Windows (« ApplicationFrameHost ») : le
    /// vrai programme, celui qui joue le son, est dans la fenêtre du dedans.
    fn pid_of(hwnd: HWND) -> u32 {
        unsafe extern "system" fn each(child: HWND, out: LPARAM) -> BOOL {
            let (frame, found) = unsafe { &mut *(out as *mut (u32, u32)) };
            let pid = owner(child);
            if pid != *frame && class_name(child) == "Windows.UI.Core.CoreWindow" {
                *found = pid;
                return 0;
            }
            1
        }
        let pid = owner(hwnd);
        if class_name(hwnd) != "ApplicationFrameWindow" {
            return pid;
        }
        let mut search = (pid, pid);
        unsafe { EnumChildWindows(hwnd, Some(each), &mut search as *mut _ as LPARAM) };
        search.1
    }

    /// Nom du programme (sans dossier ni « .exe »).
    fn process_name(pid: u32) -> String {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return String::new();
            }
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(h);
            if ok == 0 {
                return String::new();
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            let file = path.rsplit(['\\', '/']).next().unwrap_or("");
            file.strip_suffix(".exe")
                .or_else(|| file.strip_suffix(".EXE"))
                .unwrap_or(file)
                .to_string()
        }
    }

    fn client_size(hwnd: HWND) -> (i32, i32) {
        let mut r: RECT = unsafe { std::mem::zeroed() };
        unsafe { GetClientRect(hwnd, &mut r) };
        (r.right - r.left, r.bottom - r.top)
    }

    /// Taille d'une fenêtre réduite, une fois rouverte.
    fn restored_size(hwnd: HWND) -> (i32, i32) {
        let mut place: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
        place.length = std::mem::size_of::<WINDOWPLACEMENT>() as u32;
        unsafe { GetWindowPlacement(hwnd, &mut place) };
        let r = place.rcNormalPosition;
        (r.right - r.left, r.bottom - r.top)
    }

    /// Fenêtres que l'on proposerait dans la barre des tâches, même réduites.
    fn windows() -> Vec<HWND> {
        unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
            unsafe {
                let out = &mut *(out as *mut Vec<HWND>);
                if IsWindowVisible(hwnd) == 0 {
                    return 1;
                }
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                if ex & WS_EX_TOOLWINDOW != 0 {
                    return 1;
                }
                if !GetWindow(hwnd, GW_OWNER).is_null() && ex & WS_EX_APPWINDOW == 0 {
                    return 1;
                }
                let mut cloaked = 0u32;
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAKED as u32,
                    &mut cloaked as *mut u32 as *mut _,
                    4,
                );
                if cloaked != 0 {
                    return 1;
                }
                out.push(hwnd);
            }
            1
        }
        let mut found: Vec<HWND> = Vec::new();
        unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
        found
    }

    /// Toutes les fenêtres d'un programme, même cachées ou réduites.
    fn windows_of(pid: u32) -> Vec<HWND> {
        unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
            let (pid, found) = unsafe { &mut *(out as *mut (u32, Vec<HWND>)) };
            if owner(hwnd) == *pid {
                found.push(hwnd);
            }
            1
        }
        let mut search = (pid, Vec::new());
        unsafe { EnumWindows(Some(each), &mut search as *mut _ as LPARAM) };
        search.1
    }

    /// Un jeu qui passe en plein écran ou change de définition ferme souvent
    /// sa fenêtre pour en ouvrir une autre : on attend celle-ci ce temps-là.
    const REPLACED: Duration = Duration::from_secs(5);

    /// De quoi reconnaître la fenêtre qui remplace celle qu'on partage.
    struct Kin {
        pid: u32,
        class: String,
        title: String,
        /// Les fenêtres que ce programme avait déjà : aucune n'a été choisie
        /// par celui qui partage, on ne doit jamais passer à l'une d'elles.
        others: Vec<HWND>,
        looked: Instant,
        /// Depuis quand la fenêtre a disparu.
        lost: Option<Instant>,
    }

    impl Kin {
        fn of(hwnd: HWND) -> Self {
            let pid = owner(hwnd);
            Self {
                pid,
                class: class_name(hwnd),
                title: window_title(hwnd),
                others: windows_of(pid),
                looked: Instant::now(),
                lost: None,
            }
        }

        fn successor(&self) -> Option<HWND> {
            windows().into_iter().find(|&w| {
                owner(w) == self.pid
                    && !self.others.contains(&w)
                    && class_name(w) == self.class
                    && window_title(w) == self.title
            })
        }
    }

    pub fn list() -> Vec<SourceInfo> {
        let mut out = Vec::new();
        let screens = monitors();
        for (i, (r, _)) in screens.iter().enumerate() {
            out.push(SourceInfo {
                source: Source::Screen(i as u32),
                title: if screens.len() == 1 {
                    "Écran entier".to_string()
                } else {
                    format!("Écran {}", i + 1)
                },
                detail: format!(
                    "{} × {}{}",
                    r.right - r.left,
                    r.bottom - r.top,
                    if i == 0 && screens.len() > 1 {
                        " · principal"
                    } else {
                        ""
                    }
                ),
                pid: 0,
                minimized: false,
                thumb: None,
            });
        }
        let me = std::process::id();
        for hwnd in windows() {
            let pid = pid_of(hwnd);
            let title = window_title(hwnd);
            let minimized = unsafe { IsIconic(hwnd) } != 0;
            let (w, h) = if minimized {
                restored_size(hwnd)
            } else {
                client_size(hwnd)
            };
            if pid == me || title.is_empty() || title == "Program Manager" || w < 32 || h < 32 {
                continue;
            }
            out.push(SourceInfo {
                source: Source::Window(hwnd as usize as u64),
                title,
                detail: process_name(pid),
                pid,
                minimized,
                thumb: None,
            });
        }
        // Ce qui est à l'écran d'abord.
        out.sort_by_key(|s| s.minimized);
        out
    }

    pub fn window_pid(id: u64) -> Option<u32> {
        let hwnd = id as usize as HWND;
        if unsafe { IsWindow(hwnd) } == 0 {
            return None;
        }
        Some(pid_of(hwnd)).filter(|p| *p != 0)
    }

    /// Image en mémoire dans laquelle GDI dessine.
    struct Surface {
        dc: HDC,
        bitmap: HBITMAP,
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    impl Surface {
        fn new(screen_dc: HDC, w: i32, h: i32) -> Result<Self> {
            unsafe {
                let dc = CreateCompatibleDC(screen_dc);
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
                if bitmap.is_null() || bits.is_null() || dc.is_null() {
                    if !bitmap.is_null() {
                        DeleteObject(bitmap as HGDIOBJ);
                    }
                    if !dc.is_null() {
                        DeleteDC(dc);
                    }
                    bail!("impossible de préparer la capture d'écran");
                }
                SelectObject(dc, bitmap as HGDIOBJ);
                Ok(Self {
                    dc,
                    bitmap,
                    bits: bits as *mut u8,
                    w,
                    h,
                })
            }
        }

        /// Les pixels, une fois que GDI a fini de dessiner.
        fn pixels(&mut self) -> &mut [u8] {
            let len = (self.w * self.h * 4) as usize;
            unsafe {
                GdiFlush();
                std::slice::from_raw_parts_mut(self.bits, len)
            }
        }

        fn frame(&self, shape: Option<(u32, u32)>) -> Frame {
            let len = (self.w * self.h * 4) as usize;
            let bgra = unsafe { std::slice::from_raw_parts(self.bits, len).to_vec() };
            Frame {
                width: self.w as u32,
                height: self.h as u32,
                bgra,
                shape,
            }
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                DeleteDC(self.dc);
                DeleteObject(self.bitmap as HGDIOBJ);
            }
        }
    }

    /// Capture par GDI (aucune dépendance, fonctionne sur toutes les versions
    /// de Windows) : un écran par BitBlt, une fenêtre par PrintWindow, ce qui
    /// la capture même recouverte par une autre. Un jeu en plein écran exclusif
    /// leur échappe : son écran est alors copié par la carte graphique.
    pub struct Native {
        /// Fenêtre partagée, ou nul pour un écran.
        hwnd: HWND,
        /// Coin haut gauche de l'écran partagé dans le bureau.
        origin: (i32, i32),
        /// L'écran partagé, pour retrouver le même après un échec.
        screen: Option<ScreenName>,
        kin: Option<Kin>,
        screen_dc: HDC,
        surface: Surface,
        /// Dernière image d'une fenêtre (réutilisée quand elle est réduite).
        last: Option<Frame>,
        /// Taille de l'écran partagé pour GDI, et quand on l'a demandée.
        size: (i32, i32),
        sized: Instant,
        gpu: Gpu,
        /// Comment l'écran montre une image de cette taille.
        shape: Option<Shape>,
    }

    /// Entre deux essais de copie par la carte graphique, ou deux questions à
    /// Windows sur le plein écran.
    const AGAIN: Duration = Duration::from_millis(500);

    /// Entre deux questions à Windows sur la forme de l'écran, tant que la
    /// définition ne change pas.
    const SHAPE_AGAIN: Duration = Duration::from_secs(3);

    /// Réponse de `panel::shape`, et pour quoi elle vaut.
    struct Shape {
        at: Instant,
        screen: ScreenName,
        size: (i32, i32),
        seen: Option<(u32, u32)>,
    }

    /// Copie de l'écran par la carte graphique, seulement quand GDI ne voit rien.
    #[derive(Default)]
    struct Gpu {
        copy: Option<Duplicate>,
        /// Dernier refus.
        refused: Option<Instant>,
        /// GDI a déjà donné une image, et la dernière était toute noire.
        tried: bool,
        dark: bool,
        /// Un jeu a l'écran pour lui seul, et quand on l'a demandé.
        exclusive: Option<(Instant, bool)>,
    }

    impl Gpu {
        /// La première image vient toujours de GDI : une vignette s'en contente,
        /// et un écran ne se copie qu'une fois à la fois.
        fn needed(&mut self) -> bool {
            if !self.tried {
                return false;
            }
            if self.exclusive.is_none_or(|(at, _)| at.elapsed() > AGAIN) {
                self.exclusive = Some((Instant::now(), front::exclusive()));
            }
            self.copy.is_some() || self.dark || self.exclusive.is_some_and(|(_, on)| on)
        }

        fn saw(&mut self, bgra: &[u8]) {
            self.tried = true;
            self.dark = is_black(bgra);
        }

        /// L'image de cet écran est prête : sa taille et sa place.
        fn image(&mut self, name: &ScreenName) -> Option<((i32, i32), (i32, i32))> {
            if self.copy.as_ref().is_some_and(|c| c.name != *name) {
                self.copy = None;
            }
            // Un changement de définition oblige à rouvrir : une fois suffit.
            for _ in 0..2 {
                let fresh = self.copy.is_none();
                if fresh {
                    if self.refused.is_some_and(|at| at.elapsed() < AGAIN) {
                        return None;
                    }
                    match Duplicate::open(*name) {
                        Ok(copy) => {
                            tracing::info!("écran copié par la carte graphique");
                            self.copy = Some(copy);
                        }
                        Err(e) => {
                            if self.refused.is_none() {
                                tracing::warn!("copie par la carte graphique refusée : {e:#}");
                            }
                            self.refused = Some(Instant::now());
                            return None;
                        }
                    }
                }
                let copy = self.copy.as_mut()?;
                match copy.refresh() {
                    Ok(size) => return size.map(|(w, h)| ((w as i32, h as i32), copy.origin)),
                    Err(e) => {
                        tracing::debug!("copie de l'écran à rouvrir : {e:#}");
                        self.copy = None;
                        // Rouvrir coûte beaucoup de mémoire : pas à chaque image.
                        if fresh {
                            self.refused = Some(Instant::now());
                            return None;
                        }
                    }
                }
            }
            None
        }
    }

    /// Image noire en attendant qu'une fenêtre réduite revienne.
    fn waiting((w, h): (i32, i32)) -> Frame {
        let (width, height) = if w < 32 || h < 32 {
            (1280, 720)
        } else {
            (w as u32, h as u32)
        };
        Frame {
            width,
            height,
            bgra: [0, 0, 0, 255].repeat((width * height) as usize),
            shape: None,
        }
    }

    /// Image toute noire, jugée sur quelques milliers de points.
    fn is_black(bgra: &[u8]) -> bool {
        let pixels = bgra.as_chunks::<4>().0;
        let step = (pixels.len() / 5000).max(1) | 1;
        pixels.iter().step_by(step).all(|p| p[..3] == [0; 3])
    }

    /// L'écran que cette fenêtre remplit, si elle est devant : une image de
    /// l'écran ne montre alors rien d'autre qu'elle.
    fn screen_filled_by(hwnd: HWND) -> Option<ScreenName> {
        if unsafe { GetForegroundWindow() } != hwnd {
            return None;
        }
        screen_covered_by(hwnd)
    }

    /// L'écran que cette fenêtre remplit, même si une autre est devant.
    fn screen_covered_by(hwnd: HWND) -> Option<ScreenName> {
        unsafe {
            if !front::covers_screen(hwnd) {
                return None;
            }
            let mut info: MONITORINFOEXW = std::mem::zeroed();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            (GetMonitorInfoW(monitor, &mut info as *mut _ as *mut MONITORINFO) != 0)
                .then_some(info.szDevice)
        }
    }

    // Les handles GDI ne sont utilisés que par le thread de capture.
    unsafe impl Send for Native {}

    impl Native {
        pub fn new(source: Source) -> Result<Self> {
            let mut screen = None;
            let (hwnd, origin, w, h) = match source {
                Source::Window(id) => {
                    let hwnd = id as usize as HWND;
                    if unsafe { IsWindow(hwnd) } == 0 {
                        bail!(Gone("cette fenêtre n'existe plus"));
                    }
                    let (w, h) = client_size(hwnd);
                    (hwnd, (0, 0), w.max(2), h.max(2))
                }
                other => {
                    let screens = monitors();
                    let index = match other {
                        Source::Screen(i) => i as usize,
                        _ => 0,
                    };
                    match screens.get(index).or(screens.first()) {
                        Some((r, name)) => {
                            screen = Some(*name);
                            (
                                null_mut(),
                                (r.left, r.top),
                                r.right - r.left,
                                r.bottom - r.top,
                            )
                        }
                        None => unsafe {
                            (
                                null_mut(),
                                (0, 0),
                                GetSystemMetrics(SM_CXSCREEN),
                                GetSystemMetrics(SM_CYSCREEN),
                            )
                        },
                    }
                }
            };
            Self::open(hwnd, origin, screen, w, h)
        }

        fn open(
            hwnd: HWND,
            origin: (i32, i32),
            screen: Option<ScreenName>,
            w: i32,
            h: i32,
        ) -> Result<Self> {
            if w <= 0 || h <= 0 {
                bail!("taille d'écran inconnue");
            }
            unsafe {
                let screen_dc = GetDC(null_mut());
                if screen_dc.is_null() {
                    bail!("accès à l'écran refusé");
                }
                match Surface::new(screen_dc, w, h) {
                    Ok(surface) => Ok(Self {
                        hwnd,
                        origin,
                        screen,
                        kin: (!hwnd.is_null()).then(|| Kin::of(hwnd)),
                        screen_dc,
                        surface,
                        last: None,
                        size: (w, h),
                        sized: Instant::now(),
                        gpu: Gpu::default(),
                        shape: None,
                    }),
                    Err(e) => {
                        ReleaseDC(null_mut(), screen_dc);
                        Err(e)
                    }
                }
            }
        }

        pub fn by_gpu(&self) -> bool {
            self.gpu.copy.is_some()
        }

        /// Rouvre la même fenêtre ou le même écran, jamais un autre.
        pub fn reopen(&mut self) -> Result<()> {
            let mut new = if !self.hwnd.is_null() {
                Self::new(Source::Window(self.hwnd as usize as u64))?
            } else if let Some(name) = self.screen {
                let (r, _) = monitors()
                    .into_iter()
                    .find(|(_, n)| *n == name)
                    .context("l'écran partagé n'est plus branché")?;
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                Self::open(null_mut(), (r.left, r.top), self.screen, w, h)?
            } else {
                Self::new(Source::Primary)?
            };
            new.last = self.last.take();
            *self = new;
            Ok(())
        }

        pub fn frame(&mut self) -> Result<Frame> {
            if self.hwnd.is_null() {
                self.screen_frame()
            } else {
                self.window_frame()
            }
        }

        /// Les proportions à donner à l'image de la surface, qui remplit cet
        /// écran, s'il l'étire.
        fn shape(&mut self, screen: &ScreenName) -> Option<(u32, u32)> {
            let size = (self.surface.w, self.surface.h);
            if let Some(s) = &self.shape
                && s.screen == *screen
                && s.size == size
                && s.at.elapsed() < SHAPE_AGAIN
            {
                return s.seen;
            }
            let seen = panel::shape(screen, (size.0 as u32, size.1 as u32));
            self.shape = Some(Shape {
                at: Instant::now(),
                screen: *screen,
                size,
                seen,
            });
            seen
        }

        /// Met dans la surface l'image de cet écran vue par la carte graphique,
        /// avec le curseur. Faux : il faut s'en passer cette fois.
        fn draw_gpu(&mut self, name: &ScreenName) -> bool {
            let Some(((w, h), origin)) = self.gpu.image(name) else {
                return false;
            };
            if (w, h) != (self.surface.w, self.surface.h) {
                match Surface::new(self.screen_dc, w, h) {
                    Ok(surface) => self.surface = surface,
                    Err(_) => return false,
                }
            }
            let Some(copy) = &self.gpu.copy else {
                return false;
            };
            if let Err(e) = copy.read(self.surface.pixels()) {
                tracing::debug!("copie de l'écran illisible : {e:#}");
                self.gpu.copy = None;
                return false;
            }
            unsafe {
                self.draw_cursor(origin);
                GdiFlush();
            }
            true
        }

        fn screen_frame(&mut self) -> Result<Frame> {
            if let Some(name) = self.screen
                && self.gpu.needed()
                && self.draw_gpu(&name)
            {
                let shape = self.shape(&name);
                return Ok(self.surface.frame(shape));
            }
            // Un jeu change la définition de l'écran sans prévenir : garder
            // l'ancienne laisserait du noir autour de l'image.
            if let Some(name) = self.screen
                && self.sized.elapsed() > AGAIN
            {
                self.sized = Instant::now();
                if let Some((r, _)) = monitors().into_iter().find(|(_, n)| *n == name) {
                    self.origin = (r.left, r.top);
                    self.size = (r.right - r.left, r.bottom - r.top);
                }
            }
            if self.size != (self.surface.w, self.surface.h) {
                self.surface = Surface::new(self.screen_dc, self.size.0, self.size.1)?;
            }
            // Sans CAPTUREBLT : Windows cacherait le vrai curseur à chaque image,
            // et il clignoterait chez qui partage. Les fenêtres transparentes
            // sont là quand même, le bureau étant toujours composé.
            unsafe {
                if BitBlt(
                    self.surface.dc,
                    0,
                    0,
                    self.surface.w,
                    self.surface.h,
                    self.screen_dc,
                    self.origin.0,
                    self.origin.1,
                    SRCCOPY,
                ) == 0
                {
                    bail!("la capture d'écran a échoué");
                }
                self.gpu.saw(self.surface.pixels());
                self.draw_cursor(self.origin);
                GdiFlush();
            }
            let shape = self.screen.and_then(|name| self.shape(&name));
            Ok(self.surface.frame(shape))
        }

        fn window_frame(&mut self) -> Result<Frame> {
            if let Some(kin) = &mut self.kin {
                // Windows peut redonner le même numéro à une autre fenêtre.
                if unsafe { IsWindow(self.hwnd) } == 0 || owner(self.hwnd) != kin.pid {
                    let lost = *kin.lost.get_or_insert_with(Instant::now);
                    match (kin.successor(), &self.last) {
                        (Some(hwnd), _) => {
                            tracing::info!("la fenêtre partagée a été remplacée");
                            self.hwnd = hwnd;
                            *kin = Kin::of(hwnd);
                        }
                        (None, Some(last)) if lost.elapsed() < REPLACED => {
                            return Ok(last.clone());
                        }
                        _ => bail!(Gone("la fenêtre partagée a été fermée")),
                    }
                } else if kin.looked.elapsed() > Duration::from_secs(1) {
                    *kin = Kin::of(self.hwnd);
                }
            }
            match screen_filled_by(self.hwnd) {
                Some(name) => {
                    if self.gpu.needed()
                        && self.draw_gpu(&name)
                        // Toujours devant : rien d'autre n'a pu se glisser
                        // dans l'image.
                        && screen_filled_by(self.hwnd).is_some()
                    {
                        let shape = self.shape(&name);
                        let frame = self.surface.frame(shape);
                        self.last = Some(frame.clone());
                        return Ok(frame);
                    }
                }
                None => self.gpu.copy = None,
            }
            unsafe {
                let (w, h) = client_size(self.hwnd);
                // Fenêtre réduite dans la barre des tâches : on garde la
                // dernière image, comme une pause.
                if IsIconic(self.hwnd) != 0 || w < 2 || h < 2 {
                    return Ok(match &self.last {
                        Some(f) => f.clone(),
                        None => waiting(restored_size(self.hwnd)),
                    });
                }
                if (w, h) != (self.surface.w, self.surface.h) {
                    self.surface = Surface::new(self.screen_dc, w, h)?;
                }
                if PrintWindow(
                    self.hwnd,
                    self.surface.dc,
                    PW_CLIENTONLY | PW_RENDERFULLCONTENT,
                ) == 0
                {
                    // Très anciennes versions de Windows : copie directe de
                    // ce que la fenêtre affiche à l'écran.
                    let dc = GetDC(self.hwnd);
                    let ok = !dc.is_null()
                        && BitBlt(self.surface.dc, 0, 0, w, h, dc, 0, 0, SRCCOPY) != 0;
                    if !dc.is_null() {
                        ReleaseDC(self.hwnd, dc);
                    }
                    if !ok {
                        bail!("la capture de la fenêtre a échoué");
                    }
                }
                self.gpu.saw(self.surface.pixels());
                // Le curseur n'apparaît que s'il survole cette fenêtre.
                let mut pos: POINT = std::mem::zeroed();
                if GetCursorPos(&mut pos) != 0 {
                    let root = GetAncestor(self.hwnd, GA_ROOT);
                    let under = GetAncestor(WindowFromPoint(pos), GA_ROOT);
                    if !root.is_null() && root == under {
                        let mut corner = POINT { x: 0, y: 0 };
                        ClientToScreen(self.hwnd, &mut corner);
                        self.draw_cursor((corner.x, corner.y));
                    }
                }
                GdiFlush();
            }
            let shape = screen_covered_by(self.hwnd).and_then(|name| self.shape(&name));
            let frame = self.surface.frame(shape);
            self.last = Some(frame.clone());
            Ok(frame)
        }

        /// BitBlt et PrintWindow ne copient pas le curseur : on le dessine
        /// par-dessus. `origin` = position à l'écran du coin de l'image.
        unsafe fn draw_cursor(&self, origin: (i32, i32)) {
            unsafe {
                let mut ci: CURSORINFO = std::mem::zeroed();
                ci.cbSize = std::mem::size_of::<CURSORINFO>() as u32;
                if GetCursorInfo(&mut ci) != 0 && ci.flags & CURSOR_SHOWING != 0 {
                    let mut ii: ICONINFO = std::mem::zeroed();
                    if GetIconInfo(ci.hCursor, &mut ii) != 0 {
                        DrawIconEx(
                            self.surface.dc,
                            ci.ptScreenPos.x - origin.0 - ii.xHotspot as i32,
                            ci.ptScreenPos.y - origin.1 - ii.yHotspot as i32,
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
            }
        }
    }

    impl Drop for Native {
        fn drop(&mut self) {
            unsafe {
                ReleaseDC(null_mut(), self.screen_dc);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn black_is_seen_from_a_few_points() {
            let mut image = [0, 0, 0, 255].repeat(300 * 200);
            assert!(is_black(&image));
            for px in image.as_chunks_mut::<4>().0.iter_mut().skip(20_000) {
                px[1] = 9;
            }
            assert!(!is_black(&image));
        }

        /// Un jeu en plein écran exclusif se réduit dès qu'on le quitte : il
        /// doit rester proposé, et se partager en attendant son retour.
        #[test]
        fn a_minimized_window_can_be_shared() {
            let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
            let (class, title) = (wide("STATIC"), wide("Jeu réduit"));
            unsafe {
                let hwnd = CreateWindowExW(
                    WS_EX_APPWINDOW,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    50,
                    50,
                    640,
                    400,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                ShowWindow(hwnd, SW_MINIMIZE);
                assert!(IsIconic(hwnd) != 0);
                assert!(windows().contains(&hwnd));
                assert_eq!(restored_size(hwnd), (640, 400));
                assert!(!front::covers_screen(hwnd));
                let mut native = Native::new(Source::Window(hwnd as usize as u64)).unwrap();
                let frame = native.frame().unwrap();
                assert_eq!((frame.width, frame.height), (640, 400));
                DestroyWindow(hwnd);
            }
        }

        /// Une fenêtre sans bord qui remplit l'écran compte comme un jeu, le
        /// bureau non.
        #[test]
        fn a_borderless_window_fills_the_screen() {
            let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
            let (r, _) = monitors()[0];
            unsafe {
                let open = |h: i32| {
                    CreateWindowExW(
                        WS_EX_NOACTIVATE,
                        class.as_ptr(),
                        std::ptr::null(),
                        WS_POPUP | WS_VISIBLE,
                        r.left,
                        r.top,
                        r.right - r.left,
                        h,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        std::ptr::null(),
                    )
                };
                let whole = open(r.bottom - r.top);
                let part = open((r.bottom - r.top) / 2);
                assert!(front::covers_screen(whole));
                assert!(!front::covers_screen(part));
                assert!(!front::covers_screen(GetShellWindow()));
                DestroyWindow(whole);
                DestroyWindow(part);
            }
        }

        /// Les fenêtres transparentes, comme l'overlay, restent dans l'image de
        /// l'écran sans CAPTUREBLT, qui ferait clignoter le curseur.
        #[test]
        fn a_layered_window_is_in_the_screen() {
            const PINK: [u8; 3] = [200, 30, 250];
            let class: Vec<u16> = "STATIC".encode_utf16().chain([0]).collect();
            let (r, _) = monitors()[0];
            unsafe {
                let hwnd = CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class.as_ptr(),
                    std::ptr::null(),
                    WS_POPUP | WS_VISIBLE,
                    r.left + 20,
                    r.top + 20,
                    100,
                    100,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    std::ptr::null(),
                );
                assert!(!hwnd.is_null());
                assert!(SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA) != 0);
                UpdateWindow(hwnd);
                let dc = GetDC(hwnd);
                let [blue, green, red] = PINK.map(u32::from);
                let brush = CreateSolidBrush(red | green << 8 | blue << 16);
                let all = RECT {
                    left: 0,
                    top: 0,
                    right: 100,
                    bottom: 100,
                };
                // Le bureau se recompose à son rythme.
                let seen = (0..40).any(|_| {
                    FillRect(dc, &all, brush);
                    GdiFlush();
                    std::thread::sleep(Duration::from_millis(50));
                    // Une capture neuve commence toujours par GDI.
                    let frame = Native::new(Source::Screen(0)).unwrap().frame().unwrap();
                    let at = (80 * frame.width as usize + 80) * 4;
                    frame.bgra[at..at + 3] == PINK
                });
                DeleteObject(brush as HGDIOBJ);
                ReleaseDC(hwnd, dc);
                DestroyWindow(hwnd);
                assert!(seen);
            }
        }

        /// La carte graphique et GDI donnent la même taille d'écran. Une
        /// machine sans carte graphique refuse, et GDI continue seul.
        #[test]
        fn the_graphics_card_copies_the_screen() {
            let (r, name) = monitors()[0];
            let mut native = Native::new(Source::Screen(0)).unwrap();
            native.frame().unwrap();
            native.gpu.dark = true;
            let frame = native.frame().unwrap();
            let size = ((r.right - r.left) as u32, (r.bottom - r.top) as u32);
            assert_eq!((frame.width, frame.height), size);
            native.gpu.copy = None;
            match Duplicate::open(name) {
                Ok(mut copy) => println!("copie : {:?}", copy.refresh()),
                Err(e) => println!("copie refusée : {e:#}"),
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::{Frame, Gone, Source, SourceInfo};
    use anyhow::{Context, Result, bail};
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt, ImageFormat, MapState};
    use x11rb::rust_connection::RustConnection;

    fn connect() -> Result<(RustConnection, u32, u16, u16)> {
        let (conn, screen_num) = x11rb::connect(None).context(
            "capture d'écran indisponible (serveur X11 introuvable ; Wayland pur n'est pas encore géré)",
        )?;
        let screen = &conn.setup().roots[screen_num];
        let (root, w, h) = (screen.root, screen.width_in_pixels, screen.height_in_pixels);
        Ok((conn, root, w, h))
    }

    /// Écrans (x, y, largeur, hauteur), le principal d'abord.
    fn monitors(conn: &RustConnection, root: u32, w: u16, h: u16) -> Vec<(i16, i16, u16, u16)> {
        let mut list: Vec<(bool, i16, i16, u16, u16)> = conn
            .randr_get_monitors(root, true)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| {
                r.monitors
                    .iter()
                    .filter(|m| m.width > 0 && m.height > 0)
                    .map(|m| (m.primary, m.x, m.y, m.width, m.height))
                    .collect()
            })
            .unwrap_or_default();
        if list.is_empty() {
            return vec![(0, 0, w, h)];
        }
        list.sort_by_key(|m| (!m.0, m.1, m.2));
        list.into_iter().map(|m| (m.1, m.2, m.3, m.4)).collect()
    }

    fn atom(conn: &RustConnection, name: &str) -> Option<u32> {
        Some(
            conn.intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()?
                .atom,
        )
    }

    fn property(conn: &RustConnection, window: u32, prop: u32) -> Option<Vec<u8>> {
        let r = conn
            .get_property(false, window, prop, AtomEnum::ANY, 0, 4096)
            .ok()?
            .reply()
            .ok()?;
        (!r.value.is_empty()).then_some(r.value)
    }

    fn title_of(conn: &RustConnection, window: u32) -> String {
        let utf8 = atom(conn, "_NET_WM_NAME").and_then(|a| property(conn, window, a));
        let raw = utf8.or_else(|| property(conn, window, AtomEnum::WM_NAME.into()));
        raw.map(|v| String::from_utf8_lossy(&v).trim().to_string())
            .unwrap_or_default()
    }

    fn pid_of(conn: &RustConnection, window: u32) -> u32 {
        atom(conn, "_NET_WM_PID")
            .and_then(|a| property(conn, window, a))
            .filter(|v| v.len() >= 4)
            .map(|v| u32::from_ne_bytes([v[0], v[1], v[2], v[3]]))
            .unwrap_or(0)
    }

    pub fn list() -> Vec<SourceInfo> {
        let Ok((conn, root, w, h)) = connect() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let screens = monitors(&conn, root, w, h);
        for (i, m) in screens.iter().enumerate() {
            out.push(SourceInfo {
                source: Source::Screen(i as u32),
                title: if screens.len() == 1 {
                    "Écran entier".to_string()
                } else {
                    format!("Écran {}", i + 1)
                },
                detail: format!("{} × {}", m.2, m.3),
                pid: 0,
                minimized: false,
                thumb: None,
            });
        }
        // Fenêtres déclarées par le gestionnaire de fenêtres, sinon les
        // fenêtres de premier niveau.
        let managed: Option<Vec<u32>> = atom(&conn, "_NET_CLIENT_LIST")
            .and_then(|a| {
                conn.get_property(false, root, a, AtomEnum::WINDOW, 0, 4096)
                    .ok()?
                    .reply()
                    .ok()
            })
            .and_then(|r| r.value32().map(|v| v.collect::<Vec<u32>>()))
            .filter(|v| !v.is_empty());
        let candidates = managed.unwrap_or_else(|| {
            conn.query_tree(root)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.children)
                .unwrap_or_default()
        });
        let me = std::process::id();
        for window in candidates {
            let viewable = conn
                .get_window_attributes(window)
                .ok()
                .and_then(|c| c.reply().ok())
                .is_some_and(|a| a.map_state == MapState::VIEWABLE);
            let title = title_of(&conn, window);
            let pid = pid_of(&conn, window);
            if !viewable || title.is_empty() || pid == me {
                continue;
            }
            let detail = std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            out.push(SourceInfo {
                source: Source::Window(window as u64),
                title,
                detail,
                pid,
                minimized: false,
                thumb: None,
            });
        }
        out
    }

    pub fn window_pid(id: u64) -> Option<u32> {
        let (conn, ..) = connect().ok()?;
        Some(pid_of(&conn, id as u32)).filter(|p| *p != 0)
    }

    /// Capture X11 (fonctionne aussi sous XWayland pour les fenêtres X11).
    pub struct Native {
        source: Source,
        conn: RustConnection,
        root: u32,
        /// Fenêtre partagée, ou zone de l'écran.
        window: Option<u32>,
        area: (i16, i16, u16, u16),
        last: Option<Frame>,
    }

    impl Native {
        pub fn new(source: Source) -> Result<Self> {
            let (conn, root, w, h) = connect()?;
            let (window, area) = match source {
                Source::Window(id) => {
                    conn.get_geometry(id as u32)?
                        .reply()
                        .map_err(|_| Gone("cette fenêtre n'existe plus"))?;
                    (Some(id as u32), (0, 0, 0, 0))
                }
                other => {
                    let screens = monitors(&conn, root, w, h);
                    let index = match other {
                        Source::Screen(i) => i as usize,
                        _ => 0,
                    };
                    (None, *screens.get(index).unwrap_or(&screens[0]))
                }
            };
            Ok(Self {
                source,
                conn,
                root,
                window,
                area,
                last: None,
            })
        }

        pub fn reopen(&mut self) -> Result<()> {
            let last = self.last.take();
            *self = Self::new(self.source)?;
            self.last = last;
            Ok(())
        }

        pub fn frame(&mut self) -> Result<Frame> {
            let (drawable, x, y, w, h) = match self.window {
                None => (
                    self.root,
                    self.area.0,
                    self.area.1,
                    self.area.2,
                    self.area.3,
                ),
                Some(window) => {
                    let g = self
                        .conn
                        .get_geometry(window)?
                        .reply()
                        .map_err(|_| Gone("la fenêtre partagée a été fermée"))?;
                    (window, 0, 0, g.width, g.height)
                }
            };
            let img = self
                .conn
                .get_image(ImageFormat::Z_PIXMAP, drawable, x, y, w, h, !0)?
                .reply();
            let img = match (img, &self.last) {
                (Ok(img), _) => img,
                // Fenêtre masquée ou en partie hors de l'écran : dernière image.
                (Err(_), Some(last)) if self.window.is_some() => return Ok(last.clone()),
                (Err(e), _) => return Err(e).context("capture X11"),
            };
            let expected = w as usize * h as usize * 4;
            if img.data.len() != expected {
                bail!("format d'écran X11 non géré (profondeur {})", img.depth);
            }
            let mut bgra = img.data;
            for px in bgra.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
            let frame = Frame {
                width: w as u32,
                height: h as u32,
                bgra,
                shape: None,
            };
            if self.window.is_some() {
                self.last = Some(frame.clone());
            }
            Ok(frame)
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::{Frame, Source, SourceInfo};
    use anyhow::{Result, bail};

    pub struct Native;

    pub fn list() -> Vec<SourceInfo> {
        Vec::new()
    }

    pub fn window_pid(_id: u64) -> Option<u32> {
        None
    }

    impl Native {
        pub fn new(_source: Source) -> Result<Self> {
            bail!("le partage d'écran n'est pas encore disponible sur ce système")
        }
        pub fn reopen(&mut self) -> Result<()> {
            bail!("non disponible")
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
/// Hauteur maximale d'un rectangle : assez bas pour répartir une image entière
/// sur plusieurs cœurs.
const STRIP: usize = TILE * 2;
/// En dessous, démarrer des threads coûte plus que l'encodage lui-même.
const PARALLEL_PIXELS: usize = 200_000;
/// Qualité JPEG la plus basse quand la connexion ne suit pas.
const MIN_QUALITY: u8 = 30;

/// Applique `f` à chaque rectangle, sur plusieurs cœurs si l'image est grande.
/// Au plus la moitié du processeur : le jeu partagé garde le reste.
fn for_each_rect<T: Sync, R: Send>(
    items: &[T],
    pixels: usize,
    f: impl Fn(&T) -> Result<R> + Sync,
) -> Result<Vec<R>> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let workers = (cores / 2).clamp(1, 6).min(items.len());
    if workers < 2 || pixels < PARALLEL_PIXELS {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, Result<R>)> = std::thread::scope(|scope| {
        let work = || {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(item) = items.get(i) else {
                    return mine;
                };
                mine.push((i, f(item)));
            }
        };
        let others: Vec<_> = (1..workers).map(|_| scope.spawn(work)).collect();
        let mut all = work();
        for other in others {
            all.extend(other.join().expect("thread d'image"));
        }
        all
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().map(|(_, r)| r).collect()
}

/// Adapte la qualité à la connexion : quand les images attendent pour partir,
/// mieux vaut les alléger que ralentir la cadence.
pub struct Pace {
    max: u8,
    quality: u8,
    /// Dernier changement de qualité.
    changed: Instant,
    last_request: Option<Instant>,
}

impl Pace {
    pub fn new(max: u8) -> Self {
        Self {
            max: max.clamp(MIN_QUALITY, 100),
            quality: max.clamp(MIN_QUALITY, 100),
            changed: Instant::now(),
            last_request: None,
        }
    }

    pub fn quality(&self) -> u8 {
        self.quality
    }

    /// Une image a attendu `waited` avant de pouvoir partir.
    pub fn sent(&mut self, waited: Duration, interval: Duration) {
        if waited > interval / 2 {
            self.lower();
        } else if waited < interval / 10
            && self.quality < self.max
            && self.changed.elapsed() > Duration::from_secs(1)
        {
            self.quality = (self.quality + 5).min(self.max);
            self.changed = Instant::now();
        }
    }

    /// Le serveur réclame une image complète. Plusieurs demandes rapprochées :
    /// un spectateur n'arrive pas à suivre.
    pub fn key_requested(&mut self) {
        let now = Instant::now();
        if self
            .last_request
            .is_some_and(|t| now - t < Duration::from_secs(3))
        {
            self.lower();
        }
        self.last_request = Some(now);
    }

    fn lower(&mut self) {
        self.quality = self.quality.saturating_sub(10).max(MIN_QUALITY);
        self.changed = Instant::now();
    }
}

pub struct Encoder {
    opts: ShareOptions,
    prev: Vec<u8>,
    width: usize,
    height: usize,
    resizer: fir::Resizer,
    scaled: Vec<u8>,
    /// Aperçu en cours de réduction.
    small: Vec<u8>,
    camera: Option<Inset>,
    /// L'écran et la webcam à part, réunis dans une seule image.
    sheet: Vec<u8>,
    pane: Option<CameraPane>,
    /// La webcam posée sur la dernière image : x, y, largeur et hauteur, en parts
    /// de l'image.
    inset: Option<[f32; 4]>,
    /// Le H.264 est permis, et l'encodeur s'il sert.
    video: bool,
    coder: Option<h264::Coder>,
    /// L'encodeur H.264 a échoué : on ne le retente pas à chaque image.
    no_video: bool,
    /// Images encore à envoyer après le dernier mouvement.
    settle: u32,
}

/// Une image de vidéo s'affine avec les suivantes : après un mouvement, on en
/// envoie encore quelques-unes, qui ne pèsent presque rien.
const SETTLE: u32 = 12;

/// La webcam jointe, et sa dernière image à la bonne taille.
struct Inset {
    feed: Arc<Feed>,
    opts: CameraOptions,
    seen: u64,
    at: Option<Instant>,
    size: (u32, u32),
    pixels: Vec<u8>,
}

/// La webcam ne dépasse pas cette cadence : elle bouge tout le temps, et
/// chaque image coûte.
const CAMERA_EVERY: Duration = Duration::from_millis(40);

impl Inset {
    /// Reprend l'image de la webcam si elle a changé, pour un écran de `w` × `h`.
    fn refresh(&mut self, w: u32, h: u32, resizer: &mut fir::Resizer) -> Result<()> {
        let Some((seq, frame)) = self.feed.latest() else {
            return Ok(());
        };
        let (fw, fh) = (frame.width.max(1) as f32, frame.height.max(1) as f32);
        let (cw, ch) = if self.opts.place == CameraPlace::Apart {
            let ch = (self.opts.size.height() as f32).min(fh);
            (ch * fw / fh, ch)
        } else {
            let cw = w as f32 * self.opts.size.part();
            let ch = (cw * fh / fw).min(h as f32 * 0.6);
            (ch * fw / fh, ch)
        };
        let size = ((cw as u32).max(2) & !1, (ch as u32).max(2) & !1);
        let early = self.at.is_some_and(|t| t.elapsed() < CAMERA_EVERY);
        if size == self.size && (seq == self.seen || early) {
            return Ok(());
        }
        self.pixels.resize((size.0 * size.1 * 4) as usize, 0);
        let src = fir::images::ImageRef::new(
            frame.width,
            frame.height,
            &frame.bgra,
            fir::PixelType::U8x4,
        )?;
        let mut dst = fir::images::Image::from_slice_u8(
            size.0,
            size.1,
            &mut self.pixels,
            fir::PixelType::U8x4,
        )?;
        let opts = fir::ResizeOptions::new()
            .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
            .use_alpha(false);
        resizer.resize(&src, &mut dst, &opts)?;
        self.size = size;
        self.seen = seq;
        self.at = Some(Instant::now());
        Ok(())
    }

    /// Pose la webcam sur l'image, coins arrondis, et dit où.
    fn draw(&self, pixels: &mut [u8], w: usize, h: usize) -> Option<[f32; 4]> {
        let (cw, ch) = (self.size.0 as usize, self.size.1 as usize);
        if cw == 0 || cw > w || ch > h {
            return None;
        }
        let room = ((w - cw) as f32, (h - ch) as f32);
        let (x0, y0) = self.opts.place.spot(room, (w / 60) as f32);
        let (x0, y0) = (x0 as usize, y0 as usize);
        let radius = cw as f32 / 18.0;
        for y in 0..ch {
            // Ce que l'arrondi enlève à gauche et à droite de cette ligne.
            let edge = (y as f32 + 0.5).min(ch as f32 - y as f32 - 0.5);
            let up = (radius - edge).max(0.0);
            let cut = (radius - (radius * radius - up * up).max(0.0).sqrt()) as usize;
            let from = (y * cw + cut) * 4;
            let to = ((y0 + y) * w + x0 + cut) * 4;
            let len = (cw - 2 * cut) * 4;
            pixels[to..to + len].copy_from_slice(&self.pixels[from..from + len]);
        }
        let (w, h) = (w as f32, h as f32);
        Some([x0 as f32 / w, y0 as f32 / h, cw as f32 / w, ch as f32 / h])
    }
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
            small: Vec::new(),
            camera: None,
            sheet: Vec::new(),
            pane: None,
            inset: None,
            video: false,
            no_video: false,
            coder: None,
            settle: 0,
        }
    }

    /// Permet le H.264 pour les prochaines images, ou revient au JPEG. La première
    /// image d'un format est toujours complète.
    pub fn set_video(&mut self, on: bool) {
        if self.video != on {
            self.video = on;
            self.coder = None;
            self.prev.clear();
        }
    }

    /// La dernière image est-elle en H.264 ?
    pub fn is_video(&self) -> bool {
        self.coder.is_some()
    }

    /// Joint une webcam aux prochaines images, ou l'enlève.
    pub fn set_camera(&mut self, camera: Option<(Arc<Feed>, CameraOptions)>) {
        self.camera = camera.map(|(feed, opts)| Inset {
            feed,
            opts,
            seen: 0,
            at: None,
            size: (0, 0),
            pixels: Vec::new(),
        });
    }

    /// Déplace la webcam jointe, dès la prochaine image.
    pub fn place_camera(&mut self, place: CameraPlace) {
        if let Some(inset) = &mut self.camera {
            inset.opts.place = place;
        }
    }

    /// Pourquoi la webcam s'est arrêtée, le cas échéant.
    pub fn camera_error(&self) -> Option<String> {
        self.camera.as_ref()?.feed.error()
    }

    /// Où est la webcam dans la dernière image, si elle est à part.
    pub fn pane(&self) -> Option<CameraPane> {
        self.pane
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
        // L'écran étire l'image : on l'élargit pareil, pour que tous ceux qui
        // regardent la voient comme le joueur, quelle que soit leur version.
        let (sw, sh) = frame
            .shape
            .or_else(|| self.opts.widened(frame.width, frame.height))
            .unwrap_or((frame.width, frame.height));
        let mut h = frame.height;
        let max_h = if self.opts.max_height == 0 {
            4320
        } else {
            self.opts.max_height
        };
        h = h.min(max_h);
        let mut w = (h as u64 * sw as u64 / sh.max(1) as u64) as u32;
        w = (w & !1).clamp(2, 16384);
        h = (h & !1).clamp(2, 16384);
        let resized = (w, h) != (frame.width, frame.height);
        let pixels: &mut [u8] = if resized {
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
            &mut self.scaled
        } else {
            &mut frame.bgra
        };
        let (mut w, mut h) = (w as usize, h as usize);
        self.pane = None;
        self.inset = None;
        let mut pixels: &[u8] = match &mut self.camera {
            None => pixels,
            Some(inset) => {
                inset.refresh(w as u32, h as u32, &mut self.resizer)?;
                if inset.opts.place != CameraPlace::Apart {
                    self.inset = inset.draw(pixels, w, h);
                }
                pixels
            }
        };
        if let Some(inset) = &self.camera
            && inset.opts.place == CameraPlace::Apart
            && inset.size.0 > 0
        {
            // Sur sa propre rangée de tuiles : quand elle bouge, l'écran ne
            // repart pas avec elle.
            let (cw, ch) = (inset.size.0 as usize, inset.size.1 as usize);
            let top = h.next_multiple_of(TILE);
            let (sw, sh) = (w.max(cw), top + ch);
            self.sheet.clear();
            self.sheet.resize(sw * sh * 4, 0);
            let mut put = |from: &[u8], fw: usize, y0: usize| {
                for (y, line) in from.chunks_exact(fw * 4).enumerate() {
                    let to = (y0 + y) * sw * 4;
                    self.sheet[to..to + fw * 4].copy_from_slice(line);
                }
            };
            put(pixels, w, 0);
            put(&inset.pixels, cw, top);
            self.pane = Some(CameraPane {
                screen: (w as u16, h as u16),
                camera: (0, top as u16, cw as u16, ch as u16),
            });
            (w, h) = (sw, sh);
            pixels = &self.sheet;
        }

        let mut key =
            force_key || self.width != w || self.height != h || self.prev.len() != pixels.len();
        if self.video && !self.no_video && h264::fits(w, h) {
            if key {
                self.settle = SETTLE;
            } else if self.prev != pixels {
                self.settle = SETTLE + 1;
            }
            if self.settle == 0 {
                return Ok(None);
            }
            self.settle -= 1;
            // Le JPEG à 70 vaut le plein débit.
            let share = (self.opts.quality as f64 - 10.0) / 60.0;
            if self.coder.as_ref().is_none_or(|c| c.size() != (w, h)) {
                self.coder = h264::Coder::new(w, h, self.opts.fps, share).ok();
            }
            let out = self.coder.as_mut().map(|coder| {
                coder.set_share(share);
                coder.encode(pixels, key)
            });
            if let Some(Ok(out)) = out {
                self.keep(frame, resized);
                (self.width, self.height) = (w, h);
                return Ok(out.map(|(data, key)| {
                    let (w, h) = (w as u16, h as u16);
                    let rects = vec![ScreenRect {
                        x: 0,
                        y: 0,
                        w,
                        h,
                        jpeg: data,
                    }];
                    let (width, height) = (w, h);
                    let frame = ScreenFrame {
                        width,
                        height,
                        rects,
                    };
                    (frame, key)
                }));
            }
            // Ce PC n'y arrive pas : le partage continue en JPEG.
            tracing::warn!("H.264 indisponible, retour au JPEG");
            self.no_video = true;
            key = true;
        }
        self.coder = None;
        let rects: Vec<(usize, usize, usize, usize)> = if key {
            // Image clé : bandes horizontales (limite la taille de chaque JPEG).
            (0..h)
                .step_by(STRIP)
                .map(|y| (0, y, w, STRIP.min(h - y)))
                .collect()
        } else {
            dirty_rects(&self.prev, pixels, w, h)
        };
        if rects.is_empty() {
            return Ok(None);
        }

        let quality = self.opts.quality.clamp(1, 100);
        let area = rects.iter().map(|r| r.2 * r.3).sum();
        let out = for_each_rect(&rects, area, |&(x, y, rw, rh)| {
            let mut scratch = Vec::with_capacity(rw * rh * 4);
            for row in y..y + rh {
                let start = (row * w + x) * 4;
                scratch.extend_from_slice(&pixels[start..start + rw * 4]);
            }
            let mut jpeg = Vec::with_capacity(rw * rh / 4);
            let mut enc = jpeg_encoder::Encoder::new(&mut jpeg, quality);
            // Pas de sous-échantillonnage de la couleur (le texte reste net),
            // sauf quand il faut alléger l'image pour tenir la cadence.
            enc.set_sampling_factor(if quality < 55 {
                jpeg_encoder::SamplingFactor::R_4_2_0
            } else {
                jpeg_encoder::SamplingFactor::R_4_4_4
            });
            enc.encode(
                &scratch,
                rw as u16,
                rh as u16,
                jpeg_encoder::ColorType::Bgra,
            )
            .map_err(|e| anyhow!("encodage JPEG : {e}"))?;
            Ok(ScreenRect {
                x: x as u16,
                y: y as u16,
                w: rw as u16,
                h: rh as u16,
                jpeg,
            })
        })?;

        self.keep(frame, resized);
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
    /// Garde l'image envoyée pour la comparer à la suivante. Elle est échangée
    /// avec la précédente, pas copiée : tout est réécrit à l'image d'après.
    fn keep(&mut self, mut frame: Frame, resized: bool) {
        let sent = if self.pane.is_some() {
            &mut self.sheet
        } else if resized {
            &mut self.scaled
        } else {
            &mut frame.bgra
        };
        std::mem::swap(&mut self.prev, sent);
    }

    /// Qualité JPEG des prochaines images.
    pub fn set_quality(&mut self, quality: u8) {
        self.opts.quality = quality;
    }

    /// Aperçu de la dernière image envoyée (pour voir son propre partage),
    /// réduit à `max_w` pixels de large au plus.
    pub fn preview_into(&mut self, view: &mut ScreenView, max_w: usize) -> Result<()> {
        if self.width == 0 || self.prev.len() != self.width * self.height * 4 {
            return Ok(());
        }
        let w = self.width.min(max_w.max(1));
        let h = (self.height * w / self.width).max(1);
        let pixels: &[u8] = if w == self.width {
            &self.prev
        } else {
            self.small.resize(w * h * 4, 0);
            let src = fir::images::ImageRef::new(
                self.width as u32,
                self.height as u32,
                &self.prev,
                fir::PixelType::U8x4,
            )?;
            let mut dst = fir::images::Image::from_slice_u8(
                w as u32,
                h as u32,
                &mut self.small,
                fir::PixelType::U8x4,
            )?;
            let opts = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
                .use_alpha(false);
            self.resizer.resize(&src, &mut dst, &opts)?;
            &self.small
        };
        view.inset = self.inset;
        view.width = w;
        view.height = h;
        view.rgba.resize(w * h * 4, 255);
        let (from, to) = (pixels.as_chunks::<4>().0, view.rgba.as_chunks_mut::<4>().0);
        for (d, s) in to.iter_mut().zip(from) {
            *d = [s[2], s[1], s[0], 255];
        }
        view.version += 1;
        Ok(())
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
                .position(|o| o.0 == run.0 && o.2 == run.2 && o.3 < STRIP)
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
    /// Pareil pour la webcam seule, quand elle est à part.
    pub camera_version: u64,
    pub pane: Option<CameraPane>,
    /// Dans l'aperçu de mon partage : où ma webcam est posée, en parts de l'image
    /// (x, y, largeur, hauteur).
    pub inset: Option<[f32; 4]>,
    /// La dernière image reçue était en H.264.
    pub video: bool,
}

impl ScreenView {
    /// Taille et pixels de l'écran seul, ou de la webcam seule.
    pub fn part(&self, camera: bool) -> Option<([usize; 2], Cow<'_, [u8]>)> {
        let (x, y, w, h) = match self.pane {
            _ if self.width == 0 => return None,
            None if camera => return None,
            None => return Some(([self.width, self.height], Cow::Borrowed(&self.rgba))),
            Some(p) if camera => p.camera,
            Some(p) => (0, 0, p.screen.0, p.screen.1),
        };
        let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
        if x + w > self.width || y + h > self.height {
            return None;
        }
        if w == self.width {
            let line = w * 4;
            return Some(([w, h], Cow::Borrowed(&self.rgba[y * line..(y + h) * line])));
        }
        let mut out = Vec::with_capacity(w * h * 4);
        for row in y..y + h {
            let at = (row * self.width + x) * 4;
            out.extend_from_slice(&self.rgba[at..at + w * 4]);
        }
        Some(([w, h], Cow::Owned(out)))
    }
}

/// Rectangles décodés, prêts à être appliqués.
pub struct Decoded {
    width: usize,
    height: usize,
    rects: Vec<(usize, usize, usize, usize, Vec<u8>)>,
    pane: Option<CameraPane>,
}

/// Au-delà de la 8K, une image reçue est refusée : elle remplirait la mémoire.
const MAX_PIXELS: usize = 50_000_000;

/// Décode une image en H.264. `reader` suit le partage du début à la fin. `None` :
/// l'image n'est pas encore complète.
pub fn decode_video(
    reader: &mut Option<h264::Reader>,
    frame: &ScreenFrame,
    pane: Option<CameraPane>,
) -> Result<Option<Decoded>> {
    let [rect] = &frame.rects[..] else {
        bail!("image H.264 incomplète");
    };
    if reader.is_none() {
        *reader = Some(h264::Reader::new()?);
    }
    let reader = reader.as_mut().expect("créé juste avant");
    let Some((width, height, rgba)) = reader.decode(&rect.jpeg)? else {
        return Ok(None);
    };
    if (width, height) != (frame.width as usize, frame.height as usize) {
        bail!("taille d'image incohérente");
    }
    Ok(Some(Decoded {
        width,
        height,
        rects: vec![(0, 0, width, height, rgba)],
        pane,
    }))
}

/// Décode les JPEG d'une image (coûteux : à appeler hors du thread réseau).
pub fn decode(frame: &ScreenFrame, pane: Option<CameraPane>) -> Result<Decoded> {
    let (width, height) = (frame.width as usize, frame.height as usize);
    if width == 0 || height == 0 || width > 16384 || height > 16384 || width * height > MAX_PIXELS {
        bail!("dimensions invalides");
    }
    let area = frame
        .rects
        .iter()
        .map(|r| r.w as usize * r.h as usize)
        .sum();
    let rects = for_each_rect(&frame.rects, area, |r| {
        let (x, y, w, h) = (r.x as usize, r.y as usize, r.w as usize, r.h as usize);
        if w == 0 || h == 0 || x + w > width || y + h > height {
            bail!("rectangle hors de l'image");
        }
        let img =
            image::load_from_memory_with_format(&r.jpeg, image::ImageFormat::Jpeg)?.to_rgba8();
        if img.width() as usize != w || img.height() as usize != h {
            bail!("taille de rectangle incohérente");
        }
        Ok((x, y, w, h, img.into_raw()))
    })?;
    Ok(Decoded {
        width,
        height,
        rects,
        pane,
    })
}

impl ScreenView {
    pub fn apply(&mut self, mut d: Decoded) {
        // Une image entière prend la place de l'ancienne, sans copie.
        let size = (d.width, d.height);
        let entire = matches!(&d.rects[..], [(0, 0, w, h, data)]
            if (*w, *h) == size && data.len() == w * h * 4);
        if entire {
            (self.width, self.height) = size;
            self.rgba = std::mem::take(&mut d.rects[0].4);
        } else if self.width != d.width || self.height != d.height {
            self.width = d.width;
            self.height = d.height;
            self.rgba = vec![0; d.width * d.height * 4];
        }
        let edge = d.pane.map_or(usize::MAX, |p| p.camera.1 as usize);
        let whole = self.pane != d.pane;
        self.pane = d.pane;
        // Chaque morceau ne se redessine que s'il a changé.
        if whole || d.rects.iter().any(|r| r.1 < edge) {
            self.version += 1;
        }
        if whole || d.rects.iter().any(|r| r.1 + r.3 > edge) {
            self.camera_version += 1;
        }
        if entire {
            return;
        }
        for (x, y, w, h, data) in d.rects {
            for row in 0..h {
                let dst = ((y + row) * self.width + x) * 4;
                self.rgba[dst..dst + w * 4].copy_from_slice(&data[row * w * 4..(row + 1) * w * 4]);
            }
        }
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
            ..Default::default()
        });
        let mut view = ScreenView::default();

        let (f1, key) = enc
            .encode(test_pattern(640, 360, 1), false)
            .unwrap()
            .unwrap();
        assert!(key);
        view.apply(decode(&f1, None).unwrap());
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
        view.apply(decode(&f2, None).unwrap());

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

    fn with_camera(place: CameraPlace) -> (ScreenView, Encoder) {
        let feed = Arc::new(Feed::default());
        feed.push(Frame {
            width: 160,
            height: 90,
            bgra: [0, 0, 255, 255].repeat(160 * 90),
            shape: None,
        });
        let mut enc = Encoder::new(ShareOptions::default());
        let camera = CameraOptions {
            id: 0,
            place,
            size: CameraSize::Medium,
        };
        enc.set_camera(Some((feed, camera)));
        let blue = Frame {
            width: 640,
            height: 350,
            bgra: [255, 0, 0, 255].repeat(640 * 350),
            shape: None,
        };
        let (f, _) = enc.encode(blue.clone(), true).unwrap().unwrap();
        let mut view = ScreenView::default();
        view.apply(decode(&f, enc.pane()).unwrap());
        // Rien n'a bougé : rien ne repart.
        assert!(enc.encode(blue, false).unwrap().is_none());
        (view, enc)
    }

    /// Du JPEG au H.264 et retour, comme quand un vieux client vient regarder.
    #[test]
    fn video_takes_over_and_gives_back() {
        let mut enc = Encoder::new(ShareOptions::default());
        let mut view = ScreenView::default();
        let mut reader = None;
        let mut sent = [0usize; 2];
        for i in 0..60u32 {
            enc.set_video((20..40).contains(&i));
            let frame = test_pattern(640, 360, i);
            let (f, key) = enc.encode(frame.clone(), false).unwrap().unwrap();
            assert_eq!(key, i % 20 == 0, "image {i}");
            assert_eq!(enc.is_video(), (20..40).contains(&i));
            view.apply(if enc.is_video() {
                decode_video(&mut reader, &f, None).unwrap().unwrap()
            } else {
                decode(&f, None).unwrap()
            });
            sent[enc.is_video() as usize] += f.rects.iter().map(|r| r.jpeg.len()).sum::<usize>();
            let at = (180 * 640 + 320) * 4;
            for (a, b) in [(0, 2), (1, 1), (2, 0)] {
                let gap = frame.bgra[at + a].abs_diff(view.rgba[at + b]);
                assert!(gap < 30, "image {i} : écart de {gap}");
            }
        }
        // Immobile : l'image finit de s'affiner, puis plus rien ne part.
        enc.set_video(true);
        let still = test_pattern(640, 360, 60);
        let mut n = 0;
        while enc.encode(still.clone(), false).unwrap().is_some() {
            n += 1;
        }
        assert_eq!(n, SETTLE);
        // Trop grand pour l'encodeur : retour au JPEG de lui-même.
        let mut enc = Encoder::new(ShareOptions {
            max_height: 0,
            ..Default::default()
        });
        enc.set_video(true);
        enc.encode(test_pattern(5120, 1440, 0), false).unwrap();
        assert!(!enc.is_video());
    }

    #[test]
    fn camera_over_the_screen() {
        let (view, enc) = with_camera(CameraPlace::BottomRight);
        assert!(enc.pane().is_none() && view.part(true).is_none());
        assert_eq!((view.width, view.height), (640, 350));
        let red = |x: usize, y: usize| view.rgba[(y * 640 + x) * 4] > 200;
        assert!(red(560, 300) && !red(320, 100) && !red(639, 349));
        // Coin arrondi : l'écran se voit derrière.
        let (w, h) = (640 * 22 / 100, 78);
        assert!(!red(640 - 10 - w, 350 - 10 - h));
    }

    /// Glissée n'importe où, elle y va sans sortir de l'image, et l'aperçu dit où.
    #[test]
    fn camera_goes_where_it_is_dropped() {
        let (_, mut enc) = with_camera(CameraPlace::BottomRight);
        let blue = Frame {
            width: 640,
            height: 350,
            bgra: [255, 0, 0, 255].repeat(640 * 350),
            shape: None,
        };
        let (cw, ch) = (140.0, 78.0);
        let room = (640.0 - cw, 350.0 - ch);
        for (at, want) in [
            ((200.0, 100.0), (200.0, 100.0)),
            ((-50.0, 9000.0), (0.0, room.1)),
            ((9000.0, -50.0), (room.0, 0.0)),
        ] {
            enc.place_camera(CameraPlace::free(at, room));
            let (f, _) = enc.encode(blue.clone(), false).unwrap().unwrap();
            assert!(!f.rects.is_empty());
            let mut view = ScreenView::default();
            enc.preview_into(&mut view, 640).unwrap();
            let [x, y, w, h] = view.inset.unwrap();
            let got = (x * 640.0, y * 350.0);
            assert!((got.0 - want.0).abs() <= 1.0 && (got.1 - want.1).abs() <= 1.0);
            assert!((w * 640.0 - cw).abs() < 0.1 && (h * 350.0 - ch).abs() < 0.1);
            let red = |x: f32, y: f32| view.rgba[(y as usize * 640 + x as usize) * 4] > 200;
            assert!(red(got.0 + cw / 2.0, got.1 + ch / 2.0));
            assert!(!red(320.0, 300.0));
        }
    }

    #[test]
    fn camera_apart_leaves_the_screen_alone() {
        let (mut view, mut enc) = with_camera(CameraPlace::Apart);
        let ([w, h], screen) = view.part(false).unwrap();
        assert_eq!((w, h), (640, 350));
        assert!(screen.chunks(4).all(|p| p[2] > 200 && p[0] < 60));
        let ([w, h], camera) = view.part(true).unwrap();
        assert_eq!((w, h), (160, 90));
        assert!(camera.chunks(4).all(|p| p[0] > 200 && p[2] < 60));
        // La webcam bouge seule : l'écran n'est pas redessiné.
        let before = (view.version, view.camera_version);
        std::thread::sleep(CAMERA_EVERY);
        enc.camera.as_ref().unwrap().feed.push(Frame {
            width: 160,
            height: 90,
            bgra: [0, 255, 0, 255].repeat(160 * 90),
            shape: None,
        });
        let blue = Frame {
            width: 640,
            height: 350,
            bgra: [255, 0, 0, 255].repeat(640 * 350),
            shape: None,
        };
        let (f, key) = enc.encode(blue, false).unwrap().unwrap();
        assert!(!key && f.rects.iter().all(|r| r.y >= 384));
        view.apply(decode(&f, enc.pane()).unwrap());
        assert_eq!(
            (view.version, view.camera_version),
            (before.0, before.1 + 1)
        );
    }

    #[test]
    fn quality_follows_the_connection() {
        let interval = Duration::from_millis(16);
        let mut pace = Pace::new(70);
        // Les images partent sans attendre : rien ne bouge.
        pace.sent(Duration::ZERO, interval);
        assert_eq!(pace.quality(), 70);
        // Elles attendent : la qualité baisse, jusqu'à un plancher.
        pace.sent(interval, interval);
        assert_eq!(pace.quality(), 60);
        for _ in 0..20 {
            pace.sent(interval, interval);
        }
        assert_eq!(pace.quality(), MIN_QUALITY);
        // Puis remonte quand la connexion respire.
        pace.changed -= Duration::from_secs(2);
        pace.sent(Duration::ZERO, interval);
        assert_eq!(pace.quality(), MIN_QUALITY + 5);
        // Un nouveau spectateur n'y change rien, un spectateur à la traîne si.
        let mut pace = Pace::new(70);
        pace.key_requested();
        assert_eq!(pace.quality(), 70);
        pace.key_requested();
        assert_eq!(pace.quality(), 60);
    }

    #[test]
    fn large_frames_and_preview() {
        let mut enc = Encoder::new(ShareOptions {
            max_height: 0,
            ..Default::default()
        });
        let (f, _) = enc
            .encode(test_pattern(1920, 1080, 1), true)
            .unwrap()
            .unwrap();
        // Les bandes, encodées en parallèle, restent dans l'ordre.
        assert!(f.rects.windows(2).all(|r| r[0].y < r[1].y));
        let mut view = ScreenView::default();
        view.apply(decode(&f, None).unwrap());
        assert_eq!((view.width, view.height), (1920, 1080));
        let mut preview = ScreenView::default();
        enc.preview_into(&mut preview, 1280).unwrap();
        assert_eq!((preview.width, preview.height), (1280, 720));
        // Mêmes couleurs que l'image envoyée, au même endroit.
        for (x, y) in [(100, 100), (1000, 200), (640, 700)] {
            let small = (y * 1280 + x) * 4;
            let big = (y * 3 / 2 * 1920 + x * 3 / 2) * 4;
            for c in 0..3 {
                let gap = preview.rgba[small + c].abs_diff(view.rgba[big + c]);
                assert!(gap < 8, "({x}, {y}) canal {c} : {gap}");
            }
        }
    }

    #[test]
    fn downscale() {
        let mut enc = Encoder::new(ShareOptions {
            max_height: 180,
            fps: 10,
            ..Default::default()
        });
        let (f, _) = enc
            .encode(test_pattern(640, 360, 1), false)
            .unwrap()
            .unwrap();
        assert_eq!((f.width, f.height), (320, 180));
    }

    /// Un jeu en 1280 × 960 étiré sur un écran 16/9 arrive en 16/9, bords
    /// compris, sans bandes.
    #[test]
    fn a_stretched_game_fills_the_view() {
        for (max_height, size) in [(1080, (1706, 960)), (720, (1280, 720))] {
            let mut enc = Encoder::new(ShareOptions {
                max_height,
                ..Default::default()
            });
            let frame = Frame {
                width: 1280,
                height: 960,
                bgra: [40, 90, 200, 255].repeat(1280 * 960),
                shape: Some((1920, 1080)),
            };
            let (f, _) = enc.encode(frame, false).unwrap().unwrap();
            assert_eq!((f.width, f.height), size);
            let mut view = ScreenView::default();
            view.apply(decode(&f, None).unwrap());
            let row = size.0 as usize * 4;
            let middle = &view.rgba[row * (size.1 as usize / 2)..][..row];
            for px in [&middle[..4], &middle[row - 4..]] {
                assert!(px[0] > 180 && px[2] < 60, "bord noir : {px:?}");
            }
        }
    }

    /// Le mode étiré élargit le 4/3 sans rien demander à Windows, et laisse le
    /// reste tranquille.
    #[test]
    fn the_stretched_mode_fills_16_9() {
        let size = |stretch, source, w, h| {
            let mut enc = Encoder::new(ShareOptions {
                stretch,
                source,
                ..Default::default()
            });
            let (f, _) = enc.encode(test_pattern(w, h, 1), false).unwrap().unwrap();
            (f.width, f.height)
        };
        let screen = Source::Primary;
        assert_eq!(size(true, screen, 640, 480), (852, 480));
        assert_eq!(size(false, screen, 640, 480), (640, 480));
        assert_eq!(size(true, screen, 640, 360), (640, 360));
        assert_eq!(size(true, screen, 840, 360), (840, 360));
        assert_eq!(size(true, screen, 360, 640), (360, 640));
        assert_eq!(size(true, Source::Camera(1), 640, 480), (640, 480));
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
        assert!(decode(&f, None).is_err());
    }
}

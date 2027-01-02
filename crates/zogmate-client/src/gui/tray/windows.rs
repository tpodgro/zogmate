//! L'icône et son menu, sur leur propre fil, et la fenêtre qu'on y range.
//! C'est aussi ce fil qui allume l'icône, ici et sur le bouton de la barre des
//! tâches : une fenêtre réduite se redessine trop peu pour suivre une voix.

use super::{Ask, FLAMES, Shared, flame, talking};
use crate::i18n::tr;
use crate::motion;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};
use windows_core::HSTRING;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Classe de la fenêtre invisible qui reçoit les clics sur l'icône.
/// L'installeur la cherche par ce nom pour demander à Zogmate de se fermer.
const CLASS: &str = "ZogmateTray";
/// Message envoyé par l'icône.
const CLICKED: u32 = WM_APP + 1;
/// Je me mets à parler : l'icône suit ma voix.
const LISTEN: u32 = WM_APP + 2;
/// Le minuteur qui la suit, et son rythme en millisecondes.
const VOICE: usize = 1;
const BEAT: u32 = 90;
/// Marque des messages d'un Zogmate à l'autre.
const LAUNCHED: usize = 0x5A06;
/// Plus long qu'aucun lien d'invitation.
const LINK_MAX: usize = 4096;

/// Temps laissé à Zogmate pour se fermer quand Windows le met à jour.
const LEAVING: Duration = Duration::from_secs(5);

const UPDATE: usize = 1;
const THANKS: usize = 2;
const QUIT: usize = 3;

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
static HOST: AtomicIsize = AtomicIsize::new(0);
/// L'application est quittée : ce fil ne vit plus que le temps de finir.
static GONE: AtomicBool = AtomicBool::new(false);
/// La fenêtre de Zogmate, vue du fil de l'icône.
static MAIN: AtomicIsize = AtomicIsize::new(0);
/// « L'explorateur a redémarré » : il faut remettre l'icône.
static TASKBAR_BACK: OnceLock<u32> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Copie un texte dans un champ de taille fixe, terminé par zéro.
fn fill(field: &mut [u16], text: &str) {
    let room = field.len() - 1;
    for (to, c) in field[..room].iter_mut().zip(text.encode_utf16()) {
        *to = c;
    }
}

// ---------------------------------------------------------------------------
// La fenêtre de Zogmate
// ---------------------------------------------------------------------------

pub struct Window(HWND);

impl Window {
    pub fn of(cc: &eframe::CreationContext<'_>) -> Self {
        let handle = cc.window_handle().map(|h| h.as_raw());
        let hwnd = match handle {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
            _ => null_mut(),
        };
        MAIN.store(hwnd as isize, Ordering::Relaxed);
        Self(hwnd)
    }

    pub fn known(&self) -> bool {
        !self.0.is_null()
    }

    pub fn handle(&self) -> isize {
        self.0 as isize
    }

    /// Réduit la fenêtre et retire son bouton de la barre des tâches.
    pub fn away(&self) {
        self.cloak(true);
        // SAFETY : notre fenêtre, sur son propre fil.
        unsafe { ShowWindow(self.0, SW_MINIMIZE) };
        self.in_taskbar(false);
    }

    /// Remet le bouton ; la fenêtre reste réduite.
    pub fn back(&self) {
        self.in_taskbar(true);
        self.cloak(false);
    }

    /// Windows ne relit ce style que quand la fenêtre reparaît.
    fn in_taskbar(&self, yes: bool) {
        // SAFETY : notre fenêtre, sur son propre fil.
        unsafe {
            ShowWindow(self.0, SW_HIDE);
            let style = GetWindowLongW(self.0, GWL_EXSTYLE) as u32;
            let style = match yes {
                true => style & !WS_EX_TOOLWINDOW | WS_EX_APPWINDOW,
                false => style & !WS_EX_APPWINDOW | WS_EX_TOOLWINDOW,
            };
            SetWindowLongW(self.0, GWL_EXSTYLE, style as i32);
            ShowWindow(self.0, SW_SHOWMINNOACTIVE);
        }
    }

    /// Rien à l'écran, même la petite barre de titre que Windows laisse aux
    /// fenêtres réduites sans bouton.
    fn cloak(&self, yes: bool) {
        let value = i32::from(yes);
        // SAFETY : l'attribut attend un entier de quatre octets.
        unsafe {
            DwmSetWindowAttribute(self.0, DWMWA_CLOAK as u32, &raw const value as *const _, 4);
        }
    }
}

// ---------------------------------------------------------------------------
// L'icône
// ---------------------------------------------------------------------------

pub fn start(shared: Arc<Shared>) {
    if SHARED.set(shared).is_err() {
        return;
    }
    let thread = std::thread::Builder::new().name("zog-icone".into());
    if let Err(e) = thread.spawn(run) {
        tracing::warn!("icône de la zone de notification : {e}");
    }
}

fn run() {
    let class = wide(CLASS);
    // SAFETY : les chaînes vivent pendant les appels, la fenêtre sur ce fil.
    unsafe {
        let _ = TASKBAR_BACK.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        let mut info: WNDCLASSW = std::mem::zeroed();
        info.lpfnWndProc = Some(on_message);
        info.lpszClassName = class.as_ptr();
        info.hInstance = GetModuleHandleW(null());
        RegisterClassW(&info);
        // Une vraie fenêtre, jamais montrée : celles réservées aux messages ne
        // savent pas que l'explorateur a redémarré.
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            info.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        HOST.store(hwnd as isize, Ordering::Relaxed);
        // La barre des tâches est parfois occupée à l'ouverture de la session.
        for _ in 0..5 {
            if add(hwnd) {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    // SAFETY : une structure de nombres et de tableaux, valide à zéro.
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = 1;
    data
}

fn add(hwnd: HWND) -> bool {
    let mut data = data(hwnd);
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = CLICKED;
    fill(&mut data.szTip, crate::WINDOW_TITLE);
    data.hIcon = calm_icon();
    // SAFETY : la structure est complète.
    let done = unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 };
    if let Some(shared) = SHARED.get() {
        shared.shown.store(done, Ordering::Relaxed);
    }
    done
}

/// L'icône quand il ne se passe rien.
fn calm_icon() -> HICON {
    // SAFETY : la ressource 1 est l'icône de l'exécutable (build.rs).
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let icon = LoadImageW(
            GetModuleHandleW(null()),
            1 as _,
            IMAGE_ICON,
            w,
            h,
            LR_SHARED,
        );
        match icon.is_null() {
            true => LoadIconW(null_mut(), IDI_APPLICATION),
            false => icon,
        }
    }
}

/// La première fois, dit où est passée la fenêtre.
pub fn tell() {
    let mut data = data(HOST.load(Ordering::Relaxed) as HWND);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_NONE;
    fill(&mut data.szInfoTitle, tr("Zogmate reste ouvert ici"));
    fill(
        &mut data.szInfo,
        tr("Clique sur l'icône pour le rouvrir. Pour le fermer : clic droit, « Quitter Zogmate »."),
    );
    // SAFETY : la structure est complète.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

/// Sans ça, l'icône d'une application fermée traîne jusqu'au passage de la
/// souris.
pub fn remove() {
    GONE.store(true, Ordering::Relaxed);
    let data = data(HOST.load(Ordering::Relaxed) as HWND);
    // SAFETY : la structure est complète.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(shared) = SHARED.get() else {
        // SAFETY : traitement par défaut.
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    };
    match msg {
        CLICKED => match l as u32 {
            WM_LBUTTONUP | NIN_BALLOONUSERCLICK => shared.ask(Ask::Open),
            WM_RBUTTONUP => match menu(hwnd) {
                UPDATE => shared.ask(Ask::Update),
                THANKS => shared.ask(Ask::Thanks),
                QUIT => shared.ask(Ask::Quit),
                _ => {}
            },
            _ => {}
        },
        LISTEN | WM_TIMER if msg == LISTEN || w == VOICE => {
            glow(|glow| glow.beat(hwnd, shared));
        }
        // L'installeur a besoin de remplacer l'application.
        WM_CLOSE => shared.ask(Ask::Quit),
        // Windows (ou le Store) remplace l'application et lui demande de se
        // fermer. La fenêtre, elle, se rangerait près de l'horloge : le fichier
        // resterait occupé et la mise à jour échouerait. L'arrêt du PC, sans
        // cette marque, garde le traitement par défaut.
        WM_ENDSESSION if w != 0 && l as u32 & ENDSESSION_CLOSEAPP != 0 => {
            // L'application est déjà quittée : rien à ranger, on libère le fichier.
            if GONE.load(Ordering::Relaxed) {
                std::process::exit(0);
            }
            shared.ask(Ask::Leave);
            // Windows peut arrêter l'application dès la réponse : on la donne
            // le plus tard possible. Le programme se termine pendant l'attente.
            std::thread::sleep(LEAVING);
        }
        WM_COPYDATA => {
            // SAFETY : Windows garde ces données en vie pendant le message.
            let invite = unsafe { received(l) };
            let Some(invite) = invite.filter(|_| shared.away.load(Ordering::Relaxed)) else {
                return 0;
            };
            shared.ask(Ask::Launched(invite));
            return 1;
        }
        _ if TASKBAR_BACK.get() == Some(&msg) => {
            add(hwnd);
            // L'icône remise est celle du repos.
            glow(|glow| glow.shown = None);
        }
        // SAFETY : traitement par défaut.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    0
}

// ---------------------------------------------------------------------------
// L'icône qui suit ma voix
// ---------------------------------------------------------------------------

thread_local! {
    /// Seulement sur le fil de l'icône.
    static GLOW: RefCell<Glow> = RefCell::default();
}

/// Windows peut livrer un message pendant qu'on lui parle : celui-là attendra le
/// prochain battement.
fn glow(change: impl FnOnce(&mut Glow)) {
    GLOW.with(|glow| glow.try_borrow_mut().map(|mut g| change(&mut g)).ok());
}

/// Ma voix part, ou s'arrête. Se dit de n'importe quel fil, sans attendre.
pub fn listen() {
    let hwnd = HOST.load(Ordering::Relaxed) as HWND;
    if !hwnd.is_null() {
        // SAFETY : un message sans données.
        unsafe { PostMessageW(hwnd, LISTEN, 0, 0) };
    }
}

/// Un dessin, aux tailles où Windows le montre.
struct Lit {
    small: HICON,
    big: HICON,
    /// Posé sur le bouton de la barre des tâches. Windows y garde l'icône
    /// d'origine quand Zogmate y est épinglé : la pastille, elle, se voit.
    badge: HICON,
}

/// Faits à la première parole, et gardés : Windows les montre sans les copier.
struct Kit {
    lit: Vec<Lit>,
    taskbar: Option<ITaskbarList3>,
}

#[derive(Default)]
struct Glow {
    kit: Option<Kit>,
    /// Le dessin montré, s'il y en a un.
    shown: Option<usize>,
}

impl Glow {
    fn beat(&mut self, host: HWND, shared: &Shared) {
        let main = MAIN.load(Ordering::Relaxed) as HWND;
        // SAFETY : une question sur une fenêtre, et un minuteur sur la nôtre.
        let hidden = unsafe {
            match talking(&shared.controls) {
                true => SetTimer(host, VOICE, BEAT, None),
                false => KillTimer(host, VOICE) as usize,
            };
            shared.away.load(Ordering::Relaxed) || !main.is_null() && IsIconic(main) != 0
        };
        let wanted = flame(&shared.controls, hidden, motion::calm(), self.shown);
        if wanted != self.shown {
            self.show(host, main, wanted);
            self.shown = wanted;
        }
    }

    fn show(&mut self, host: HWND, main: HWND, wanted: Option<usize>) {
        let kit = self.kit.get_or_insert_with(Kit::new);
        let lit = wanted.and_then(|n| kit.lit.get(n));
        let mut data = data(host);
        data.uFlags = NIF_ICON;
        data.hIcon = lit.map_or_else(calm_icon, |l| l.small);
        // SAFETY : la structure est complète.
        unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
        if main.is_null() {
            return;
        }
        let icons = lit.map_or_else(own_icons, |l| [l.big as isize; 2]);
        for (kind, icon) in [ICON_BIG, ICON_SMALL].into_iter().zip(icons) {
            // SAFETY : l'icône reste en vie ; la fenêtre la prend quand elle peut.
            unsafe { PostMessageW(main, WM_SETICON, kind as WPARAM, icon) };
        }
        if let Some(taskbar) = &kit.taskbar {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::HICON;
            let badge = HICON(lit.map_or(null_mut(), |l| l.badge));
            let text = HSTRING::from(if lit.is_some() { tr("Tu parles") } else { "" });
            // SAFETY : notre fenêtre. Sans bouton, Windows refuse, et c'est sans suite.
            let _ = unsafe { taskbar.SetOverlayIcon(HWND(main), badge, &text) };
        }
    }
}

/// La grande et la petite icône de la fenêtre au repos, les mêmes qu'à
/// l'ouverture. On ne les demande pas à la fenêtre : occupée, elle ne répond pas
/// à temps, et on lui rendrait une icône vide.
fn own_icons() -> [isize; 2] {
    static OWN: OnceLock<[isize; 2]> = OnceLock::new();
    *OWN.get_or_init(|| {
        let image = image::load_from_memory(include_bytes!("../../../../../assets/icon.png"));
        let image = image.map(|i| i.into_rgba8()).unwrap_or_default();
        [SM_CXICON, SM_CXSMICON].map(|metric| {
            // SAFETY : une simple mesure.
            let size = unsafe { GetSystemMetrics(metric) }.max(1) as u32;
            let filter = image::imageops::FilterType::Lanczos3;
            to_icon(image::imageops::resize(&image, size, size, filter)) as isize
        })
    })
}

impl Kit {
    fn new() -> Self {
        let sheet = image::load_from_memory(include_bytes!("../../../../../assets/icone-voix.png"));
        let sheet = sheet.map(|i| i.into_rgba8()).unwrap_or_default();
        // SAFETY : de simples mesures.
        let (small, big) = unsafe { (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CXICON)) };
        let lit = (0..FLAMES as u32).map(|n| Lit {
            small: icon(&sheet, n, 0, small),
            big: icon(&sheet, n, 0, big),
            badge: icon(&sheet, n, 1, small),
        });
        // SAFETY : COM reste ouvert sur ce fil, qui vit autant que l'application.
        let taskbar = unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_ALL)
                .and_then(|t| t.HrInit().map(|()| t))
        };
        if let Err(e) = &taskbar {
            tracing::warn!("barre des tâches : {e}");
        }
        Self {
            lit: lit.collect(),
            taskbar: taskbar.ok(),
        }
    }
}

/// Une case de la planche, à la taille voulue.
fn icon(sheet: &image::RgbaImage, column: u32, row: u32, size: i32) -> HICON {
    let (side, size) = (sheet.height() / 2, size.max(1) as u32);
    let one = image::imageops::crop_imm(sheet, column * side, row * side, side, side).to_image();
    to_icon(image::imageops::thumbnail(&one, size, size))
}

/// Une image carrée, déjà à la bonne taille.
fn to_icon(mut one: image::RgbaImage) -> HICON {
    let size = one.width();
    // Windows range le bleu avant le rouge.
    one.pixels_mut().for_each(|p| p.0.swap(0, 2));
    // Le masque, une ligne par mot de 16 bits, ne sert qu'aux icônes sans transparence.
    let mask = vec![0u8; (size.div_ceil(16) * 2 * size) as usize];
    // SAFETY : les deux tableaux couvrent `size` lignes de `size` points.
    unsafe {
        let (w, module) = (size as i32, GetModuleHandleW(null()));
        CreateIcon(module, w, w, 1, 32, mask.as_ptr(), one.as_ptr())
    }
}

/// Montre le menu sous la souris et renvoie ce qui a été choisi (0 : rien).
fn menu(hwnd: HWND) -> usize {
    let lines = [
        (UPDATE, tr("Rechercher une mise à jour")),
        (THANKS, tr("Remerciements")),
        (0, ""),
        (QUIT, tr("Quitter Zogmate")),
    ];
    // SAFETY : les textes vivent pendant les appels, le menu est détruit ici.
    unsafe {
        let menu = CreatePopupMenu();
        for (id, text) in lines {
            let kind = if id == 0 { MF_SEPARATOR } else { MF_STRING };
            AppendMenuW(menu, kind, id, wide(text).as_ptr());
        }
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Au premier plan, sinon le menu ne se referme pas en cliquant ailleurs.
        SetForegroundWindow(hwnd);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
        let chosen = TrackPopupMenu(menu, flags, at.x, at.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
        chosen as usize
    }
}

// ---------------------------------------------------------------------------
// Relancé alors qu'il est rangé
// ---------------------------------------------------------------------------

/// Si un Zogmate est rangé près de l'horloge, c'est lui qui s'ouvre, avec ce
/// lien d'invitation. Renvoie vrai s'il s'en charge.
pub fn wake_other(invite: Option<&str>) -> bool {
    // Un autre dossier de réglages : un Zogmate à part.
    if std::env::var_os("ZOGMATE_HOME").is_some() {
        return false;
    }
    let text = invite.unwrap_or_default().as_bytes();
    if text.len() > LINK_MAX {
        return false;
    }
    // SAFETY : le texte vit pendant l'envoi, qui attend la réponse.
    unsafe {
        let hwnd = FindWindowW(wide(CLASS).as_ptr(), null());
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        AllowSetForegroundWindow(pid);
        let data = COPYDATASTRUCT {
            dwData: LAUNCHED,
            cbData: text.len() as u32,
            lpData: text.as_ptr() as *mut _,
        };
        let mut answer = 0;
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            0,
            &raw const data as LPARAM,
            SMTO_ABORTIFHUNG,
            2000,
            &mut answer,
        );
        answer == 1
    }
}

/// Le lien d'un autre Zogmate, vide s'il a été lancé sans.
///
/// # Safety
/// `l` vient d'un message `WM_COPYDATA`.
unsafe fn received(l: LPARAM) -> Option<String> {
    // SAFETY : garanti par l'appelant.
    let data = unsafe { (l as *const COPYDATASTRUCT).as_ref() }?;
    let size = data.cbData as usize;
    if data.dwData != LAUNCHED || size > LINK_MAX {
        return None;
    }
    if size == 0 || data.lpData.is_null() {
        return Some(String::new());
    }
    // SAFETY : Windows a copié `cbData` octets à cette adresse.
    let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, size) };
    String::from_utf8(bytes.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::audio::{Controls, TransmitMode};

    #[test]
    fn every_flame_makes_its_icons() {
        let kit = Kit::new();
        assert_eq!(kit.lit.len(), FLAMES);
        for l in &kit.lit {
            assert!([l.small, l.big, l.badge].iter().all(|i| !i.is_null()));
        }
    }

    /// Le fil de l'icône, le même pour tous les tests.
    fn begun() -> (HWND, Arc<Shared>) {
        let shared = Arc::new(Shared {
            ctx: Default::default(),
            asked: Default::default(),
            shown: Default::default(),
            away: Default::default(),
            controls: Controls::new(TransmitMode::Vad, -40, 1.0),
        });
        start(shared);
        let mut waited = 0;
        while HOST.load(Ordering::Relaxed) == 0 && waited < 100 {
            std::thread::sleep(Duration::from_millis(50));
            waited += 1;
        }
        let hwnd = HOST.load(Ordering::Relaxed) as HWND;
        assert!(!hwnd.is_null());
        (hwnd, SHARED.get().unwrap().clone())
    }

    /// Une fenêtre réduite change d'icône quand je parle, encore quand je crie,
    /// et retrouve la sienne quand je me tais, même si elle était occupée quand
    /// j'ai commencé à parler.
    #[test]
    fn a_minimized_window_lights_up_with_my_voice() {
        let (_, shared) = begun();
        let class = wide("STATIC");
        // SAFETY : une fenêtre à nous, sur ce fil, détruite à la fin.
        let main = unsafe {
            let (none, name) = (null_mut(), class.as_ptr());
            let kind = WS_OVERLAPPEDWINDOW;
            CreateWindowExW(
                0,
                name,
                name,
                kind,
                0,
                0,
                200,
                200,
                none,
                none,
                none,
                null(),
            )
        };
        assert!(!main.is_null());
        let calm = own_icons()[0];
        assert_ne!(calm, 0);
        // SAFETY : la même fenêtre.
        unsafe {
            SendMessageW(main, WM_SETICON, ICON_BIG as WPARAM, calm);
            ShowWindow(main, SW_SHOWMINNOACTIVE);
        }
        MAIN.store(main as isize, Ordering::Relaxed);
        // SAFETY : la même fenêtre, sur ce fil.
        let now = || unsafe { SendMessageW(main, WM_GETICON, ICON_BIG as WPARAM, 0) };
        // Les messages de la fenêtre passent pendant qu'on attend.
        let until = |done: &dyn Fn(isize) -> bool| {
            let start = std::time::Instant::now();
            while !done(now()) && start.elapsed() < Duration::from_secs(10) {
                // SAFETY : la file de ce fil.
                unsafe {
                    let mut msg: MSG = std::mem::zeroed();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(done(now()));
            now()
        };
        let c = &shared.controls;
        c.input_level_db.store(-60, Ordering::Relaxed);
        c.transmitting.store(true, Ordering::Relaxed);
        listen();
        std::thread::sleep(Duration::from_millis(1500));
        let low = until(&|icon| icon != calm && icon != 0);
        c.input_level_db.store(-10, Ordering::Relaxed);
        until(&|icon| icon != low && icon != calm);
        c.transmitting.store(false, Ordering::Relaxed);
        until(&|icon| icon == calm);
        MAIN.store(0, Ordering::Relaxed);
        // SAFETY : la même fenêtre.
        unsafe { DestroyWindow(main) };
    }

    /// Une mise à jour lancée depuis le Store ferme Zogmate pour de bon ; la
    /// simple question de Windows, ou l'arrêt du PC, ne demande rien.
    #[test]
    fn leaves_when_windows_updates_the_app() {
        let (hwnd, shared) = begun();
        let update = ENDSESSION_CLOSEAPP as LPARAM;
        // SAFETY : la fenêtre du fil lancé plus haut.
        unsafe {
            assert_eq!(SendMessageW(hwnd, WM_QUERYENDSESSION, 0, update), 1);
            SendMessageW(hwnd, WM_ENDSESSION, 0, update);
            SendMessageW(hwnd, WM_ENDSESSION, 1, 0);
            assert!(shared.asked.lock().unwrap().is_empty());
            SendMessageW(hwnd, WM_ENDSESSION, 1, update);
        }
        let asked = shared.asked.lock().unwrap();
        assert!(matches!(asked[..], [Ask::Leave]));
    }
}

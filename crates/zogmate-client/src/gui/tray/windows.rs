//! L'icône et son menu, sur leur propre fil, et la fenêtre qu'on y range.

use super::{Ask, Shared};
use crate::i18n::tr;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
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
        Self(match handle {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get() as HWND,
            _ => null_mut(),
        })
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
    // SAFETY : la ressource 1 est l'icône de l'exécutable (build.rs).
    let done = unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let module = GetModuleHandleW(null());
        data.hIcon = LoadImageW(module, 1 as _, IMAGE_ICON, w, h, LR_SHARED);
        if data.hIcon.is_null() {
            data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        Shell_NotifyIconW(NIM_ADD, &data) != 0
    };
    if let Some(shared) = SHARED.get() {
        shared.shown.store(done, Ordering::Relaxed);
    }
    done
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
        // L'installeur a besoin de remplacer l'application.
        WM_CLOSE => shared.ask(Ask::Quit),
        // Windows (ou le Store) remplace l'application et lui demande de se
        // fermer. La fenêtre, elle, se rangerait près de l'horloge : le fichier
        // resterait occupé et la mise à jour échouerait. L'arrêt du PC, sans
        // cette marque, garde le traitement par défaut.
        WM_ENDSESSION if w != 0 && l as u32 & ENDSESSION_CLOSEAPP != 0 => {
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
        }
        // SAFETY : traitement par défaut.
        _ => return unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
    0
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

    /// Une mise à jour lancée depuis le Store ferme Zogmate pour de bon ; la
    /// simple question de Windows, ou l'arrêt du PC, ne demande rien.
    #[test]
    fn leaves_when_windows_updates_the_app() {
        let shared = Arc::new(Shared {
            ctx: Default::default(),
            asked: Default::default(),
            shown: Default::default(),
            away: Default::default(),
        });
        start(shared.clone());
        let mut waited = 0;
        while HOST.load(Ordering::Relaxed) == 0 && waited < 100 {
            std::thread::sleep(Duration::from_millis(50));
            waited += 1;
        }
        let hwnd = HOST.load(Ordering::Relaxed) as HWND;
        assert!(!hwnd.is_null());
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

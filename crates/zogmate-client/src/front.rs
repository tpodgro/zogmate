//! L'application au premier plan : un jeu en plein écran, ou autre chose ?

/// Une autre application occupe-t-elle tout l'écran, un jeu par exemple ?
#[cfg(windows)]
pub fn other_app_fullscreen() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        !window.is_null()
            && pid != GetCurrentProcessId()
            && !is_shell(&class_of(window))
            && (covers_screen(window) || exclusive())
    }
}

/// L'application en plein écran, même quand on la quitte des yeux : un jeu en « plein
/// écran fenêtré » tourne toujours pendant qu'on clique sur un autre écran.
#[derive(Default)]
pub struct Fullscreen {
    /// Sa fenêtre et son programme.
    #[cfg(windows)]
    last: Option<(isize, u32)>,
}

impl Fullscreen {
    #[cfg(windows)]
    pub fn there(&mut self) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        if other_app_fullscreen() {
            let window = unsafe { GetForegroundWindow() };
            self.last = Some((window as isize, owner(window)));
            return true;
        }
        self.last = self.last.filter(|&(window, pid)| {
            let window = window as windows_sys::Win32::Foundation::HWND;
            // Une fenêtre fermée n'a plus de programme.
            pid != 0 && owner(window) == pid && on_screen(window) && covers_screen(window)
        });
        self.last.is_some()
    }

    #[cfg(not(windows))]
    pub fn there(&mut self) -> bool {
        other_app_fullscreen()
    }
}

/// Le programme de cette fenêtre, zéro si elle n'existe pas.
#[cfg(windows)]
fn owner(window: windows_sys::Win32::Foundation::HWND) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// Ni cachée, ni mise de côté par Windows : une application du Store fermée, ou une
/// fenêtre d'un autre bureau virtuel.
#[cfg(windows)]
fn on_screen(window: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    let mut cloaked = 0u32;
    // SAFETY : Windows écrit quatre octets, la taille annoncée.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        );
        IsWindowVisible(window) != 0 && cloaked == 0
    }
}

/// Un moment où ne pas déranger : la même chose, ou une présentation.
#[cfg(windows)]
pub fn busy() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Shell::QUNS_PRESENTATION_MODE;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    let ours = pid == 0 || pid == unsafe { GetCurrentProcessId() };
    !ours && (state() == Some(QUNS_PRESENTATION_MODE) || other_app_fullscreen())
}

#[cfg(not(windows))]
pub fn busy() -> bool {
    false
}

#[cfg(windows)]
fn class_of(window: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut name = [0u16; 64];
    let len = unsafe { GetClassNameW(window, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..len.max(0) as usize])
}

#[cfg(not(windows))]
pub fn other_app_fullscreen() -> bool {
    false
}

/// Fenêtres de Windows qui couvrent l'écran sans être une application : le
/// bureau, le menu Démarrer, le choix d'une fenêtre par Alt + Tab.
#[cfg(any(windows, test))]
fn is_shell(class: &str) -> bool {
    matches!(
        class,
        "#32769"
            | "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "MultitaskingViewFrame"
            | "ForegroundStaging"
    )
}

/// Cette fenêtre remplit-elle tout son écran, barre des tâches comprise ?
#[cfg(windows)]
pub(crate) fn covers_screen(window: windows_sys::Win32::Foundation::HWND) -> bool {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetClientRect, GetWindowLongW, IsIconic, IsZoomed, WS_THICKFRAME,
    };
    unsafe {
        if IsIconic(window) != 0 || is_shell(&class_of(window)) {
            return false;
        }
        // Une fenêtre ordinaire agrandie couvre aussi tout l'écran quand la
        // barre des tâches se masque toute seule.
        let resizable = GetWindowLongW(window, GWL_STYLE) as u32 & WS_THICKFRAME != 0;
        if IsZoomed(window) != 0 && resizable {
            return false;
        }
        let mut inside: RECT = std::mem::zeroed();
        let mut corner = POINT { x: 0, y: 0 };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        if GetClientRect(window, &mut inside) == 0
            || ClientToScreen(window, &mut corner) == 0
            || GetMonitorInfoW(monitor, &mut info) == 0
        {
            return false;
        }
        let whole = info.rcMonitor;
        corner.x <= whole.left
            && corner.y <= whole.top
            && corner.x + inside.right >= whole.right
            && corner.y + inside.bottom >= whole.bottom
    }
}

/// Combien d'images par seconde montre l'écran où est cette fenêtre. Rien : Windows
/// ne le dit pas.
#[cfg(windows)]
pub fn refresh_rate(window: isize) -> Option<u32> {
    use windows_sys::Win32::Graphics::Gdi::{
        DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
    };
    unsafe {
        let monitor = MonitorFromWindow(window as _, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let base: *mut MONITORINFO = (&raw mut info).cast();
        if GetMonitorInfoW(monitor, base) == 0 {
            return None;
        }
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        let name = info.szDevice.as_ptr();
        // Zéro et un veulent dire « la fréquence d'origine », sans la donner.
        (EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode) != 0
            && mode.dmDisplayFrequency >= 20)
            .then_some(mode.dmDisplayFrequency)
    }
}

#[cfg(not(windows))]
pub fn refresh_rate(_window: isize) -> Option<u32> {
    None
}

/// Une autre application, au premier plan, cache-t-elle cette fenêtre en entier ?
#[cfg(windows)]
pub fn covered(window: isize) -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetForegroundWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
        IsIconic, WS_EX_LAYERED, WS_EX_TOPMOST,
    };
    unsafe {
        let front = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(front, &mut pid);
        if front.is_null()
            || pid == GetCurrentProcessId()
            || IsIconic(front) != 0
            || is_shell(&class_of(front))
            // Elle peut laisser voir ce qu'il y a derrière.
            || GetWindowLongW(front, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0
            // La nôtre reste devant toutes les autres.
            || GetWindowLongW(window as _, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0
        {
            return false;
        }
        let (mut over, mut own): (RECT, RECT) = std::mem::zeroed();
        GetWindowRect(front, &mut over) != 0
            && GetWindowRect(window as _, &mut own) != 0
            && holds(
                [over.left, over.top, over.right, over.bottom],
                [own.left, own.top, own.right, own.bottom],
            )
    }
}

#[cfg(not(windows))]
pub fn covered(_window: isize) -> bool {
    false
}

/// Le premier cadre contient-il le second ? Une fenêtre agrandie déborde de l'écran
/// de l'épaisseur de son bord : on ne chipote pas pour quelques pixels.
#[cfg(any(windows, test))]
fn holds(over: [i32; 4], own: [i32; 4]) -> bool {
    const EDGE: i32 = 12;
    own[2] > own[0]
        && over[0] <= own[0] + EDGE
        && over[1] <= own[1] + EDGE
        && over[2] >= own[2] - EDGE
        && over[3] >= own[3] - EDGE
}

/// Un jeu a-t-il pris l'écran pour lui seul (plein écran exclusif) ? Windows ne
/// dessine alors rien par-dessus, et ne montre pas son image aux captures
/// ordinaires.
#[cfg(windows)]
pub fn exclusive() -> bool {
    use windows_sys::Win32::UI::Shell::QUNS_RUNNING_D3D_FULL_SCREEN;
    state() == Some(QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// Ce que Windows dit de l'application au premier plan.
#[cfg(windows)]
fn state() -> Option<i32> {
    use windows_sys::Win32::UI::Shell::SHQueryUserNotificationState;
    STATE.ask(|| {
        let mut state = 0;
        (unsafe { SHQueryUserNotificationState(&mut state) } == 0).then_some(state)
    })
}

#[cfg(windows)]
static STATE: Asked = Asked::new();

/// L'explorateur de Windows tarde-t-il à répondre ? Montrer une fenêtre sans bouton
/// dans la barre des tâches l'attendrait sans limite.
#[cfg(windows)]
pub fn shell_stuck() -> bool {
    state();
    STATE.late()
}

#[cfg(not(windows))]
pub fn shell_stuck() -> bool {
    false
}

/// Une question à l'explorateur de Windows, posée sur un autre fil : il répond en
/// quelques millisecondes, mais s'il est bloqué Windows l'attend 7 secondes à chaque
/// fois, et la fenêtre de Zogmate gelait avec lui.
#[cfg(any(windows, test))]
struct Asked {
    now: std::sync::Mutex<Answer>,
    bell: std::sync::Condvar,
}

#[cfg(any(windows, test))]
struct Answer {
    last: Option<i32>,
    at: Option<std::time::Instant>,
    /// Quand la question a été posée, tant que la réponse n'est pas là.
    asked: Option<std::time::Instant>,
    /// La dernière réponse a trop tardé : rien ne dit qu'il est débloqué.
    slow: bool,
}

#[cfg(any(windows, test))]
impl Asked {
    /// Une réponse sert pendant ce temps.
    const FRESH: std::time::Duration = std::time::Duration::from_millis(100);
    /// On n'attend jamais plus que ça, tous appels compris, avant de le dire bloqué.
    const PATIENCE: std::time::Duration = std::time::Duration::from_millis(150);

    const fn new() -> Self {
        Self {
            now: std::sync::Mutex::new(Answer {
                last: None,
                at: None,
                asked: None,
                slow: false,
            }),
            bell: std::sync::Condvar::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Answer> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// La réponse, ou la dernière connue si celle-ci tarde.
    fn ask(&'static self, question: fn() -> Option<i32>) -> Option<i32> {
        let mut now = self.lock();
        if now.at.is_some_and(|t| t.elapsed() < Self::FRESH) {
            return now.last;
        }
        if now.asked.is_none() {
            let thread = std::thread::Builder::new().name("zog-explorateur".into());
            let asked = thread.spawn(move || {
                let answer = question();
                let mut now = self.lock();
                (now.last, now.at) = (answer, Some(std::time::Instant::now()));
                let asked = now.asked.take();
                now.slow = asked.is_some_and(|t| t.elapsed() >= Self::PATIENCE);
                self.bell.notify_all();
            });
            if asked.is_err() {
                return now.last;
            }
            now.asked = Some(std::time::Instant::now());
        }
        let past = now.asked.map_or(Self::PATIENCE, |t| t.elapsed());
        let left = Self::PATIENCE.saturating_sub(past);
        let wait = self
            .bell
            .wait_timeout_while(now, left, |n| n.asked.is_some());
        wait.unwrap_or_else(|e| e.into_inner()).0.last
    }

    fn late(&self) -> bool {
        let now = self.lock();
        now.slow || now.asked.is_some_and(|t| t.elapsed() >= Self::PATIENCE)
    }
}

#[cfg(not(windows))]
pub fn exclusive() -> bool {
    false
}

/// Titre de la fenêtre au premier plan, vide si c'est une des nôtres : Windows
/// le demanderait au fil de cette fenêtre, et attendrait sa réponse.
#[cfg(windows)]
pub fn title() -> String {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };
    let mut buf = [0u16; 256];
    let n = unsafe {
        let window = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(window, &mut pid);
        if pid == GetCurrentProcessId() {
            return String::new();
        }
        GetWindowTextW(window, buf.as_mut_ptr(), buf.len() as i32)
    };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

#[cfg(not(windows))]
pub fn title() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un explorateur bloqué ne bloque pas Zogmate, et sa réponse finit par servir.
    #[test]
    fn a_stuck_shell_does_not_freeze_us() {
        use std::time::{Duration, Instant};
        static QUICK: Asked = Asked::new();
        let start = Instant::now();
        while QUICK.ask(|| Some(3)) != Some(3) {
            assert!(start.elapsed() < Duration::from_secs(20));
        }
        assert!(!QUICK.late());

        static SLOW: Asked = Asked::new();
        let slow = || {
            std::thread::sleep(Duration::from_secs(2));
            Some(5)
        };
        let start = Instant::now();
        for _ in 0..100 {
            assert_eq!(SLOW.ask(slow), None);
        }
        assert!(start.elapsed() < Duration::from_millis(1500));
        assert!(SLOW.late());
        while SLOW.lock().asked.is_some() {
            assert!(start.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(SLOW.lock().last, Some(5));
        // Une réponse si tardive ne dit pas qu'il est débloqué ; une rapide, si.
        assert!(SLOW.late());
        while SLOW.late() {
            assert!(start.elapsed() < Duration::from_secs(20));
            SLOW.ask(|| Some(5));
        }
    }

    #[test]
    fn the_desktop_is_not_a_game() {
        assert!(is_shell("Progman") && is_shell("WorkerW") && is_shell("#32769"));
        assert!(!is_shell("SDL_app") && !is_shell(""));
    }

    /// Sans fenêtre, comme pendant l'essai, Windows répond quand même.
    #[test]
    fn asking_about_no_window_is_harmless() {
        assert!(refresh_rate(0).is_none_or(|hertz| hertz >= 20));
        assert!(!covered(0));
    }

    /// Un jeu qu'on ne regarde plus compte encore, jusqu'à sa fermeture.
    #[cfg(windows)]
    #[test]
    fn a_game_left_running_still_counts() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SW_HIDE,
            SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE, WS_POPUP,
        };
        let class: Vec<u16> = "Static\0".encode_utf16().collect();
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                class.as_ptr(),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                GetSystemMetrics(SM_CXSCREEN),
                GetSystemMetrics(SM_CYSCREEN),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        assert!(!window.is_null());
        let last = Some((window as isize, owner(window)));
        unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };
        assert!(Fullscreen { last }.there());
        unsafe { ShowWindow(window, SW_HIDE) };
        assert_eq!(Fullscreen { last }.there(), other_app_fullscreen());
        unsafe { DestroyWindow(window) };
        assert_eq!(Fullscreen { last }.there(), other_app_fullscreen());
    }

    /// Une fenêtre fermée entre-temps ne passe pas pour un jeu qui tourne.
    #[cfg(windows)]
    #[test]
    fn a_closed_game_is_forgotten() {
        let mut seen = Fullscreen {
            last: Some((0x7FFF_FFF0, 1234)),
        };
        assert_eq!(seen.there(), other_app_fullscreen());
    }

    #[test]
    fn a_maximised_window_hides_ours_but_a_smaller_one_does_not() {
        let screen = [0, 0, 1920, 1080];
        assert!(holds([-8, -8, 1928, 1048], [100, 100, 1280, 820]));
        assert!(holds(screen, screen));
        // Sur l'autre écran, ou à moitié dessous.
        assert!(!holds(screen, [1920, 0, 3840, 1080]));
        assert!(!holds([0, 0, 900, 1080], [100, 100, 1280, 820]));
        // Une fenêtre sans taille n'est cachée par rien.
        assert!(!holds(screen, [0, 0, 0, 0]));
    }
}

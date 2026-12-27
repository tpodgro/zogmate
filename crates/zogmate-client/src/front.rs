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
    let mut state = 0;
    (unsafe { SHQueryUserNotificationState(&mut state) } == 0).then_some(state)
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

    #[test]
    fn the_desktop_is_not_a_game() {
        assert!(is_shell("Progman") && is_shell("WorkerW") && is_shell("#32769"));
        assert!(!is_shell("SDL_app") && !is_shell(""));
    }
}

//! Une fenêtre qui reste vivante sous Windows. Tant qu'un menu de la barre de
//! titre est ouvert, ou que cette barre est tenue par la souris, Windows garde
//! la main et l'application ne dessinerait plus rien : elle paraîtrait plantée.
//!
//! Et si la fenêtre se bloque vraiment, le journal dit quand et combien de
//! temps : Windows ne le note pas toujours, et n'en donne pas la raison.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

/// L'interface est en train d'être calculée.
static DRAWING: AtomicBool = AtomicBool::new(false);

/// À garder pendant le calcul d'une image.
pub struct Drawing;

impl Drawing {
    pub fn start() -> Self {
        DRAWING.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for Drawing {
    fn drop(&mut self) {
        DRAWING.store(false, Ordering::Relaxed);
    }
}

#[cfg(windows)]
pub use imp::keep;

#[cfg(not(windows))]
pub fn keep(_cc: &eframe::CreationContext<'_>) {}

/// La fenêtre de Zogmate pour Windows, zéro tant qu'elle n'existe pas.
static WINDOW: AtomicIsize = AtomicIsize::new(0);

pub fn window() -> isize {
    WINDOW.load(Ordering::Relaxed)
}

#[cfg(windows)]
mod imp {
    use super::{DRAWING, Ordering, WINDOW};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::cell::Cell;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{RDW_INTERNALPAINT, RDW_UPDATENOW, RedrawWindow};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Nos numéros sur la fenêtre, loin de ceux des bibliothèques.
    const SUBCLASS: usize = 0x5A06;
    const TIMER: usize = 0x5A07;
    /// Une trentaine d'images par seconde suffit le temps d'un menu.
    const EVERY: u32 = 33;
    /// Au-delà, la fenêtre est dite bloquée.
    const STUCK: Duration = Duration::from_secs(2);

    thread_local! {
        /// Messages en cours dans lesquels Windows peut garder la main.
        static DEPTH: Cell<u32> = const { Cell::new(0) };
    }

    pub fn keep(cc: &eframe::CreationContext<'_>) {
        let Ok(RawWindowHandle::Win32(handle)) = cc.window_handle().map(|h| h.as_raw()) else {
            return;
        };
        let window = handle.hwnd.get();
        WINDOW.store(window, Ordering::Relaxed);
        redraw_in_menus(window as HWND);
        let thread = std::thread::Builder::new().name("zog-veille".into());
        if let Err(e) = thread.spawn(move || watch(window as HWND)) {
            tracing::warn!("surveillance de la fenêtre : {e}");
        }
    }

    pub(super) fn redraw_in_menus(window: HWND) {
        // SAFETY : notre fenêtre, sur son propre fil.
        unsafe { SetWindowSubclass(window, Some(on_message), SUBCLASS, 0) };
    }

    unsafe extern "system" fn on_message(
        window: HWND,
        msg: u32,
        w: WPARAM,
        l: LPARAM,
        _: usize,
        _: usize,
    ) -> LRESULT {
        // SAFETY : la fenêtre du message, sur son propre fil.
        unsafe {
            match msg {
                WM_TIMER if w == TIMER => {
                    // Tout de suite : un menu ouvert ne laisse pas passer les
                    // demandes de dessin ordinaires.
                    let how = RDW_INTERNALPAINT | RDW_UPDATENOW;
                    RedrawWindow(window, null(), null_mut(), how);
                    0
                }
                WM_ENTERMENULOOP => {
                    SetTimer(window, TIMER, EVERY, None);
                    DefSubclassProc(window, msg, w, l)
                }
                WM_EXITMENULOOP => {
                    if DEPTH.get() == 0 {
                        KillTimer(window, TIMER);
                    }
                    DefSubclassProc(window, msg, w, l)
                }
                // Windows peut ne rendre la main qu'une fois le menu fermé ou
                // la souris relâchée.
                WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP | WM_CONTEXTMENU
                | WM_SYSCOMMAND => {
                    if DEPTH.replace(DEPTH.get() + 1) == 0 {
                        SetTimer(window, TIMER, EVERY, None);
                    }
                    let answer = DefSubclassProc(window, msg, w, l);
                    DEPTH.set(DEPTH.get() - 1);
                    if DEPTH.get() == 0 {
                        KillTimer(window, TIMER);
                    }
                    answer
                }
                _ => DefSubclassProc(window, msg, w, l),
            }
        }
    }

    /// Demande à la fenêtre si elle répond, jusqu'à ce qu'elle disparaisse.
    fn watch(window: HWND) {
        // SAFETY : un message vide, à une fenêtre qui peut avoir disparu.
        let answers = |wait: Duration| unsafe {
            let mut out = 0;
            let wait = wait.as_millis() as u32;
            SendMessageTimeoutW(window, WM_NULL, 0, 0, SMTO_NORMAL, wait, &mut out) != 0
        };
        while unsafe { IsWindow(window) } != 0 {
            std::thread::sleep(Duration::from_secs(1));
            let asked = Instant::now();
            // Un refus immédiat : la fenêtre se ferme.
            if answers(STUCK) || asked.elapsed() < STUCK {
                continue;
            }
            let place = match DRAWING.load(Ordering::Relaxed) {
                true => "en calculant l'interface",
                false => "hors de l'interface (affichage ou système)",
            };
            tracing::warn!("la fenêtre ne répond plus, {place}");
            while unsafe { IsWindow(window) } != 0 && !answers(STUCK) {
                std::thread::sleep(Duration::from_millis(50));
            }
            let lasted = asked.elapsed().as_secs_f32();
            tracing::warn!("la fenêtre répond de nouveau, après {lasted:.1} s");
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::imp::redraw_in_menus;
    use std::cell::Cell;
    use std::ptr::{null, null_mut};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Gdi::ValidateRect;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    thread_local!(static DRAWN: Cell<u32> = const { Cell::new(0) });

    /// Distribue les messages pendant un moment, comme le fait un menu ouvert.
    fn pump(during: Duration) {
        let start = Instant::now();
        while start.elapsed() < during {
            // SAFETY : les messages de ce fil.
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        match msg {
            WM_PAINT => {
                DRAWN.set(DRAWN.get() + 1);
                unsafe { ValidateRect(hwnd, null()) };
                0
            }
            WM_SYSCOMMAND => {
                pump(Duration::from_millis(600));
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
        }
    }

    #[test]
    fn the_window_keeps_drawing_while_a_menu_is_open() {
        let class: Vec<u16> = "ZogmateMenuTest\0".encode_utf16().collect();
        // SAFETY : une fenêtre de ce fil, détruite à la fin.
        unsafe {
            let mut info: WNDCLASSW = std::mem::zeroed();
            info.lpfnWndProc = Some(on_message);
            info.lpszClassName = class.as_ptr();
            RegisterClassW(&info);
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                0,
                0,
                40,
                40,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            redraw_in_menus(hwnd);
            pump(Duration::from_millis(100));
            DRAWN.set(0);
            SendMessageW(hwnd, WM_SYSCOMMAND, SC_KEYMENU as usize, 0);
            let during = DRAWN.replace(0);
            pump(Duration::from_millis(300));
            let after = DRAWN.get();
            DestroyWindow(hwnd);
            assert!(during >= 5, "{during} images pendant le menu");
            assert!(after <= 1, "{after} images une fois le menu fermé");
        }
    }
}

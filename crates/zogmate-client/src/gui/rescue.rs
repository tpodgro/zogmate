//! Quand la fenêtre ne peut pas s'ouvrir. Zogmate dessine avec OpenGL, que Windows ne
//! fournit pas : il vient du pilote de la carte graphique. Sur un vieux PC, Windows
//! pose souvent un pilote qui ne l'a pas.
//!
//! ANGLE traduit OpenGL vers DirectX, que tous les pilotes ont, et que Windows sait faire
//! sans carte graphique. Zogmate se relance donc en passant par lui. Si rien ne marche, il dit pourquoi :
//! sans cela, il se fermerait sans un mot.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// Posée par un Zogmate qui n'a pas pu s'ouvrir, pour celui qu'il relance.
#[cfg(windows)]
const AGAIN: &str = "ZOGMATE_PAR_DIRECTX";

static OPENED: AtomicBool = AtomicBool::new(false);
/// Ce Zogmate est celui qu'on a relancé.
#[cfg(windows)]
static LAST_TRY: AtomicBool = AtomicBool::new(false);

/// La fenêtre est là : ce qui arrive ensuite est une autre histoire.
pub fn opened() {
    OPENED.store(true, Relaxed);
}

/// Livré à côté de l'application (voir `installer/angle.sh`).
#[cfg(windows)]
fn angle() -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.with_file_name("av_libglesv2.dll").is_file()
}

/// À appeler avant d'ouvrir la fenêtre. Vrai s'il faut passer par ANGLE.
#[cfg(windows)]
pub fn through_directx() -> bool {
    if std::env::var_os(AGAIN).is_none() {
        return false;
    }
    LAST_TRY.store(true, Relaxed);
    // Ce que Zogmate lancera ensuite, une mise à jour par exemple, n'en hérite pas.
    // SAFETY : sous Windows, un autre fil peut lire l'environnement pendant ce temps.
    unsafe { std::env::remove_var(AGAIN) };
    tracing::info!("affichage par DirectX");
    angle()
}

#[cfg(not(windows))]
pub fn through_directx() -> bool {
    false
}

/// La fenêtre ne s'est pas ouverte. Vrai si un autre Zogmate prend la suite.
#[cfg(windows)]
pub fn failed() -> bool {
    if OPENED.load(Relaxed) {
        return false;
    }
    if !LAST_TRY.load(Relaxed) && angle() {
        let again = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .args(std::env::args_os().skip(1))
                .env(AGAIN, "1")
                .spawn()
        });
        match again {
            Ok(_) => return true,
            Err(e) => tracing::warn!("relance impossible : {e}"),
        }
    }
    explain();
    false
}

#[cfg(not(windows))]
pub fn failed() -> bool {
    false
}

#[cfg(windows)]
fn explain() {
    use super::i18n::{self, tr};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };

    i18n::set("");
    let text = tr(
        "Zogmate n'a pas pu ouvrir sa fenêtre : le pilote de la carte graphique de ce PC est absent ou trop ancien.\n\nInstalle celui du fabricant (Intel, AMD ou NVIDIA), puis redémarre le PC.\n\nEn attendant, Zogmate marche aussi dans un navigateur : app.zogmate.com",
    );
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY : deux textes terminés par zéro, qui vivent jusqu'à la réponse.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide("Zogmate").as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

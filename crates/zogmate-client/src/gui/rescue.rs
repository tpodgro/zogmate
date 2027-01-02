//! Quand la fenêtre ne peut pas s'ouvrir. Zogmate dessine avec OpenGL, que Windows ne
//! fournit pas : il vient du pilote de la carte graphique. Sur un vieux PC, Windows
//! pose souvent un pilote qui ne l'a pas.
//!
//! Edge et Chrome apportent ANGLE, qui traduit OpenGL vers DirectX, que tous les pilotes
//! ont. Zogmate se relance donc en passant par lui. Si rien ne marche, il dit pourquoi :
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

/// Un dossier de version (« 131.0.2903.86 »), à comparer aux autres.
#[cfg(any(windows, test))]
fn version(name: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = name.split('.').map(|n| n.parse().ok()).collect();
    parts.filter(|p| p.len() == 4)
}

/// Le dossier d'ANGLE le plus récent. Seulement là où il faut être administrateur pour
/// écrire : personne d'autre n'a pu y glisser son programme.
#[cfg(windows)]
fn angle() -> Option<std::path::PathBuf> {
    let homes = [
        ("ProgramFiles(x86)", r"Microsoft\Edge\Application"),
        ("ProgramFiles(x86)", r"Microsoft\EdgeWebView\Application"),
        ("ProgramFiles", r"Microsoft\Edge\Application"),
        ("ProgramFiles", r"Google\Chrome\Application"),
    ];
    homes.iter().find_map(|(root, home)| {
        let home = std::path::PathBuf::from(std::env::var_os(root)?).join(home);
        let found = std::fs::read_dir(home).ok()?.flatten();
        let found = found.filter_map(|d| Some((version(d.file_name().to_str()?)?, d.path())));
        let whole = |dir: &std::path::Path| {
            ["libEGL.dll", "libGLESv2.dll"]
                .iter()
                .all(|dll| dir.join(dll).is_file())
        };
        let (_, dir) = found.filter(|(_, dir)| whole(dir)).max()?;
        Some(dir)
    })
}

/// À appeler avant d'ouvrir la fenêtre. Vrai s'il faut passer par ANGLE.
#[cfg(windows)]
pub fn through_directx() -> bool {
    use std::os::windows::ffi::OsStrExt as _;
    use windows_sys::Win32::System::LibraryLoader::AddDllDirectory;

    if std::env::var_os(AGAIN).is_none() {
        return false;
    }
    LAST_TRY.store(true, Relaxed);
    // Ce que Zogmate lancera ensuite, une mise à jour par exemple, n'en hérite pas.
    // SAFETY : sous Windows, un autre fil peut lire l'environnement pendant ce temps.
    unsafe { std::env::remove_var(AGAIN) };
    let Some(dir) = angle() else { return false };
    tracing::info!("affichage par DirectX : {}", dir.display());
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY : un chemin terminé par zéro.
    !unsafe { AddDllDirectory(wide.as_ptr()) }.is_null()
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
    if !LAST_TRY.load(Relaxed) && angle().is_some() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_version_wins() {
        let all = ["131.0.2903.86", "99.0.1150.30", "SetupMetrics", "131.0"];
        let best = all.iter().filter_map(|n| Some((version(n)?, n))).max();
        assert_eq!(best.unwrap().1, &"131.0.2903.86");
    }
}

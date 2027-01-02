//! L'icône de Zogmate épinglé à la barre des tâches, version du Microsoft Store.
//!
//! Épingler le raccourci du bureau en fait une copie, qui va chercher son icône
//! dans le dossier de la version installée. Windows supprime ce dossier à chaque
//! mise à jour sans corriger la copie, et montre alors une page blanche. On lui
//! donne une icône rangée là où les mises à jour ne passent pas.

use anyhow::{Context, Result};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, IPersistFile,
    STGM_READWRITE,
};
use windows::Win32::UI::Shell::{
    IShellLinkW, SHCNE_UPDATEITEM, SHCNF_PATHW, SHChangeNotify, ShellLink,
};
use windows::core::{HSTRING, Interface, PCWSTR};

/// L'icône, dans le paquet du Store (installer/msix/build.ps1).
const ICON: &str = "zogmate.ico";
/// Les raccourcis épinglés, dans les données de l'utilisateur.
const PINNED: &str = r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";

/// Répare, sans faire attendre l'ouverture.
pub fn mend_soon() {
    let thread = std::thread::Builder::new().name("zog-epingle".into());
    let _ = thread.spawn(|| match mend() {
        Ok(0) => {}
        Ok(n) => tracing::info!("barre des tâches : icône réparée ({n})"),
        Err(e) => tracing::warn!("barre des tâches : icône non réparée : {e:#}"),
    });
}

fn mend() -> Result<usize> {
    let exe = std::env::current_exe()?;
    let package = exe.parent().context("dossier du paquet")?;
    let name = package.file_name().and_then(|n| n.to_str());
    let family = name.and_then(family).context("nom du paquet")?;
    let pinned = PathBuf::from(std::env::var_os("APPDATA").context("APPDATA")?).join(PINNED);
    if !pinned.is_dir() {
        return Ok(0);
    }
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA")?);
    let icon = local
        .join("Packages")
        .join(&family)
        .join("LocalState")
        .join(ICON);
    let fresh = std::fs::read(package.join(ICON)).context("icône du paquet")?;
    if std::fs::read(&icon).ok().as_ref() != Some(&fresh) {
        std::fs::write(&icon, &fresh).context("copie de l'icône")?;
    }
    mend_in(&pinned, &format!("{family}!Zogmate"), &icon)
}

/// « Nom_1.2.3.0_x64__éditeur » devient « Nom_éditeur ».
fn family(package: &str) -> Option<String> {
    let (name, _) = package.split_once('_')?;
    let (_, publisher) = package.rsplit_once('_')?;
    Some(format!("{name}_{publisher}"))
}

/// Donne `icon` aux raccourcis de `dir` qui ouvrent l'application `app`. Ne
/// touche pas aux autres, et renvoie le nombre de ceux qui ont changé.
fn mend_in(dir: &Path, app: &str, icon: &Path) -> Result<usize> {
    let app: Vec<u8> = app.encode_utf16().flat_map(u16::to_le_bytes).collect();
    // SAFETY : COM reste ouvert sur ce fil, qui ne sert qu'à ça.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut mended = 0;
    for entry in std::fs::read_dir(dir)?.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "lnk") {
            continue;
        }
        let ours = std::fs::read(&path).is_ok_and(|b| b.windows(app.len()).any(|w| w == app));
        if ours && set_icon(&path, icon)? {
            mended += 1;
        }
    }
    Ok(mended)
}

fn open(path: &Path) -> Result<(IShellLinkW, IPersistFile)> {
    // SAFETY : COM est ouvert par l'appelant.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(&HSTRING::from(path), STGM_READWRITE)?;
        Ok((link, file))
    }
}

fn icon_of(link: &IShellLinkW) -> PathBuf {
    let (mut text, mut index) = ([0u16; 1024], 0);
    // SAFETY : Windows écrit dans `text`, terminé par zéro.
    if unsafe { link.GetIconLocation(&mut text, &mut index) }.is_err() {
        return PathBuf::new();
    }
    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
    std::ffi::OsString::from_wide(&text[..end]).into()
}

fn set_icon(path: &Path, icon: &Path) -> Result<bool> {
    let (link, file) = open(path)?;
    if icon_of(&link) == icon {
        return Ok(false);
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY : les textes vivent pendant les appels.
    unsafe {
        link.SetIconLocation(&HSTRING::from(icon), 0)?;
        file.Save(PCWSTR(wide.as_ptr()), true)?;
        let item = Some(wide.as_ptr().cast());
        SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, item, None);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_package_has_a_family() {
        let name = "TOMAZKI.Zogmate_0.47.1.0_x64__cj56jtk60z7yt";
        assert_eq!(
            family(name).as_deref(),
            Some("TOMAZKI.Zogmate_cj56jtk60z7yt")
        );
        assert_eq!(family("release"), None);
    }

    #[test]
    fn only_our_pin_gets_our_icon_and_only_once() {
        let dir = std::env::temp_dir().join(format!("zog-epingles-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str, app: &str| {
            let path = dir.join(name);
            // SAFETY : COM ouvert sur ce fil, textes en vie pendant les appels.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(&HSTRING::from(r"C:\Windows\notepad.exe"))
                    .unwrap();
                link.SetDescription(&HSTRING::from(app)).unwrap();
                link.SetIconLocation(&HSTRING::from(r"C:\parti\zogmate.exe"), 0)
                    .unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(&HSTRING::from(path.as_path()), true).unwrap();
            }
            path
        };
        let ours = make("Zogmate.lnk", "Zog_abc!Zogmate");
        let other = make("Autre.lnk", "Autre_abc!Autre");
        let icon = dir.join(ICON);
        assert_eq!(mend_in(&dir, "Zog_abc!Zogmate", &icon).unwrap(), 1);
        assert_eq!(icon_of(&open(&ours).unwrap().0), icon);
        let kept = icon_of(&open(&other).unwrap().0);
        assert_eq!(kept, Path::new(r"C:\parti\zogmate.exe"));
        assert_eq!(mend_in(&dir, "Zog_abc!Zogmate", &icon).unwrap(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

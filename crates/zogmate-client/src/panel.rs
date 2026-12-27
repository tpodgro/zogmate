//! La forme de l'image sur la dalle, quand elle n'est pas celle de ses pixels.
//!
//! Un jeu en 4/3 étiré envoie 1280 × 960 à un écran 16/9 : la carte graphique ou
//! l'écran l'élargit ensuite, et aucune capture ne voit cet étirement. Sans le
//! refaire, ceux qui regardent auraient des bandes noires sur les côtés.

/// Ce qui arrive à une image qui n'a pas la forme de la dalle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Scaling {
    /// La carte graphique l'étire.
    Fills,
    /// La carte graphique garde ses proportions : le joueur aussi a des bandes.
    Keeps,
    /// C'est l'écran qui décide, et il ne le dit pas.
    Unknown,
}

/// La dalle montre-t-elle étirée une image de cette taille ?
#[cfg_attr(not(windows), allow(dead_code))]
fn stretched(image: (u32, u32), panel: (u32, u32), scaling: Scaling) -> bool {
    if image.0 == 0 || image.1 == 0 || panel.0 == 0 || panel.1 == 0 {
        return false;
    }
    let shape = |(w, h): (u32, u32)| w as f32 / h as f32;
    let wider = shape(panel) / shape(image);
    match scaling {
        Scaling::Keeps => false,
        Scaling::Fills => !(0.97..1.03).contains(&wider),
        // Presque tous les écrans étirent le 4/3 et le 16/10. Du 16/9 sur un
        // écran ultra-large garde souvent ses bandes : on n'y touche pas.
        Scaling::Unknown => wider > 1.03 && shape(image) < 1.7,
    }
}

/// Les proportions sous lesquelles l'écran `name` montre une image de cette
/// taille, si elle y est étirée.
#[cfg(windows)]
pub fn shape(name: &[u16; 32], image: (u32, u32)) -> Option<(u32, u32)> {
    let (panel, scaling) = ask(name)?;
    stretched(image, panel, scaling).then_some(panel)
}

/// Taille de la dalle, dans le sens où elle est tournée, et ce que la carte
/// graphique fait des autres tailles.
#[cfg(windows)]
fn ask(name: &[u16; 32]) -> Option<((u32, u32), Scaling)> {
    use std::mem::{size_of, zeroed};
    use std::ptr::null_mut;
    use windows_sys::Win32::Devices::Display::*;

    unsafe {
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != 0 {
            return None;
        }
        let mut path: Vec<DISPLAYCONFIG_PATH_INFO> = vec![zeroed(); paths as usize];
        let mut mode: Vec<DISPLAYCONFIG_MODE_INFO> = vec![zeroed(); modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path.as_mut_ptr(),
            &mut modes,
            mode.as_mut_ptr(),
            null_mut(),
        ) != 0
        {
            return None;
        }
        path.truncate(paths as usize);
        let target = path.iter().find_map(|p| {
            let mut source: DISPLAYCONFIG_SOURCE_DEVICE_NAME = zeroed();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            let ok = DisplayConfigGetDeviceInfo(&mut source as *mut _ as *mut _) == 0;
            (ok && source.viewGdiDeviceName == *name).then_some(p.targetInfo)
        })?;
        // La définition d'origine de l'écran, celle qu'il annonce lui-même.
        let mut native: DISPLAYCONFIG_TARGET_PREFERRED_MODE = zeroed();
        native.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_PREFERRED_MODE;
        native.header.size = size_of::<DISPLAYCONFIG_TARGET_PREFERRED_MODE>() as u32;
        native.header.adapterId = target.adapterId;
        native.header.id = target.id;
        if DisplayConfigGetDeviceInfo(&mut native as *mut _ as *mut _) != 0 {
            return None;
        }
        let turned = matches!(
            target.rotation,
            DISPLAYCONFIG_ROTATION_ROTATE90 | DISPLAYCONFIG_ROTATION_ROTATE270
        );
        let panel = if turned {
            (native.height, native.width)
        } else {
            (native.width, native.height)
        };
        let scaling = match target.scaling {
            DISPLAYCONFIG_SCALING_STRETCHED => Scaling::Fills,
            DISPLAYCONFIG_SCALING_CENTERED | DISPLAYCONFIG_SCALING_ASPECTRATIOCENTEREDMAX => {
                Scaling::Keeps
            }
            _ => Scaling::Unknown,
        };
        Some((panel, scaling))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HD: (u32, u32) = (1920, 1080);

    #[test]
    fn a_4_3_game_is_stretched_like_on_the_panel() {
        for image in [(1280, 960), (1440, 1080), (1024, 768), (1680, 1050)] {
            assert!(stretched(image, HD, Scaling::Fills));
            assert!(stretched(image, HD, Scaling::Unknown));
            // Le joueur a choisi les bandes noires.
            assert!(!stretched(image, HD, Scaling::Keeps));
        }
    }

    #[test]
    fn the_right_shape_is_left_alone() {
        for scaling in [Scaling::Fills, Scaling::Unknown] {
            assert!(!stretched(HD, HD, scaling));
            assert!(!stretched((1366, 768), HD, scaling));
            assert!(!stretched((2560, 1440), HD, scaling));
            // Écran debout.
            assert!(!stretched((1080, 1920), (1080, 1920), scaling));
            assert!(!stretched((0, 0), HD, scaling));
        }
        // 16/9 sur un écran ultra-large, ou sur un projecteur 4096 × 2160.
        assert!(!stretched(HD, (3440, 1440), Scaling::Unknown));
        assert!(!stretched((3840, 2160), (4096, 2160), Scaling::Unknown));
        assert!(stretched(HD, (3440, 1440), Scaling::Fills));
    }

    /// Windows répond pour l'écran de cette machine, ou refuse sans dommage.
    #[cfg(windows)]
    #[test]
    fn windows_knows_the_panel() {
        let mut name = [0u16; 32];
        for (to, from) in name.iter_mut().zip("\\\\.\\DISPLAY1".encode_utf16()) {
            *to = from;
        }
        println!("dalle : {:?}", ask(&name));
        assert_eq!(ask(&[0; 32]), None);
    }
}

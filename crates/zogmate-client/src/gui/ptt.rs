//! Touche « appuyer pour parler ». Sous Windows elle est globale : elle
//! fonctionne même quand Zogmate est en arrière-plan (en jeu, par exemple).
use crate::i18n::tr;

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    pub const GLOBAL: bool = true;

    pub fn is_down(vk: u32) -> bool {
        vk != 0 && unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0
    }

    /// Première touche actuellement enfoncée (pour le choix de la touche).
    pub fn any_down() -> Option<u32> {
        // On ignore les codes génériques (Maj/Ctrl/Alt sans côté) au profit
        // des codes gauche/droite, et le clic gauche qui sert à cliquer.
        (2u32..=254)
            .filter(|vk| !matches!(vk, 0x10..=0x12))
            .find(|&vk| is_down(vk))
    }
}

#[cfg(not(windows))]
mod imp {
    pub const GLOBAL: bool = false;
    pub fn is_down(_vk: u32) -> bool {
        false
    }
    pub fn any_down() -> Option<u32> {
        None
    }
}

pub use imp::*;

pub fn key_name(vk: u32) -> String {
    match vk {
        0x02 => tr("Clic droit").into(),
        0x04 => tr("Clic molette").into(),
        0x05 => tr("Souris 4").into(),
        0x06 => tr("Souris 5").into(),
        0x08 => tr("Retour arrière").into(),
        0x09 => tr("Tab").into(),
        0x0D => tr("Entrée").into(),
        0x14 => tr("Verr. Maj").into(),
        0x1B => tr("Échap").into(),
        0x20 => tr("Espace").into(),
        0x21 => tr("Page préc.").into(),
        0x22 => tr("Page suiv.").into(),
        0x23 => tr("Fin").into(),
        0x24 => tr("Début").into(),
        0x25 => tr("Flèche gauche").into(),
        0x26 => tr("Flèche haut").into(),
        0x27 => tr("Flèche droite").into(),
        0x28 => tr("Flèche bas").into(),
        0x2D => tr("Inser").into(),
        0x2E => tr("Suppr").into(),
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk)
            .map(|c| c.to_string())
            .unwrap_or_default(),
        0x60..=0x69 => tf!("Pavé num. {}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0xA0 => tr("Maj gauche").into(),
        0xA1 => tr("Maj droite").into(),
        0xA2 => tr("Ctrl gauche").into(),
        0xA3 => tr("Ctrl droit").into(),
        0xA4 => tr("Alt gauche").into(),
        0xA5 => tr("Alt Gr").into(),
        0xC0 => "²".into(),
        other => tf!("Touche {}", format!("{other:#04X}")),
    }
}

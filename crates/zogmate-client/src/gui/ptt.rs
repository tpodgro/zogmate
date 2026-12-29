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

    /// Touches enfoncées (pour le choix d'une touche).
    pub fn all_down() -> Vec<u32> {
        // On ignore les codes génériques (Maj/Ctrl/Alt sans côté) au profit
        // des codes gauche/droite, et le clic gauche qui sert à cliquer.
        (2u32..=254)
            .filter(|vk| !matches!(vk, 0x10..=0x12))
            .filter(|&vk| is_down(vk))
            .collect()
    }

    pub fn feed(_ctx: &eframe::egui::Context) {}

    /// Temps depuis la dernière touche ou le dernier mouvement de souris.
    pub fn idle() -> std::time::Duration {
        use windows_sys::Win32::System::SystemInformation::GetTickCount;
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        let ms = unsafe {
            if GetLastInputInfo(&mut info) == 0 {
                return std::time::Duration::MAX;
            }
            GetTickCount().wrapping_sub(info.dwTime)
        };
        std::time::Duration::from_millis(ms as u64)
    }
}

/// Ailleurs, seules les touches reçues par la fenêtre sont connues.
#[cfg(not(windows))]
mod imp {
    use eframe::egui;
    use std::collections::BTreeSet;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    pub const GLOBAL: bool = false;

    static DOWN: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);

    fn code(key: egui::Key) -> Option<u32> {
        let name = key.name();
        if let [c] = name.as_bytes()
            && c.is_ascii_alphanumeric()
        {
            return Some(*c as u32);
        }
        if key == egui::Key::Escape {
            return Some(0x1B);
        }
        let n: u32 = name.strip_prefix('F')?.parse().ok()?;
        (1..=24).contains(&n).then_some(0x6F + n)
    }

    /// Touches et boutons de souris tenus, avec les codes de Windows.
    fn pressed(i: &egui::InputState) -> BTreeSet<u32> {
        use egui::PointerButton::{Extra1, Extra2, Middle, Secondary};
        let mut down: BTreeSet<u32> = i.keys_down.iter().filter_map(|k| code(*k)).collect();
        // Le côté n'est pas connu : on dit « gauche ».
        let m = i.modifiers;
        // Une fenêtre qui n'est plus devant peut manquer le relâchement d'un bouton.
        let mouse = |b| i.focused && i.pointer.button_down(b);
        for (on, vk) in [
            (m.shift, 0xA0),
            (m.ctrl, 0xA2),
            (m.alt, 0xA4),
            (mouse(Secondary), 0x02),
            (mouse(Middle), 0x04),
            (mouse(Extra1), 0x05),
            (mouse(Extra2), 0x06),
        ] {
            if on {
                down.insert(vk);
            }
        }
        down
    }

    pub fn feed(ctx: &egui::Context) {
        let (down, busy) = ctx.input(|i| (pressed(i), !i.events.is_empty()));
        if let Ok(mut d) = DOWN.lock() {
            *d = down;
        }
        if busy && let Ok(mut l) = LAST.lock() {
            *l = Some(Instant::now());
        }
    }

    pub fn is_down(vk: u32) -> bool {
        DOWN.lock().is_ok_and(|d| d.contains(&vk))
    }

    pub fn all_down() -> Vec<u32> {
        DOWN.lock()
            .map_or(Vec::new(), |d| d.iter().copied().collect())
    }

    pub fn idle() -> Duration {
        let last = LAST.lock().ok().and_then(|l| *l);
        last.map_or(Duration::MAX, |l| l.elapsed())
    }

    #[test]
    fn mouse_buttons_are_keys() {
        use egui::PointerButton::{Extra1, Extra2, Middle, Primary, Secondary};
        let ctx = egui::Context::default();
        let step = |button, pressed_now, focused| {
            let event = egui::Event::PointerButton {
                pos: egui::pos2(5.0, 5.0),
                button,
                pressed: pressed_now,
                modifiers: egui::Modifiers::NONE,
            };
            ctx.begin_pass(egui::RawInput {
                events: vec![event],
                focused,
                ..Default::default()
            });
            let down = ctx.input(pressed);
            let _ = ctx.end_pass();
            down.into_iter().collect::<Vec<_>>()
        };
        for (button, vk) in [
            (Secondary, 0x02),
            (Middle, 0x04),
            (Extra1, 0x05),
            (Extra2, 0x06),
        ] {
            assert_eq!(step(button, true, true), [vk]);
            assert!(step(button, false, true).is_empty());
        }
        // Le clic gauche sert à cliquer.
        assert!(step(Primary, true, true).is_empty());
        assert!(step(Extra1, true, false).is_empty());
    }
}

pub use imp::*;

/// Touches qu'un raccourci peut réunir.
pub const MOST: usize = 3;

/// Où chaque touche est rangée dans un raccourci : un octet lui suffit. Les deux
/// premières gardent leur place d'avant, quand un raccourci n'en avait que deux.
const PLACES: [u32; MOST] = [0, 16, 8];

/// Un raccourci est une touche, ou jusqu'à [`MOST`] touches tenues ensemble.
pub fn parts(combo: u32) -> impl Iterator<Item = u32> {
    PLACES
        .into_iter()
        .map(move |place| combo >> place & 0xFF)
        .filter(|k| *k != 0)
}

/// Raccourci fait de ces touches ([`MOST`] au plus), Ctrl, Alt et Maj en premier.
pub fn combo(keys: &[u32]) -> u32 {
    let mut keys = keys.to_vec();
    keys.sort_by_key(|k| (!matches!(k, 0xA0..=0xA5 | 0x5B | 0x5C), *k));
    keys.iter()
        .zip(PLACES)
        .fold(0, |combo, (k, place)| combo | (k & 0xFF) << place)
}

/// Toutes les touches de `inner` sont-elles dans `outer` ?
pub fn includes(outer: u32, inner: u32) -> bool {
    inner != 0 && parts(inner).all(|k| parts(outer).any(|o| o == k))
}

/// Toutes les touches du raccourci sont-elles tenues ?
pub fn held(combo: u32) -> bool {
    combo != 0 && parts(combo).all(is_down)
}

pub fn combo_name(combo: u32) -> String {
    parts(combo).map(key_name).collect::<Vec<_>>().join(" + ")
}

fn key_name(vk: u32) -> String {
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
        0x5B | 0x5C => "Windows".into(),
        0xC0 => "²".into(),
        other => tf!("Touche {}", format!("{other:#04X}")),
    }
}

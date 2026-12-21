//! Lecture à voix haute du message d'un poke, avec la synthèse vocale du
//! système : rien n'est chargé tant qu'aucun message n'est lu, et aucune voix
//! n'est fournie avec l'application.
//!
//! Les voix dépendent de ce qui est installé sur le PC de celui qui écoute :
//! l'expéditeur choisit un genre de voix, pas une voix précise.

use std::sync::atomic::{AtomicBool, Ordering};

/// Genre de voix demandé par l'expéditeur (voir `zogmate_proto::POKE_VOICES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Voice {
    Female,
    Male,
    Deep,
    High,
}

impl Voice {
    pub const ALL: [Voice; 4] = [Voice::Female, Voice::Male, Voice::Deep, Voice::High];

    pub fn from_wire(n: u8) -> Option<Self> {
        match n {
            1 => Some(Voice::Female),
            2 => Some(Voice::Male),
            3 => Some(Voice::Deep),
            4 => Some(Voice::High),
            _ => None,
        }
    }

    pub fn wire(self) -> u8 {
        match self {
            Voice::Female => 1,
            Voice::Male => 2,
            Voice::Deep => 3,
            Voice::High => 4,
        }
    }

    /// Nom affiché (en français, à traduire par l'interface).
    pub fn label(self) -> &'static str {
        match self {
            Voice::Female => "Voix féminine",
            Voice::Male => "Voix masculine",
            Voice::Deep => "Voix grave",
            Voice::High => "Voix aiguë",
        }
    }

    /// Hauteur (-10 à 10) et débit (-10 à 10) appliqués à la voix.
    fn tuning(self) -> (i32, i32) {
        match self {
            Voice::Female => (0, 0),
            Voice::Male => (-3, 0),
            Voice::Deep => (-10, -2),
            Voice::High => (10, 2),
        }
    }

    fn female(self) -> bool {
        matches!(self, Voice::Female | Voice::High)
    }
}

/// Une seule lecture à la fois : les suivantes sont ignorées tant qu'elle dure.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Lit `text` à voix haute après `delay`, sans bloquer. `volume` va de 0 à 1.
pub fn speak(text: &str, voice: Voice, english: bool, volume: f32, delay: std::time::Duration) {
    let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    if text.trim().is_empty() || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let volume = volume.clamp(0.0, 1.0);
    let spawned = std::thread::Builder::new()
        .name("lecture".into())
        .spawn(move || {
            std::thread::sleep(delay);
            let _ = system::speak(&text, voice, english, volume);
            BUSY.store(false, Ordering::SeqCst);
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::SeqCst);
    }
}

/// Texte balisé pour la synthèse vocale de Windows (SAPI).
#[cfg_attr(not(windows), allow(dead_code))]
fn sapi_markup(text: &str, voice: Voice, english: bool) -> String {
    let mut escaped = String::with_capacity(text.len() + 16);
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            c => escaped.push(c),
        }
    }
    let (pitch, rate) = voice.tuning();
    // 40C : français, 409 : anglais. Sans voix de cette langue ou de ce
    // genre, Windows garde sa voix par défaut.
    let language = if english { "409" } else { "40C" };
    let gender = if voice.female() { "Female" } else { "Male" };
    format!(
        "<voice required=\"Language={language}\" optional=\"Gender={gender}\">\
         <pitch absmiddle=\"{pitch}\"><rate absspeed=\"{rate}\">{escaped}</rate></pitch></voice>"
    )
}

#[cfg(windows)]
mod system {
    use super::Voice;
    use windows::Win32::Media::Speech::{ISpVoice, SpVoice};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
    };
    use windows::core::PCWSTR;

    /// `SPF_IS_XML` : le texte contient des balises.
    const IS_XML: u32 = 8;

    pub fn speak(text: &str, voice: Voice, english: bool, volume: f32) -> Result<(), String> {
        let markup: Vec<u16> = super::sapi_markup(text, voice, english)
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: COM est initialisé puis libéré sur ce fil, qui ne sert qu'à
        // cette lecture ; `markup` se termine par un zéro et vit jusqu'à la
        // fin de l'appel, qui ne rend la main qu'une fois la lecture finie.
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if init.is_err() {
                return Err(format!("{init:?}"));
            }
            let result = (|| -> windows::core::Result<()> {
                let sp: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
                sp.SetVolume((volume * 100.0).round() as u16)?;
                sp.Speak(PCWSTR(markup.as_ptr()), IS_XML, None)
            })();
            CoUninitialize();
            result.map_err(|e| e.to_string())
        }
    }
}

#[cfg(not(windows))]
mod system {
    use super::Voice;
    use std::process::{Command, Stdio};

    fn run(program: &str, args: &[String]) -> bool {
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Passe par le programme de synthèse du système, s'il y en a un.
    pub fn speak(text: &str, voice: Voice, english: bool, volume: f32) -> Result<(), String> {
        let (pitch, rate) = voice.tuning();
        let language = if english { "en" } else { "fr" };
        if cfg!(target_os = "macos") {
            let words = 180 + rate * 12;
            return run("say", &["-r".into(), words.to_string(), text.into()])
                .then_some(())
                .ok_or_else(|| "say".into());
        }
        let kind = if voice.female() { "female1" } else { "male1" };
        let spd = [
            "-w".to_string(),
            "-l".into(),
            language.into(),
            "-t".into(),
            kind.into(),
            "-p".into(),
            (pitch * 10).to_string(),
            "-r".into(),
            (rate * 10).to_string(),
            "-i".into(),
            ((volume * 200.0) as i32 - 100).to_string(),
            "--".into(),
            text.into(),
        ];
        if run("spd-say", &spd) {
            return Ok(());
        }
        let variant = if voice.female() { "+f3" } else { "+m3" };
        let espeak = [
            "-v".to_string(),
            format!("{language}{variant}"),
            "-p".into(),
            (50 + pitch * 5).to_string(),
            "-s".into(),
            (165 + rate * 10).to_string(),
            "-a".into(),
            ((volume * 200.0) as i32).to_string(),
            "--".into(),
            text.into(),
        ];
        if run("espeak-ng", &espeak) || run("espeak", &espeak) {
            return Ok(());
        }
        Err("aucune synthèse vocale installée".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_round_trip() {
        for v in Voice::ALL {
            assert_eq!(Voice::from_wire(v.wire()), Some(v));
        }
        assert_eq!(Voice::from_wire(0), None);
        assert_eq!(Voice::from_wire(9), None);
        assert_eq!(Voice::ALL.len(), zogmate_proto::POKE_VOICES as usize);
    }

    #[test]
    fn markup_escapes_the_message() {
        let m = sapi_markup("a < b & \"c\" </voice>", Voice::Deep, false);
        assert!(
            m.contains("a &lt; b &amp; &quot;c&quot; &lt;/voice&gt;"),
            "{m}"
        );
        assert!(m.starts_with("<voice required=\"Language=40C\" optional=\"Gender=Male\">"));
        assert!(m.contains("<pitch absmiddle=\"-10\">"));
        assert_eq!(m.matches("</voice>").count(), 1);
        assert!(sapi_markup("hi", Voice::High, true).contains("Language=409"));
    }
}

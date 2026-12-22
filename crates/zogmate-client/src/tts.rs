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

    /// Hauteur (-10 à 10) et débit (-10 à 10) appliqués à la voix quand on
    /// ne choisit pas une voix précise du système.
    fn tuning(self) -> (i32, i32) {
        match self {
            Voice::Female => (2, 0),
            Voice::Male => (-5, -1),
            Voice::Deep => (-10, -4),
            Voice::High => (10, 4),
        }
    }

    /// Quelle voix du système prendre, avec quelle hauteur et quel débit,
    /// selon le nombre de voix féminines et masculines installées pour la
    /// langue. Les quatre réglages doivent s'entendre nettement : chacun
    /// prend une voix différente quand il y en a assez, et sinon force
    /// franchement la hauteur et le débit.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn plan(self, females: usize, males: usize) -> (Pick, i32, i32) {
        use Pick::{Default, Female as F, Male as M};
        match self {
            Voice::Female if females > 0 => (F(0), 0, 0),
            Voice::Female if males > 0 => (M(0), 5, 1),
            Voice::Male if males > 0 => (M(0), 0, 0),
            Voice::Male if females > 0 => (F(0), -5, -1),
            Voice::Deep if males > 1 => (M(1), -5, -2),
            Voice::Deep if males > 0 => (M(0), -10, -3),
            Voice::Deep if females > 0 => (F(0), -10, -4),
            Voice::High if females > 1 => (F(1), 6, 2),
            Voice::High if females > 0 => (F(0), 10, 4),
            Voice::High if males > 0 => (M(0), 10, 4),
            v => {
                let (pitch, rate) = v.tuning();
                (Default, pitch, rate)
            }
        }
    }

    fn female(self) -> bool {
        matches!(self, Voice::Female | Voice::High)
    }
}

/// Voix du système retenue : la n-ième voix féminine ou masculine de la
/// langue, ou celle que le système choisit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum Pick {
    Female(usize),
    Male(usize),
    Default,
}

/// Une seule lecture à la fois : les suivantes sont ignorées tant qu'elle dure.
static BUSY: AtomicBool = AtomicBool::new(false);

/// Lit `text` à voix haute après `delay`, sans bloquer. `volume` va de 0 à 1.
/// Rend `false` si une autre lecture est en cours : celle-ci n'aura pas lieu.
pub fn speak(
    text: &str,
    voice: Voice,
    english: bool,
    volume: f32,
    delay: std::time::Duration,
) -> bool {
    let text: String = text.chars().filter(|c| !c.is_control()).take(200).collect();
    if text.trim().is_empty() || BUSY.swap(true, Ordering::SeqCst) {
        return false;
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
    spawned.is_ok()
}

/// Texte balisé pour la synthèse vocale de Windows (SAPI). `chosen` : une
/// voix précise est déjà réglée, seules la hauteur et le débit s'appliquent.
#[cfg_attr(not(windows), allow(dead_code))]
fn sapi_markup(
    text: &str,
    voice: Voice,
    english: bool,
    tuning: (i32, i32),
    chosen: bool,
) -> String {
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
    let (pitch, rate) = tuning;
    let body =
        format!("<pitch absmiddle=\"{pitch}\"><rate absspeed=\"{rate}\">{escaped}</rate></pitch>");
    if chosen {
        return body;
    }
    // 40C : français, 409 : anglais. Sans voix de cette langue ou de ce
    // genre, Windows garde sa voix par défaut.
    let language = if english { "409" } else { "40C" };
    let gender = if voice.female() { "Female" } else { "Male" };
    format!("<voice required=\"Language={language}\" optional=\"Gender={gender}\">{body}</voice>")
}

#[cfg(windows)]
mod system {
    use super::{Pick, Voice};
    use windows::Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpVoice, SpObjectTokenCategory, SpVoice,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
        CoUninitialize,
    };
    use windows::core::{PCWSTR, w};

    /// `SPF_IS_XML` : le texte contient des balises.
    const IS_XML: u32 = 8;

    /// Voix de Windows : celles d'aujourd'hui (OneCore, souvent plusieurs par
    /// langue) puis les voix classiques.
    const CATEGORIES: [PCWSTR; 2] = [
        w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech_OneCore\\Voices"),
        w!("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices"),
    ];

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Nom d'une voix, sans le suffixe des voix classiques, pour ne pas
    /// compter deux fois la même.
    unsafe fn name_of(token: &ISpObjectToken) -> String {
        unsafe {
            let Ok(key) = token.OpenKey(w!("Attributes")) else {
                return String::new();
            };
            let Ok(p) = key.GetStringValue(w!("Name")) else {
                return String::new();
            };
            let name = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            name.trim_end_matches(" Desktop").to_lowercase()
        }
    }

    /// Voix installées pour cette langue et ce genre, sans doublon.
    unsafe fn voices(language: &str, gender: &str) -> Vec<ISpObjectToken> {
        let required = wide(&format!("Language={language};Gender={gender}"));
        let mut seen: Vec<String> = Vec::new();
        let mut out = Vec::new();
        for category in CATEGORIES {
            unsafe {
                let Ok(cat) = CoCreateInstance::<_, ISpObjectTokenCategory>(
                    &SpObjectTokenCategory,
                    None,
                    CLSCTX_ALL,
                ) else {
                    continue;
                };
                if cat.SetId(category, false).is_err() {
                    continue;
                }
                let Ok(list) = cat.EnumTokens(PCWSTR(required.as_ptr()), PCWSTR::null()) else {
                    continue;
                };
                let mut count = 0u32;
                if list.GetCount(&mut count).is_err() {
                    continue;
                }
                for i in 0..count {
                    let Ok(token) = list.Item(i) else { continue };
                    let name = name_of(&token);
                    if !name.is_empty() && seen.contains(&name) {
                        continue;
                    }
                    seen.push(name);
                    out.push(token);
                }
            }
        }
        out
    }

    pub fn speak(text: &str, voice: Voice, english: bool, volume: f32) -> Result<(), String> {
        // SAFETY: COM est initialisé puis libéré sur ce fil, qui ne sert qu'à
        // cette lecture ; `markup` se termine par un zéro et vit jusqu'à la
        // fin de l'appel, qui ne rend la main qu'une fois la lecture finie.
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            if init.is_err() {
                return Err(format!("{init:?}"));
            }
            let result = (|| -> windows::core::Result<()> {
                let language = if english { "409" } else { "40C" };
                let females = voices(language, "Female");
                let males = voices(language, "Male");
                let (pick, pitch, rate) = voice.plan(females.len(), males.len());
                let token = match pick {
                    Pick::Female(i) => females.get(i),
                    Pick::Male(i) => males.get(i),
                    Pick::Default => None,
                };
                let sp: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL)?;
                // Une voix récente refusée par l'ancien moteur : on garde
                // celle du système, avec la hauteur et le débit.
                let chosen = token.is_some_and(|t| sp.SetVoice(t).is_ok());
                let tuning = if chosen {
                    (pitch, rate)
                } else {
                    voice.tuning()
                };
                let markup = wide(&super::sapi_markup(text, voice, english, tuning, chosen));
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
        let kind = match voice {
            Voice::Female => "female1",
            Voice::Male => "male1",
            Voice::Deep => "male2",
            Voice::High => "female2",
        };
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
        let variant = match voice {
            Voice::Female => "+f3",
            Voice::Male => "+m3",
            Voice::Deep => "+m7",
            Voice::High => "+f5",
        };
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
        let m = sapi_markup(
            "a < b & \"c\" </voice>",
            Voice::Deep,
            false,
            Voice::Deep.tuning(),
            false,
        );
        assert!(
            m.contains("a &lt; b &amp; &quot;c&quot; &lt;/voice&gt;"),
            "{m}"
        );
        assert!(m.starts_with("<voice required=\"Language=40C\" optional=\"Gender=Male\">"));
        assert!(m.contains("<pitch absmiddle=\"-10\">"));
        assert_eq!(m.matches("</voice>").count(), 1);
        let high = sapi_markup("hi", Voice::High, true, Voice::High.tuning(), false);
        assert!(high.contains("Language=409"));
        // Voix déjà choisie : pas de balise de voix, seulement hauteur et débit.
        let chosen = sapi_markup("hi", Voice::Male, false, (0, 0), true);
        assert!(!chosen.contains("<voice"), "{chosen}");
    }

    #[test]
    fn the_four_voices_differ() {
        // Quelles que soient les voix installées, deux réglages ne donnent
        // jamais la même voix avec la même hauteur.
        for females in 0..4 {
            for males in 0..4 {
                let plans: Vec<_> = Voice::ALL.iter().map(|v| v.plan(females, males)).collect();
                for (i, a) in plans.iter().enumerate() {
                    for b in &plans[i + 1..] {
                        assert!(a != b, "{females} f, {males} m : {plans:?}");
                        if a.0 == b.0 {
                            assert!((a.1 - b.1).abs() >= 5, "{females} f, {males} m : {plans:?}");
                        }
                    }
                }
            }
        }
        // Avec deux voix de chaque, quatre voix différentes.
        let picks: Vec<_> = Voice::ALL.iter().map(|v| v.plan(2, 2).0).collect();
        assert_eq!(
            picks,
            [
                Pick::Female(0),
                Pick::Male(0),
                Pick::Male(1),
                Pick::Female(1)
            ]
        );
    }
}

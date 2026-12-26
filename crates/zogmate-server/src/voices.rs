//! Les voix qui annoncent les évènements, enregistrées d'avance avec Pocket TTS
//! (`tools/gen-voix.py`) : l'application les joue, et le serveur les donne au
//! client web.

/// Une voix : son identifiant dans les réglages, et le nom qu'on affiche. Elle ne
/// parle que sa langue maternelle.
pub struct Voice {
    pub id: &'static str,
    pub name: &'static str,
    pub english: bool,
    /// Ses phrases, en MP3.
    pub recording: &'static [u8],
}

macro_rules! voices {
    ($($id:literal $lang:literal $name:literal),*) => {
        [$(Voice {
            id: $id,
            name: $name,
            english: matches!($lang.as_bytes(), b"en"),
            recording: include_bytes!(concat!("../../../assets/voix/", $id, "-", $lang, ".mp3")),
        }),*]
    };
}

/// La première de chaque langue est celle qu'on entend sans avoir choisi.
pub static VOICES: [Voice; 19] = voices!(
    "estelle" "fr" "Estelle",
    "camille" "fr" "Camille",
    "louise" "fr" "Louise",
    "manon" "fr" "Manon",
    "juliette" "fr" "Juliette",
    "sacha" "fr" "Sacha",
    "charlie" "fr" "Charlie",
    "anna" "en" "Anna",
    "vera" "en" "Vera",
    "paul" "en" "Paul",
    "stuart_bell" "en" "Stuart",
    "peter_yearsley" "en" "Peter",
    "alex" "en" "Alex",
    "alba" "en" "Alba",
    "eponine" "en" "Éponine",
    "fantine" "en" "Fantine",
    "jane" "en" "Jane",
    "george" "en" "George",
    "michael" "en" "Michael"
);

/// Chaque enregistrement dit toutes les phrases, une toutes les `SLOT` secondes.
pub const SLOT: usize = 2;
pub const PHRASES: usize = 10;

/// Les voix qui parlent cette langue.
pub fn speaking(english: bool) -> impl Iterator<Item = &'static Voice> {
    VOICES.iter().filter(move |v| v.english == english)
}

/// La voix choisie. Sans choix, ou si elle ne parle pas cette langue : la
/// première qui la parle.
pub fn chosen(id: &str, english: bool) -> &'static Voice {
    speaking(english)
        .find(|v| v.id == id)
        .or_else(|| speaking(english).next())
        .unwrap_or(&VOICES[0])
}

/// Le fichier demandé par le client web, par exemple `paul-en.mp3`.
pub fn file(name: &str) -> Option<&'static [u8]> {
    let (id, lang) = name.strip_suffix(".mp3")?.rsplit_once('-')?;
    let english = match lang {
        "fr" => false,
        "en" => true,
        _ => return None,
    };
    let voice = speaking(english).find(|v| v.id == id)?;
    Some(voice.recording)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_default_voices() {
        assert_eq!(file("paul-en.mp3"), Some(chosen("paul", true).recording));
        assert_eq!(file("paul-fr.mp3"), None);
        assert_eq!(file("paul-de.mp3"), None);
        assert_eq!(file("../paul-en.mp3"), None);
        assert_eq!(chosen("", false).id, "estelle");
        assert_eq!(chosen("partie", true).id, "anna");
        assert_eq!(chosen("vera", true).id, "vera");
        // Une voix anglaise ne parle pas français.
        assert_eq!(chosen("vera", false).id, "estelle");
    }

    /// Le client web a sa propre liste : elle doit rester la même.
    #[test]
    fn the_web_client_knows_the_same_voices() {
        let js = include_str!("../web/app.js");
        for (lang, english) in [("fr", false), ("en", true)] {
            let list: Vec<String> = speaking(english)
                .map(|v| format!("['{}', '{}']", v.id, v.name))
                .collect();
            let line = format!("  {lang}: [{}],", list.join(", "));
            assert!(js.contains(&line), "{line}");
        }
        assert!(js.contains(&format!("VOICE_SLOT = {SLOT}")));
    }
}

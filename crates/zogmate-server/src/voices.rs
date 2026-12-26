//! Les voix qui annoncent les évènements, enregistrées d'avance avec Pocket TTS
//! (`tools/gen-voix.py`) : l'application les joue, et le serveur les donne au
//! client web.

/// Une voix : son identifiant dans les réglages, et le nom qu'on affiche.
pub struct Voice {
    pub id: &'static str,
    pub name: &'static str,
    french: &'static [u8],
    english: &'static [u8],
}

macro_rules! voices {
    ($($id:literal $name:literal),*) => {
        [$(Voice {
            id: $id,
            name: $name,
            french: include_bytes!(concat!("../../../assets/voix/", $id, "-fr.mp3")),
            english: include_bytes!(concat!("../../../assets/voix/", $id, "-en.mp3")),
        }),*]
    };
}

pub static VOICES: [Voice; 6] = voices!(
    "estelle" "Estelle",
    "anna" "Anna",
    "vera" "Vera",
    "paul" "Paul",
    "stuart_bell" "Stuart",
    "peter_yearsley" "Peter"
);

/// Chaque enregistrement dit toutes les phrases, une toutes les `SLOT` secondes.
pub const SLOT: usize = 2;
pub const PHRASES: usize = 10;

impl Voice {
    /// L'enregistrement de cette voix, en MP3.
    pub fn recording(&self, english: bool) -> &'static [u8] {
        if english { self.english } else { self.french }
    }
}

/// Numéro de la voix choisie. Sans choix, ou si elle n'existe plus : celle qui
/// parle sa langue maternelle.
pub fn index(id: &str, english: bool) -> usize {
    let known = VOICES.iter().position(|v| v.id == id);
    known.unwrap_or(usize::from(english))
}

/// Le fichier demandé par le client web, par exemple `paul-fr.mp3`.
pub fn file(name: &str) -> Option<&'static [u8]> {
    let (id, lang) = name.strip_suffix(".mp3")?.rsplit_once('-')?;
    let voice = VOICES.iter().find(|v| v.id == id)?;
    match lang {
        "fr" => Some(voice.french),
        "en" => Some(voice.english),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_default_voices() {
        assert_eq!(file("paul-en.mp3"), Some(VOICES[3].recording(true)));
        assert_eq!(file("paul-de.mp3"), None);
        assert_eq!(file("../paul-fr.mp3"), None);
        assert_eq!(VOICES[index("", false)].id, "estelle");
        assert_eq!(VOICES[index("partie", true)].id, "anna");
        assert_eq!(VOICES[index("vera", true)].id, "vera");
    }

    /// Le client web a sa propre liste : elle doit rester la même.
    #[test]
    fn the_web_client_knows_the_same_voices() {
        let js = include_str!("../web/app.js");
        let list: Vec<String> = VOICES
            .iter()
            .map(|v| format!("['{}', '{}']", v.id, v.name))
            .collect();
        assert!(js.contains(&format!("const VOICES = [{}];", list.join(", "))));
        assert!(js.contains(&format!("VOICE_SLOT = {SLOT}")));
    }
}

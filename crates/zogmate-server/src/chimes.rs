//! Les sons de notification, fabriqués d'avance (`tools/gen-notifs.py`) :
//! l'application les joue, et le serveur les donne au client web. Chaque ensemble
//! a un son pour chaque notification.

/// Un ensemble : son identifiant dans les réglages, le nom qu'on affiche (en
/// français), et tous ses sons à la suite, en MP3.
pub struct Set {
    pub id: &'static str,
    pub name: &'static str,
    pub recording: &'static [u8],
}

macro_rules! set {
    ($id:literal $name:literal) => {
        Set {
            id: $id,
            name: $name,
            recording: include_bytes!(concat!("../../../assets/sons/", $id, ".mp3")),
        }
    };
}
macro_rules! sets {
    ($($id:literal $name:literal),*) => { [$(set!($id $name)),*] };
}

/// Le premier est celui qu'on entend sans avoir choisi.
pub static SETS: [Set; 6] = sets!(
    "zogmate" "Zogmate",
    "bruitages" "Bruitages",
    "doux" "Doux",
    "cristal" "Cristal",
    "arcade" "Arcade",
    "classique" "Classique"
);

/// Le bruit de chaque animation de poke, sous son numéro (`zogmate_proto::pokes`).
/// Il s'entend quel que soit l'ensemble choisi. La première animation n'en a pas :
/// c'est le son de poke de l'ensemble.
pub static ANIMATIONS: Set = set!("animations" "");

/// Où commence chaque son de chaque ensemble, et combien il dure, en secondes.
pub static PLACES: &str = include_str!("../../../assets/sons/sons.json");

/// L'ensemble choisi. Sans choix, ou s'il n'existe plus : le premier.
pub fn chosen(id: &str) -> &'static Set {
    SETS.iter().find(|s| s.id == id).unwrap_or(&SETS[0])
}

/// Le fichier demandé par le client web, par exemple `doux.mp3`.
pub fn file(name: &str) -> Option<&'static [u8]> {
    let id = name.strip_suffix(".mp3")?;
    let mut all = SETS.iter().chain([&ANIMATIONS]);
    all.find(|s| s.id == id).map(|s| s.recording)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_the_first_set() {
        assert_eq!(file("doux.mp3"), Some(chosen("doux").recording));
        assert_eq!(file("animations.mp3"), Some(ANIMATIONS.recording));
        assert_eq!(file("doux"), None);
        assert_eq!(file("../sons/doux.mp3"), None);
        assert_eq!(chosen("").id, "zogmate");
        assert_eq!(chosen("disparu").id, "zogmate");
    }

    /// Le client web a sa propre liste : elle doit rester la même.
    #[test]
    fn the_web_client_knows_the_same_sets() {
        let js = include_str!("../web/app.js");
        let list: Vec<_> = SETS
            .iter()
            .map(|s| format!("['{}', tr('{}')]", s.id, s.name))
            .collect();
        let line = format!("const SOUND_SETS = [{}];", list.join(", "));
        assert!(js.contains(&line), "{line}");
    }
}

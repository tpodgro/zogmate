//! La tenue d'une flamme : un octet par famille, zéro quand rien n'est choisi.
//! Le catalogue et les dessins sont dans `assets/accessoires.json`, que
//! l'application, le serveur et le client web lisent tous les trois.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Le catalogue, fabriqué par `tools/gen-accessoires.py`.
pub const CATALOG: &str = include_str!("../../../assets/accessoires.json");

/// Les familles, dans l'ordre où elles voyagent.
pub const SLOTS: [&str; 8] = [
    "yeux", "bouche", "lunettes", "tete", "parure", "outil", "meches", "matiere",
];
pub const EYES: usize = 0;
pub const MOUTH: usize = 1;
pub const GLASSES: usize = 2;
pub const HEAD: usize = 3;
pub const TRIM: usize = 4;
pub const TOOL: usize = 5;
pub const LOCKS: usize = 6;
pub const MATTER: usize = 7;

/// Place gardée pour des familles à venir.
pub const MAX_SLOTS: usize = 16;

#[derive(Deserialize)]
struct Levels {
    niveau_max: u8,
    raretes: Vec<(String, String)>,
    niveaux: HashMap<String, Vec<u8>>,
}

/// La rareté la plus haute qu'on propose, celle de chaque objet, puis le nom et la
/// couleur de chacune.
type Rarities = Vec<(String, String)>;
static LEVELS: LazyLock<(u8, [Vec<u8>; 8], Rarities)> = LazyLock::new(|| {
    let Ok(mut all) = serde_json::from_str::<Levels>(CATALOG) else {
        return Default::default();
    };
    let levels = SLOTS.map(|slot| all.niveaux.remove(slot).unwrap_or_default());
    (all.niveau_max, levels, all.raretes)
});

/// Nombre d'objets d'une famille.
pub fn count(slot: usize) -> u8 {
    LEVELS.1.get(slot).map_or(0, |l| l.len() as u8)
}

/// Rareté d'un objet : 0 commun, 1 peu commun, 2 rare, 3 épique, 4 légendaire,
/// 5 mythique. Rien si l'objet n'est pas au catalogue.
pub fn level(slot: usize, item: u8) -> Option<u8> {
    let at = usize::from(item).checked_sub(1)?;
    LEVELS.1.get(slot)?.get(at).copied()
}

/// Nom d'une rareté et sa couleur, en « #rrggbb ».
pub fn rarity(level: u8) -> Option<(&'static str, &'static str)> {
    let (name, color) = LEVELS.2.get(usize::from(level))?;
    Some((name, color))
}

/// Peut-on choisir cet objet dans l'atelier ?
pub fn offered(slot: usize, item: u8) -> bool {
    level(slot, item).is_some_and(|l| l <= LEVELS.0)
}

/// La même tenue, sans zéros à la fin. Rien si elle est trop longue. Un numéro
/// inconnu passe : un client plus récent que le serveur a droit à ses objets.
pub fn tidy(mut skin: Vec<u8>) -> Option<Vec<u8>> {
    let end = skin.iter().rposition(|n| *n != 0).map_or(0, |i| i + 1);
    skin.truncate(end);
    (end <= MAX_SLOTS).then_some(skin)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_complete() {
        for (slot, name) in SLOTS.iter().enumerate() {
            assert!(count(slot) > 0, "{name}");
            assert!((1..=count(slot)).all(|n| level(slot, n).and_then(rarity).is_some()));
            assert_eq!((level(slot, 0), level(slot, count(slot) + 1)), (None, None));
        }
        assert_eq!(level(SLOTS.len(), 1), None);
        // Chaque rareté a au moins un objet à montrer.
        let any = |l| (0..SLOTS.len()).any(|s| (1..=count(s)).any(|n| level(s, n) == Some(l)));
        assert!((0..6).all(any));
        assert_eq!(rarity(6), None);
    }

    #[test]
    fn a_skin_is_tidied() {
        assert_eq!(tidy(vec![0, 3, 0, 0]), Some(vec![0, 3]));
        assert_eq!(tidy(vec![0; 40]), Some(vec![]));
        assert_eq!(tidy(vec![1; MAX_SLOTS + 1]), None);
    }
}

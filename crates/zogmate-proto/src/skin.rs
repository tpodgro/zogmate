//! La tenue d'une flamme : un octet par famille, zéro quand rien n'est choisi.
//! Le catalogue et les dessins sont dans `assets/accessoires.json`, que
//! l'application, le serveur et le client web lisent tous les trois.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::LazyLock;

/// Le catalogue, fabriqué par `tools/gen-accessoires.py`.
pub const CATALOG: &str = include_str!("../../../assets/accessoires.json");

/// Les familles, dans l'ordre où elles voyagent.
pub const SLOTS: [&str; 9] = [
    "yeux", "bouche", "lunettes", "tete", "parure", "outil", "meches", "matiere", "barbe",
];
pub const EYES: usize = 0;
pub const MOUTH: usize = 1;
pub const GLASSES: usize = 2;
pub const HEAD: usize = 3;
pub const TRIM: usize = 4;
pub const TOOL: usize = 5;
pub const LOCKS: usize = 6;
pub const MATTER: usize = 7;
pub const BEARD: usize = 8;

/// Place gardée pour des familles à venir.
pub const MAX_SLOTS: usize = 16;

#[derive(Deserialize)]
struct Levels {
    niveau_max: u8,
    raretes: Vec<(String, String)>,
    niveaux: HashMap<String, Vec<u8>>,
    /// Objets qu'on garde sans plus les proposer.
    retires: HashMap<String, Vec<u8>>,
    /// Chapeaux qui rangent les mèches dessous.
    couvre: Vec<u8>,
    /// Une tenue entière, sous un nom.
    packs: Vec<(String, Vec<u8>)>,
}

#[derive(Default)]
struct Catalog {
    highest: u8,
    levels: [Vec<u8>; SLOTS.len()],
    rarities: Vec<(String, String)>,
    retired: [Vec<u8>; SLOTS.len()],
    covering: Vec<u8>,
    packs: Vec<(String, Vec<u8>)>,
}

static READ: LazyLock<Catalog> = LazyLock::new(|| {
    let Ok(mut all) = serde_json::from_str::<Levels>(CATALOG) else {
        return Default::default();
    };
    Catalog {
        highest: all.niveau_max,
        levels: SLOTS.map(|slot| all.niveaux.remove(slot).unwrap_or_default()),
        rarities: all.raretes,
        retired: SLOTS.map(|slot| all.retires.remove(slot).unwrap_or_default()),
        covering: all.couvre,
        packs: all.packs,
    }
});

/// Nombre d'objets d'une famille.
pub fn count(slot: usize) -> u8 {
    READ.levels.get(slot).map_or(0, |l| l.len() as u8)
}

/// Rareté d'un objet : 0 commun, 1 peu commun, 2 rare, 3 épique, 4 légendaire,
/// 5 mythique. Rien si l'objet n'est pas au catalogue.
pub fn level(slot: usize, item: u8) -> Option<u8> {
    let at = usize::from(item).checked_sub(1)?;
    READ.levels.get(slot)?.get(at).copied()
}

/// Nom d'une rareté et sa couleur, en « #rrggbb ».
pub fn rarity(level: u8) -> Option<(&'static str, &'static str)> {
    let (name, color) = READ.rarities.get(usize::from(level))?;
    Some((name, color))
}

/// Peut-on choisir cet objet dans l'atelier ?
pub fn offered(slot: usize, item: u8) -> bool {
    let retired = READ.retired.get(slot).is_some_and(|r| r.contains(&item));
    !retired && level(slot, item).is_some_and(|l| l <= READ.highest)
}

/// Ce chapeau couvre-t-il la tête, mèches comprises ?
pub fn covering(hat: u8) -> bool {
    READ.covering.contains(&hat)
}

/// Les packs, par nom : le premier porte le numéro 1.
pub fn packs() -> &'static [(String, Vec<u8>)] {
    &READ.packs
}

/// Les objets d'un pack : leur famille et leur numéro.
pub fn pack_items(skin: &[u8]) -> impl Iterator<Item = (usize, u8)> {
    skin.iter().copied().enumerate().filter(|(_, n)| *n != 0)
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

    /// Un pack ne contient que des objets qu'on propose, et l'un d'eux est
    /// gratuit : il se porte avant même d'avoir des Sparks.
    #[test]
    fn packs_hold_known_items() {
        assert!(packs().iter().all(|(name, skin)| {
            !name.is_empty() && pack_items(skin).all(|(slot, n)| offered(slot, n))
        }));
        let free = |skin: &[u8]| pack_items(skin).all(|(slot, n)| level(slot, n) == Some(0));
        assert!(packs().iter().any(|(_, skin)| free(skin)));
        // Un pack habille la flamme sans toucher à ses mèches.
        assert!(
            packs()
                .iter()
                .all(|(_, s)| s.get(LOCKS).is_none_or(|n| *n == 0))
        );
    }

    #[test]
    fn a_skin_is_tidied() {
        assert_eq!(tidy(vec![0, 3, 0, 0]), Some(vec![0, 3]));
        assert_eq!(tidy(vec![0; 40]), Some(vec![]));
        assert_eq!(tidy(vec![1; MAX_SLOTS + 1]), None);
    }
}

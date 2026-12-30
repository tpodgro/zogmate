//! La tenue d'une flamme : un octet par famille, zéro quand rien n'est choisi.
//! Le catalogue et les dessins sont dans `assets/accessoires.json`, que
//! l'application, le serveur et le client web lisent tous les trois.

use serde::de::{Error, IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Le catalogue, fabriqué par `tools/gen-accessoires.py`.
pub const CATALOG: &str = include_str!("../../../assets/accessoires.json");

/// Les familles, dans l'ordre où elles voyagent. Trois places sans objet portent la
/// couleur de la barbe : elles voyageaient déjà là avant les tatouages.
pub const SLOTS: [&str; 15] = [
    "yeux",
    "bouche",
    "lunettes",
    "tete",
    "parure",
    "outil",
    "meches",
    "matiere",
    "barbe",
    "coupe",
    "",
    "",
    "",
    "tatouage",
    "maquillage",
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
/// D'autres mèches, à la place de celles de la silhouette.
pub const CUT: usize = 9;

/// La couleur de la barbe : rouge, vert et bleu, trois zéros sans choix. Une version
/// d'avant ne la lit pas.
pub const BEARD_COLOR: usize = 10;
/// Sous le visage, sur la peau. Une version d'avant ne les montre pas.
pub const TATTOO: usize = 13;
pub const MAKEUP: usize = 14;

/// Après les familles, une seconde place pour trois d'entre elles : une autre parure,
/// l'outil de l'autre main et le tatouage du dos.
pub const TRIM_2: usize = 15;
pub const TOOL_2: usize = 16;
pub const TATTOO_BACK: usize = 17;
/// Toutes les places d'une tenue.
pub const PLACES: usize = 18;

/// Les yeux du Cyclope : un seul, au milieu.
pub const CYCLOPS: u8 = 17;

/// Les premiers noms de ces trois familles, dont l'application et le client web
/// dessinent eux-mêmes les objets. Ceux du catalogue viennent à la suite.
pub const EYE_NAMES: [&str; 18] = [
    "Billes",
    "Rieurs",
    "Malicieux",
    "Doux",
    "Écarquillés",
    "Blasés",
    "Rêveurs",
    "Grognons",
    "Clin d'œil",
    "Perles",
    "Cœurs",
    "Étoiles",
    "Pétillants",
    "Spirales",
    "Félins",
    "Cils",
    "Cyclope",
    "Gourmands",
];
pub const MOUTH_NAMES: [&str; 13] = [
    "Sourire",
    "Grand rire",
    "En coin",
    "Petite",
    "Oh !",
    "Blasée",
    "Langue tirée",
    "Crocs",
    "Boudeuse",
    "Minou",
    "Lapin",
    "Toutes dents",
    "Rouge à lèvres",
];
pub const LOCK_NAMES: [&str; 5] = [
    "Une mèche",
    "Deux mèches",
    "Trois mèches",
    "Quatre mèches",
    "Cinq mèches",
];

/// Place gardée pour des familles à venir.
pub const MAX_SLOTS: usize = 24;
/// À partir de ce protocole, une tenue a ses secondes places.
pub const SECONDS_SINCE: u32 = 48;

/// Le nom d'un objet, en tête de sa ligne ; le reste est son dessin.
struct Named(String);

impl<'de> Deserialize<'de> for Named {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Line;
        impl<'de> Visitor<'de> for Line {
            type Value = Named;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("un nom, puis un dessin")
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut line: A) -> Result<Named, A::Error> {
                let name = line.next_element()?;
                while line.next_element::<IgnoredAny>()?.is_some() {}
                name.map(Named)
                    .ok_or_else(|| Error::invalid_length(0, &self))
            }
        }
        from.deserialize_seq(Line)
    }
}

#[derive(Deserialize)]
struct Levels {
    niveau_max: u8,
    raretes: Vec<(String, String)>,
    niveaux: HashMap<String, Vec<u8>>,
    /// Objets qu'on garde sans plus les proposer.
    retires: HashMap<String, Vec<u8>>,
    /// Objets qui ne se vendent pas : ils se gagnent pendant leur saison.
    saisons: HashMap<String, Vec<u8>>,
    /// Chapeaux qui rangent les mèches dessous.
    couvre: Vec<u8>,
    /// Où vont les objets d'une famille qui se porte à deux.
    endroits: HashMap<String, Vec<String>>,
    /// Pour chacun d'eux, le numéro de son endroit ; zéro s'il se porte seul.
    paires: HashMap<String, Vec<u8>>,
    /// Une tenue entière, sous un nom.
    packs: Vec<(String, Vec<u8>)>,
    /// Un visage d'avant, en éléments séparés : yeux, bouche et parure.
    visages: Vec<[u8; 3]>,
    /// Couleurs proposées pour une barbe.
    poils: Vec<(String, String)>,
    yeux: Vec<Named>,
    bouche: Vec<Named>,
    lunettes: Vec<Named>,
    tete: Vec<Named>,
    parure: Vec<Named>,
    outil: Vec<Named>,
    matiere: Vec<Named>,
    barbe: Vec<Named>,
    coupe: Vec<Named>,
    tatouage: Vec<Named>,
    maquillage: Vec<Named>,
}

#[derive(Default)]
struct Catalog {
    highest: u8,
    levels: [Vec<u8>; SLOTS.len()],
    names: [Vec<String>; SLOTS.len()],
    rarities: Vec<(String, String)>,
    retired: [Vec<u8>; SLOTS.len()],
    seasonal: [Vec<u8>; SLOTS.len()],
    covering: Vec<u8>,
    spots: [Vec<String>; SLOTS.len()],
    pairs: [Vec<u8>; SLOTS.len()],
    packs: Vec<(String, Vec<u8>)>,
    faces: Vec<[u8; 3]>,
    beard_colors: Vec<(String, String)>,
}

static READ: LazyLock<Catalog> = LazyLock::new(|| {
    let Ok(mut all) = serde_json::from_str::<Levels>(CATALOG) else {
        return Default::default();
    };
    let named = |first: &[&str], then: Vec<Named>| {
        let first = first.iter().map(|n| n.to_string());
        first.chain(then.into_iter().map(|n| n.0)).collect()
    };
    Catalog {
        highest: all.niveau_max,
        levels: SLOTS.map(|slot| all.niveaux.remove(slot).unwrap_or_default()),
        // Dans l'ordre de `SLOTS`.
        names: [
            named(&EYE_NAMES, all.yeux),
            named(&MOUTH_NAMES, all.bouche),
            named(&[], all.lunettes),
            named(&[], all.tete),
            named(&[], all.parure),
            named(&[], all.outil),
            named(&LOCK_NAMES, vec![]),
            named(&[], all.matiere),
            named(&[], all.barbe),
            named(&[], all.coupe),
            vec![],
            vec![],
            vec![],
            named(&[], all.tatouage),
            named(&[], all.maquillage),
        ],
        rarities: all.raretes,
        retired: SLOTS.map(|slot| all.retires.remove(slot).unwrap_or_default()),
        seasonal: SLOTS.map(|slot| all.saisons.remove(slot).unwrap_or_default()),
        covering: all.couvre,
        spots: SLOTS.map(|slot| all.endroits.remove(slot).unwrap_or_default()),
        pairs: SLOTS.map(|slot| all.paires.remove(slot).unwrap_or_default()),
        packs: all.packs,
        faces: all.visages,
        beard_colors: all.poils,
    }
});

/// Nombre d'objets d'une famille.
pub fn count(slot: usize) -> u8 {
    READ.levels.get(slot).map_or(0, |l| l.len() as u8)
}

/// Nom d'un objet, tel que l'application le montre.
pub fn name(slot: usize, item: u8) -> Option<&'static str> {
    let at = usize::from(item).checked_sub(1)?;
    READ.names.get(slot)?.get(at).map(String::as_str)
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

/// Cet objet ne se vend pas : il se gagne pendant sa saison.
pub fn seasonal(slot: usize, item: u8) -> bool {
    READ.seasonal.get(slot).is_some_and(|s| s.contains(&item))
}

/// Ce chapeau couvre-t-il la tête, mèches comprises ?
pub fn covering(hat: u8) -> bool {
    READ.covering.contains(&hat)
}

/// La famille des objets d'une place.
pub fn family(place: usize) -> usize {
    match place {
        TRIM_2 => TRIM,
        TOOL_2 => TOOL,
        TATTOO_BACK => TATTOO,
        own => own,
    }
}

/// La seconde place d'une famille, si elle en a une.
pub fn second(family: usize) -> Option<usize> {
    (SLOTS.len()..PLACES).find(|place| self::family(*place) == family)
}

/// Les endroits où vont les objets d'une famille : le premier porte le numéro 1. Rien
/// si elle ne se range pas ainsi.
pub fn spots(family: usize) -> &'static [String] {
    READ.spots.get(family).map_or(&[], Vec::as_slice)
}

/// L'endroit où va un objet. Zéro : il se porte seul.
pub fn spot(family: usize, item: u8) -> u8 {
    let at = usize::from(item).checked_sub(1);
    let spots = READ.pairs.get(family);
    at.and_then(|at| spots?.get(at).copied()).unwrap_or(0)
}

/// Ces deux objets d'une même famille se portent-ils ensemble ?
pub fn paired(family: usize, a: u8, b: u8) -> bool {
    if a == 0 || b == 0 || family == TATTOO {
        return true;
    }
    let (p, q) = (spot(family, a), spot(family, b));
    // Un outil dans chaque main, mais une seule parure par endroit.
    a != b && p != 0 && q != 0 && (family == TOOL || p != q)
}

/// L'objet porté à cette place.
pub fn at(skin: &[u8], place: usize) -> u8 {
    skin.get(place).copied().unwrap_or(0)
}

/// Porte-t-elle cet objet, à l'une ou l'autre place de sa famille ?
pub fn wears(skin: &[u8], family: usize, item: u8) -> bool {
    at(skin, family) == item || second(family).is_some_and(|place| at(skin, place) == item)
}

/// `skin` avec cet objet à cette place.
pub fn placed(skin: &[u8], place: usize, item: u8) -> Vec<u8> {
    let mut skin = skin.to_vec();
    skin.resize(skin.len().max(place + 1), 0);
    skin[place] = item;
    tidy(skin).unwrap_or_default()
}

/// Met cet objet, avec ce qui va avec lui. Un troisième prend la place du dernier. Rend
/// la tenue et la place de l'objet.
pub fn put_on(skin: &[u8], family: usize, item: u8) -> (Vec<u8>, usize) {
    let (Some(second), false) = (second(family), family == TATTOO || item == 0) else {
        return (placed(skin, family, item), family);
    };
    let worn = [at(skin, family), at(skin, second)];
    match worn.iter().position(|n| *n == item) {
        Some(0) => return (skin.to_vec(), family),
        Some(_) => return (skin.to_vec(), second),
        None => {}
    }
    let mut kept = worn.into_iter();
    match kept.find(|n| *n != 0 && paired(family, *n, item)) {
        Some(first) => {
            let skin = placed(skin, family, first);
            (placed(&skin, second, item), second)
        }
        None => (placed(&placed(skin, second, 0), family, item), family),
    }
}

/// Enlève cet objet d'une famille qui se porte à deux : l'autre prend la première place,
/// la seule que voient les versions d'avant.
pub fn take_off(skin: &[u8], family: usize, item: u8) -> Vec<u8> {
    let Some(second) = second(family) else {
        return placed(skin, family, 0);
    };
    let mut kept = [at(skin, family), at(skin, second)]
        .into_iter()
        .filter(|n| *n != 0 && *n != item);
    let skin = placed(skin, family, kept.next().unwrap_or(0));
    placed(&skin, second, kept.next().unwrap_or(0))
}

/// La tenue telle qu'une version `protocol` l'accepte.
pub fn for_protocol(skin: &[u8], protocol: u32) -> Vec<u8> {
    let kept = if protocol < SECONDS_SINCE {
        skin.len().min(SLOTS.len())
    } else {
        skin.len()
    };
    tidy(skin[..kept].to_vec()).unwrap_or_default()
}

/// Les packs, par nom : le premier porte le numéro 1.
pub fn packs() -> &'static [(String, Vec<u8>)] {
    &READ.packs
}

/// Les objets d'un pack : leur famille et leur numéro.
pub fn pack_items(skin: &[u8]) -> impl Iterator<Item = (usize, u8)> {
    skin.iter().copied().enumerate().filter(|(_, n)| *n != 0)
}

/// Les yeux, la bouche et la parure (zéro : aucune) d'un visage, de 1 à `FACES`.
pub fn face_parts(face: u8) -> [u8; 3] {
    let at = usize::from(face).saturating_sub(1);
    READ.faces.get(at).copied().unwrap_or([1, 1, 0])
}

/// Couleurs proposées pour une barbe : un nom, et la couleur en « #rrggbb ».
pub fn beard_colors() -> &'static [(String, String)] {
    &READ.beard_colors
}

/// La couleur choisie pour la barbe.
pub fn beard_color(skin: &[u8]) -> Option<[u8; 3]> {
    let own = [0, 1, 2].map(|i| skin.get(BEARD_COLOR + i).copied().unwrap_or(0));
    (own != [0; 3]).then_some(own)
}

/// La même tenue, avec cette couleur de barbe. Le noir pur ne voyage pas : il
/// dirait « sans choix ».
pub fn with_beard_color(mut skin: Vec<u8>, color: Option<[u8; 3]>) -> Vec<u8> {
    let color = match color {
        Some([0, 0, 0]) => [1; 3],
        other => other.unwrap_or_default(),
    };
    skin.resize(skin.len().max(BEARD_COLOR + 3), 0);
    skin[BEARD_COLOR..BEARD_COLOR + 3].copy_from_slice(&color);
    tidy(skin).unwrap_or_default()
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
            assert_eq!(count(slot) > 0, !name.is_empty(), "{slot} {name}");
            assert!((1..=count(slot)).all(|n| level(slot, n).and_then(rarity).is_some()));
            assert_eq!((level(slot, 0), level(slot, count(slot) + 1)), (None, None));
        }
        assert_eq!(level(SLOTS.len(), 1), None);
        // La couleur de la barbe garde sa place, et les familles la leur.
        assert!((BEARD_COLOR..BEARD_COLOR + 3).all(|slot| SLOTS[slot].is_empty()));
        assert_eq!((SLOTS[TATTOO], SLOTS[MAKEUP]), ("tatouage", "maquillage"));
        // Chaque rareté a au moins un objet à montrer.
        let any = |l| (0..SLOTS.len()).any(|s| (1..=count(s)).any(|n| level(s, n) == Some(l)));
        assert!((0..6).all(any));
        assert_eq!(rarity(6), None);
    }

    /// Chaque objet a son nom, un seul par famille : on le retrouve en le cherchant.
    #[test]
    fn every_item_has_its_own_name() {
        for (slot, family) in SLOTS.iter().enumerate() {
            assert_eq!(READ.names[slot].len(), usize::from(count(slot)), "{family}");
            let names: std::collections::HashSet<_> = READ.names[slot].iter().collect();
            assert_eq!(names.len(), usize::from(count(slot)), "{family}");
            assert!(names.iter().all(|n| !n.trim().is_empty()), "{family}");
        }
        assert_eq!(name(EYES, 1), Some("Billes"));
        assert_eq!(name(EYES, 19), Some("Nébuleux"));
        assert_eq!(
            (name(EYES, 0), name(EYES, 200), name(99, 1)),
            (None, None, None)
        );
    }

    /// Le client web a ses propres listes pour les premiers, les mêmes.
    #[test]
    fn the_web_client_knows_the_same_names() {
        let web = include_str!("../../zogmate-server/web/skin.js");
        let names = |from: &str| -> Vec<&str> {
            let list = web.split_once(from).unwrap().1;
            let list = list.split_once("...WARDROBE").unwrap().0;
            let lines = list.split('[').filter_map(|l| {
                let quote = l.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
                l[1..].split_once(quote).map(|(name, _)| name)
            });
            lines.collect()
        };
        assert_eq!(names("const EYES = () => ["), EYE_NAMES);
        assert_eq!(names("const MOUTHS = ["), MOUTH_NAMES);
        let locks = LOCK_NAMES.map(|n| format!("'{n}'")).join(", ");
        assert!(web.contains(&format!("const LOCK_NAMES = [{locks}];")));
    }

    /// Un pack ne contient que des objets qu'on propose, et l'un d'eux est
    /// gratuit : il se porte avant même d'avoir des Sparks.
    #[test]
    fn packs_hold_known_items() {
        assert!(packs().iter().all(|(name, skin)| {
            !name.is_empty()
                && pack_items(skin).all(|(slot, n)| offered(slot, n) && !seasonal(slot, n))
        }));
        let free = |skin: &[u8]| pack_items(skin).all(|(slot, n)| level(slot, n) == Some(0));
        assert!(packs().iter().any(|(_, skin)| free(skin)));
        // Un pack habille la flamme sans toucher à ses mèches.
        assert!(packs().iter().all(|(_, s)| {
            [LOCKS, CUT]
                .iter()
                .all(|l| s.get(*l).is_none_or(|n| *n == 0))
        }));
    }

    /// Un visage d'avant se retrouve en éléments séparés, tous gratuits : personne
    /// ne perd le sien.
    #[test]
    fn every_face_has_free_parts() {
        assert_eq!(READ.faces.len(), usize::from(crate::FACES));
        for face in 1..=crate::FACES {
            let [eyes, mouth, trim] = face_parts(face);
            for (slot, n) in [(EYES, eyes), (MOUTH, mouth)] {
                assert!(offered(slot, n) && level(slot, n) == Some(0), "{face}");
            }
            assert!(trim == 0 || offered(TRIM, trim) && level(TRIM, trim) == Some(0));
        }
    }

    #[test]
    fn a_beard_keeps_its_color() {
        let red = with_beard_color(vec![0, 3], Some([200, 0, 0]));
        assert_eq!((red.len(), beard_color(&red)), (11, Some([200, 0, 0])));
        assert_eq!(with_beard_color(red.clone(), None), vec![0, 3]);
        // Elle ne touche ni au tatouage ni au maquillage, rangés après elle.
        let mut inked = red.clone();
        inked.extend([0, 0, 4, 5]);
        assert_eq!(beard_color(&inked), Some([200, 0, 0]));
        assert_eq!(with_beard_color(inked, None)[TATTOO..], [4, 5]);
        // Le noir reste un choix, et la couleur est à tout le monde.
        let black = with_beard_color(Vec::new(), Some([0; 3]));
        assert_eq!(beard_color(&black), Some([1; 3]));
        assert_eq!(crate::sparks::earned(&black, |_, _| false), black);
        assert!(black.len() <= MAX_SLOTS && beard_colors().len() > 9);
    }

    /// Chaque parure et chaque outil disent où ils vont, ou qu'ils se portent seuls.
    #[test]
    fn every_double_has_its_spot() {
        for slot in [TRIM, TOOL] {
            assert_eq!(READ.pairs[slot].len(), usize::from(count(slot)));
            let last = spots(slot).len() as u8;
            assert!(READ.pairs[slot].iter().all(|n| *n <= last));
            assert!((0..=last).all(|n| READ.pairs[slot].contains(&n)));
        }
        assert_eq!(second(TATTOO), Some(TATTOO_BACK));
        assert_eq!((second(HEAD), PLACES - SLOTS.len()), (None, 3));
    }

    #[test]
    fn two_items_are_worn_when_they_match() {
        let find = |slot, wanted: &str| {
            (1..=count(slot))
                .find(|n| name(slot, *n) == Some(wanted))
                .unwrap()
        };
        let trim = |wanted| find(TRIM, wanted);
        let (wings, chain, tie, tutu) = (
            trim("Ailes d'ange"),
            trim("Chaîne en or"),
            trim("Cravate"),
            trim("Tutu"),
        );
        let worn = |skin: &[u8]| (at(skin, TRIM), at(skin, TRIM_2));
        let (one, place) = put_on(&[], TRIM, chain);
        assert_eq!((worn(&one), place), ((chain, 0), TRIM));
        let (two, place) = put_on(&one, TRIM, wings);
        assert_eq!((worn(&two), place), ((chain, wings), TRIM_2));
        assert_eq!(put_on(&two, TRIM, chain), (two.clone(), TRIM));
        // Une cravate va au même endroit que la chaîne : elle la remplace.
        assert_eq!(worn(&put_on(&two, TRIM, tie).0), (wings, tie));
        // Un tutu se porte seul.
        let (alone, _) = put_on(&two, TRIM, tutu);
        assert_eq!(worn(&alone), (tutu, 0));
        assert_eq!(worn(&put_on(&alone, TRIM, wings).0), (wings, 0));
        assert_eq!(worn(&take_off(&two, TRIM, chain)), (wings, 0));
        assert_eq!(take_off(&one, TRIM, chain), Vec::<u8>::new());

        // Un outil dans chaque main ; un troisième remplace le dernier.
        let tool = |wanted| find(TOOL, wanted);
        let (sword, shield, cup) = (tool("Épée"), tool("Bouclier"), tool("Tasse"));
        let armed = put_on(&put_on(&[], TOOL, sword).0, TOOL, shield).0;
        assert_eq!((at(&armed, TOOL), at(&armed, TOOL_2)), (sword, shield));
        let armed = put_on(&armed, TOOL, cup).0;
        assert_eq!((at(&armed, TOOL), at(&armed, TOOL_2)), (sword, cup));
        assert!(!paired(TOOL, sword, tool("Guitare")) && !paired(TOOL, sword, sword));

        // Une version d'avant ne reçoit que ce qu'elle connaît.
        assert_eq!(for_protocol(&armed, 48), armed);
        assert_eq!(for_protocol(&armed, 47), put_on(&[], TOOL, sword).0);
    }

    #[test]
    fn a_skin_is_tidied() {
        assert_eq!(tidy(vec![0, 3, 0, 0]), Some(vec![0, 3]));
        assert_eq!(tidy(vec![0; 40]), Some(vec![]));
        assert_eq!(tidy(vec![1; MAX_SLOTS + 1]), None);
    }
}

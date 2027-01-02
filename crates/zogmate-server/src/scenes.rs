//! Les décors du lobby, préparés d'avance : l'application les affiche, et le
//! serveur les donne au client web.

use zogmate_proto::PLACES;

/// Une image d'`assets`. Sans la fonction `decors`, rien : le téléphone a déjà les siennes
/// et ne donne pas de page web.
#[cfg(feature = "decors")]
macro_rules! picture {
    ($($part:expr),*) => { include_bytes!(concat!("../../../assets/", $($part),*)) };
}
#[cfg(not(feature = "decors"))]
macro_rules! picture {
    ($($part:expr),*) => {
        &[]
    };
}

/// Images d'un lieu à une heure : le décor, les coussins et les ombres de ceux
/// qui y sont assis, ce qu'on voit au loin derrière le décor, et la lumière que
/// le feu ajoute.
type Layers = [&'static [u8]; 4];

/// Les heures, dans l'ordre des images.
pub const HOURS: [&str; 4] = ["matin", "jour", "coucher", "nuit"];

/// Noms des lieux, dans l'ordre du protocole (le premier porte le numéro 1).
pub const NAMES: [&str; PLACES as usize] = [
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
    "ocean",
];

/// Où sont les places, le feu et l'écran, en parts de chaque image.
pub static PLAN: &str = include_str!("../../../assets/lieux/places.json");

macro_rules! files {
    ($($place:literal),*) => {
        [$([
            files!(@hour $place, "matin"),
            files!(@hour $place, "jour"),
            files!(@hour $place, "coucher"),
            files!(@hour $place, "nuit"),
        ]),*]
    };
    (@hour $place:literal, $hour:literal) => {
        [
            files!(@file $place, $hour, ""),
            files!(@file $place, $hour, "-sieges"),
            files!(@file $place, $hour, "-loin"),
            files!(@file $place, $hour, "-feu"),
        ]
    };
    (@file $place:literal, $hour:literal, $layer:literal) => {
        picture!("lieux/", $place, "-", $hour, $layer, ".webp")
    };
}

static FILES: [[Layers; 4]; PLACES as usize] = files!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
    "ocean"
);

/// Les plans d'un lieu, de 0 à 3 : le décor, les coussins, le lointain et la
/// lumière du feu.
pub fn layer(place: usize, hour: usize, layer: usize) -> Option<&'static [u8]> {
    FILES.get(place)?.get(hour)?.get(layer).copied()
}

macro_rules! minis {
    ($($place:literal),*) => {
        [$(picture!("lieux/", $place, "-mini.webp")),*]
    };
}

/// Une petite image de chaque lieu, pour le choisir.
static MINIS: [&[u8]; PLACES as usize] = minis!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
    "ocean"
);

macro_rules! fronts {
    ($($place:literal),*) => {
        [$(picture!("lieux/", $place, "-devant.webp")),*]
    };
}

/// Ce qui passe devant l'écran du lieu, en blanc sur noir.
static FRONTS: [&[u8]; PLACES as usize] = fronts!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
    "ocean"
);

/// Le masque d'un lieu, par son numéro (le premier porte le 1).
pub fn front(place: u8) -> Option<&'static [u8]> {
    FRONTS.get(usize::from(place).checked_sub(1)?).copied()
}

/// Les bêtes qui passent autour d'un lieu, image par image ; seul le fond de l'océan
/// en a.
pub fn beasts(place: u8) -> Option<&'static [u8]> {
    (NAMES.get(usize::from(place).checked_sub(1)?) == Some(&"ocean"))
        .then_some(picture!("lieux/ocean-betes.webp") as &[u8])
}

/// L'image qui porte ce nom : `salon-nuit.webp`, `salon-nuit-sieges.webp`.
pub fn image(name: &str) -> Option<&'static [u8]> {
    let name = name.strip_suffix(".webp")?;
    if let Some(place) = name.strip_suffix("-mini") {
        return MINIS.get(NAMES.iter().position(|n| *n == place)?).copied();
    }
    if let Some(place) = name.strip_suffix("-devant") {
        return FRONTS.get(NAMES.iter().position(|n| *n == place)?).copied();
    }
    if let Some(place) = name.strip_suffix("-betes") {
        return beasts(NAMES.iter().position(|n| *n == place)? as u8 + 1);
    }
    let mut parts = name.split('-');
    let (place, hour) = (parts.next()?, parts.next()?);
    let plan = match parts.next() {
        None => 0,
        Some("sieges") => 1,
        Some("loin") => 2,
        Some("feu") => 3,
        Some(_) => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    let place = NAMES.iter().position(|n| *n == place)?;
    let hour = HOURS.iter().position(|h| *h == hour)?;
    layer(place, hour, plan)
}

macro_rules! game {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/jeux/", $name))
    };
}

/// Ce que montre la table de poker : la salle, en large pour une fenêtre et en
/// haut pour un téléphone, ce que son feu éclaire, les gradins des spectateurs, les
/// cartes et les jetons. Puis les autres salles, au choix (voir `tools/gen-salles.py`).
/// Les décors de Gribouille : l'atelier et le podium. Les cartes de « Qui a
/// soufflé ? », et les objets de ses corvées. Puis le village des Loups-garous et ses rôles.
/// `styles.json` : le style de chaque jeu, ses couleurs, sa police, son motif et
/// ses bruitages.
pub fn game(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "styles.json" => game!("styles.json"),
        "salle.json" => game!("salle.json"),
        "salle-large.webp" => picture!("jeux/salle-large.webp"),
        "salle-large-feu.webp" => picture!("jeux/salle-large-feu.webp"),
        "salle-haut.webp" => picture!("jeux/salle-haut.webp"),
        "salle-haut-feu.webp" => picture!("jeux/salle-haut-feu.webp"),
        "salle-mini.webp" => picture!("jeux/salle-mini.webp"),
        "salles.json" => game!("salles.json"),
        "gradins.json" => game!("gradins.json"),
        "gradins-large.webp" => picture!("jeux/gradins-large.webp"),
        "gradins-haut.webp" => picture!("jeux/gradins-haut.webp"),
        "salle-plage-large.webp" => picture!("jeux/salle-plage-large.webp"),
        "salle-plage-large-feu.webp" => picture!("jeux/salle-plage-large-feu.webp"),
        "salle-plage-haut.webp" => picture!("jeux/salle-plage-haut.webp"),
        "salle-plage-haut-feu.webp" => picture!("jeux/salle-plage-haut-feu.webp"),
        "salle-plage-mini.webp" => picture!("jeux/salle-plage-mini.webp"),
        "gradins-plage-large.webp" => picture!("jeux/gradins-plage-large.webp"),
        "gradins-plage-haut.webp" => picture!("jeux/gradins-plage-haut.webp"),
        "salle-toit-large.webp" => picture!("jeux/salle-toit-large.webp"),
        "salle-toit-large-feu.webp" => picture!("jeux/salle-toit-large-feu.webp"),
        "salle-toit-haut.webp" => picture!("jeux/salle-toit-haut.webp"),
        "salle-toit-haut-feu.webp" => picture!("jeux/salle-toit-haut-feu.webp"),
        "salle-toit-mini.webp" => picture!("jeux/salle-toit-mini.webp"),
        "gradins-toit-large.webp" => picture!("jeux/gradins-toit-large.webp"),
        "gradins-toit-haut.webp" => picture!("jeux/gradins-toit-haut.webp"),
        "salle-station-large.webp" => picture!("jeux/salle-station-large.webp"),
        "salle-station-large-feu.webp" => picture!("jeux/salle-station-large-feu.webp"),
        "salle-station-haut.webp" => picture!("jeux/salle-station-haut.webp"),
        "salle-station-haut-feu.webp" => picture!("jeux/salle-station-haut-feu.webp"),
        "salle-station-mini.webp" => picture!("jeux/salle-station-mini.webp"),
        "gradins-station-large.webp" => picture!("jeux/gradins-station-large.webp"),
        "gradins-station-haut.webp" => picture!("jeux/gradins-station-haut.webp"),
        "salle-coffre-large.webp" => picture!("jeux/salle-coffre-large.webp"),
        "salle-coffre-large-feu.webp" => picture!("jeux/salle-coffre-large-feu.webp"),
        "salle-coffre-haut.webp" => picture!("jeux/salle-coffre-haut.webp"),
        "salle-coffre-haut-feu.webp" => picture!("jeux/salle-coffre-haut-feu.webp"),
        "salle-coffre-mini.webp" => picture!("jeux/salle-coffre-mini.webp"),
        "gradins-coffre-large.webp" => picture!("jeux/gradins-coffre-large.webp"),
        "gradins-coffre-haut.webp" => picture!("jeux/gradins-coffre-haut.webp"),
        "cartes.webp" => picture!("jeux/cartes.webp"),
        "jetons.webp" => picture!("jeux/jetons.webp"),
        "atelier.json" => game!("atelier.json"),
        "atelier.webp" => picture!("jeux/atelier.webp"),
        "atelier-feu.webp" => picture!("jeux/atelier-feu.webp"),
        "podium.json" => game!("podium.json"),
        "podium.webp" => picture!("jeux/podium.webp"),
        "podium-feu.webp" => picture!("jeux/podium-feu.webp"),
        "refuge.json" => game!("refuge.json"),
        "refuge.webp" => picture!("jeux/refuge.webp"),
        "refuge-mini.webp" => picture!("jeux/refuge-mini.webp"),
        "phare.json" => game!("phare.json"),
        "phare.webp" => picture!("jeux/phare.webp"),
        "phare-mini.webp" => picture!("jeux/phare-mini.webp"),
        "gare.json" => game!("gare.json"),
        "gare.webp" => picture!("jeux/gare.webp"),
        "gare-mini.webp" => picture!("jeux/gare-mini.webp"),
        "corvees.json" => game!("corvees.json"),
        "corvees.webp" => picture!("jeux/corvees.webp"),
        "corvee-etabli.webp" => picture!("jeux/corvee-etabli.webp"),
        "corvee-pierre.webp" => picture!("jeux/corvee-pierre.webp"),
        "corvee-nappe.webp" => picture!("jeux/corvee-nappe.webp"),
        "corvee-metal.webp" => picture!("jeux/corvee-metal.webp"),
        "corvee-bureau.webp" => picture!("jeux/corvee-bureau.webp"),
        "corvee-nuit.webp" => picture!("jeux/corvee-nuit.webp"),
        "corvee-jardin.webp" => picture!("jeux/corvee-jardin.webp"),
        "refuge-sons.json" => game!("refuge-sons.json"),
        "refuge.mp3" => game!("refuge.mp3"),
        "village-nuit.webp" => picture!("jeux/village-nuit.webp"),
        "village-jour.webp" => picture!("jeux/village-jour.webp"),
        "village-mini.webp" => picture!("jeux/village-mini.webp"),
        "village-roles.webp" => picture!("jeux/village-roles.webp"),
        "village-lueurs.webp" => picture!("jeux/village-lueurs.webp"),
        "village-ciel.webp" => picture!("jeux/village-ciel.webp"),
        "village-lune.webp" => picture!("jeux/village-lune.webp"),
        "village-nuages.webp" => picture!("jeux/village-nuages.webp"),
        "village-halo.webp" => picture!("jeux/village-halo.webp"),
        "village-devant.webp" => picture!("jeux/village-devant.webp"),
        "village-tetes.webp" => picture!("jeux/village-tetes.webp"),
        "village-tombe.webp" => picture!("jeux/village-tombe.webp"),
        "village.json" => game!("village.json"),
        _ => return None,
    })
}

macro_rules! tools {
    ($name:ident, $($file:literal),*) => {
        match $name {
            $($file => Some(picture!("outils/", $file))),*,
            _ => None,
        }
    };
}

/// Les outils des flammes, rendus d'avance par `tools/gen-outils.py` : la boucle de
/// chacun, sous son numéro, et `repos.webp`, la première image de tous.
pub fn tool(name: &str) -> Option<&'static [u8]> {
    tools!(
        name,
        "repos.webp",
        "1.webp",
        "2.webp",
        "3.webp",
        "4.webp",
        "5.webp",
        "6.webp",
        "7.webp",
        "8.webp",
        "9.webp",
        "10.webp",
        "11.webp",
        "12.webp",
        "13.webp",
        "14.webp",
        "15.webp",
        "16.webp",
        "17.webp",
        "18.webp",
        "19.webp",
        "20.webp",
        "21.webp",
        "22.webp",
        "23.webp",
        "24.webp",
        "25.webp",
        "26.webp",
        "27.webp",
        "28.webp",
        "29.webp",
        "30.webp",
        "31.webp",
        "32.webp",
        "33.webp",
        "34.webp",
        "35.webp",
        "36.webp",
        "37.webp",
        "38.webp",
        "39.webp",
        "40.webp",
        "41.webp",
        "42.webp",
        "43.webp",
        "44.webp",
        "45.webp",
        "46.webp",
        "47.webp",
        "48.webp",
        "49.webp",
        "50.webp",
        "51.webp",
        "52.webp",
        "53.webp",
        "54.webp"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_have_a_name() {
        for place in NAMES {
            assert!(image(&format!("{place}-mini.webp")).is_some());
            assert!(image(&format!("{place}-devant.webp")).is_some());
            for hour in HOURS {
                let all = ["", "-sieges", "-loin", "-feu"]
                    .map(|layer| image(&format!("{place}-{hour}{layer}.webp")).unwrap());
                for (i, one) in all.iter().enumerate() {
                    assert!(one.starts_with(b"RIFF"));
                    assert!(all[..i].iter().all(|other| other != one));
                }
            }
        }
        assert!(image("ocean-betes.webp").is_some());
        assert!(image("salon-betes.webp").is_none());
        assert!(image("salon-nuit-feu-feu.webp").is_none());
        assert!(image("salon-nuit-ailleurs.webp").is_none());
        assert!(image("salon.webp").is_none());
        assert!(image("../secret-nuit.webp").is_none());
    }
}

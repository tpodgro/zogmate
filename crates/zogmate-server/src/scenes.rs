//! Les décors du lobby, préparés d'avance : l'application les affiche, et le
//! serveur les donne au client web.

use zogmate_proto::PLACES;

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
        include_bytes!(concat!("../../../assets/lieux/", $place, "-", $hour, $layer, ".webp"))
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
        [$(include_bytes!(concat!("../../../assets/lieux/", $place, "-mini.webp"))),*]
    };
}

/// Une petite image de chaque lieu, pour le choisir.
static MINIS: [&[u8]; PLACES as usize] = minis!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
    "ocean"
);

macro_rules! fronts {
    ($($place:literal),*) => {
        [$(include_bytes!(concat!("../../../assets/lieux/", $place, "-devant.webp"))),*]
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
        .then_some(include_bytes!("../../../assets/lieux/ocean-betes.webp"))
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
        "salle-large.webp" => game!("salle-large.webp"),
        "salle-large-feu.webp" => game!("salle-large-feu.webp"),
        "salle-haut.webp" => game!("salle-haut.webp"),
        "salle-haut-feu.webp" => game!("salle-haut-feu.webp"),
        "salle-mini.webp" => game!("salle-mini.webp"),
        "salles.json" => game!("salles.json"),
        "gradins.json" => game!("gradins.json"),
        "gradins-large.webp" => game!("gradins-large.webp"),
        "gradins-haut.webp" => game!("gradins-haut.webp"),
        "salle-plage-large.webp" => game!("salle-plage-large.webp"),
        "salle-plage-large-feu.webp" => game!("salle-plage-large-feu.webp"),
        "salle-plage-haut.webp" => game!("salle-plage-haut.webp"),
        "salle-plage-haut-feu.webp" => game!("salle-plage-haut-feu.webp"),
        "salle-plage-mini.webp" => game!("salle-plage-mini.webp"),
        "gradins-plage-large.webp" => game!("gradins-plage-large.webp"),
        "gradins-plage-haut.webp" => game!("gradins-plage-haut.webp"),
        "salle-toit-large.webp" => game!("salle-toit-large.webp"),
        "salle-toit-large-feu.webp" => game!("salle-toit-large-feu.webp"),
        "salle-toit-haut.webp" => game!("salle-toit-haut.webp"),
        "salle-toit-haut-feu.webp" => game!("salle-toit-haut-feu.webp"),
        "salle-toit-mini.webp" => game!("salle-toit-mini.webp"),
        "gradins-toit-large.webp" => game!("gradins-toit-large.webp"),
        "gradins-toit-haut.webp" => game!("gradins-toit-haut.webp"),
        "salle-station-large.webp" => game!("salle-station-large.webp"),
        "salle-station-large-feu.webp" => game!("salle-station-large-feu.webp"),
        "salle-station-haut.webp" => game!("salle-station-haut.webp"),
        "salle-station-haut-feu.webp" => game!("salle-station-haut-feu.webp"),
        "salle-station-mini.webp" => game!("salle-station-mini.webp"),
        "gradins-station-large.webp" => game!("gradins-station-large.webp"),
        "gradins-station-haut.webp" => game!("gradins-station-haut.webp"),
        "salle-coffre-large.webp" => game!("salle-coffre-large.webp"),
        "salle-coffre-large-feu.webp" => game!("salle-coffre-large-feu.webp"),
        "salle-coffre-haut.webp" => game!("salle-coffre-haut.webp"),
        "salle-coffre-haut-feu.webp" => game!("salle-coffre-haut-feu.webp"),
        "salle-coffre-mini.webp" => game!("salle-coffre-mini.webp"),
        "gradins-coffre-large.webp" => game!("gradins-coffre-large.webp"),
        "gradins-coffre-haut.webp" => game!("gradins-coffre-haut.webp"),
        "cartes.webp" => game!("cartes.webp"),
        "jetons.webp" => game!("jetons.webp"),
        "atelier.json" => game!("atelier.json"),
        "atelier.webp" => game!("atelier.webp"),
        "atelier-feu.webp" => game!("atelier-feu.webp"),
        "podium.json" => game!("podium.json"),
        "podium.webp" => game!("podium.webp"),
        "podium-feu.webp" => game!("podium-feu.webp"),
        "refuge.json" => game!("refuge.json"),
        "refuge.webp" => game!("refuge.webp"),
        "refuge-mini.webp" => game!("refuge-mini.webp"),
        "phare.json" => game!("phare.json"),
        "phare.webp" => game!("phare.webp"),
        "phare-mini.webp" => game!("phare-mini.webp"),
        "gare.json" => game!("gare.json"),
        "gare.webp" => game!("gare.webp"),
        "gare-mini.webp" => game!("gare-mini.webp"),
        "corvees.json" => game!("corvees.json"),
        "corvees.webp" => game!("corvees.webp"),
        "corvee-etabli.webp" => game!("corvee-etabli.webp"),
        "corvee-pierre.webp" => game!("corvee-pierre.webp"),
        "corvee-nappe.webp" => game!("corvee-nappe.webp"),
        "corvee-metal.webp" => game!("corvee-metal.webp"),
        "corvee-bureau.webp" => game!("corvee-bureau.webp"),
        "corvee-nuit.webp" => game!("corvee-nuit.webp"),
        "corvee-jardin.webp" => game!("corvee-jardin.webp"),
        "refuge-sons.json" => game!("refuge-sons.json"),
        "refuge.mp3" => game!("refuge.mp3"),
        "village-nuit.webp" => game!("village-nuit.webp"),
        "village-jour.webp" => game!("village-jour.webp"),
        "village-mini.webp" => game!("village-mini.webp"),
        "village-roles.webp" => game!("village-roles.webp"),
        "village-lueurs.webp" => game!("village-lueurs.webp"),
        "village-ciel.webp" => game!("village-ciel.webp"),
        "village-lune.webp" => game!("village-lune.webp"),
        "village-nuages.webp" => game!("village-nuages.webp"),
        "village-halo.webp" => game!("village-halo.webp"),
        "village-devant.webp" => game!("village-devant.webp"),
        "village-tetes.webp" => game!("village-tetes.webp"),
        "village-tombe.webp" => game!("village-tombe.webp"),
        "village.json" => game!("village.json"),
        _ => return None,
    })
}

macro_rules! tools {
    ($name:ident, $($file:literal),*) => {
        match $name {
            $($file => Some(include_bytes!(concat!("../../../assets/outils/", $file)))),*,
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
        "48.webp"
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

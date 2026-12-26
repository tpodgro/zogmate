//! Les décors du lobby, préparés d'avance : l'application les affiche, et le
//! serveur les donne au client web.

use zogmate_proto::PLACES;

/// Images d'un lieu à une heure : le décor, puis les coussins et les ombres de
/// ceux qui y sont assis.
type Pair = [&'static [u8]; 2];

/// Les heures, dans l'ordre des images.
pub const HOURS: [&str; 4] = ["matin", "jour", "coucher", "nuit"];

/// Noms des lieux, dans l'ordre du protocole (le premier porte le numéro 1).
pub const NAMES: [&str; PLACES as usize] = [
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite",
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
            include_bytes!(concat!("../../../assets/lieux/", $place, "-", $hour, ".webp")),
            include_bytes!(concat!("../../../assets/lieux/", $place, "-", $hour, "-sieges.webp")),
        ]
    };
}

static FILES: [[Pair; 4]; PLACES as usize] = files!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite"
);

/// Un lieu vivant a deux images de plus par heure : ce qu'on voit au loin,
/// derrière le décor, et la lumière que son feu ajoute.
macro_rules! alive {
    ($($place:literal),*) => {
        &[$(($place, [
            alive!(@hour $place, "matin"),
            alive!(@hour $place, "jour"),
            alive!(@hour $place, "coucher"),
            alive!(@hour $place, "nuit"),
        ])),*]
    };
    (@hour $place:literal, $hour:literal) => {
        [
            include_bytes!(concat!("../../../assets/lieux/", $place, "-", $hour, "-loin.webp")),
            include_bytes!(concat!("../../../assets/lieux/", $place, "-", $hour, "-feu.webp")),
        ]
    };
}

static ALIVE: &[(&str, [Pair; 4])] = alive!("salon");

/// Les plans d'un lieu, de 0 à 3 : le décor, les coussins, le lointain et la
/// lumière du feu. Les deux derniers manquent dans certains lieux.
pub fn layer(place: usize, hour: usize, layer: usize) -> Option<&'static [u8]> {
    if layer < 2 {
        return FILES.get(place)?.get(hour)?.get(layer).copied();
    }
    let name = NAMES.get(place)?;
    let (_, hours) = ALIVE.iter().find(|(n, _)| n == name)?;
    hours.get(hour)?.get(layer - 2).copied()
}

/// L'image qui porte ce nom : `salon-nuit.webp`, `salon-nuit-sieges.webp`.
pub fn image(name: &str) -> Option<&'static [u8]> {
    let mut parts = name.strip_suffix(".webp")?.split('-');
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_have_a_name() {
        for place in NAMES {
            for hour in HOURS {
                let ground = image(&format!("{place}-{hour}.webp")).unwrap();
                let seats = image(&format!("{place}-{hour}-sieges.webp")).unwrap();
                assert!(ground.starts_with(b"RIFF") && seats.starts_with(b"RIFF"));
                assert_ne!(ground, seats);
            }
        }
        assert_ne!(image("salon-nuit-loin.webp"), image("salon-nuit-feu.webp"));
        assert!(image("salon-nuit-feu.webp").is_some());
        assert!(image("salon-nuit-feu-feu.webp").is_none());
        assert!(image("salon-nuit-ailleurs.webp").is_none());
        assert!(image("salon.webp").is_none());
        assert!(image("../secret-nuit.webp").is_none());
    }
}

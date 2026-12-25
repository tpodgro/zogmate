//! Les décors du lobby, préparés d'avance : l'application les affiche, et le
//! serveur les donne au client web.

use zogmate_proto::PLACES;

/// Images d'un lieu à une heure : le décor, puis les coussins et les ombres de
/// ceux qui y sont assis.
pub type Pair = [&'static [u8]; 2];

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

pub static FILES: [[Pair; 4]; PLACES as usize] = files!(
    "salon", "toit", "plage", "chalet", "crete", "arcade", "desert", "jardin", "cabane", "orbite"
);

/// L'image qui porte ce nom : `salon-nuit.webp`, `salon-nuit-sieges.webp`.
pub fn image(name: &str) -> Option<&'static [u8]> {
    let name = name.strip_suffix(".webp")?;
    let (name, layer) = match name.strip_suffix("-sieges") {
        Some(name) => (name, 1),
        None => (name, 0),
    };
    let (place, hour) = name.split_once('-')?;
    let place = NAMES.iter().position(|n| *n == place)?;
    let hour = HOURS.iter().position(|h| *h == hour)?;
    Some(FILES[place][hour][layer])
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
        assert!(image("salon.webp").is_none());
        assert!(image("../secret-nuit.webp").is_none());
    }
}

//! Les voix d'annonce qui se débloquent avec des Sparks. Pour le registre, ce
//! sont des objets d'une famille à part, qu'aucune tenue ne porte.

/// Leur famille : loin après celles des tenues (`skin::MAX_SLOTS`).
pub const FAMILY: u8 = 32;

/// Identifiant, nom et rareté. Une voix absente d'ici est gratuite. Sa place
/// est son numéro au registre : en ajouter à la fin, ne jamais en déplacer.
pub const SOLD: &[(&str, &str, u8)] = &[
    // Françaises.
    ("estelle", "Estelle", 2),
    ("camille", "Camille", 2),
    ("louise", "Louise", 2),
    ("manon", "Manon", 2),
    ("juliette", "Juliette", 2),
    ("charlie", "Charlie", 2),
    // Anglaises.
    ("vera", "Vera", 2),
    ("stuart_bell", "Stuart", 2),
    ("peter_yearsley", "Peter", 2),
    ("alex", "Alex", 2),
    ("alba", "Alba", 2),
    ("eponine", "Éponine", 2),
    ("fantine", "Fantine", 2),
    ("jane", "Jane", 2),
    ("george", "George", 2),
    ("michael", "Michael", 2),
    // Françaises, celles du club.
    ("yass", "Yass", 2),
    ("bruno", "Bruno", 2),
    ("momo", "Momo", 2),
    ("toma", "Toma", 2),
    ("lucas", "Lucas", 2),
    ("karim", "Karim", 2),
    ("ludo", "Ludo", 2),
];

/// Le numéro d'une voix, à partir de 1. Rien si elle est gratuite.
pub fn number(id: &str) -> Option<u8> {
    let at = SOLD.iter().position(|(known, ..)| *known == id)?;
    u8::try_from(at + 1).ok()
}

/// La voix qui porte ce numéro.
pub fn sold(number: u8) -> Option<&'static (&'static str, &'static str, u8)> {
    SOLD.get(usize::from(number).checked_sub(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_voice_has_its_number() {
        assert!(usize::from(FAMILY) >= crate::skin::MAX_SLOTS);
        for (at, voice) in SOLD.iter().enumerate() {
            assert_eq!(number(voice.0), Some(at as u8 + 1));
            assert_eq!(sold(at as u8 + 1), Some(voice));
        }
        assert_eq!((number("inconnue"), sold(0)), (None, None));
    }

    /// Le client web et le panel ont leur propre liste, la même.
    #[test]
    fn the_web_pages_know_the_same_voices() {
        let list = |pick: fn(&(&str, &str, u8)) -> String| {
            SOLD.iter().map(pick).collect::<Vec<_>>().join(", ")
        };
        let ids = list(|v| format!("'{}'", v.0));
        let names = list(|v| format!("'{}'", v.1));
        let web = include_str!("../../zogmate-server/web/sparks.js");
        assert!(web.contains(&format!(
            "const SOLD_VOICES = [{ids}], VOICE_FAMILY = {FAMILY};"
        )));
        let panel = include_str!("../../zogmate-admin/web/admin.js");
        assert!(panel.contains(&format!(
            "const VOICES = [{names}], VOICE_FAMILY = {FAMILY};"
        )));
    }
}

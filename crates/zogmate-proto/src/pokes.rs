//! Les animations d'un poke : ce que fait la flamme de qui le reçoit. Certaines
//! se débloquent avec des Sparks ; pour le registre, ce sont des objets d'une
//! famille à part, comme les voix d'annonce.

/// Leur famille, après celle des voix (`voices::FAMILY`).
pub const FAMILY: u8 = 33;

/// Nom, rareté (0 : gratuite) et durée en millisecondes. Leur place est leur
/// numéro : en ajouter à la fin, ne jamais en déplacer.
pub const STYLES: &[(&str, u8, u16)] = &[
    ("Sursaut", 0, 770),
    ("Tremblote", 0, 900),
    ("Pirouette", 1, 1000),
    ("Salto", 1, 950),
    ("Crêpe", 2, 1200),
    ("Ballon", 2, 1700),
    ("Fusée", 3, 1700),
    ("Coup de foudre", 3, 1300),
    ("Feu d'artifice", 4, 1900),
];

/// L'animation qui porte ce numéro ; la première s'il est inconnu.
pub fn style(number: u8) -> &'static (&'static str, u8, u16) {
    STYLES.get(usize::from(number)).unwrap_or(&STYLES[0])
}

/// Celles qui se débloquent, avec leur numéro.
pub fn sold() -> impl Iterator<Item = (u8, &'static (&'static str, u8, u16))> {
    (0..).zip(STYLES).filter(|(_, s)| s.1 > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le client web et le panel ont leur propre liste, la même.
    #[test]
    fn the_web_pages_know_the_same_pokes() {
        assert_ne!(FAMILY, crate::voices::FAMILY);
        assert_eq!(STYLES[0].1, 0, "la première est à tout le monde");
        assert_eq!(style(200), &STYLES[0]);
        let list = |pick: fn(&(&str, u8, u16)) -> String| {
            STYLES.iter().map(pick).collect::<Vec<_>>().join(", ")
        };
        let web = include_str!("../../zogmate-server/web/lobby.js");
        let styles = list(|(name, rarity, ms)| format!("[\"{name}\", {rarity}, {ms}]"));
        assert!(web.contains(&format!(
            "const POKES = [{styles}], POKE_FAMILY = {FAMILY};"
        )));
        let panel = include_str!("../../zogmate-admin/web/admin.js");
        let names = list(|s| format!("\"{}\"", s.0));
        assert!(panel.contains(&format!("const POKES = [{names}], POKE_FAMILY = {FAMILY};")));
    }
}

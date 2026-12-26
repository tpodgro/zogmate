//! Les Sparks : ce que le serveur transmet et ce que chacun vérifie. Les
//! comptes sont tenus par `zogmate-registre`.

use crate::skin;
use serde::{Deserialize, Serialize};

/// Clé publique du registre, en hexadécimal. Tant que le fichier est vide, les
/// Sparks sont éteints : rien n'est à débloquer, rien n'est caché.
pub const KEY: &str = include_str!("../../../assets/sparks-cle-publique.txt").trim_ascii();

/// Taille maximale du texte d'une preuve.
pub const MAX_PROOF: usize = 4096;

/// La preuve de quelqu'un, telle que le registre l'a signée.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Proof {
    pub identity: String,
    pub body: String,
    pub signature: String,
}

/// Forme plausible ? La signature, elle, se vérifie chez les clients.
pub fn plausible(body: &str, signature: &str) -> bool {
    if body.is_empty() {
        return signature.is_empty();
    }
    body.len() <= MAX_PROOF
        && signature.len() == 128
        && signature.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Cette tenue sans les objets payants que `owned` refuse.
pub fn earned(worn: &[u8], owned: impl Fn(u8, u8) -> bool) -> Vec<u8> {
    let keep = |(slot, item): (usize, &u8)| {
        let free = skin::level(slot, *item).is_none_or(|l| l == 0);
        if free || owned(slot as u8, *item) {
            *item
        } else {
            0
        }
    };
    let kept = worn.iter().enumerate().map(keep).collect();
    skin::tidy(kept).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpaid_items_are_taken_off() {
        // Lunettes : 1 est gratuit, 2 non.
        assert_eq!(earned(&[1, 0, 2], |_, _| false), vec![1]);
        assert_eq!(earned(&[1, 0, 1], |_, _| false), vec![1, 0, 1]);
        assert_eq!(earned(&[1, 0, 2], |s, i| (s, i) == (2, 2)), vec![1, 0, 2]);
        // Un objet d'une version plus récente ne se voit pas : on le laisse.
        assert_eq!(earned(&[250], |_, _| false), vec![250]);
    }

    #[test]
    fn the_key_is_empty_or_whole() {
        assert!(KEY.is_empty() || (KEY.len() == 64 && KEY.bytes().all(|b| b.is_ascii_hexdigit())));
    }
}

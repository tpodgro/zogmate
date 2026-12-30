//! Les Sparks : ce que le serveur transmet et ce que chacun vérifie. Les
//! comptes sont tenus par `zogmate-registre`.

use crate::skin;
use serde::{Deserialize, Serialize};

/// Clé publique du registre, en hexadécimal. Tant que le fichier est vide, les
/// Sparks sont éteints : rien n'est à débloquer, rien n'est caché.
pub const KEY: &str = include_str!("../../../assets/sparks-cle-publique.txt").trim_ascii();

/// La clé qui compte. En développement, `ZOGMATE_SPARKS_KEY` la remplace, pour
/// essayer avec un registre à soi.
pub fn key() -> Option<Vec<u8>> {
    #[cfg(debug_assertions)]
    if let Ok(key) = std::env::var("ZOGMATE_SPARKS_KEY") {
        return unhex(key.trim()).filter(|k| k.len() == 32);
    }
    unhex(KEY).filter(|k| k.len() == 32)
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let pair = |p: &[u8]| Some(digit(p[0])? << 4 | digit(*p.get(1)?)?);
    text.as_bytes().chunks(2).map(pair).collect()
}

/// Ce que le registre signe devant la liste de ce que quelqu'un a débloqué.
pub const RECEIPT: &[u8] = b"zogmate-recu-1\n";

/// Et devant la preuve d'une mise.
pub const TICKET: &[u8] = b"zogmate-mise-1\n";

/// Et devant celle d'une recave, ou de ce qu'on apporte à un cashgame. `amount` y
/// compte tout ce qui a été déposé pour cette partie : la même preuve ne sert pas
/// deux fois.
pub const CAVE: &[u8] = b"zogmate-cave-1\n";

/// Une mise déposée auprès du registre pour une partie.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Ticket {
    pub table: String,
    pub identity: String,
    pub amount: u32,
}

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
        // Un second objet se débloque avec sa famille : il sert aux deux places.
        let slot = skin::family(slot);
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
        // Un second outil aussi doit être débloqué.
        let mut armed = vec![0; skin::PLACES];
        (armed[skin::TOOL], armed[skin::TOOL_2]) = (1, 9);
        assert_eq!(earned(&armed, |_, _| false), vec![0, 0, 0, 0, 0, 1]);
        let mine = |s: u8, i| (usize::from(s), i) == (skin::TOOL, 9);
        assert_eq!(earned(&armed, mine), skin::tidy(armed.clone()).unwrap());
        // Un objet d'une version plus récente ne se voit pas : on le laisse.
        assert_eq!(earned(&[250], |_, _| false), vec![250]);
    }

    #[test]
    fn the_key_is_empty_or_whole() {
        assert!(KEY.is_empty() || (KEY.len() == 64 && KEY.bytes().all(|b| b.is_ascii_hexdigit())));
    }
}

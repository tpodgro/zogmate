//! Le code de secours : retrouver son compte sans aucun de ses appareils.
//!
//! Le compte est chiffré ici avec ce code, puis gardé par le registre de Zogmate
//! (voir `zogmate_registre::rescue`). Le code est tiré au hasard et assez long pour
//! qu'on ne puisse pas l'essayer au hasard, même avec la copie en main. Le registre
//! n'en voit qu'une empreinte, la place où il range la copie : elle ne permet ni de
//! retrouver le code, ni d'ouvrir le compte.

use crate::account::{self, Bundle};
use anyhow::{Context, Result};
use sha2::{Digest, Sha256};
use zogmate_server::names;

/// Longueur du code (base 32 : 120 bits). Un code d'appairage est plus court : la
/// même case accepte les deux.
pub const CODE_LEN: usize = 24;
/// Côté d'une photo où chercher un QR code. Au-delà, elle est réduite.
const PHOTO: u32 = 1600;

/// Nouveau code : `ABCD-EFGH-JKMN-PQRS-TVWX-YZ01`.
pub fn new_code() -> String {
    format_code(&account::random_letters(CODE_LEN))
}

fn format_code(raw: &str) -> String {
    account::grouped(raw, 4)
}

/// Le code sous sa forme canonique, ou rien s'il est incomplet.
pub fn normalize_code(input: &str) -> Option<String> {
    account::letters(input, CODE_LEN).map(|raw| format_code(&raw))
}

fn drawn(usage: &str, code: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(usage);
    h.update(b"\0");
    h.update(code);
    h.finalize().into()
}

/// Où le registre range la copie.
pub fn place(code: &str) -> String {
    account::hex(&drawn("zogmate-secours-place", code))
}

pub fn seal(code: &str, bundle: &Bundle) -> Result<Vec<u8>> {
    names::seal(&drawn("zogmate-secours-cle", code), &bundle.encode()?)
}

pub fn open(code: &str, sealed: &[u8]) -> Result<Bundle> {
    let plain = names::open(&drawn("zogmate-secours-cle", code), sealed);
    Bundle::decode(&plain.context("compte illisible")?)
}

/// Le code que porte l'image enregistrée, ou une photo de celle-ci.
pub fn read_image(image: &image::DynamicImage) -> Option<String> {
    let whole = image.width().max(image.height());
    // Réduite, une photo se lit mieux ; entière, un petit QR code se lit encore.
    [PHOTO, PHOTO / 2, whole].into_iter().find_map(|side| {
        let gray = match whole > side {
            true => image.thumbnail(side, side).to_luma8(),
            false => image.to_luma8(),
        };
        let mut sheet = rqrr::PreparedImage::prepare_from_greyscale(
            gray.width() as usize,
            gray.height() as usize,
            |x, y| gray.get_pixel(x as u32, y as u32).0[0],
        );
        let grids = sheet.detect_grids();
        let mut texts = grids.iter().filter_map(|g| g.decode().ok());
        texts.find_map(|(_, text)| normalize_code(&text))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rescue_code_opens_only_its_own_copy() {
        let bundle = Bundle {
            cert: "aa".into(),
            key: "bb".into(),
            settings: "nickname = \"Léa\"\n".into(),
            updated: 7,
        };
        let code = new_code();
        let sealed = seal(&code, &bundle).unwrap();
        assert_eq!(open(&code, &sealed).unwrap(), bundle);
        assert!(open(&new_code(), &sealed).is_err());
        assert_ne!(place(&code), place(&new_code()));
        // La place ne donne pas la clé.
        assert_ne!(
            place(&code),
            account::hex(&drawn("zogmate-secours-cle", &code))
        );
    }

    #[test]
    fn a_rescue_code_is_not_a_pairing_code() {
        let code = new_code();
        assert_eq!(code.len(), CODE_LEN + 5);
        let typed = code.to_lowercase().replace('-', " ");
        assert_eq!(normalize_code(&typed), Some(code.clone()));
        assert_eq!(account::normalize_code(&code), None);
        assert_eq!(normalize_code(&account::new_code()), None);
    }
}

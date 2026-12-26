//! Ce qu'il faut pour entrer : une clé d'accès et le code du téléphone.
//!
//! La clé est tirée au hasard par le programme (120 bits), jamais choisie : on
//! ne peut pas la deviner, et une simple empreinte suffit à la garder. Le code
//! change toutes les trente secondes (TOTP, RFC 6238), comme dans toutes les
//! applications d'authentification.

use anyhow::{Context, Result};
use ring::hmac;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use zogmate_proto::ct_eq;
use zogmate_registre::{hex, normalize_code, random_code};

const FILE: &str = "acces.json";
const STEP: u64 = 30;
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

#[derive(Clone, Serialize, Deserialize)]
pub struct Access {
    /// Empreinte de la clé d'accès.
    key: String,
    /// Secret partagé avec le téléphone, en base 32.
    secret: String,
}

fn digest(key: &str) -> String {
    let key = normalize_code(key);
    hex(&Sha256::digest(format!("zogmate-admin:{key}")))
}

impl Access {
    /// Un nouvel accès, et sa clé à montrer une seule fois.
    pub fn generate() -> (Self, String) {
        let key = random_code(24);
        let groups: Vec<_> = (0..6).map(|i| &key[i * 4..i * 4 + 4]).collect();
        // Chaque caractère vaut 5 bits dans les deux alphabets.
        let secret = random_code(32)
            .bytes()
            .map(|b| BASE32[usize::from(b) % 32] as char)
            .collect();
        let access = Self {
            key: digest(&key),
            secret,
        };
        (access, groups.join("-"))
    }

    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    pub fn load(dir: &Path) -> Result<Self> {
        let path = Self::path(dir);
        let data =
            std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
        serde_json::from_slice(&data).context("acces.json est abîmé")
    }

    /// Remplace l'accès d'un coup : l'ancien reste entier si l'écriture échoue.
    pub fn save(&self, dir: &Path) -> Result<()> {
        let new = dir.join("acces.nouveau");
        let _ = std::fs::remove_file(&new);
        zogmate_registre::signed::write_private(&new, &serde_json::to_vec(self)?)?;
        std::fs::rename(&new, Self::path(dir)).context("enregistrement de l'accès")
    }

    pub fn secret(&self) -> &str {
        &self.secret
    }

    /// Change dès que l'accès est remplacé : les sessions d'avant tombent.
    pub fn mark(&self) -> &str {
        &self.key
    }

    pub fn is_key(&self, key: &str) -> bool {
        ct_eq(&self.key, &digest(key))
    }

    /// Le code affiché par le téléphone à l'heure `now`.
    pub fn code_at(&self, now: u64) -> String {
        self.code(now / STEP)
    }

    fn code(&self, step: u64) -> String {
        let key = hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, &base32(&self.secret));
        let tag = hmac::sign(&key, &step.to_be_bytes());
        let tag = tag.as_ref();
        let at = usize::from(tag[19] & 15);
        let four = [tag[at] & 0x7f, tag[at + 1], tag[at + 2], tag[at + 3]];
        format!("{:06}", u32::from_be_bytes(four) % 1_000_000)
    }

    /// Le pas de temps d'un code juste, à trente secondes près. Un code ne sert
    /// qu'une fois : il doit être plus récent que `last`.
    pub fn check_code(&self, typed: &str, now: u64, last: u64) -> Option<u64> {
        let typed: String = typed.chars().filter(char::is_ascii_digit).collect();
        let step = now / STEP;
        (step.saturating_sub(1)..=step + 1)
            .filter(|s| *s > last)
            .find(|s| ct_eq(&self.code(*s), &typed))
    }

    /// À lire avec l'application d'authentification.
    pub fn link(&self, site: &str) -> String {
        format!(
            "otpauth://totp/Zogmate:{site}?secret={}&issuer=Zogmate",
            self.secret
        )
    }
}

fn base32(text: &str) -> Vec<u8> {
    let (mut bits, mut held, mut out) = (0u32, 0, vec![]);
    for value in text
        .bytes()
        .filter_map(|b| BASE32.iter().position(|c| *c == b))
    {
        bits = (bits << 5) | value as u32;
        held += 5;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_match_the_standard() {
        // RFC 6238, annexe B (six derniers chiffres).
        let access = Access {
            key: String::new(),
            secret: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(),
        };
        assert_eq!(base32(access.secret()), b"12345678901234567890");
        for (at, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_234_567_890, "005924"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(access.code_at(at), code);
        }
    }

    #[test]
    fn a_code_works_once_and_not_for_long() {
        let (access, key) = Access::generate();
        assert!(access.is_key(&key) && access.is_key(&key.to_lowercase().replace('-', " ")));
        assert!(!access.is_key("") && !access.is_key(&key[1..]));
        let now = 1_800_000_000;
        let code = access.code_at(now);
        let step = access.check_code(&code, now + 29, 0).unwrap();
        assert_eq!(access.check_code(&code, now + 29, step), None);
        assert_eq!(access.check_code(&code, now + 90, 0), None);
        assert_eq!(access.check_code("", now, 0), None);
    }
}

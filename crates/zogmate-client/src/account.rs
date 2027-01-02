//! Le même compte sur plusieurs appareils, sans serveur de comptes.
//!
//! Un « compte » Zogmate, c'est l'identité de l'appareil (un certificat et
//! sa clé, d'où viennent le tag, les rôles et les amis) et les réglages.
//! Pour l'avoir ailleurs :
//!
//! * **Appairage par code** : l'appareil d'origine dépose le compte, chiffré
//!   avec un code à usage unique, dans l'annuaire décentralisé ; le nouvel
//!   appareil le relit avec ce code. Rien n'est lisible sans le code.
//! * **Fichier de compte** : la même chose dans un fichier protégé par un
//!   mot de passe (sauvegarde, ou appareil sans accès à l'annuaire).
//! * **Synchronisation** : les appareils d'un même compte déposent ensuite
//!   leurs réglages partagés sous un secret tiré de la clé du compte ; le
//!   dépôt le plus récent l'emporte.

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::{Duration, Instant};
use zogmate_server::names;

/// Longueur du code d'appairage (base 32 : 100 bits).
pub const CODE_LEN: usize = 20;
/// Page ouverte par le QR code. Le code est après le « # » : le navigateur ne
/// l'envoie jamais au site. L'application Android ouvre aussi ces adresses.
const PAIR_PAGE: &str = "https://zogmate.com/appareil/#";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Temps laissé à l'autre appareil pour finir de déposer le compte.
const CLAIM_PATIENCE: Duration = Duration::from_secs(20);
/// Temps accordé au retrait d'un compte qui vient d'être récupéré.
const CLEAR_PATIENCE: Duration = Duration::from_secs(15);
/// En-tête d'un fichier de compte.
const FILE_MAGIC: &[u8] = b"ZOGMATE-COMPTE-1\n";

/// Ce qui passe d'un appareil à l'autre.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bundle {
    /// Certificat et clé de l'identité (DER, en hexadécimal).
    pub cert: String,
    pub key: String,
    /// Réglages partagés, au format TOML.
    pub settings: String,
    /// Date de dernière modification des réglages (secondes Unix).
    pub updated: u64,
}

impl Bundle {
    /// Compte de cet appareil, avec ses réglages partagés.
    pub fn from_device(dir: &Path, settings: String, updated: u64) -> Result<Self> {
        let cert = std::fs::read(dir.join("identity-cert.der")).context("identité introuvable")?;
        let key = std::fs::read(dir.join("identity-key.der")).context("identité introuvable")?;
        Ok(Self {
            cert: hex(&cert),
            key: hex(&key),
            settings,
            updated,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        Ok(toml::to_string(self)?.into_bytes())
    }

    pub fn decode(data: &[u8]) -> Result<Self> {
        let b: Self = toml::from_str(std::str::from_utf8(data).context("compte illisible")?)
            .context("compte illisible")?;
        if unhex(&b.cert).is_none() || unhex(&b.key).is_none() {
            bail!("compte illisible");
        }
        Ok(b)
    }

    /// Identité transportée (celle d'où vient le tag).
    pub fn identity(&self) -> String {
        zogmate_proto::identity_of(&unhex(&self.cert).unwrap_or_default())
    }

    /// Installe l'identité sur cet appareil. L'ancienne est gardée à côté
    /// (`identity-*.der.ancien`) au cas où.
    pub fn install_identity(&self, dir: &Path) -> Result<()> {
        let cert = unhex(&self.cert).context("compte illisible")?;
        let key = unhex(&self.key).context("compte illisible")?;
        std::fs::create_dir_all(dir)?;
        for (name, data) in [("identity-cert.der", cert), ("identity-key.der", key)] {
            let path = dir.join(name);
            if let Ok(old) = std::fs::read(&path)
                && old != data
            {
                let _ = crate::net::write_secret(&dir.join(format!("{name}.ancien")), &old);
            }
            crate::net::write_secret(&path, &data)
                .with_context(|| format!("écriture de {name}"))?;
        }
        Ok(())
    }
}

pub(crate) fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Nouveau code d'appairage, à lire ou à recopier : `ABCDE-FGHJK-MNPQR-STVWX`.
pub fn new_code() -> String {
    format_code(&random_letters(CODE_LEN))
}

/// Lettres et chiffres au hasard, sans ceux qui se confondent.
pub(crate) fn random_letters(len: usize) -> String {
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("générateur aléatoire du système indisponible");
    bytes
        .iter()
        .map(|b| ALPHABET[(b & 31) as usize] as char)
        .collect()
}

fn format_code(raw: &str) -> String {
    grouped(raw, 5)
}

/// Un code se lit mieux par petits groupes.
pub(crate) fn grouped(raw: &str, by: usize) -> String {
    raw.as_bytes()
        .chunks(by)
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join("-")
}

/// Remet un code saisi à la main sous sa forme canonique (majuscules,
/// lettres ambiguës corrigées, tirets ignorés). Le lien du QR code convient
/// aussi. `None` s'il est incomplet.
pub fn normalize_code(input: &str) -> Option<String> {
    letters(input, CODE_LEN).map(|raw| format_code(&raw))
}

/// Les `len` caractères d'un code tapé à la main, sans rien d'autre.
pub(crate) fn letters(input: &str, len: usize) -> Option<String> {
    let code = input.rsplit(['#', '/']).next()?;
    let raw: String = code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            'U' => 'V',
            c => c,
        })
        .collect();
    (raw.len() == len && raw.bytes().all(|b| ALPHABET.contains(&b))).then_some(raw)
}

/// Lien porté par le QR code d'un code d'appairage.
pub fn pair_link(code: &str) -> String {
    format!("{PAIR_PAGE}{code}")
}

fn pairing_secret(code: &str) -> String {
    format!("zogmate-appairage:{code}")
}

/// Secret sous lequel les appareils d'un même compte se synchronisent :
/// seul qui possède la clé du compte peut le calculer.
pub fn sync_secret(dir: &Path) -> Result<String> {
    let key = std::fs::read(dir.join("identity-key.der")).context("identité introuvable")?;
    let mut h = Sha256::new();
    h.update(b"zogmate-compte\0");
    h.update(&key);
    Ok(format!("zogmate-compte:{}", hex(&h.finalize())))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Dépose le compte sous un code d'appairage (appareil d'origine).
pub async fn offer(code: &str, bundle: &Bundle) -> Result<()> {
    let code = normalize_code(code).context("code d'appairage invalide")?;
    names::directory()?
        .put_blob(&pairing_secret(&code), &bundle.encode()?, now())
        .await
}

/// Retire le compte déposé sous un code (fin ou annulation de l'appairage).
pub async fn withdraw(code: &str) -> Result<()> {
    let code = normalize_code(code).context("code d'appairage invalide")?;
    names::directory()?
        .clear_blob(&pairing_secret(&code), now())
        .await
}

/// Le compte déposé sous ce code a-t-il été récupéré ? Le nouvel appareil le
/// retire dès qu'il l'a.
pub async fn claimed(code: &str) -> Result<bool> {
    let code = normalize_code(code).context("code d'appairage invalide")?;
    let found = names::directory()?.get_blob(&pairing_secret(&code)).await?;
    Ok(found.is_some_and(|(data, _)| data.is_empty()))
}

/// Relit le compte déposé sous un code (nouvel appareil). Le code s'affiche
/// avant la fin du dépôt : tant que rien n'est là, on repasse un moment. Le
/// compte est retiré aussitôt lu : un code ne sert qu'une fois.
pub async fn claim(code: &str) -> Result<Bundle> {
    claim_within(code, CLAIM_PATIENCE).await
}

/// [`claim`], en repassant aussi longtemps que `patience`. Un code scanné n'a pas
/// de faute de frappe : s'il ne mène à rien, c'est que le dépôt n'est pas fini.
pub async fn claim_within(code: &str, patience: Duration) -> Result<Bundle> {
    let code = normalize_code(code)
        .ok_or_else(|| anyhow!("code incomplet : il compte 20 lettres et chiffres"))?;
    let (directory, secret) = (names::directory()?, pairing_secret(&code));
    let started = Instant::now();
    loop {
        let found = match directory.get_blob(&secret).await {
            Ok(found) => found,
            // Un réseau qui vacille ne fait pas tout recommencer.
            Err(e) if started.elapsed() < patience => {
                tracing::debug!("annuaire injoignable, on repasse : {e:#}");
                None
            }
            Err(e) => return Err(e),
        };
        match found {
            Some((data, _)) if !data.is_empty() => {
                let bundle = Bundle::decode(&data)?;
                let clear = directory.clear_blob(&secret, now());
                match tokio::time::timeout(CLEAR_PATIENCE, clear).await {
                    Ok(Ok(())) => {}
                    // L'autre appareil le retirera en fermant l'appairage.
                    Ok(Err(e)) => tracing::warn!("compte non retiré de l'annuaire : {e:#}"),
                    Err(_) => tracing::warn!("compte non retiré de l'annuaire à temps"),
                }
                return Ok(bundle);
            }
            // Pas encore déposé, ou dépôt en cours.
            None if started.elapsed() < patience => {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            // Dépôt vide : l'appairage est terminé, inutile d'attendre.
            _ => bail!(
                "aucun compte trouvé avec ce code : vérifie-le, et que la fenêtre d'appairage est \
                 toujours ouverte sur l'autre appareil"
            ),
        }
    }
}

/// Dépose les réglages partagés pour les autres appareils du compte.
pub async fn push_settings(secret: &str, settings: &str, updated: u64) -> Result<()> {
    names::directory()?
        .put_blob(secret, settings.as_bytes(), updated)
        .await
}

/// Réglages partagés les plus récents déposés par un appareil du compte.
pub async fn pull_settings(secret: &str) -> Result<Option<(String, u64)>> {
    Ok(names::directory()?
        .get_blob(secret)
        .await?
        .and_then(|(data, stamp)| Some((String::from_utf8(data).ok()?, stamp))))
}

/// Écrit le compte dans un fichier protégé par un mot de passe.
pub fn export_file(path: &Path, password: &str, bundle: &Bundle) -> Result<()> {
    if password.chars().count() < 8 {
        bail!("le mot de passe doit compter au moins 8 caractères");
    }
    let mut out = FILE_MAGIC.to_vec();
    out.extend_from_slice(&names::seal_with_password(password, &bundle.encode()?)?);
    std::fs::write(path, out).with_context(|| format!("écriture de {}", path.display()))
}

/// Relit un fichier de compte.
pub fn import_file(path: &Path, password: &str) -> Result<Bundle> {
    let data = std::fs::read(path).with_context(|| format!("lecture de {}", path.display()))?;
    let sealed = data
        .strip_prefix(FILE_MAGIC)
        .context("ce fichier n'est pas un compte Zogmate")?;
    let plain = names::open_with_password(password, sealed)
        .context("mot de passe incorrect, ou fichier abîmé")?;
    Bundle::decode(&plain)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> Bundle {
        Bundle {
            cert: hex(b"certificat"),
            key: hex(b"cle privee"),
            settings: "nickname = \"Thomas\"\n".into(),
            updated: 42,
        }
    }

    #[test]
    fn codes() {
        let code = new_code();
        assert_eq!(code.len(), CODE_LEN + 3);
        assert_eq!(normalize_code(&code), Some(code.clone()));
        assert_eq!(
            normalize_code(&code.to_lowercase().replace('-', " ")),
            Some(code.clone())
        );
        assert_ne!(code, new_code());
        // Lettres ambiguës : O comme 0, I et L comme 1.
        assert_eq!(
            normalize_code("OIL00-00000-00000-00000"),
            Some("01100-00000-00000-00000".into())
        );
        assert_eq!(normalize_code("ABCDE-FGHJK"), None);
        // Le lien du QR code, dans le navigateur ou dans l'application.
        assert_eq!(normalize_code(&pair_link(&code)), Some(code.clone()));
        assert_eq!(
            normalize_code(&format!("zogmate://appareil/{code}")),
            Some(code)
        );
        assert_eq!(normalize_code("https://zogmate.com/appareil/"), None);
    }

    #[test]
    fn file_round_trip() {
        let dir = std::env::temp_dir().join(format!("zogmate-compte-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("compte.zogmate");
        let b = bundle();
        assert!(export_file(&path, "court", &b).is_err());
        export_file(&path, "un bon mot de passe", &b).unwrap();
        let raw = std::fs::read(&path).unwrap();
        assert!(!raw.windows(6).any(|w| w == b"Thomas"));
        assert_eq!(import_file(&path, "un bon mot de passe").unwrap(), b);
        let err = import_file(&path, "mauvais mot de passe").unwrap_err();
        assert!(format!("{err:#}").contains("mot de passe"));

        // L'identité s'installe et l'ancienne est conservée à côté.
        std::fs::write(dir.join("identity-cert.der"), b"ancien").unwrap();
        b.install_identity(&dir).unwrap();
        assert_eq!(
            std::fs::read(dir.join("identity-cert.der")).unwrap(),
            b"certificat"
        );
        assert_eq!(
            std::fs::read(dir.join("identity-cert.der.ancien")).unwrap(),
            b"ancien"
        );
        assert_eq!(
            Bundle::from_device(&dir, b.settings.clone(), 42).unwrap(),
            b
        );
    }
}

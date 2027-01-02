//! Connecter un PC avec le téléphone : le PC montre un QR code, le téléphone le
//! scanne, demande l'accord de la personne, puis envoie le compte.
//!
//! Le QR code ne donne accès à rien. Il ne porte que la moitié publique d'une
//! clé que le PC vient de tirer : le téléphone chiffre le compte pour elle, et
//! seul ce PC peut l'ouvrir. Qui photographie l'écran n'obtient donc pas le
//! compte. L'autre moitié n'est jamais écrite sur le disque et disparaît quand
//! le PC cesse d'attendre : un vieux QR code ne mène plus à rien, même si un
//! compte a été déposé pour lui.
//!
//! Ce que la cryptographie ne peut pas empêcher : faire scanner à quelqu'un le
//! QR code du PC d'un autre. D'où l'accord demandé sur le téléphone, et un lien
//! que l'application n'accepte que de son propre appareil photo.

use crate::account::Bundle;
use anyhow::{Context, Result, anyhow, bail};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::rand::SystemRandom;
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use zogmate_server::names;

/// Page du site qui explique quoi faire à qui scanne avec l'appareil photo du
/// téléphone. La clé est après le « # » : elle n'est pas envoyée au site.
const PAGE: &str = "https://zogmate.com/appareil/#PC-";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const KEY: usize = 32;
/// Une clé de 32 octets en base 32.
const KEY_TEXT: usize = 52;
/// Format de ce que dépose le téléphone.
const VERSION: u8 = 1;

/// Temps pendant lequel un QR code s'affiche.
pub const SHOWN: Duration = Duration::from_secs(5 * 60);
/// Le PC attend encore un peu après : le compte a pu partir au dernier moment.
pub const GRACE: Duration = Duration::from_secs(90);
/// Temps laissé au PC pour prendre le compte, une fois celui-ci déposé.
pub const TAKEN_WITHIN: Duration = Duration::from_secs(75);
/// Temps accordé au dépôt du compte, puis à son retrait.
const DROP_WITHIN: Duration = Duration::from_secs(90);
const CLEAR_WITHIN: Duration = Duration::from_secs(15);
const LOOK_EVERY: Duration = Duration::from_millis(1500);

fn base32(data: &[u8]) -> String {
    let (mut out, mut acc, mut bits) = (String::new(), 0u32, 0);
    for b in data {
        acc = (acc << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[(acc >> bits) as usize & 31] as char);
        }
        acc &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(ALPHABET[(acc << (5 - bits)) as usize & 31] as char);
    }
    out
}

/// Une seule écriture par clé : les bits en trop doivent être nuls.
fn unbase32(text: &str) -> Option<[u8; KEY]> {
    if text.len() != KEY_TEXT {
        return None;
    }
    let (mut out, mut acc, mut bits) = (Vec::with_capacity(KEY), 0u32, 0);
    for c in text.bytes() {
        let v = ALPHABET.iter().position(|a| *a == c)? as u32;
        acc = (acc << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
        acc &= (1 << bits) - 1;
    }
    (acc == 0).then(|| out.try_into().ok()).flatten()
}

/// La clé que porte ce QR code, si c'est celui d'un PC à connecter.
fn key_in(link: &str) -> Option<[u8; KEY]> {
    unbase32(link.trim().strip_prefix(PAGE)?)
}

/// Est-ce le QR code d'un PC qui attend un compte ?
pub fn is_pc_link(link: &str) -> bool {
    key_in(link).is_some()
}

/// Où le compte attend le PC dans l'annuaire. Seul qui a vu le QR code trouve
/// l'endroit, et il n'y lit rien sans la clé du PC.
fn place(pc: &[u8; KEY]) -> String {
    format!("zogmate-pc:{}", base32(pc))
}

/// La clé du compte vient du secret commun et des deux moitiés publiques.
fn account_key(shared: &[u8], pc: &[u8], phone: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"zogmate-pc-compte-1\0");
    for part in [shared, pc, phone] {
        h.update(part);
    }
    h.finalize().into()
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn new_key() -> Result<(EphemeralPrivateKey, [u8; KEY])> {
    let private = EphemeralPrivateKey::generate(&X25519, &SystemRandom::new())
        .map_err(|_| anyhow!("aléa indisponible"))?;
    let public = private
        .compute_public_key()
        .map_err(|_| anyhow!("aléa indisponible"))?;
    let public = public.as_ref().try_into().context("clé")?;
    Ok((private, public))
}

/// Chiffre le compte pour ce PC, et pour lui seul.
fn lock(pc: &[u8; KEY], bundle: &Bundle) -> Result<Vec<u8>> {
    let (private, public) = new_key()?;
    let key = agreement::agree_ephemeral(private, &UnparsedPublicKey::new(&X25519, pc), |s| {
        account_key(s, pc, &public)
    })
    .map_err(|_| anyhow!("ce QR code n'est pas valable"))?;
    let mut out = vec![VERSION];
    out.extend_from_slice(&public);
    out.extend_from_slice(&names::seal(&key, &bundle.encode()?)?);
    Ok(out)
}

/// Un PC qui attend un compte. La clé secrète ne vit qu'ici.
pub struct Door {
    private: EphemeralPrivateKey,
    public: [u8; KEY],
}

impl Door {
    pub fn new() -> Result<Self> {
        let (private, public) = new_key()?;
        Ok(Self { private, public })
    }

    /// Ce que contient le QR code.
    pub fn link(&self) -> String {
        format!("{PAGE}{}", base32(&self.public))
    }

    fn open(self, data: &[u8]) -> Result<Bundle> {
        let rest = match data.split_first() {
            Some((&VERSION, rest)) if rest.len() > KEY => rest,
            Some((&v, _)) if v > VERSION => bail!("mets Zogmate à jour sur ce PC, puis recommence"),
            _ => bail!("compte illisible"),
        };
        let (phone, sealed) = rest.split_at(KEY);
        let phone_key = UnparsedPublicKey::new(&X25519, phone);
        let key = agreement::agree_ephemeral(self.private, &phone_key, |s| {
            account_key(s, &self.public, phone)
        })
        .map_err(|_| anyhow!("compte illisible"))?;
        Bundle::decode(&names::open(&key, sealed).context("compte illisible")?)
    }

    /// Attend le compte envoyé par le téléphone. Rien si le temps est passé, ou si
    /// `stop` le demande. Aussitôt lu, il est retiré de l'annuaire : c'est ce qui
    /// dit au téléphone qu'il est arrivé.
    pub async fn wait(self, patience: Duration, stop: impl Fn() -> bool) -> Result<Option<Bundle>> {
        let (place, started) = (place(&self.public), Instant::now());
        while !stop() && started.elapsed() < patience {
            let found = match names::directory() {
                Ok(directory) => directory.glance_blob(&place).await,
                Err(e) => Err(e),
            };
            match found {
                Ok(Some((data, _))) if !data.is_empty() => {
                    let bundle = self.open(&data)?;
                    clear(&place).await;
                    return Ok(Some(bundle));
                }
                Ok(_) => {}
                // Le réseau peut revenir : le QR code reste bon.
                Err(e) => tracing::debug!("annuaire injoignable, on repasse : {e:#}"),
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
        Ok(None)
    }
}

async fn clear(place: &str) {
    let clear = async { names::directory()?.clear_blob(place, now()).await };
    match tokio::time::timeout(CLEAR_WITHIN, clear).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::warn!("compte non retiré de l'annuaire : {e:#}"),
        Err(_) => tracing::warn!("compte non retiré de l'annuaire à temps"),
    }
}

/// Envoie le compte au PC dont on vient de scanner le QR code, et attend qu'il
/// l'ait pris. À n'appeler qu'avec l'accord de la personne. Si le PC ne répond
/// pas, le compte est retiré.
pub async fn give(link: &str, bundle: &Bundle, patience: Duration) -> Result<()> {
    let pc = key_in(link).context("ce QR code n'est pas celui d'un PC")?;
    let (place, data) = (place(&pc), lock(&pc, bundle)?);
    let directory = names::directory()?;
    let dropped = directory.put_blob(&place, &data, now());
    match tokio::time::timeout(DROP_WITHIN, dropped).await {
        Ok(done) => done?,
        Err(_) => bail!("le compte n'est pas parti : vérifie ta connexion à Internet"),
    }
    let started = Instant::now();
    while started.elapsed() < patience {
        tokio::time::sleep(LOOK_EVERY).await;
        // Un réseau qui vacille ne veut pas dire que le PC n'a rien reçu.
        if let Ok(Some((data, _))) = directory.glance_blob(&place).await
            && data.is_empty()
        {
            return Ok(());
        }
    }
    clear(&place).await;
    bail!("le PC n'a pas répondu : affiche un nouveau QR code, puis recommence")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bundle() -> Bundle {
        Bundle {
            cert: "00ff".into(),
            key: "a1b2".into(),
            settings: "nickname = \"Thomas\"\n".into(),
            updated: 7,
        }
    }

    #[test]
    fn only_a_pc_link_is_a_pc_link() {
        let link = Door::new().unwrap().link();
        assert!(is_pc_link(&link) && is_pc_link(&format!(" {link}\n")));
        assert_eq!(
            key_in(&link).map(|k| base32(&k)).unwrap(),
            link[PAGE.len()..]
        );
        assert_ne!(link, Door::new().unwrap().link());
        let code = crate::account::pair_link(&crate::account::new_code());
        for no in [
            code.as_str(),
            &link[..link.len() - 1],
            &format!("{link}0"),
            &link.replace("zogmate.com", "zogmate.com.pirate.fr"),
            &link.replace("https", "http"),
            // Des bits en trop : ce n'est pas l'écriture de cette clé.
            &format!("{}Z", &link[..link.len() - 1]),
        ] {
            assert!(!is_pc_link(no), "{no}");
        }
        // Et un code d'appairage n'y est pas lu par erreur.
        assert_eq!(crate::account::normalize_code(&link), None);
    }

    #[test]
    fn only_this_pc_opens_the_account() {
        let (door, other) = (Door::new().unwrap(), Door::new().unwrap());
        let data = lock(&door.public, &bundle()).unwrap();
        assert!(!data.windows(6).any(|w| w == b"Thomas"));
        // Avoir vu le QR code ne suffit pas : il ne porte que `public`.
        let spy = Door {
            private: other.private,
            public: door.public,
        };
        assert!(spy.open(&data).is_err());
        assert_eq!(door.open(&data).unwrap(), bundle());
    }

    #[test]
    fn a_damaged_account_is_refused() {
        let damaged = |change: fn(&mut Vec<u8>)| {
            let door = Door::new().unwrap();
            let mut data = lock(&door.public, &bundle()).unwrap();
            change(&mut data);
            door.open(&data).unwrap_err().to_string()
        };
        assert!(damaged(|d| *d.last_mut().unwrap() ^= 1).contains("illisible"));
        assert!(damaged(|d| d[5] ^= 1).contains("illisible"));
        assert!(damaged(|d| d.truncate(20)).contains("illisible"));
        assert!(damaged(|d| d[0] = 2).contains("à jour"));
        // Une clé nulle donnerait un secret connu de tous.
        assert!(damaged(|d| d[1..33].fill(0)).contains("illisible"));
        assert!(lock(&[0; KEY], &bundle()).is_err());
    }
}

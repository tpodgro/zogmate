//! Demandes d'ami entre deux personnes qui n'ont aucun serveur en commun.
//!
//! On se donne un **code ami** court, `Pseudo#K7QF2M9XPA` : le début de
//! l'empreinte de son identité, comme le nom d'un serveur ([`names::code_of`]).
//! Ses cinq premiers caractères sont le tag affiché partout.
//!
//! Tout passe par l'annuaire décentralisé, sans connexion directe : cela marche
//! même si une box bloque, ou si les deux applications ne sont pas ouvertes au
//! même moment (une entrée y reste environ deux heures, et l'expéditeur la
//! redépose tant qu'il n'a pas de réponse).
//!
//! * **La carte** : chacun dépose, sous son code, son identité, son pseudo et
//!   une clé pour lui écrire. Signée par l'identité, elle ne peut pas être
//!   contrefaite. Elle ne contient ni adresse, ni clé de rendez-vous.
//! * **Les lettres** : on écrit dans l'une des quelques cases de la boîte du
//!   destinataire. Une lettre est signée par son auteur et chiffrée pour le
//!   seul destinataire. Elle porte la clé de rendez-vous de l'auteur.
//!
//! La clé de rendez-vous permet de trouver l'adresse de quelqu'un : qui écrit
//! donne la sienne, et ne reçoit celle de l'autre qu'une fois accepté.
//!
//! Limite connue : qui a mon code peut encombrer ma boîte et retarder les
//! demandes des autres. Il ne peut ni les lire, ni en écrire à leur place.

use crate::names::{self, Directory};
use anyhow::{Context, Result, anyhow, ensure};
use curve25519_dalek::MontgomeryPoint;
use futures_util::future::join_all;
use ring::rand::SystemRandom;
use ring::signature::{
    ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P384_SHA384_ASN1_SIGNING, EcdsaKeyPair,
};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// Cases d'une boîte : autant de personnes peuvent m'écrire en même temps.
const SLOTS: usize = 4;
/// Une case plus vieille que cela est libre : l'annuaire l'a oubliée, ou presque.
const SLOT_LIFE: u64 = 2 * 3600;
/// Une lettre plus vieille que cela ne compte plus (large : horloges déréglées).
const LETTER_LIFE: u64 = 3 * 24 * 3600;
/// Marque de l'auteur en tête de case : lui seul y reconnaît sa lettre.
const MARK: usize = 8;

/// Préfixes : une signature faite pour un usage ne vaut pas pour un autre.
const CARD: &str = "zogmate-carte-1\n";
const LETTER: &str = "zogmate-lettre-1\n";

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn hash(label: &str, parts: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    for p in parts {
        h.update((p.len() as u32).to_le_bytes());
        h.update(p);
    }
    h.finalize().into()
}

/// Pseudo reçu d'ailleurs, ramené à ce que l'application affiche.
fn clean_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(32).collect();
    let name = name.trim();
    if name.is_empty() { "Ami" } else { name }.to_string()
}

/// Code ami saisi ou collé : pseudo (vide s'il manque) et code.
pub fn parse_friend_code(input: &str) -> Option<(String, String)> {
    let input = input.trim();
    let (name, code) = input.rsplit_once('#').unwrap_or(("", input));
    let code = code.replace([' ', '-'], "");
    let code = names::parse_code(&format!("#{code}"))?;
    let name = if name.trim().is_empty() {
        String::new()
    } else {
        clean_name(name)
    };
    Some((name, code))
}

/// Un contenu signé par une identité, avec le certificat qui la prouve. Écrit en
/// binaire : une carte ou une lettre tient ainsi dans une seule entrée de
/// l'annuaire, deux fois plus vite relue.
fn pack(cert: &[u8], signature: &[u8], body: &[u8]) -> Vec<u8> {
    let mut out = (cert.len() as u16).to_le_bytes().to_vec();
    out.extend_from_slice(cert);
    out.push(signature.len() as u8);
    out.extend_from_slice(signature);
    out.extend_from_slice(body);
    out
}

/// Vérifie la signature ; renvoie l'identité de l'auteur et le contenu.
fn check<'a>(purpose: &str, data: &'a [u8]) -> Option<(String, &'a [u8])> {
    let (len, rest) = data.split_first_chunk::<2>()?;
    let (cert, rest) = rest.split_at_checked(u16::from_le_bytes(*len) as usize)?;
    let (len, rest) = rest.split_first()?;
    let (signature, body) = rest.split_at_checked(*len as usize)?;
    let der = pki_types::CertificateDer::from(cert);
    let holder = webpki::EndEntityCert::try_from(&der).ok()?;
    let message = [purpose.as_bytes(), body].concat();
    [
        webpki::ring::ECDSA_P384_SHA384,
        webpki::ring::ECDSA_P256_SHA256,
    ]
    .into_iter()
    .any(|alg| holder.verify_signature(alg, &message, signature).is_ok())
    .then(|| (zogmate_proto::identity_of(cert), body))
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut out = [0; N];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// La carte de quelqu'un, vérifiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub identity: String,
    pub name: String,
    key: [u8; 32],
}

/// Une lettre reçue, vérifiée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Letter {
    /// Identité de l'auteur, prouvée par sa signature.
    pub from: String,
    pub name: String,
    /// Clé de rendez-vous de l'auteur.
    pub rendezvous: String,
    pub answer: bool,
    pub time: u64,
}

/// Une case de l'annuaire : son contenu et sa date, s'il y en a un.
type Found = Result<Option<(Vec<u8>, u64)>>;

/// Celui qui dépose et relève : son certificat et sa clé d'identité.
pub struct Me {
    cert: Vec<u8>,
    pair: EcdsaKeyPair,
    pub identity: String,
    pub code: String,
    /// Clé privée X25519, tirée de l'identité : la même sur tous ses appareils.
    secret: [u8; 32],
}

fn card_secret(code: &str) -> String {
    format!("zogmate-carte:{code}")
}

fn slot_secret(code: &str, slot: usize) -> String {
    format!("zogmate-boite:{code}:{slot}")
}

impl Me {
    /// `key` : clé PKCS#8 de l'identité.
    pub fn new(cert: &[u8], key: &[u8]) -> Result<Self> {
        let rng = SystemRandom::new();
        // P-384 ou P-256, selon la version qui a créé l'identité.
        let pair = [
            &ECDSA_P384_SHA384_ASN1_SIGNING,
            &ECDSA_P256_SHA256_ASN1_SIGNING,
        ]
        .into_iter()
        .find_map(|alg| EcdsaKeyPair::from_pkcs8(alg, key, &rng).ok())
        .context("clé d'identité illisible")?;
        let identity = zogmate_proto::identity_of(cert);
        Ok(Self {
            cert: cert.to_vec(),
            pair,
            code: names::code_of(&identity),
            identity,
            secret: hash("zogmate-courrier-cle", &[key]),
        })
    }

    fn sign(&self, purpose: &str, body: &[u8]) -> Result<Vec<u8>> {
        let message = [purpose.as_bytes(), body].concat();
        let signature = self
            .pair
            .sign(&SystemRandom::new(), &message)
            .map_err(|_| anyhow!("signature impossible"))?;
        Ok(pack(&self.cert, signature.as_ref(), body))
    }

    /// Carte : clé pour m'écrire (X25519), puis pseudo.
    fn card(&self, name: &str) -> Result<Vec<u8>> {
        let mut body = MontgomeryPoint::mul_base_clamped(self.secret)
            .to_bytes()
            .to_vec();
        body.extend_from_slice(clean_name(name).as_bytes());
        self.sign(CARD, &body)
    }

    /// Lettre : destinataire (il ne peut donc pas la faire suivre à un autre),
    /// clé de rendez-vous, date, réponse ou non, puis pseudo.
    fn letter(&self, to: &str, name: &str, rendezvous: &str, answer: bool) -> Result<Vec<u8>> {
        let mut body = unhex::<32>(to).context("identité illisible")?.to_vec();
        body.extend(unhex::<20>(rendezvous).context("clé de rendez-vous illisible")?);
        body.extend(now().to_le_bytes());
        body.push(answer as u8);
        body.extend_from_slice(clean_name(name).as_bytes());
        self.sign(LETTER, &body)
    }

    /// Chiffre pour `to` : clé éphémère, puis contenu scellé.
    fn encrypt(to: &Card, plain: &[u8]) -> Result<Vec<u8>> {
        let mut once = [0u8; 32];
        getrandom::fill(&mut once).map_err(|e| anyhow!("aléa : {e}"))?;
        let public = MontgomeryPoint::mul_base_clamped(once).to_bytes();
        let shared = MontgomeryPoint(to.key).mul_clamped(once).to_bytes();
        let key = hash("zogmate-courrier", &[&shared, &public, &to.key]);
        let mut out = public.to_vec();
        out.extend(names::seal(&key, plain)?);
        Ok(out)
    }

    /// Ouvre une lettre. `None` : pas pour moi, abîmée, fausse ou périmée.
    fn read(&self, sealed: &[u8]) -> Option<Letter> {
        let (public, rest) = sealed.split_first_chunk::<32>()?;
        let mine = MontgomeryPoint::mul_base_clamped(self.secret).to_bytes();
        let shared = MontgomeryPoint(*public).mul_clamped(self.secret).to_bytes();
        let key = hash("zogmate-courrier", &[&shared, public, &mine]);
        let plain = names::open(&key, rest)?;
        let (from, body) = check(LETTER, &plain)?;
        let (to, body) = body.split_first_chunk::<32>()?;
        let (rendezvous, body) = body.split_first_chunk::<20>()?;
        let (time, body) = body.split_first_chunk::<8>()?;
        let (answer, name) = body.split_first()?;
        let time = u64::from_le_bytes(*time);
        let valid =
            hex(to) == self.identity && from != self.identity && time.abs_diff(now()) < LETTER_LIFE;
        valid.then(|| Letter {
            from,
            name: clean_name(&String::from_utf8_lossy(name)),
            rendezvous: hex(rendezvous),
            answer: *answer == 1,
            time,
        })
    }

    /// Dépose ma carte : on peut alors m'ajouter avec mon code.
    pub async fn publish_card(&self, dir: &Directory, name: &str) -> Result<()> {
        dir.put_blob(&card_secret(&self.code), &self.card(name)?, now())
            .await
    }

    /// Écrit à quelqu'un, dans une case libre de sa boîte.
    pub async fn send(
        &self,
        dir: &Directory,
        to: &Card,
        name: &str,
        rendezvous: &str,
        answer: bool,
    ) -> Result<()> {
        let code = names::code_of(&to.identity);
        let mark = hash("zogmate-marque", &[&self.secret, code.as_bytes()]);
        let first = mark[MARK] as usize % SLOTS;
        let mut oldest: Option<(u64, usize)> = None;
        let mut chosen = None;
        for (slot, found) in Self::slots(dir, &code, first, true).await {
            match found? {
                Some((data, stamp))
                    if !data.starts_with(&mark[..MARK])
                        && stamp.saturating_add(SLOT_LIFE) > now() =>
                {
                    if oldest.is_none_or(|(s, _)| stamp < s) {
                        oldest = Some((stamp, slot));
                    }
                }
                found => {
                    chosen = Some((found.map_or(0, |(_, stamp)| stamp), slot));
                    break;
                }
            }
        }
        // Boîte pleine : la plus vieille lettre laisse sa place, son auteur la
        // redéposera ailleurs.
        let (stamp, slot) = chosen.or(oldest).unwrap_or((0, first));
        let mut data = mark[..MARK].to_vec();
        data.extend(Self::encrypt(
            to,
            &self.letter(&to.identity, name, rendezvous, answer)?,
        )?);
        // L'annuaire refuse un dépôt qui n'est pas plus récent que l'ancien.
        let stamp = now().max(stamp.saturating_add(1));
        dir.put_blob(&slot_secret(&code, slot), &data, stamp).await
    }

    /// Contenu de toutes les cases d'une boîte, en commençant par `first`. `sure` :
    /// chercher deux fois avant de dire qu'une case est vide.
    async fn slots(dir: &Directory, code: &str, first: usize, sure: bool) -> Vec<(usize, Found)> {
        join_all((0..SLOTS).map(|i| async move {
            let slot = (first + i) % SLOTS;
            let secret = slot_secret(code, slot);
            let found = match sure {
                true => dir.get_blob(&secret).await,
                false => dir.glance_blob(&secret).await,
            };
            (slot, found)
        }))
        .await
    }

    /// Relève ma boîte. Ce qui s'est perdu en route se retrouve à la relève suivante.
    pub async fn collect(&self, dir: &Directory) -> Result<Vec<Letter>> {
        let mut letters = Vec::new();
        for (_, found) in Self::slots(dir, &self.code, 0, false).await {
            if let Some((data, _)) = found?
                && let Some(letter) = data.get(MARK..).and_then(|sealed| self.read(sealed))
            {
                letters.push(letter);
            }
        }
        letters.sort_by_key(|l| l.time);
        Ok(letters)
    }
}

/// Lit une carte déposée sous `code`.
fn open_card(code: &str, data: &[u8]) -> Result<Card> {
    let (identity, body) = check(CARD, data).context("carte illisible")?;
    ensure!(
        names::code_of(&identity) == code,
        "cette carte n'est pas celle de ce code"
    );
    let (key, name) = body.split_first_chunk::<32>().context("carte illisible")?;
    Ok(Card {
        identity,
        name: clean_name(&String::from_utf8_lossy(name)),
        key: *key,
    })
}

/// Retrouve quelqu'un par son code. `None` : pas vu depuis environ deux heures.
pub async fn find(dir: &Directory, code: &str) -> Result<Option<Card>> {
    match dir.get_blob(&card_secret(code)).await? {
        Some((data, _)) => open_card(code, &data).map(Some),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn someone() -> Me {
        let made = rcgen::generate_simple_self_signed(vec!["zogmate-user".to_string()]).unwrap();
        Me::new(made.cert.der(), &made.signing_key.serialize_der()).unwrap()
    }

    fn key(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn a_friend_code_starts_with_the_tag() {
        let me = someone();
        assert!(me.code.starts_with(&zogmate_proto::tag_of(&me.identity)));
        let typed = format!(" Léa B#{} ", me.code.to_lowercase());
        assert_eq!(
            parse_friend_code(&typed),
            Some(("Léa B".into(), me.code.clone()))
        );
        // Le code seul, ou coupé en deux pour être dicté.
        let (a, b) = me.code.split_at(5);
        let spoken = format!("{a}-{b}");
        assert_eq!(
            parse_friend_code(&spoken),
            Some((String::new(), me.code.clone()))
        );
        assert_eq!(parse_friend_code("TOMAZKI#EUW99"), None);
        assert_eq!(parse_friend_code(""), None);
    }

    #[test]
    fn only_the_owner_makes_a_card() {
        let (lea, max) = (someone(), someone());
        let card = lea.card("Léa").unwrap();
        assert_eq!(open_card(&lea.code, &card).unwrap().identity, lea.identity);
        // La carte de Max, déposée sous le code de Léa, ne trompe personne.
        assert!(open_card(&lea.code, &max.card("Léa").unwrap()).is_err());
        // Une carte retouchée non plus.
        let mut forged = card.clone();
        *forged.last_mut().unwrap() ^= 1;
        assert!(open_card(&lea.code, &forged).is_err());
        assert!(open_card(&lea.code, &card[..100]).is_err());
    }

    #[test]
    fn a_letter_is_for_one_person() {
        let (lea, max, eve) = (someone(), someone(), someone());
        let card = |m: &Me| open_card(&m.code, &m.card("x").unwrap()).unwrap();
        // Le pseudo le plus long, avec l'enveloppe : une seule entrée d'annuaire.
        let signed = lea
            .letter(&max.identity, &"é🔥".repeat(16), &key('a'), false)
            .unwrap();
        assert!(Me::encrypt(&card(&max), &signed).unwrap().len() + MARK <= 880);
        let signed = lea.letter(&max.identity, "Léa", &key('a'), false).unwrap();
        let sealed = Me::encrypt(&card(&max), &signed).unwrap();
        let read = max.read(&sealed).unwrap();
        assert_eq!((read.from, read.answer), (lea.identity.clone(), false));
        assert_eq!((read.name, read.rendezvous), ("Léa".into(), key('a')));
        assert!(eve.read(&sealed).is_none());
        // Max ne peut pas la faire suivre à Ève sous le nom de Léa.
        let relayed = Me::encrypt(&card(&eve), &signed).unwrap();
        assert!(eve.read(&relayed).is_none());
        assert!(max.read(b"trop court").is_none());
    }

    /// Le parcours entier sur un annuaire d'essai : plusieurs inconnus écrivent
    /// à Max, qui lit tout et répond à Léa.
    #[test]
    fn strangers_become_friends() {
        let testnet = mainline::Testnet::new(8).unwrap();
        let bootstrap: Vec<String> = testnet
            .bootstrap
            .iter()
            .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
            .collect();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let a = Directory::start(Some(&bootstrap)).unwrap();
            let b = Directory::start(Some(&bootstrap)).unwrap();
            let (lea, max, zoe) = (someone(), someone(), someone());
            assert_eq!(find(&a, &max.code).await.unwrap(), None);
            let (one, two) = tokio::join!(max.publish_card(&b, "Max"), lea.publish_card(&a, "Léa"));
            one.and(two).unwrap();
            let to_max = find(&a, &max.code).await.unwrap().unwrap();
            assert_eq!(
                (&to_max.name, &to_max.identity),
                (&"Max".into(), &max.identity)
            );

            lea.send(&a, &to_max, "Léa", &key('a'), false)
                .await
                .unwrap();
            zoe.send(&a, &to_max, "Zoé", &key('c'), false)
                .await
                .unwrap();
            // Redéposée, une lettre reprend sa case au lieu d'en remplir une autre.
            let to_lea = find(&b, &lea.code).await.unwrap().unwrap();
            let (key_a, key_b) = (key('a'), key('b'));
            let (one, two) = tokio::join!(
                lea.send(&a, &to_max, "Léa", &key_a, false),
                max.send(&b, &to_lea, "Max", &key_b, true),
            );
            one.and(two).unwrap();
            let got = max.collect(&b).await.unwrap();
            let mut names: Vec<&str> = got.iter().map(|l| l.name.as_str()).collect();
            names.sort();
            assert_eq!(names, ["Léa", "Zoé"]);

            let got = lea.collect(&a).await.unwrap();
            assert_eq!(got.len(), 1);
            assert!(got[0].answer);
            assert_eq!(got[0].from, max.identity);
            assert_eq!(got[0].rendezvous, key('b'));
        });
    }
}

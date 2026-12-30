//! Noms de serveur : se connecter avec `MonServeur#K7QF2M9XPA` plutôt
//! qu'avec une adresse IP.
//!
//! Il n'y a pas de serveur central. L'adresse courante du serveur est
//! déposée dans l'annuaire décentralisé « Mainline DHT » (celui de
//! BitTorrent, des millions de nœuds), sous une clé dérivée du code et
//! **chiffrée** avec ce même code : seul quelqu'un qui connaît le nom peut
//! retrouver l'adresse. Le code est par ailleurs le début de l'empreinte du
//! certificat du serveur, vérifiée à la connexion : personne ne peut se
//! faire passer pour le serveur, même en déposant une fausse adresse.
//!
//! Le même mécanisme sert aux appels directs entre amis, avec comme secret
//! la clé de rendez-vous que deux amis se sont échangée.

use anyhow::{Context, Result, anyhow, bail};
use futures_util::{StreamExt, TryStreamExt, stream};
use mainline::errors::{PutMutableError, PutQueryError};
use mainline::{Dht, MutableItem, SigningKey, async_dht::AsyncDht};
use ring::aead;
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Longueur du code (base 32 : 50 bits de l'empreinte du certificat).
pub const CODE_LEN: usize = 10;
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Code d'un serveur, dérivé de l'empreinte de son certificat.
pub fn code_of(fingerprint: &str) -> String {
    let mut bits: u64 = 0;
    for c in fingerprint
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(13)
    {
        bits = (bits << 4) | c.to_digit(16).unwrap_or(0) as u64;
    }
    // 13 chiffres hexadécimaux = 52 bits ; on garde les 50 premiers.
    bits >>= 2;
    (0..CODE_LEN)
        .map(|i| ALPHABET[((bits >> (45 - i * 5)) & 31) as usize] as char)
        .collect()
}

/// Nom à partager : `Nom-du-serveur#CODE`. Seul le code compte pour se
/// connecter ; le nom devant est là pour s'y retrouver.
pub fn share_name(name: &str, fingerprint: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().chars() {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug: String = slug.trim_end_matches('-').chars().take(24).collect();
    let slug = if slug.is_empty() {
        "Serveur".to_string()
    } else {
        slug
    };
    format!("{slug}#{}", code_of(fingerprint))
}

/// Code contenu dans une adresse saisie (`Nom#CODE`, `#CODE`), s'il y en a un.
pub fn parse_code(address: &str) -> Option<String> {
    let (_, code) = address.trim().rsplit_once('#')?;
    let code = zogmate_proto::normalize_tag(code);
    (code.len() == CODE_LEN && code.bytes().all(|b| ALPHABET.contains(&b))).then_some(code)
}

/// Secret d'annuaire d'un serveur public (connu de qui a son nom).
pub fn server_secret(code: &str) -> String {
    format!("zogmate-serveur:{code}")
}

/// Secret d'annuaire d'une personne (sa clé de rendez-vous, donnée à ses amis).
pub fn friend_secret(rendezvous: &str) -> String {
    format!("zogmate-ami:{rendezvous}")
}

pub(crate) fn derive(label: &str, secret: &str) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(label.as_bytes());
    h.update([0]);
    h.update(secret.as_bytes());
    h.finalize().into()
}

/// Chiffre avec une clé de 32 octets ; [`open`] fait l'inverse.
pub fn seal(key: &[u8; 32], plain: &[u8]) -> Result<Vec<u8>> {
    let key = aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::CHACHA20_POLY1305, key).map_err(|_| anyhow!("clé"))?,
    );
    let mut nonce = [0u8; 12];
    getrandom::fill(&mut nonce).map_err(|e| anyhow!("aléa : {e}"))?;
    let mut data = plain.to_vec();
    key.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::empty(),
        &mut data,
    )
    .map_err(|_| anyhow!("chiffrement"))?;
    let mut out = nonce.to_vec();
    out.extend_from_slice(&data);
    Ok(out)
}

/// Déchiffre ce qu'a produit [`seal`]. `None` : mauvaise clé, ou données abîmées.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < 12 + 16 {
        return None;
    }
    let key = aead::LessSafeKey::new(aead::UnboundKey::new(&aead::CHACHA20_POLY1305, key).ok()?);
    let nonce = aead::Nonce::try_assume_unique_for_key(&sealed[..12]).ok()?;
    let mut data = sealed[12..].to_vec();
    let plain = key
        .open_in_place(nonce, aead::Aad::empty(), &mut data)
        .ok()?;
    Some(plain.to_vec())
}

fn encode(addrs: &[SocketAddr]) -> String {
    addrs
        .iter()
        .take(6)
        .map(|a| a.to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode(text: &str) -> Vec<SocketAddr> {
    text.lines()
        .filter_map(|l| l.trim().parse().ok())
        .take(6)
        .collect()
}

/// Essais pour déposer une entrée.
const PUT_TRIES: u32 = 3;

/// Essais pour rejoindre l'annuaire, de deux secondes chacun.
const JOIN_TRIES: u32 = 3;

/// Cherche, et recommence une fois si rien ne vient : des réponses perdues
/// ressemblent à une entrée absente.
async fn twice<T, F: Future<Output = Option<T>>>(find: impl Fn() -> F) -> Option<T> {
    if let Some(found) = find().await {
        return Some(found);
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    find().await
}

/// Accès à l'annuaire décentralisé.
pub struct Directory {
    dht: AsyncDht,
}

impl Directory {
    /// Rejoint l'annuaire. `bootstrap` : nœuds d'entrée (tests) ; sinon ceux
    /// du réseau public.
    pub fn start(bootstrap: Option<&[String]>) -> Result<Self> {
        let mut builder = Dht::builder();
        if let Some(nodes) = bootstrap {
            builder.bootstrap(nodes);
            // Annuaire d'essai sur cette machine : on reste sur la boucle
            // locale (Windows et macOS n'y accèdent pas autrement).
            let local = !nodes.is_empty()
                && nodes.iter().all(|n| {
                    n.parse::<SocketAddr>()
                        .is_ok_and(|a| a.ip().is_loopback() || a.ip().is_unspecified())
                });
            if local {
                builder.bind_address(std::net::Ipv4Addr::LOCALHOST);
            }
        }
        let dht = builder.build().context("démarrage de l'annuaire")?;
        Ok(Self {
            dht: dht.as_async(),
        })
    }

    /// Attend d'avoir rejoint l'annuaire. Si les réponses se perdent en arrivant,
    /// on recommence. Le deuxième essai suit souvent une recherche déjà en
    /// route, perdue elle aussi : il en faut un troisième.
    async fn ready(&self) -> Result<()> {
        for _ in 0..JOIN_TRIES {
            if self.dht.bootstrapped().await {
                return Ok(());
            }
        }
        bail!("annuaire injoignable (pas d'accès à Internet, ou UDP bloqué)");
    }

    /// Dépose une entrée. Une recherche dont toutes les réponses se perdent ne
    /// trouve aucun nœud où déposer : cela ne dure pas, on recommence.
    async fn put(&self, item: MutableItem) -> Result<()> {
        let mut tries = 0;
        loop {
            tries += 1;
            match self.dht.put_mutable(item.clone(), None).await {
                Ok(_) => return Ok(()),
                Err(PutMutableError::Query(
                    PutQueryError::NoClosestNodes | PutQueryError::Timeout,
                )) if tries < PUT_TRIES => {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                Err(e) => bail!("publication dans l'annuaire : {e}"),
            }
        }
    }

    /// Dépose les adresses, chiffrées, sous la clé dérivée de `secret`.
    pub async fn publish(&self, secret: &str, addrs: &[SocketAddr]) -> Result<()> {
        self.ready().await?;
        let signer = SigningKey::from_bytes(&derive("zogmate-signature", secret));
        let value = seal(
            &derive("zogmate-chiffrement", secret),
            encode(addrs).as_bytes(),
        )?;
        let seq = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let item = MutableItem::new(signer, &value, seq, None);
        self.put(item).await?;
        Ok(())
    }

    /// Retrouve les adresses déposées sous `secret` (les plus récentes).
    pub async fn resolve(&self, secret: &str) -> Result<Vec<SocketAddr>> {
        self.ready().await?;
        let signer = SigningKey::from_bytes(&derive("zogmate-signature", secret));
        let public = signer.verifying_key().to_bytes();
        let find = || self.dht.get_mutable_most_recent(&public, None);
        let Some(item) = twice(find).await else {
            return Ok(Vec::new());
        };
        let plain = open(&derive("zogmate-chiffrement", secret), item.value())
            .ok_or_else(|| anyhow!("entrée d'annuaire illisible"))?;
        Ok(decode(&String::from_utf8_lossy(&plain)))
    }
}

/// Mots gardés dans la boîte d'une personne : au-delà, le plus ancien part.
/// Six mots pleins tiennent dans une entrée de l'annuaire.
const KNOCKS: usize = 6;

/// Mot laissé à un ami qu'on n'arrive pas à joindre : il répond en perçant sa
/// box vers ces adresses (voir [`crate::direct`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Knock {
    /// Numéro que portent les paquets de cet essai.
    pub token: [u8; 12],
    /// Date, en secondes Unix.
    pub at: u64,
    pub addrs: Vec<SocketAddr>,
}

impl Knock {
    pub fn new(token: [u8; 12], mut addrs: Vec<SocketAddr>) -> Self {
        addrs.truncate(6);
        Self {
            token,
            at: unix_now(),
            addrs,
        }
    }

    /// Large, car l'heure de deux ordinateurs peut différer.
    pub fn recent(&self) -> bool {
        self.at.abs_diff(unix_now()) < 3600
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl Directory {
    async fn read_knocks(&self, secret: &str) -> (Vec<Knock>, i64) {
        let signer = SigningKey::from_bytes(&derive("zogmate-signature", secret));
        let public = signer.verifying_key().to_bytes();
        let Some(item) = self.dht.get_mutable_most_recent(&public, None).await else {
            return (Vec::new(), 0);
        };
        let knocks = open(&derive("zogmate-chiffrement", secret), item.value())
            .and_then(|plain| postcard::from_bytes(&plain).ok())
            .unwrap_or_default();
        (knocks, item.seq())
    }

    /// Mots laissés à la personne dont c'est la clé de rendez-vous.
    pub async fn knocks(&self, rendezvous: &str) -> Result<Vec<Knock>> {
        self.ready().await?;
        Ok(self.read_knocks(&knock_secret(rendezvous)).await.0)
    }

    /// Laisse un mot, à côté de ceux des autres.
    pub async fn knock(&self, rendezvous: &str, knock: &Knock) -> Result<()> {
        self.ready().await?;
        let secret = knock_secret(rendezvous);
        let (mut knocks, seq) = self.read_knocks(&secret).await;
        knocks.retain(|k| k.token != knock.token && k.recent());
        knocks.push(knock.clone());
        let extra = knocks.len().saturating_sub(KNOCKS);
        knocks.drain(..extra);
        let value = seal(
            &derive("zogmate-chiffrement", &secret),
            &postcard::to_stdvec(&knocks)?,
        )?;
        let signer = SigningKey::from_bytes(&derive("zogmate-signature", &secret));
        let seq = (seq + 1).max(unix_now() as i64);
        self.put(MutableItem::new(signer, &value, seq, None)).await
    }
}

/// Secret de la boîte où l'on laisse un mot à une personne.
fn knock_secret(rendezvous: &str) -> String {
    format!("zogmate-toc:{rendezvous}")
}

/// Taille utile d'un morceau : une entrée de l'annuaire est limitée à
/// 1000 octets, chiffrement et en-tête compris.
const BLOB_CHUNK: usize = 880;
/// Nombre maximal de morceaux (environ 56 Ko).
const BLOB_MAX_CHUNKS: usize = 64;
/// Morceaux déposés ou relus en même temps : chacun demande plusieurs secondes
/// de recherche sur le réseau public, l'un après l'autre c'est interminable.
const BLOB_PARALLEL: usize = 8;

impl Directory {
    fn blob_key(secret: &str, index: usize) -> (SigningKey, [u8; 32]) {
        let part = format!("{secret}/{index}");
        (
            SigningKey::from_bytes(&derive("zogmate-signature", &part)),
            derive("zogmate-chiffrement", &part),
        )
    }

    /// Dépose des données quelconques, chiffrées avec `secret`, découpées
    /// en morceaux. `stamp` date le dépôt (le plus récent l'emporte).
    pub async fn put_blob(&self, secret: &str, data: &[u8], stamp: u64) -> Result<()> {
        self.ready().await?;
        let chunks: Vec<&[u8]> = if data.is_empty() {
            vec![&[]]
        } else {
            data.chunks(BLOB_CHUNK).collect()
        };
        if chunks.len() > BLOB_MAX_CHUNKS {
            bail!("données trop volumineuses pour l'annuaire");
        }
        let count = chunks.len() as u8;
        let items = chunks
            .iter()
            .enumerate()
            .map(|(index, chunk)| {
                let (signer, key) = Self::blob_key(secret, index);
                let mut plain = Vec::with_capacity(chunk.len() + 10);
                plain.extend_from_slice(&stamp.to_le_bytes());
                plain.push(count);
                plain.push(index as u8);
                plain.extend_from_slice(chunk);
                let value = seal(&key, &plain)?;
                Ok(MutableItem::new(signer, &value, stamp as i64, None))
            })
            .collect::<Result<Vec<_>>>()?;
        // Le premier morceau part une fois tous les autres déposés : tant
        // qu'il n'est pas là, un lecteur voit l'ancien dépôt (ou rien),
        // jamais un mélange.
        let mut items = items.into_iter();
        let first = items.next().context("aucun morceau")?;
        stream::iter(items.map(|item| self.put(item)))
            .buffer_unordered(BLOB_PARALLEL)
            .try_collect::<Vec<()>>()
            .await?;
        self.put(first).await
    }

    /// Remplace un dépôt par du vide, tous ses morceaux compris : l'annuaire ne
    /// sait pas effacer. `now` date ce vide, sauf si le dépôt est plus récent.
    pub async fn clear_blob(&self, secret: &str, now: u64) -> Result<()> {
        self.ready().await?;
        let (stamp, count) = match self.get_chunk(secret, 0, true).await {
            Some((data, ..)) if data.is_empty() => return Ok(()),
            Some((_, stamp, count)) => (now.max(stamp + 1), count),
            None => (now, 1),
        };
        // Le premier morceau d'abord : sans lui, le reste ne se lit plus.
        self.put_blob(secret, b"", stamp).await?;
        let rest = (1..count).map(|index| async move {
            let (signer, key) = Self::blob_key(secret, index);
            let value = seal(&key, b"")?;
            self.put(MutableItem::new(signer, &value, stamp as i64, None))
                .await
        });
        stream::iter(rest)
            .buffer_unordered(BLOB_PARALLEL)
            .try_collect::<Vec<()>>()
            .await?;
        Ok(())
    }

    /// Relit un morceau : son contenu, la date et la taille de son dépôt.
    /// `again` : si rien ne vient, chercher une deuxième fois.
    async fn get_chunk(
        &self,
        secret: &str,
        index: usize,
        again: bool,
    ) -> Option<(Vec<u8>, u64, usize)> {
        let (signer, key) = Self::blob_key(secret, index);
        let public = signer.verifying_key().to_bytes();
        let find = || self.dht.get_mutable_most_recent(&public, None);
        let item = match again {
            true => twice(find).await?,
            false => find().await?,
        };
        let plain = open(&key, item.value()).filter(|p| p.len() >= 10)?;
        let stamp = u64::from_le_bytes(plain[..8].try_into().ok()?);
        let (count, at) = (plain[8] as usize, plain[9] as usize);
        (at == index && (1..=BLOB_MAX_CHUNKS).contains(&count))
            .then(|| (plain[10..].to_vec(), stamp, count))
    }

    /// Relit des données déposées par [`Directory::put_blob`] et leur date.
    /// `None` : rien sous ce secret (ou dépôt incomplet).
    pub async fn get_blob(&self, secret: &str) -> Result<Option<(Vec<u8>, u64)>> {
        self.read_blob(secret, true).await
    }

    /// La même chose sans insister : pour ce qu'on relève régulièrement, et qui
    /// est presque toujours vide.
    pub async fn glance_blob(&self, secret: &str) -> Result<Option<(Vec<u8>, u64)>> {
        self.read_blob(secret, false).await
    }

    async fn read_blob(&self, secret: &str, again: bool) -> Result<Option<(Vec<u8>, u64)>> {
        self.ready().await?;
        let Some((mut data, stamp, count)) = self.get_chunk(secret, 0, again).await else {
            return Ok(None);
        };
        let mut rest = stream::iter((1..count).map(|index| self.get_chunk(secret, index, true)))
            .buffered(BLOB_PARALLEL);
        while let Some(chunk) = rest.next().await {
            match chunk {
                Some((part, s, c)) if (s, c) == (stamp, count) => data.extend_from_slice(&part),
                // Morceau absent ou d'un autre dépôt : écriture en cours, on
                // repassera.
                _ => return Ok(None),
            }
        }
        Ok(Some((data, stamp)))
    }
}

/// Chiffre des données avec un mot de passe (fichier de compte exporté) :
/// sel aléatoire, PBKDF2-SHA256, ChaCha20-Poly1305.
pub fn seal_with_password(password: &str, plain: &[u8]) -> Result<Vec<u8>> {
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).map_err(|e| anyhow!("aléa : {e}"))?;
    let mut out = salt.to_vec();
    out.extend_from_slice(&seal(&stretch(password, &salt), plain)?);
    Ok(out)
}

/// Déchiffre ce qu'a produit [`seal_with_password`]. `None` : mauvais mot
/// de passe ou fichier abîmé.
pub fn open_with_password(password: &str, sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < 16 {
        return None;
    }
    let (salt, rest) = sealed.split_at(16);
    open(&stretch(password, salt), rest)
}

fn stretch(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        std::num::NonZeroU32::new(200_000).expect("non nul"),
        salt,
        password.as_bytes(),
        &mut key,
    );
    key
}

/// Octets par seconde que l'annuaire peut envoyer : un huitième de l'envoi d'une
/// petite connexion ADSL, et un peu moins quand il faut l'économiser.
const PACE: u32 = 16_000;
const SPARING_PACE: u32 = 12_000;

static SPARING: AtomicBool = AtomicBool::new(false);

/// Ménager la connexion : l'annuaire et les appels directs se font discrets.
pub fn spare(on: bool) {
    if SPARING.swap(on, Ordering::Relaxed) != on {
        mainline::set_pace(if on { SPARING_PACE } else { PACE });
    }
}

pub fn sparing() -> bool {
    SPARING.load(Ordering::Relaxed)
}

/// Annuaire partagé par tout le programme (un seul nœud, démarré au besoin).
/// `ZOGMATE_DHT_BOOTSTRAP` (adresses séparées par des virgules) remplace les
/// nœuds d'entrée publics, pour les essais.
pub fn directory() -> Result<Arc<Directory>> {
    static SHARED: OnceLock<Mutex<Option<Arc<Directory>>>> = OnceLock::new();
    let mut slot = SHARED
        .get_or_init(|| Mutex::new(None))
        .lock()
        .map_err(|_| anyhow!("annuaire indisponible"))?;
    if let Some(d) = slot.as_ref() {
        return Ok(d.clone());
    }
    let custom: Option<Vec<String>> = std::env::var("ZOGMATE_DHT_BOOTSTRAP").ok().map(|v| {
        v.split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    });
    let dir = Arc::new(Directory::start(custom.as_deref())?);
    *slot = Some(dir.clone());
    Ok(dir)
}

/// État de la publication, pour l'afficher.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Published {
    #[default]
    Pending,
    Ok,
    Failed(String),
}

/// Publie régulièrement l'adresse sous `secret`. `addresses` est appelée à
/// chaque tour (l'adresse publique peut changer). Les entrées de l'annuaire
/// expirent au bout de deux heures environ : on republie toutes les 20 min.
pub async fn announce_loop(
    secret: String,
    addresses: impl Fn() -> Vec<SocketAddr> + Send + Sync + 'static,
    status: Arc<Mutex<Published>>,
) {
    let addresses = Arc::new(addresses);
    let mut failures = 0u32;
    let mut published_once = false;
    loop {
        let lookup = addresses.clone();
        let addrs = tokio::task::spawn_blocking(move || lookup())
            .await
            .unwrap_or_default();
        let result = async {
            if addrs.is_empty() {
                bail!("adresse de cette machine inconnue");
            }
            directory()?.publish(&secret, &addrs).await
        }
        .await;
        let wait = match &result {
            Ok(()) => {
                if failures > 0 || !published_once {
                    tracing::info!("annuaire : nom du serveur publié");
                }
                published_once = true;
                failures = 0;
                Duration::from_secs(20 * 60)
            }
            Err(e) => {
                // Un échec isolé est normal au démarrage (annuaire pas encore
                // joint) : on ne le signale qu'à partir du troisième d'affilée.
                if failures == 2 {
                    tracing::warn!(
                        "annuaire : publication impossible pour l'instant ({e:#}), nouvel essai régulier"
                    );
                } else {
                    tracing::debug!("annuaire : {e:#}");
                }
                failures += 1;
                Duration::from_secs(30 * failures.min(10) as u64)
            }
        };
        if let Ok(mut s) = status.lock() {
            *s = match result {
                Ok(()) => Published::Ok,
                Err(e) => Published::Failed(format!("{e:#}")),
            };
        }
        tokio::time::sleep(wait).await;
    }
}

/// Adresses à publier pour un serveur qui écoute sur `port` : l'adresse
/// publique (STUN) puis celle du réseau local, pour les proches sous le
/// même toit.
pub fn machine_addresses(port: u16, stun: &str, lookup_public: bool) -> Vec<SocketAddr> {
    let mut out: Vec<SocketAddr> = Vec::new();
    let local = crate::upnp::local_ip_towards("1.1.1.1:53".parse().unwrap());
    let behind_box = local.is_some_and(crate::host::is_private);
    let public: Option<IpAddr> = if behind_box && lookup_public {
        crate::upnp::public_ip(stun)
    } else {
        None
    };
    for ip in [public, local].into_iter().flatten() {
        let addr = SocketAddr::new(ip, port);
        if !out.contains(&addr) {
            out.push(addr);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        let fp = "AB:CD:EF:01:23:45:67:89:AB:CD";
        let code = code_of(fp);
        assert_eq!(code.len(), CODE_LEN);
        assert_eq!(code, code_of(&fp.to_lowercase().replace(':', "")));
        assert_ne!(code, code_of("AB:CD:EF:01:23:55:67:89"));
        let name = share_name("Les copains d'abord !", fp);
        assert_eq!(name, format!("Les-copains-d-abord#{code}"));
        assert_eq!(parse_code(&name), Some(code.clone()));
        assert_eq!(
            parse_code(&format!(" #{} ", code.to_lowercase())),
            Some(code)
        );
        assert_eq!(parse_code("82.64.10.20"), None);
        assert_eq!(parse_code("serveur#court"), None);
    }

    #[test]
    fn sealed_addresses() {
        let key = derive("zogmate-chiffrement", "secret");
        let addrs: Vec<SocketAddr> = vec![
            "82.64.10.20:9987".parse().unwrap(),
            "192.168.1.20:9987".parse().unwrap(),
        ];
        let sealed = seal(&key, encode(&addrs).as_bytes()).unwrap();
        assert!(!sealed.windows(5).any(|w| w == b"82.64"));
        assert_eq!(
            decode(&String::from_utf8(open(&key, &sealed).unwrap()).unwrap()),
            addrs
        );
        assert!(open(&derive("zogmate-chiffrement", "autre"), &sealed).is_none());
    }

    /// Des réponses perdues en arrivant ne font pas croire à un annuaire injoignable.
    #[test]
    fn joining_survives_lost_answers() {
        let testnet = mainline::Testnet::new(3).unwrap();
        let node: SocketAddr = testnet.bootstrap[0]
            .replace("0.0.0.0", "127.0.0.1")
            .parse()
            .unwrap();
        // Devant l'annuaire, un relais qui perd la première demande. Il s'ouvre bien
        // avant la deuxième recherche : il en reste deux si la machine est chargée.
        let relay = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let door = relay.local_addr().unwrap().to_string();
        let opens = std::time::Instant::now() + Duration::from_millis(1200);
        std::thread::spawn(move || {
            let (mut buf, mut guest) = ([0; 2048], None);
            loop {
                let Ok((n, from)) = relay.recv_from(&mut buf) else {
                    continue;
                };
                let to = if from == node {
                    guest
                } else {
                    guest = Some(from);
                    (std::time::Instant::now() >= opens).then_some(node)
                };
                if let Some(to) = to {
                    let _ = relay.send_to(&buf[..n], to);
                }
            }
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let directory = Directory::start(Some(&[door])).unwrap();
            directory.ready().await.unwrap();
        });
    }

    /// Une réponse perdue ne fait pas croire à une entrée absente.
    #[test]
    fn a_lost_answer_is_asked_again() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            for (lost, found, asked) in [(0, true, 1), (1, true, 2), (9, false, 2)] {
                let tries = std::cell::Cell::new(0);
                let find = || {
                    tries.set(tries.get() + 1);
                    std::future::ready((tries.get() > lost).then_some(()))
                };
                assert_eq!(twice(find).await.is_some(), found);
                assert_eq!(tries.get(), asked);
            }
        });
    }

    /// Aucun nœud ne répond d'abord, puis un seul : le dépôt finit par passer.
    #[test]
    fn publishing_tries_again_when_nobody_answers() {
        let local = std::net::Ipv4Addr::LOCALHOST;
        let free = std::net::UdpSocket::bind((local, 0)).unwrap();
        let port = free.local_addr().unwrap().port();
        drop(free);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let a = Directory::start(Some(&[format!("127.0.0.1:{port}")])).unwrap();
            let item = || MutableItem::new(SigningKey::from_bytes(&[7; 32]), b"essai", 1, None);
            let first = a.dht.put_mutable(item(), None).await;
            assert!(
                matches!(
                    first,
                    Err(PutMutableError::Query(PutQueryError::NoClosestNodes))
                ),
                "{first:?}"
            );
            let late = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(1000));
                Dht::builder()
                    .bootstrap::<String>(&[])
                    .server_mode()
                    .bind_address(local)
                    .port(port)
                    .build()
                    .unwrap()
            });
            a.put(item()).await.unwrap();
            drop(late.join());
        });
    }

    #[test]
    fn publish_and_resolve_on_a_test_network() {
        let testnet = mainline::Testnet::new(8).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        // Adresses de la boucle locale : Windows et macOS n'envoient pas
        // vers 0.0.0.0.
        let bootstrap: Vec<String> = testnet
            .bootstrap
            .iter()
            .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
            .collect();
        rt.block_on(async {
            let a = Directory::start(Some(&bootstrap)).unwrap();
            let b = Directory::start(Some(&bootstrap)).unwrap();
            let secret = server_secret("K7QF2M9XPA");
            assert!(b.resolve(&secret).await.unwrap().is_empty());
            let addrs: Vec<SocketAddr> = vec!["82.64.10.20:9987".parse().unwrap()];
            a.publish(&secret, &addrs).await.unwrap();
            assert_eq!(b.resolve(&secret).await.unwrap(), addrs);
            // Sans le bon nom, rien à trouver.
            assert!(
                b.resolve(&server_secret("AAAAAAAAAA"))
                    .await
                    .unwrap()
                    .is_empty()
            );
        });
    }

    /// Une boîte pleine, avec que des IPv6, tient dans une entrée.
    #[test]
    fn a_full_box_of_knocks_fits() {
        let addr: SocketAddr = "[2001:db8:ffff:ffff:ffff:ffff:ffff:ffff]:65535"
            .parse()
            .unwrap();
        let knocks = vec![Knock::new([255; 12], vec![addr; 9]); KNOCKS];
        let sealed = seal(&[0; 32], &postcard::to_stdvec(&knocks).unwrap()).unwrap();
        assert!(sealed.len() < 990, "{}", sealed.len());
    }

    /// Un gros compte (favoris, amis) tient en beaucoup de morceaux : il
    /// revient entier et dans l'ordre, et le dépôt le plus récent l'emporte.
    #[test]
    fn a_big_blob_comes_back_whole() {
        let testnet = mainline::Testnet::new(8).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let bootstrap: Vec<String> = testnet
            .bootstrap
            .iter()
            .map(|n| n.replace("0.0.0.0", "127.0.0.1"))
            .collect();
        rt.block_on(async {
            let a = Directory::start(Some(&bootstrap)).unwrap();
            let b = Directory::start(Some(&bootstrap)).unwrap();
            let big: Vec<u8> = (0..BLOB_CHUNK * 10 + 5).map(|i| (i / 7) as u8).collect();
            a.put_blob("gros", &big, 1).await.unwrap();
            let found = b.get_blob("gros").await.unwrap();
            assert_eq!(found, Some((big, 1)));
            a.put_blob("gros", b"petit", 2).await.unwrap();
            let found = b.get_blob("gros").await.unwrap();
            assert_eq!(found, Some((b"petit".to_vec(), 2)));
        });
    }
}

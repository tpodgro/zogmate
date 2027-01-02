//! Connexion QUIC au serveur, avec épinglage du certificat à la première
//! connexion (« trust on first use »), comme les identités serveur TeamSpeak.

use anyhow::{Context, Result, anyhow, bail};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use zogmate_server::direct::{self, Direct};

/// Fournisseur crypto *ring* : pur Rust + asm, compile partout sans CMake/NASM.
#[allow(deprecated)]
pub fn crypto_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[derive(Debug)]
struct PinnedVerifier {
    known_path: PathBuf,
    provider: Arc<CryptoProvider>,
    expected: Option<String>,
    seen: Mutex<Option<String>>,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = zogmate_proto::fingerprint(end_entity);
        *self.seen.lock().unwrap() = Some(fp.clone());
        match &self.expected {
            Some(exp) if *exp != fp => Err(rustls::Error::General(format!(
                "L'EMPREINTE DU SERVEUR A CHANGÉ ! attendue {exp}, reçue {fp}. Possible \
                 usurpation. Si le serveur a vraiment été réinstallé, supprime son entrée dans \
                 {}",
                self.known_path.display()
            ))),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn config_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("ZOGMATE_HOME") {
        return PathBuf::from(p);
    }
    #[cfg(windows)]
    if let Some(p) = std::env::var_os("APPDATA") {
        return PathBuf::from(p).join("Zogmate");
    }
    if let Some(p) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(p).join("zogmate");
    }
    if let Some(p) = std::env::var_os("HOME") {
        return PathBuf::from(p).join(".config").join("zogmate");
    }
    PathBuf::from(".zogmate")
}

/// Reprend les réglages et l'identité de l'ancienne application (ZOGSPEAK)
/// à la première ouverture : le tag et les amis sont conservés. Rien n'est
/// supprimé dans l'ancien dossier. Renvoie vrai si une reprise a eu lieu.
pub fn migrate_legacy_dir() -> bool {
    if std::env::var_os("ZOGMATE_HOME").is_some() {
        return false;
    }
    let new = config_dir();
    if new.exists() {
        return false;
    }
    let Some(parent) = new.parent() else {
        return false;
    };
    let old = ["ZOGSPEAK", "zogspeak"]
        .iter()
        .map(|n| parent.join(n))
        .find(|p| p.join("identity-key.der").exists());
    let Some(old) = old else { return false };
    if std::fs::create_dir_all(&new).is_err() {
        return false;
    }
    for name in [
        "identity-cert.der",
        "identity-key.der",
        "settings.toml",
        "known_servers.toml",
    ] {
        let _ = std::fs::copy(old.join(name), new.join(name));
    }
    true
}

/// Chaîne hexadécimale aléatoire (2 caractères par octet).
pub fn random_hex(bytes: usize) -> String {
    use std::fmt::Write;
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("générateur aléatoire du système indisponible");
    let mut out = String::with_capacity(bytes * 2);
    for b in buf {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn known_servers_path(dir: &Path) -> PathBuf {
    dir.join("known_servers.toml")
}

/// La clé sous laquelle un serveur est retenu. Les majuscules d'un nom ne comptent
/// pas : « Zogma » et « zogma » sont le même.
fn known_as(known: &BTreeMap<String, String>, key: &str) -> Option<String> {
    let same = |k: &&String| k.eq_ignore_ascii_case(key);
    known
        .get_key_value(key)
        .map(|(k, _)| k)
        .or_else(|| known.keys().find(same))
        .cloned()
}

fn load_known(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(known_servers_path(dir))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_known(dir: &Path, map: &BTreeMap<String, String>) -> Result<()> {
    let path = known_servers_path(dir);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&path, toml::to_string(map)?)?;
    Ok(())
}

pub struct Connected {
    pub conn: quinn::Connection,
    pub endpoint: quinn::Endpoint,
    pub fingerprint: String,
    pub first_time: bool,
}

/// Forme normalisée `hôte:port` d'une adresse saisie par l'utilisateur.
pub fn server_key(server: &str) -> String {
    let server = server.trim();
    if let Some(code) = zogmate_server::names::parse_code(server) {
        return format!("#{code}");
    }
    let port = zogmate_proto::DEFAULT_PORT;
    if server.parse::<SocketAddr>().is_ok() {
        server.to_string()
    } else if server.starts_with('[') {
        if server.ends_with(']') {
            format!("{server}:{port}")
        } else {
            server.to_string()
        }
    } else {
        match server.matches(':').count() {
            0 => format!("{server}:{port}"),
            1 => server.to_string(),
            _ => format!("[{server}]:{port}"), // ipv6 nue
        }
    }
}

/// Début du message d'erreur quand l'identité d'un serveur connu a changé.
pub const IDENTITY_CHANGED: &str = "L'identité de ce serveur a changé";

/// Oublie l'identité épinglée d'un serveur (après réinstallation légitime).
pub fn forget_server(dir: &Path, server: &str) {
    let mut known = load_known(dir);
    let key = server_key(server);
    let before = known.len();
    known.retain(|k, _| !k.eq_ignore_ascii_case(&key));
    if known.len() != before {
        let _ = save_known(dir, &known);
    }
}

/// Résout `hôte[:port]`. Un nom de domaine sans port peut être l'alias d'un
/// serveur installé ailleurs. L'identité reste retenue sous le nom tapé : un
/// alias détourné vers une autre machine se voit.
pub async fn resolve(server: &str) -> Result<(String, SocketAddr)> {
    let key = server_key(server);
    let typed = server.trim();
    let alias = if typed.contains(':') {
        None
    } else {
        zogmate_server::alias::find(typed).await
    };
    let target = match alias {
        Some((host, port)) => format!("{host}:{port}"),
        None => key.clone(),
    };
    let look = async |target: &str| {
        let mut found = tokio::net::lookup_host(target).await?;
        std::io::Result::Ok(found.next())
    };
    let mut found = look(&target).await;
    if found.is_err()
        && let Some((host, port)) = typed.rsplit_once(':')
        && let Ok(port) = port.parse::<u16>()
        && let Some(host) = zogmate_server::alias::at_port(host, port).await
    {
        found = look(&format!("{host}:{port}")).await;
    }
    let addr = found
        .with_context(|| format!("résolution de {target}"))?
        .ok_or_else(|| anyhow!("aucune adresse pour {target}"))?;
    Ok((key, addr))
}

/// Écrit un fichier que seul ce compte de l'ordinateur peut lire. Sous Windows, le
/// dossier de l'application n'est déjà ouvert qu'à son propriétaire.
pub fn write_secret(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_secret_file(path, data).map(drop)
}

fn write_secret_file(path: &Path, data: &[u8]) -> std::io::Result<std::fs::File> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    // Le fichier existait peut-être déjà, ouvert à tous.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(data)?;
    Ok(file)
}

/// Pareil, et le fichier est vraiment sur le disque au retour.
pub fn write_secret_synced(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_secret_file(path, data)?.sync_all()
}

/// Identité de l'utilisateur : un certificat auto-signé créé au premier
/// lancement. Son empreinte identifie l'utilisateur auprès des serveurs
/// (rôles, bannissements) sans compte ni mot de passe.
pub fn load_or_create_identity(
    dir: &Path,
) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>)> {
    std::fs::create_dir_all(dir).with_context(|| format!("création de {}", dir.display()))?;
    let cert_path = dir.join("identity-cert.der");
    let key_path = dir.join("identity-key.der");
    if let (Ok(cert), Ok(key)) = (std::fs::read(&cert_path), std::fs::read(&key_path)) {
        #[cfg(unix)]
        {
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o600);
            let _ = std::fs::set_permissions(&key_path, mode);
        }
        return Ok((
            CertificateDer::from(cert),
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
        ));
    }
    let ck = rcgen::generate_simple_self_signed(vec!["zogmate-user".to_string()])?;
    let cert = ck.cert.der().to_vec();
    let key = ck.signing_key.serialize_der();
    std::fs::write(&cert_path, &cert)?;
    write_secret(&key_path, &key)?;
    Ok((
        CertificateDer::from(cert),
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
    ))
}

/// Se connecte. `dir` : dossier de configuration (identité, serveurs connus).
pub async fn connect(server: &str, dir: &Path) -> Result<Connected> {
    connect_from(direct::current(), server, dir).await
}

/// Comme [`connect`]. Les appels directs partent du salon `lounge`, dont la
/// prise sait percer les box.
pub async fn connect_from(
    lounge: Option<Arc<Direct>>,
    server: &str,
    dir: &Path,
) -> Result<Connected> {
    use zogmate_server::names;
    // Appel direct : salon privé d'un ami, retrouvé grâce à la clé de
    // rendez-vous échangée entre amis (`ami:<clé>:<identité>`), ou désigné
    // par une invitation (`appel:<identité>@adresse,adresse`). Dans les deux
    // cas le salon doit présenter le certificat de cette personne.
    if let Some(rest) = server.strip_prefix("ami:") {
        let (rendezvous, identity) = rest.split_once(':').context("adresse d'ami invalide")?;
        if let Some(c) = connect_near(lounge.as_ref(), identity, dir).await {
            return Ok(c);
        }
        let addrs = names::directory()?
            .resolve(&names::friend_secret(rendezvous))
            .await
            .context("recherche de ton ami")?;
        if addrs.is_empty() {
            bail!("injoignable pour l'instant (hors ligne, ou appels directs désactivés)");
        }
        let knock = lounge.map(|l| (l, Some(rendezvous.to_string())));
        return connect_identity(addrs, identity, dir, knock).await;
    }
    if let Some(rest) = server.strip_prefix("appel:") {
        let (identity, list) = rest.split_once('@').context("invitation invalide")?;
        if let Some(c) = connect_near(lounge.as_ref(), identity, dir).await {
            return Ok(c);
        }
        let addrs: Vec<SocketAddr> = list
            .split(',')
            .filter_map(|a| a.trim().parse().ok())
            .take(6)
            .collect();
        if addrs.is_empty() {
            bail!("invitation sans adresse");
        }
        let knock = lounge.map(|l| {
            let rendezvous = l.rendezvous_of(identity);
            (l, rendezvous)
        });
        return connect_identity(addrs, identity, dir, knock).await;
    }
    // Alias court : le registre dit quel serveur c'est, et l'annuaire où il est.
    let mut unsure = None;
    if let Some(name) = zogmate_proto::alias::clean(server) {
        match zogmate_server::badge::find(&name).await {
            Ok(Some(identity)) => return connect_alias(server, &identity, dir).await,
            // Peut-être le nom d'un ordinateur de la maison.
            Ok(None) => {}
            Err(e) => unsure = Some(e),
        }
    }
    let Some(code) = names::parse_code(server) else {
        let found = resolve(server).await;
        // On ne sait pas si l'alias existe : ne pas dire qu'il est faux.
        let (key, addr) = match (found, unsure) {
            (Err(_), Some(e)) => return Err(e),
            (found, _) => found?,
        };
        return connect_to(&key, addr, dir, None).await;
    };
    // Nom de serveur : l'adresse courante vient de l'annuaire décentralisé.
    let key = server_key(server);
    let addrs = names::directory()?
        .resolve(&names::server_secret(&code))
        .await
        .context("recherche du serveur par son nom")?;
    if addrs.is_empty() {
        bail!(
            "aucun serveur en ligne sous ce nom pour l'instant (vérifie le code après le #, ou \
             que le serveur est bien démarré)"
        );
    }
    // Le code est le début de l'empreinte du certificat : une fausse adresse
    // déposée dans l'annuaire ne trompe personne.
    connect_any(key, addrs, dir, None, move |fp| names::code_of(fp) == code)
        .await
        .map_err(|e| match e {
            Mismatch::Wrong => anyhow!("le serveur trouvé n'est pas celui que désigne ce nom"),
            Mismatch::Failed(e) => e,
        })
}

/// Rejoint le serveur `identity`, désigné par l'alias `typed`. Il est retenu sous
/// l'alias : s'il mène un jour à un autre serveur, on le dit.
async fn connect_alias(typed: &str, identity: &str, dir: &Path) -> Result<Connected> {
    use zogmate_server::names;
    let addrs = names::directory()?
        .resolve(&names::server_secret(&names::code_of(identity)))
        .await
        .context("recherche du serveur par son nom")?;
    if addrs.is_empty() {
        bail!("aucun serveur en ligne sous ce nom pour l'instant");
    }
    let wanted = identity.to_ascii_lowercase();
    connect_any(server_key(typed), addrs, dir, None, move |fp| {
        fp.replace(':', "").to_ascii_lowercase() == wanted
    })
    .await
    .map_err(|e| match e {
        Mismatch::Wrong => anyhow!("le serveur trouvé n'est pas celui que désigne ce nom"),
        Mismatch::Failed(e) => e,
    })
}

/// Le serveur répond-il ? On s'y connecte sans se présenter, puis on repart :
/// personne ne voit passer cette visite et rien n'en est retenu.
pub async fn probe(server: &str, dir: &Path) -> Result<()> {
    let c = connect(server, dir).await?;
    c.conn.close(0u32.into(), b"simple verification");
    if c.first_time {
        forget_server(dir, server);
    }
    // Laisse partir l'adieu : sinon le serveur attend pour rien.
    let _ = tokio::time::timeout(Duration::from_secs(1), c.endpoint.wait_idle()).await;
    Ok(())
}

/// Mon salon, et la clé de rendez-vous de l'ami à joindre si je la connais.
type Lounge = (Arc<Direct>, Option<String>);

/// Une box ouverte ou un même réseau répondent avant ce délai ; ensuite, on
/// demande à l'ami de percer de son côté.
const KNOCK_AFTER: Duration = Duration::from_secs(1);

/// Un passage entretenu répond en un aller-retour.
const NEAR_TIME: Duration = Duration::from_secs(3);

/// Rejoint un ami par le passage déjà ouvert vers lui, s'il y en a un.
async fn connect_near(
    lounge: Option<&Arc<Direct>>,
    identity: &str,
    dir: &Path,
) -> Option<Connected> {
    let lounge = lounge?;
    let addrs = lounge.near(identity);
    if addrs.is_empty() {
        return None;
    }
    let attempt = connect_identity(addrs, identity, dir, Some((lounge.clone(), None)));
    let done = tokio::time::timeout(NEAR_TIME, attempt).await.ok()?.ok();
    tracing::info!("appel par le passage déjà ouvert : {}", done.is_some());
    done
}

async fn connect_identity(
    mut addrs: Vec<SocketAddr>,
    identity: &str,
    dir: &Path,
    lounge: Option<Lounge>,
) -> Result<Connected> {
    let wanted = identity.to_ascii_lowercase();
    // Deux maisons ont souvent les mêmes adresses privées : ne pas s'appeler
    // soi-même.
    if let Some((l, _)) = &lounge {
        let mine = l.addresses();
        addrs.retain(|a| !mine.contains(a));
    }
    connect_any(format!("ami:{wanted}"), addrs, dir, lounge, {
        let wanted = wanted.clone();
        move |fp| fp.replace(':', "").to_ascii_lowercase() == wanted
    })
    .await
    .map_err(|e| match e {
        Mismatch::Wrong => {
            anyhow!("la machine jointe n'est pas celle de ton ami : appel abandonné")
        }
        Mismatch::Failed(e) => e,
    })
}

enum Mismatch {
    /// Une machine a répondu, mais pas avec le certificat attendu.
    Wrong,
    Failed(anyhow::Error),
}

/// Essaie toutes les adresses en même temps et garde la première connexion
/// dont le certificat passe `check`. Avec un salon, on perce en plus un
/// passage quand les adresses ne répondent pas.
async fn connect_any(
    key: String,
    addrs: Vec<SocketAddr>,
    dir: &Path,
    lounge: Option<Lounge>,
    check: impl Fn(&str) -> bool,
) -> std::result::Result<Connected, Mismatch> {
    let mut set = tokio::task::JoinSet::new();
    let endpoint = lounge.as_ref().map(|(l, _)| l.endpoint().clone());
    let attempt = |addr: SocketAddr| {
        let (key, dir, from) = (key.clone(), dir.to_path_buf(), endpoint.clone());
        async move { connect_to(&key, addr, &dir, from).await }
    };
    for addr in &addrs {
        set.spawn(attempt(*addr));
    }
    let mut last = Mismatch::Failed(anyhow!("injoignable"));
    let friend = lounge
        .as_ref()
        .and_then(|(l, rendezvous)| Some((l, rendezvous.as_deref()?)));
    let mut door: Option<direct::Door> = None;
    let mut knocked = false;
    let knock = tokio::time::sleep(KNOCK_AFTER);
    let give_up = tokio::time::sleep(KNOCK_AFTER + direct::OPENING);
    tokio::pin!(knock, give_up);
    loop {
        let opened = async {
            match door.as_mut() {
                Some(d) => d.found().await,
                None => std::future::pending().await,
            }
        };
        let done = tokio::select! {
            Some(done) = set.join_next() => done,
            addr = opened, if knocked => {
                set.spawn(attempt(addr));
                continue;
            }
            () = &mut knock, if friend.is_some() && !knocked => {
                tracing::info!("appel bloqué par une box : ouverture d'un passage");
                door = friend.map(|(l, rendezvous)| l.knock(rendezvous, &addrs));
                knocked = true;
                continue;
            }
            () = &mut give_up, if friend.is_some() => {
                if !matches!(last, Mismatch::Wrong) {
                    last = Mismatch::Failed(blocked(friend.is_some_and(|(l, _)| l.strict())));
                }
                break;
            }
            else => break,
        };
        match done {
            Ok(Ok(c)) if check(&c.fingerprint) => {
                if let Some((l, _)) = &lounge {
                    l.hold(c.conn.remote_address());
                }
                return Ok(c);
            }
            Ok(Ok(c)) => {
                c.conn.close(0u32.into(), b"mauvaise machine");
                if c.first_time {
                    forget_server(dir, &key);
                }
                last = Mismatch::Wrong;
            }
            Ok(Err(e)) => {
                if !matches!(last, Mismatch::Wrong) {
                    last = Mismatch::Failed(e);
                }
            }
            Err(_) => {}
        }
    }
    Err(last)
}

/// Aucun passage malgré les essais des deux côtés. `strict` : ma connexion est
/// de celles qui l'empêchent.
fn blocked(strict: bool) -> anyhow::Error {
    if strict {
        anyhow!(
            "aucun passage trouvé. Ta connexion bloque les appels directs (4G, entreprise ou \
             école) : change de réseau, ou retrouvez-vous sur un serveur"
        )
    } else {
        anyhow!(
            "aucun passage trouvé. Zogmate est fermé chez ton ami, ou sa connexion bloque les \
             appels directs : retrouvez-vous sur un serveur"
        )
    }
}

/// Se connecte à une adresse, depuis la prise `from` ou une nouvelle.
async fn connect_to(
    key: &str,
    addr: SocketAddr,
    dir: &Path,
    from: Option<quinn::Endpoint>,
) -> Result<Connected> {
    let key = key.to_string();
    let mut known = load_known(dir);
    let expected = known_as(&known, &key).and_then(|k| known.get(&k).cloned());

    let (id_cert, id_key) = load_or_create_identity(dir)?;
    let provider = crypto_provider();
    let verifier = Arc::new(PinnedVerifier {
        known_path: known_servers_path(dir),
        provider: provider.clone(),
        expected: expected.clone(),
        seen: Mutex::new(None),
    });
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_client_auth_cert(vec![id_cert], id_key)?;
    tls.alpn_protocols = vec![zogmate_proto::ALPN.to_vec()];

    let mut transport = quinn::TransportConfig::default();
    transport
        .max_idle_timeout(Some(Duration::from_secs(30).try_into()?))
        .keep_alive_interval(Some(Duration::from_secs(5)))
        .datagram_receive_buffer_size(Some(64 * 1024))
        // Peu d'attente cachée : un partage d'écran s'adapte dès que la
        // connexion ne suit plus, au lieu de prendre des secondes de retard.
        .send_window(1024 * 1024)
        .ack_frequency_config(Some(zogmate_server::tls::fewer_acks()));
    if crate::saver::network() {
        // Un fichier ne remplit pas la connexion avant qu'on puisse le freiner.
        transport.stream_receive_window((128u32 * 1024).into());
    }
    let mut cfg = quinn::ClientConfig::new(Arc::new(
        quinn::crypto::rustls::QuicClientConfig::try_from(tls)?,
    ));
    cfg.transport_config(Arc::new(transport));

    let bind: SocketAddr = if addr.is_ipv6() {
        "[::]:0".parse()?
    } else {
        "0.0.0.0:0".parse()?
    };
    let endpoint = match from {
        Some(e) => e,
        None => quinn::Endpoint::client(bind)?,
    };
    let connecting = endpoint.connect_with(cfg, addr, "zogmate")?;
    let conn = tokio::time::timeout(Duration::from_secs(10), connecting)
        .await
        .map_err(|_| anyhow!("pas de réponse de {key} (serveur éteint ou port UDP bloqué ?)"))?
        .map_err(|e| match e {
        _ if expected.is_some() && *verifier.seen.lock().unwrap() != expected => anyhow!(
            "{IDENTITY_CHANGED} depuis ta dernière visite. Soit il a été réinstallé, soit \
             quelqu'un essaie de se faire passer pour lui. En cas de doute, demande \
             confirmation à son administrateur."
        ),
        quinn::ConnectionError::TimedOut => {
            anyhow!("pas de réponse de {key} (serveur éteint ou port UDP bloqué ?)")
        }
        quinn::ConnectionError::ConnectionClosed(c)
            if c.reason.as_ref().windows(4).any(|w| w == b"ALPN" || w == b"alpn")
                || format!("{c}").contains("120") =>
        {
            anyhow!("version incompatible entre ce client et le serveur {key} : mets les deux à jour")
        }
        e => anyhow!("connexion à {key} : {e}"),
    })?;

    let Some(fp) = verifier.seen.lock().unwrap().clone() else {
        bail!("le serveur n'a présenté aucun certificat");
    };
    let first_time = expected.is_none();
    if first_time {
        known.insert(key, fp.clone());
        if let Err(e) = save_known(dir, &known) {
            tracing::warn!("impossible d'enregistrer l'empreinte : {e}");
        }
    }
    Ok(Connected {
        conn,
        endpoint,
        fingerprint: fp,
        first_time,
    })
}

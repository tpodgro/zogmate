//! Passerelle web : un site public (par exemple `zogmate.exemple.org`) qui
//! permet de rejoindre n'importe quel serveur Zogmate depuis un navigateur.
//!
//! Un navigateur refuse le certificat fait maison d'un serveur hébergé chez
//! soi, et ne sait pas trouver un nom de serveur dans l'annuaire. La
//! passerelle fait les deux à sa place : elle sert le client web sous son
//! propre certificat reconnu, retrouve le serveur demandé (nom ou adresse),
//! vérifie son identité quand le nom la donne, puis relaie la connexion.
//!
//! * `GET /app/`                       client web (fichiers embarqués)
//! * `GET /app/gw/<serveur>/check`     le serveur est-il joignable ?
//! * `GET /app/gw/<serveur>/ws`        WebSocket relayé
//! * `POST /app/gw/<serveur>/upload`   envoi de fichier relayé
//! * `GET /app/gw/<serveur>/file/<id>` téléchargement relayé
//! * `GET /app/gw/<serveur>/api/v1/server` activité du serveur, s'il la montre
//! * `GET /app/widget.js`              l'affiche sur un autre site
//! * tout le reste                     fichiers du site (`--site`)
//!
//! Avec `--domain` et `--app-domain`, le site et le client web ont chacun leur
//! nom : le client web est alors à la racine du sien. Voir [`Domains`].
//!
//! La passerelle écoute en HTTP simple : placez-la derrière un serveur web
//! qui s'occupe du certificat (Caddy, nginx). Elle voit passer en clair ce
//! qu'elle relaie : c'est le prix d'une connexion sans avertissement.

use crate::alias;
use crate::api;
use crate::badge;
use crate::names;
use crate::visitor::{self, parse_address};
use crate::web::{PAGE_CSP, SECURITY_HEADERS, asset, index_page, inline_safe};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

const HEAD_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_HEAD: usize = 16 * 1024;
/// Durée pendant laquelle une recherche dans l'annuaire est gardée.
const RESOLVE_CACHE: Duration = Duration::from_secs(120);
/// Noms gardés à la fois : au-delà, on redemande.
const MAX_ALIASES: usize = 10_000;
/// L'activité d'un serveur sert à tous les visiteurs d'un site pendant ce temps :
/// le serveur n'en reçoit qu'une demande, quel que soit leur nombre.
const OVERVIEW_CACHE: Duration = Duration::from_secs(5);
const MAX_OVERVIEW: u64 = 512 * 1024;
const MAX_OVERVIEWS: usize = 256;
/// Port d'un serveur quand l'adresse n'en donne pas.
const DEFAULT_PORT: u16 = 9987;
/// Marque ajoutée à la page : le client web sait qu'il passe par la passerelle.
const GATEWAY_META: &str = "<meta name=\"zogmate-gateway\" content=\"1\">";
/// Page qui fait suivre l'identité d'un navigateur quand l'adresse change.
const PASSAGE_HTML: &str = include_str!("../web/passage.html");
/// Ce qu'un serveur relayé renvoie ne doit jamais s'exécuter comme une page
/// de la passerelle.
const RELAY_HEADERS: &str = "Content-Security-Policy: sandbox; default-src 'none'; \
img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'\r\n\
X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n";

/// Une fois venu en HTTPS, le navigateur n'essaie plus jamais sans.
const ALWAYS_HTTPS: &str = "Strict-Transport-Security: max-age=31536000\r\n";

/// Liaisons ouvertes à la fois pour un même foyer : un seul ne doit pas prendre
/// toutes les places. Une école ou un cybercafé partage une seule adresse.
const PER_HOME: usize = 200;

/// La place d'un visiteur parmi les liaisons, rendue à la fin.
struct Seat {
    gateway: Arc<Gateway>,
    home: IpAddr,
}

impl Seat {
    fn take(gateway: &Arc<Gateway>, visitor: Option<IpAddr>) -> Result<Option<Self>, String> {
        // Sans adresse connue, tous les visiteurs se confondraient.
        let Some(home) = visitor.map(visitor::home).filter(|ip| !ip.is_loopback()) else {
            return Ok(None);
        };
        let mut seats = gateway.seats.lock().map_err(|e| e.to_string())?;
        let taken = seats.entry(home).or_default();
        if *taken >= PER_HOME {
            return Err("trop de connexions depuis cette adresse".into());
        }
        *taken += 1;
        let gateway = gateway.clone();
        Ok(Some(Self { gateway, home }))
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Ok(mut seats) = self.gateway.seats.lock()
            && let Some(taken) = seats.get_mut(&self.home)
        {
            *taken -= 1;
            if *taken == 0 {
                seats.remove(&self.home);
            }
        }
    }
}

/// Noms sous lesquels la passerelle répond, sans `https://`. Une demande faite
/// sous un autre nom (adresse IP, essai local) est servie comme sans eux.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Domains {
    /// Le site. `www.` y renvoie.
    pub site: String,
    /// Le client web, à la racine de ce nom.
    pub app: String,
    /// Anciennes adresses : elles renvoient vers les deux premières, et le
    /// client web y fait suivre ce que le navigateur avait gardé.
    pub old: Vec<String>,
}

/// Que faire d'une demande, selon le nom de domaine demandé.
#[derive(Debug, PartialEq, Eq)]
enum Route {
    /// Servir ce chemin.
    Serve(String),
    Redirect(String),
    /// Page de passage : sur l'ancienne adresse, ou sur la nouvelle.
    Leave,
    Arrive,
}

impl Domains {
    fn route(&self, host: &str, path: &str, query: &str) -> Route {
        let host = host.split(':').next().unwrap_or_default();
        let is = |name: &str| host.eq_ignore_ascii_case(name);
        let serve = || Route::Serve(path.to_string());
        let to = |domain: &str, path: &str| {
            let mark = if query.is_empty() { "" } else { "?" };
            Route::Redirect(format!("https://{domain}{path}{mark}{query}"))
        };
        // Chemin dans le client web, quand l'adresse passe par `/app`.
        let in_app = match path.strip_prefix("/app") {
            Some("") => Some("/"),
            Some(rest) if rest.starts_with('/') => Some(rest),
            _ => None,
        };
        if path == "/healthz" {
            return serve();
        }
        if is(&self.app) {
            return match (path, in_app) {
                ("/passage", _) if !self.old.is_empty() => Route::Arrive,
                // La page de passage prend ses fichiers sous le même chemin
                // aux deux adresses.
                (_, Some(rest)) if asset(rest.trim_start_matches('/')).is_some() => serve(),
                (_, Some(rest)) => to(&self.app, rest),
                (_, None) => Route::Serve(format!("/app{path}")),
            };
        }
        if is(&self.site) {
            return in_app.map_or_else(serve, |rest| to(&self.app, rest));
        }
        if host
            .get(..4)
            .is_some_and(|www| www.eq_ignore_ascii_case("www."))
            && host[4..].eq_ignore_ascii_case(&self.site)
        {
            return to(&self.site, path);
        }
        if self.old.iter().any(|old| is(old)) {
            return match in_app {
                Some("/" | "/index.html") => Route::Leave,
                // Les pages déjà ouvertes continuent de marcher.
                Some(_) => serve(),
                None => to(&self.site, path),
            };
        }
        serve()
    }

    /// Ce que la page du client web doit savoir des anciennes adresses.
    fn old_meta(&self) -> String {
        self.old.first().map_or_else(String::new, |old| {
            format!("<meta name=\"zogmate-ancienne\" content=\"https://{old}\">")
        })
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    /// Adresse d'écoute HTTP (derrière un serveur web qui fait le TLS).
    pub bind: SocketAddr,
    /// Dossier du site à servir en dehors de `/app/`.
    pub site: Option<PathBuf>,
    /// Autorise les serveurs d'un réseau privé ou de cette machine (essais).
    pub allow_private: bool,
    /// Nombre de connexions simultanées.
    pub max_connections: usize,
    /// Serveurs web de confiance placés devant la passerelle, en plus de
    /// celui de cette machine.
    pub trusted_proxies: Vec<IpAddr>,
    /// Noms du site et du client web, s'ils sont séparés.
    pub domains: Option<Domains>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8787".parse().expect("adresse fixe"),
            site: None,
            allow_private: false,
            max_connections: 2000,
            trusted_proxies: Vec::new(),
            domains: None,
        }
    }
}

/// Serveur demandé par le visiteur.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Target {
    /// `Nom#CODE` : cherché dans l'annuaire, identité vérifiée par le code.
    Named(String),
    /// `hôte` ou `hôte:port`. Sans port, le nom peut être un alias.
    Host(String, Option<u16>),
}

fn parse_target(text: &str) -> Result<Target, String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 200 {
        return Err("indique le nom ou l'adresse du serveur".into());
    }
    // Un lien de site à la place de l'adresse.
    let inside = zogmate_proto::address_in_link(text);
    let text = inside.as_deref().unwrap_or(text);
    if let Some(code) = names::parse_code(text) {
        return Ok(Target::Named(code));
    }
    if text.contains('#') {
        return Err("nom de serveur incomplet (il manque une partie du code)".into());
    }
    // Liens d'invitation collés tels quels.
    let text = text.trim_start_matches("zogmate://").trim_end_matches('/');
    if let Ok(addr) = text.parse::<SocketAddr>() {
        return Ok(Target::Host(addr.ip().to_string(), Some(addr.port())));
    }
    if let Ok(ip) = text.parse::<IpAddr>() {
        return Ok(Target::Host(ip.to_string(), None));
    }
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => (
            host,
            Some(
                port.parse::<u16>()
                    .map_err(|_| "port invalide".to_string())?,
            ),
        ),
        None => (text, None),
    };
    let valid = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    if !valid {
        return Err("adresse de serveur invalide".into());
    }
    Ok(Target::Host(host.to_ascii_lowercase(), port))
}

/// Une passerelle publique ne doit pas servir à atteindre la machine qui
/// l'héberge ni son réseau privé.
pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                // 100.64.0.0/10 (réseaux d'opérateur) et 192.0.0.0/24
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                // 198.18.0.0/15 (essais de matériel réseau)
                || (o[0] == 198 && (o[1] & 0xfe) == 18)
                || o[0] == 0
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v6.segments();
            let first = s[0];
            let inside = |a: u16, b: u16| {
                let ([a, b], [c, d]) = (a.to_be_bytes(), b.to_be_bytes());
                is_public(IpAddr::from([a, b, c, d]))
            };
            // Une IPv4 traduite (64:ff9b::/96) ou en 6to4 (2002::/16) : c'est elle
            // qui compte.
            if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                return inside(s[6], s[7]);
            }
            if first == 0x2002 {
                return inside(s[1], s[2]);
            }
            !(v6.is_loopback()
                // ::/96 (ancienne écriture d'une IPv4), 64:ff9b:1::/48 (traduction
                // privée), 100::/64 (nulle part), fec0::/10 (ancien réseau local)
                || s[..6] == [0; 6]
                || s[..3] == [0x64, 0xff9b, 1]
                || s[..4] == [0x100, 0, 0, 0]
                || (first & 0xffc0) == 0xfec0
                || v6.is_unspecified()
                || v6.is_multicast()
                // fc00::/7 (adresses locales) et fe80::/10 (lien local)
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
    }
}

/// Le type annoncé par un serveur relayé, s'il est sans danger sous le nom de la
/// passerelle. Sinon, un fichier quelconque.
fn relayed_type(value: &str) -> &str {
    let kind = value.split(';').next().unwrap_or_default().trim();
    let plain = matches!(kind, "application/json" | "text/plain");
    if plain || inline_safe(kind) {
        value
    } else {
        "application/octet-stream"
    }
}

/// Accepte le certificat fait maison d'un serveur : l'identité est vérifiée
/// ensuite par son empreinte, quand le nom du serveur la donne.
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

type Upstream = BufReader<TlsStream<TcpStream>>;
type Downstream = BufReader<TcpStream>;

/// Ce qu'un serveur montrait à cet instant.
type Known = (Instant, Arc<Vec<u8>>);

/// Ce que désignait un alias à cet instant.
type Aimed = (Instant, Target);

struct Gateway {
    options: Options,
    connector: TlsConnector,
    connections: AtomicUsize,
    /// Liaisons ouvertes par foyer.
    seats: Mutex<HashMap<IpAddr, usize>>,
    /// Code de serveur → adresses trouvées dans l'annuaire.
    resolved: Mutex<HashMap<String, (Instant, Vec<SocketAddr>)>>,
    /// Nom tapé sans port → ce qu'il désigne.
    aliases: Mutex<HashMap<String, Aimed>>,
    /// Dernière activité lue de chaque serveur.
    overviews: Mutex<HashMap<Target, Known>>,
    /// Le serveur web placé devant ne transmet pas l'adresse des visiteurs :
    /// déjà signalé au journal.
    proxy_reported: AtomicBool,
}

struct Head {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Lit une ligne d'en-tête (sans le retour à la ligne), en bornant la taille.
async fn read_line<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    budget: &mut usize,
) -> Result<Option<String>, String> {
    let mut line = Vec::new();
    let n = reader
        .take(*budget as u64 + 1)
        .read_until(b'\n', &mut line)
        .await
        .map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(None);
    }
    if n > *budget || line.last() != Some(&b'\n') {
        return Err("en-têtes trop longs".into());
    }
    *budget -= n;
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    String::from_utf8(line)
        .map(Some)
        .map_err(|_| "en-têtes illisibles".into())
}

async fn read_headers<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
    budget: &mut usize,
) -> Result<Vec<(String, String)>, String> {
    let mut headers = Vec::new();
    loop {
        let line = read_line(reader, budget).await?.ok_or("connexion coupée")?;
        if line.is_empty() {
            return Ok(headers);
        }
        let (name, value) = line.split_once(':').ok_or("en-tête invalide")?;
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
}

async fn read_head(stream: &mut Downstream) -> Result<Option<Head>, String> {
    let mut budget = MAX_HEAD;
    let Some(first) = read_line(stream, &mut budget).await? else {
        return Ok(None);
    };
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(_)) = (parts.next(), parts.next(), parts.next()) else {
        return Err("requête invalide".into());
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Ok(Some(Head {
        method: method.to_string(),
        path: path.to_string(),
        query: query.to_string(),
        headers: read_headers(stream, &mut budget).await?,
    }))
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

async fn respond(
    stream: &mut Downstream,
    status: &str,
    content_type: &str,
    extra: &str,
    body: &[u8],
) -> Result<(), String> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n\
         Connection: close\r\n{SECURITY_HEADERS}{extra}\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    stream.write_all(body).await.map_err(|e| e.to_string())?;
    stream.flush().await.map_err(|e| e.to_string())
}

async fn respond_json(
    stream: &mut Downstream,
    status: &str,
    ok: bool,
    error: &str,
) -> Result<(), String> {
    let body = serde_json::json!({ "ok": ok, "error": error }).to_string();
    respond(
        stream,
        status,
        "application/json; charset=utf-8",
        "Cache-Control: no-store\r\n",
        body.as_bytes(),
    )
    .await
}

fn mime_of(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "txt" | "md" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Chemin d'un fichier du site, ou `None` si la demande sort du dossier.
fn site_file(root: &Path, request_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(request_path)?;
    let mut path = root.to_path_buf();
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            // Le seul dossier caché public, à la racine : Android y lit
            // `assetlinks.json` pour ouvrir l'application depuis un lien.
            ".well-known" if path == root => path.push(part),
            // Ni remontée de dossier, ni fichiers cachés, ni séparateur Windows.
            p if p.starts_with('.') || p.contains('\\') || p.contains(':') => return None,
            p => path.push(p),
        }
    }
    if decoded.ends_with('/') || path == root {
        path.push("index.html");
    }
    Some(path)
}

/// Adresse d'une page demandée sans sa barre finale (`/en`). Une seule barre au
/// début : deux mèneraient à un autre site.
fn with_slash(path: &str, query: &str) -> String {
    let mark = if query.is_empty() { "" } else { "?" };
    format!("/{}/{mark}{query}", path.trim_matches('/'))
}

/// Le navigateur accepte-t-il une réponse compressée en gzip ?
fn takes_gzip(accepted: &str) -> bool {
    accepted.split(',').any(|one| {
        let (name, options) = one.split_once(';').unwrap_or((one, ""));
        let weight = options.trim().strip_prefix("q=").unwrap_or("1");
        name.trim().eq_ignore_ascii_case("gzip") && weight.parse().is_ok_and(|q: f32| q > 0.0)
    })
}

/// Le même fichier, compressé d'avance par `install-web.sh`.
fn packed(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".gz");
    name.into()
}

/// Voir [`Gateway::visitor`]. `None` : l'adresse n'est pas connue.
fn visitor_address(head: &Head, remote: IpAddr, proxies: &[IpAddr]) -> Option<IpAddr> {
    let remote = remote.to_canonical();
    if !remote.is_loopback() && !proxies.iter().any(|p| p.to_canonical() == remote) {
        return Some(remote);
    }
    // Chaque relais ajoute à la fin l'adresse qu'il a vue ; ce qui précède
    // vient du visiteur et ne prouve rien.
    let forwarded = head
        .headers
        .iter()
        .rev()
        .find(|(name, _)| name.eq_ignore_ascii_case("x-forwarded-for"))
        .map(|(_, list)| list.rsplit(',').next().unwrap_or_default())
        .or_else(|| head.header("x-real-ip"))?;
    parse_address(forwarded).filter(|ip| !ip.is_loopback())
}

impl Gateway {
    async fn handle(
        self: &Arc<Self>,
        mut stream: Downstream,
        remote: IpAddr,
    ) -> Result<(), String> {
        let mut head = match tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut stream)).await {
            Ok(Ok(Some(head))) => head,
            Ok(Ok(None)) | Err(_) => return Ok(()),
            Ok(Err(e)) => {
                return respond(
                    &mut stream,
                    "400 Bad Request",
                    "text/plain; charset=utf-8",
                    "",
                    e.as_bytes(),
                )
                .await;
            }
        };
        let cache = "Cache-Control: no-cache\r\n";
        let get = head.method == "GET" || head.method == "HEAD";
        let mut login_meta = GATEWAY_META.to_string();
        if let Some(domains) = &self.options.domains {
            let host = head.header("host").unwrap_or_default();
            match domains.route(host, &head.path, &head.query) {
                Route::Serve(path) => head.path = path,
                Route::Redirect(url) => {
                    // Une heure : un nom de domaine peut encore changer d'avis.
                    let extra = format!("Location: {url}\r\nCache-Control: max-age=3600\r\n");
                    return respond(
                        &mut stream,
                        "308 Permanent Redirect",
                        "text/plain; charset=utf-8",
                        &extra,
                        b"",
                    )
                    .await;
                }
                way @ (Route::Leave | Route::Arrive) => {
                    let meta = if way == Route::Leave {
                        format!(
                            "<meta name=\"zogmate-nouvelle\" content=\"https://{}\">",
                            domains.app
                        )
                    } else {
                        domains.old_meta()
                    };
                    let page = PASSAGE_HTML.replacen("<head>", &format!("<head>\n{meta}"), 1);
                    let extra = format!("{PAGE_CSP}{cache}");
                    return respond(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        &extra,
                        page.as_bytes(),
                    )
                    .await;
                }
            }
            if !domains.old.is_empty() {
                login_meta.push_str(&domains.old_meta());
                login_meta.push_str("<script src=\"passage.js\" defer></script>");
            }
        }
        match head.path.as_str() {
            "/healthz" => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/plain; charset=utf-8",
                    "",
                    b"ok",
                )
                .await
            }
            "/app" if get => {
                let location = if head.query.is_empty() {
                    "Location: /app/\r\n".to_string()
                } else {
                    format!(
                        "Location: /app/?{}\r\n",
                        head.query.replace(['\r', '\n'], "")
                    )
                };
                respond(
                    &mut stream,
                    "308 Permanent Redirect",
                    "text/plain; charset=utf-8",
                    &location,
                    b"",
                )
                .await
            }
            "/app/" | "/app/index.html" if get => {
                let page = index_page(&login_meta);
                let extra = format!("{PAGE_CSP}{cache}{}", self.always_https());
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    &extra,
                    page.as_bytes(),
                )
                .await
            }
            path if path.starts_with("/app/gw/") => {
                let rest = path["/app/gw/".len()..].to_string();
                self.relay(stream, head, &rest, remote).await
            }
            path if get && let Some(f) = path.strip_prefix("/app/").and_then(asset) => {
                respond(&mut stream, "200 OK", f.mime, f.cache, f.body).await
            }
            path if path.starts_with("/app/") => {
                respond(
                    &mut stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    "",
                    b"introuvable",
                )
                .await
            }
            _ if get => self.site(&mut stream, &head).await,
            _ => {
                respond(
                    &mut stream,
                    "405 Method Not Allowed",
                    "text/plain; charset=utf-8",
                    "",
                    b"",
                )
                .await
            }
        }
    }

    /// Avec un nom de domaine, il y a toujours un certificat devant.
    fn always_https(&self) -> &'static str {
        match &self.options.domains {
            Some(_) => ALWAYS_HTTPS,
            None => "",
        }
    }

    async fn site(&self, stream: &mut Downstream, head: &Head) -> Result<(), String> {
        let Some(root) = &self.options.site else {
            return respond(
                stream,
                "302 Found",
                "text/plain; charset=utf-8",
                "Location: /app/\r\n",
                b"",
            )
            .await;
        };
        let file = site_file(root, &head.path);
        if let Some(folder) = &file
            && !head.path.ends_with('/')
            && folder.join("index.html").is_file()
        {
            let to = with_slash(&head.path, &head.query);
            let extra = format!("Location: {to}\r\nCache-Control: max-age=3600\r\n");
            let plain = "text/plain; charset=utf-8";
            return respond(stream, "308 Permanent Redirect", plain, &extra, b"").await;
        }
        let gzip = takes_gzip(head.header("accept-encoding").unwrap_or_default());
        let mut encoding = "";
        let data = match &file {
            Some(path) => match tokio::fs::read(packed(path)).await {
                Ok(data) if gzip => {
                    encoding = "Content-Encoding: gzip\r\nVary: Accept-Encoding\r\n";
                    Some(data)
                }
                small => {
                    if small.is_ok() {
                        encoding = "Vary: Accept-Encoding\r\n";
                    }
                    tokio::fs::read(path).await.ok()
                }
            },
            None => None,
        };
        match (file, data) {
            (Some(path), Some(data)) => {
                let mime = mime_of(&path);
                let cache = if mime.starts_with("text/html") {
                    "Cache-Control: no-cache\r\n"
                } else {
                    "Cache-Control: max-age=3600\r\n"
                };
                let extra = format!("{cache}{encoding}{}", self.always_https());
                respond(stream, "200 OK", mime, &extra, &data).await
            }
            _ => {
                respond(
                    stream,
                    "404 Not Found",
                    "text/plain; charset=utf-8",
                    "",
                    b"introuvable",
                )
                .await
            }
        }
    }

    /// Le serveur que désigne un nom tapé sans port : un alias court, un nom de
    /// domaine qui mène ailleurs, ou rien de plus que lui-même. Gardé un moment :
    /// une page le demande à chaque fichier.
    async fn aim(&self, target: &Target) -> Target {
        let Target::Host(host, None) = target else {
            return target.clone();
        };
        let cached = self
            .aliases
            .lock()
            .ok()
            .and_then(|map| map.get(host).cloned())
            .filter(|(at, _)| at.elapsed() < RESOLVE_CACHE);
        if let Some((_, aimed)) = cached {
            return aimed;
        }
        let aimed = match zogmate_proto::alias::clean(host) {
            Some(name) => match badge::find(&name).await {
                Ok(found) => found.map(|server| Target::Named(names::code_of(&server))),
                // Le registre ne répond pas : on redemandera tout de suite.
                Err(e) => {
                    tracing::debug!("passerelle : {e:#}");
                    return target.clone();
                }
            },
            None => alias::find(host)
                .await
                .map(|(host, port)| Target::Host(host, Some(port))),
        };
        let aimed = aimed.unwrap_or_else(|| target.clone());
        if let Ok(mut map) = self.aliases.lock() {
            map.retain(|_, (at, _)| at.elapsed() < RESOLVE_CACHE);
            if map.len() < MAX_ALIASES {
                map.insert(host.clone(), (Instant::now(), aimed.clone()));
            }
        }
        aimed
    }

    /// Adresses possibles d'un serveur demandé.
    async fn resolve(&self, target: &Target) -> Result<Vec<SocketAddr>, String> {
        let found: Vec<SocketAddr> = match target {
            Target::Named(code) => {
                let cached = self
                    .resolved
                    .lock()
                    .ok()
                    .and_then(|map| map.get(code).cloned())
                    .filter(|(at, _)| at.elapsed() < RESOLVE_CACHE);
                match cached {
                    Some((_, addrs)) => addrs,
                    None => {
                        let addrs = names::directory()
                            .map_err(|e| format!("{e:#}"))?
                            .resolve(&names::server_secret(code))
                            .await
                            .map_err(|e| format!("{e:#}"))?;
                        if addrs.is_empty() {
                            return Err(
                                "serveur introuvable : il est éteint, ou son nom est mal écrit"
                                    .into(),
                            );
                        }
                        if let Ok(mut map) = self.resolved.lock() {
                            map.retain(|_, (at, _)| at.elapsed() < RESOLVE_CACHE);
                            map.insert(code.clone(), (Instant::now(), addrs.clone()));
                        }
                        addrs
                    }
                }
            }
            Target::Host(host, port) => {
                let port = port.unwrap_or(DEFAULT_PORT);
                let look = async |host: &str| {
                    let found = tokio::net::lookup_host((host, port)).await?;
                    std::io::Result::Ok(found.collect::<Vec<_>>())
                };
                let mut found = look(host).await;
                if found.is_err()
                    && let Some(host) = alias::at_port(host, port).await
                {
                    found = look(&host).await;
                }
                found.map_err(|_| "adresse de serveur introuvable".to_string())?
            }
        };
        let allowed: Vec<SocketAddr> = found
            .into_iter()
            .filter(|a| self.options.allow_private || is_public(a.ip()))
            .collect();
        if allowed.is_empty() {
            return Err("cette adresse n'est pas joignable depuis Internet".into());
        }
        Ok(allowed)
    }

    /// Ouvre une connexion chiffrée vers le serveur et vérifie son identité.
    async fn connect(&self, target: &Target) -> Result<Upstream, String> {
        let target = &self.aim(target).await;
        let addrs = self.resolve(target).await?;
        let mut last = "serveur injoignable".to_string();
        for addr in addrs.into_iter().take(6) {
            let attempt = async {
                let tcp = TcpStream::connect(addr).await.map_err(|e| e.to_string())?;
                let _ = tcp.set_nodelay(true);
                let name = ServerName::IpAddress(addr.ip().into());
                self.connector
                    .connect(name, tcp)
                    .await
                    .map_err(|e| e.to_string())
            };
            let tls = match tokio::time::timeout(CONNECT_TIMEOUT, attempt).await {
                Ok(Ok(tls)) => tls,
                Ok(Err(e)) => {
                    tracing::debug!(%addr, "passerelle : {e}");
                    last = "serveur injoignable (éteint, ou port fermé)".into();
                    continue;
                }
                Err(_) => {
                    last = "le serveur ne répond pas".into();
                    continue;
                }
            };
            if let Target::Named(code) = target {
                let genuine = tls
                    .get_ref()
                    .1
                    .peer_certificates()
                    .and_then(|certs| certs.first())
                    .is_some_and(|cert| names::code_of(&zogmate_proto::fingerprint(cert)) == *code);
                if !genuine {
                    last = "ce serveur n'est pas celui que désigne ce nom".into();
                    continue;
                }
            }
            return Ok(BufReader::new(tls));
        }
        Err(last)
    }

    /// Adresse du visiteur : celle de la connexion, ou celle que transmet le
    /// serveur web de confiance placé devant la passerelle.
    fn visitor(&self, head: &Head, remote: IpAddr) -> Option<IpAddr> {
        let visitor = visitor_address(head, remote, &self.options.trusted_proxies);
        if visitor.is_none() && !self.proxy_reported.swap(true, Ordering::Relaxed) {
            tracing::warn!(
                "le serveur web placé devant la passerelle ne transmet pas l'adresse des \
                 visiteurs : les serveurs les verront tous avec la même. Avec nginx, ajoute « \
                 proxy_set_header X-Forwarded-For $remote_addr; » puis recharge-le."
            );
        }
        visitor
    }

    /// L'activité d'un serveur, telle que son API la donne. `None` : il ne la
    /// montre pas, ou sa version ne la connaît pas.
    async fn overview(&self, target: Target) -> Result<Option<Arc<Vec<u8>>>, String> {
        let known = self.overviews.lock().ok();
        let known = known.and_then(|map| map.get(&target).cloned());
        if let Some((at, body)) = known
            && at.elapsed() < OVERVIEW_CACHE
        {
            return Ok(Some(body));
        }
        let mut up = self.connect(&target).await?;
        let ask = async {
            let request = format!(
                "GET {}{} HTTP/1.1\r\nHost: zogmate\r\nConnection: close\r\n\r\n",
                api::PREFIX,
                api::SERVER
            );
            up.write_all(request.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            up.flush().await.map_err(|e| e.to_string())?;
            let mut budget = MAX_HEAD;
            let status = read_line(&mut up, &mut budget)
                .await?
                .ok_or("le serveur a coupé la connexion")?;
            let headers = read_headers(&mut up, &mut budget).await?;
            if status.split(' ').nth(1) != Some("200") {
                return Ok(None);
            }
            let length = headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.parse::<u64>().ok())
                .filter(|&n| n <= MAX_OVERVIEW)
                .ok_or("réponse du serveur illisible")?;
            let mut body = vec![0; length as usize];
            up.read_exact(&mut body).await.map_err(|e| e.to_string())?;
            // Servi sous le nom de la passerelle : du JSON, ou rien.
            serde_json::from_slice::<serde::de::IgnoredAny>(&body)
                .map_err(|_| "réponse du serveur illisible")?;
            Ok::<_, String>(Some(Arc::new(body)))
        };
        let body = tokio::time::timeout(CONNECT_TIMEOUT, ask)
            .await
            .map_err(|_| "le serveur ne répond pas".to_string())??;
        if let (Some(body), Ok(mut map)) = (&body, self.overviews.lock()) {
            map.retain(|_, (at, _)| at.elapsed() < OVERVIEW_CACHE);
            if map.len() < MAX_OVERVIEWS {
                map.insert(target, (Instant::now(), body.clone()));
            }
        }
        Ok(body)
    }

    async fn relay(
        self: &Arc<Self>,
        mut down: Downstream,
        head: Head,
        rest: &str,
        remote: IpAddr,
    ) -> Result<(), String> {
        let Some((server, action)) = rest.split_once('/') else {
            return respond_json(&mut down, "404 Not Found", false, "introuvable").await;
        };
        let target = match percent_decode(server)
            .ok_or_else(|| "adresse illisible".to_string())
            .and_then(|s| parse_target(&s))
        {
            Ok(target) => target,
            Err(e) => return respond_json(&mut down, "400 Bad Request", false, &e).await,
        };
        if head.method == "GET" && action.strip_prefix("api/v1/") == Some(api::SERVER) {
            let (status, body) = match self.overview(target).await {
                Ok(Some(body)) => ("200 OK", body),
                Ok(None) => ("404 Not Found", Arc::new(api::disabled())),
                Err(e) => ("502 Bad Gateway", Arc::new(api::error("unreachable", &e))),
            };
            return respond(&mut down, status, api::JSON, api::HEADERS, &body).await;
        }
        let websocket = head
            .header("upgrade")
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
        // Seules les routes du client web sont relayées.
        let allowed = match (head.method.as_str(), action) {
            ("GET", "check") => true,
            ("GET", "ws") => websocket,
            ("POST", "upload") => true,
            ("GET", a) => a.strip_prefix("file/").is_some_and(|id| {
                !id.is_empty()
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            }),
            _ => false,
        };
        if !allowed {
            return respond_json(&mut down, "404 Not Found", false, "introuvable").await;
        }
        let visitor = self.visitor(&head, remote);
        let _seat = match Seat::take(self, visitor) {
            Ok(seat) => seat,
            Err(e) => return respond_json(&mut down, "429 Too Many Requests", false, &e).await,
        };
        let mut up = match self.connect(&target).await {
            Ok(up) => up,
            Err(e) => return respond_json(&mut down, "502 Bad Gateway", false, &e).await,
        };
        if action == "check" {
            return respond_json(&mut down, "200 OK", true, "").await;
        }
        let length: u64 = match head.header("content-length").map(str::parse) {
            None => 0,
            Some(Ok(n)) => n,
            Some(Err(_)) => {
                return respond_json(&mut down, "400 Bad Request", false, "requête invalide").await;
            }
        };
        if head.header("transfer-encoding").is_some() {
            return respond_json(
                &mut down,
                "411 Length Required",
                false,
                "taille du fichier requise",
            )
            .await;
        }
        // Une seule taille, et un corps seulement pour un envoi.
        let lengths = head
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case("content-length"))
            .count();
        if lengths > 1 || (head.method != "POST" && length > 0) {
            return respond_json(&mut down, "400 Bad Request", false, "requête invalide").await;
        }

        // Requête vers le serveur : mêmes en-têtes utiles, chemin d'origine.
        let mut request = format!("{} /{action}", head.method);
        if !head.query.is_empty() {
            request.push('?');
            request.push_str(&head.query);
        }
        request.push_str(" HTTP/1.1\r\nHost: zogmate\r\n");
        for (name, value) in &head.headers {
            let keep = matches!(
                name.to_ascii_lowercase().as_str(),
                "content-type"
                    | "range"
                    | "sec-websocket-key"
                    | "sec-websocket-version"
                    | "sec-websocket-protocol"
                    | "accept"
            );
            if keep {
                request.push_str(&format!("{name}: {value}\r\n"));
            }
        }
        // La taille lue plus haut.
        if head.method == "POST" {
            request.push_str(&format!("Content-Length: {length}\r\n"));
        }
        // L'adresse du visiteur, que le serveur ne voit pas lui-même. Celle que
        // le visiteur aurait écrite dans cet en-tête n'est pas reprise.
        request.push_str(&format!(
            "{}: {}\r\n",
            visitor::HEADER,
            match visitor {
                Some(ip) => ip.to_string(),
                None => visitor::UNKNOWN.into(),
            }
        ));
        request.push_str(if websocket {
            "Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n"
        } else {
            "Connection: close\r\n\r\n"
        });
        up.write_all(request.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        if length > 0 {
            // Un refus du serveur en cours d'envoi se lit dans sa réponse.
            let _ = tokio::io::copy(&mut (&mut down).take(length), &mut up).await;
        }
        up.flush().await.map_err(|e| e.to_string())?;

        // Réponse du serveur.
        let mut budget = MAX_HEAD;
        let status = tokio::time::timeout(Duration::from_secs(60), read_line(&mut up, &mut budget))
            .await
            .map_err(|_| "le serveur ne répond pas".to_string())??
            .ok_or("le serveur a coupé la connexion")?;
        let headers = read_headers(&mut up, &mut budget).await?;
        let code = status.split(' ').nth(1).unwrap_or_default();
        if websocket && code == "101" {
            let mut reply = format!("{status}\r\n");
            // Rien d'autre : ni cookie, ni règle pour le domaine de la passerelle.
            for (name, value) in &headers {
                if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "upgrade" | "connection" | "sec-websocket-accept" | "sec-websocket-protocol"
                ) {
                    reply.push_str(&format!("{name}: {value}\r\n"));
                }
            }
            reply.push_str("\r\n");
            down.write_all(reply.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            down.flush().await.map_err(|e| e.to_string())?;
            let _ = tokio::io::copy_bidirectional(&mut down, &mut up).await;
            return Ok(());
        }
        let mut reply = format!("{status}\r\n");
        let mut body: Option<u64> = None;
        for (name, value) in &headers {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => body = value.parse().ok(),
                "content-type" => {
                    reply.push_str(&format!("{name}: {}\r\n", relayed_type(value)));
                    continue;
                }
                "content-disposition" | "content-range" | "accept-ranges" | "cache-control" => {}
                _ => continue,
            }
            reply.push_str(&format!("{name}: {value}\r\n"));
        }
        reply.push_str("Connection: close\r\n");
        reply.push_str(RELAY_HEADERS);
        reply.push_str("\r\n");
        down.write_all(reply.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        if head.method != "HEAD" {
            match body {
                Some(n) => tokio::io::copy(&mut (&mut up).take(n), &mut down).await,
                None => tokio::io::copy(&mut up, &mut down).await,
            }
            .map_err(|e| e.to_string())?;
        }
        down.flush().await.map_err(|e| e.to_string())
    }
}

/// Démarre la passerelle sur un port déjà ouvert et ne rend la main qu'en cas
/// d'arrêt.
pub async fn serve(listener: TcpListener, options: Options) {
    #[allow(deprecated)] // ring : compile partout sans CMake/NASM
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("versions TLS par défaut")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider)))
        .with_no_client_auth();
    let gateway = Arc::new(Gateway {
        options,
        connector: TlsConnector::from(Arc::new(tls)),
        connections: AtomicUsize::new(0),
        seats: Mutex::default(),
        resolved: Mutex::new(HashMap::new()),
        aliases: Mutex::new(HashMap::new()),
        overviews: Mutex::new(HashMap::new()),
        proxy_reported: AtomicBool::new(false),
    });
    loop {
        let Ok((tcp, remote)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        if gateway.connections.load(Ordering::Relaxed) >= gateway.options.max_connections {
            continue;
        }
        let _ = tcp.set_nodelay(true);
        gateway.connections.fetch_add(1, Ordering::Relaxed);
        let gateway = gateway.clone();
        tokio::spawn(async move {
            if let Err(e) = gateway.handle(BufReader::new(tcp), remote.ip()).await {
                tracing::debug!(%remote, "passerelle : {e}");
            }
            gateway.connections.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets() {
        assert_eq!(
            parse_target("Les-copains#K7QF2M9XPA"),
            Ok(Target::Named("K7QF2M9XPA".into()))
        );
        assert_eq!(
            parse_target("82.64.10.20:9000"),
            Ok(Target::Host("82.64.10.20".into(), Some(9000)))
        );
        assert_eq!(
            parse_target("82.64.10.20"),
            Ok(Target::Host("82.64.10.20".into(), None))
        );
        assert_eq!(
            parse_target("https://Vocal.Exemple.org:9987/"),
            Ok(Target::Host("vocal.exemple.org".into(), Some(9987)))
        );
        assert_eq!(
            parse_target("http://exemple.org/"),
            Ok(Target::Host("exemple.org".into(), None))
        );
        assert_eq!(
            parse_target("zogmate://exemple.org"),
            Ok(Target::Host("exemple.org".into(), None))
        );
        assert!(parse_target("").is_err());
        assert!(parse_target("Les-copains#K7").is_err());
        assert!(parse_target("hôte/chemin").is_err());
        assert!(parse_target("exemple.org:port").is_err());
    }

    #[test]
    fn each_domain_has_its_place() {
        let domains = Domains {
            site: "zogmate.com".into(),
            app: "app.zogmate.com".into(),
            old: vec!["ancien.exemple.org".into()],
        };
        let route = |host: &str, path: &str, query: &str| domains.route(host, path, query);
        let serve = |path: &str| Route::Serve(path.into());
        let to = |url: &str| Route::Redirect(url.into());
        // Le client web est à la racine de son nom, serveurs relayés compris.
        assert_eq!(route("app.zogmate.com", "/", "s=a%23b"), serve("/app/"));
        assert_eq!(
            route("APP.zogmate.com:443", "/app.js", ""),
            serve("/app/app.js")
        );
        assert_eq!(
            route("app.zogmate.com", "/gw/Nom%23CODE/ws", ""),
            serve("/app/gw/Nom%23CODE/ws")
        );
        assert_eq!(
            route("app.zogmate.com", "/app/", "s=a%23b"),
            to("https://app.zogmate.com/?s=a%23b")
        );
        assert_eq!(route("app.zogmate.com", "/passage", "s=a"), Route::Arrive);
        // Le site.
        assert_eq!(
            route("zogmate.com", "/img/a.webp", ""),
            serve("/img/a.webp")
        );
        assert_eq!(route("zogmate.com", "/apparence", ""), serve("/apparence"));
        assert_eq!(
            route("zogmate.com", "/app/", "s=a%23b"),
            to("https://app.zogmate.com/?s=a%23b")
        );
        assert_eq!(
            route("zogmate.com", "/app", ""),
            to("https://app.zogmate.com/")
        );
        assert_eq!(
            route("www.zogmate.com", "/a", "b=c"),
            to("https://zogmate.com/a?b=c")
        );
        // Les anciennes adresses : invitations, page déjà ouverte, site.
        assert_eq!(
            route("ancien.exemple.org", "/app/", "s=a%23b"),
            Route::Leave
        );
        assert_eq!(
            route("ancien.exemple.org", "/app/gw/a/ws", ""),
            serve("/app/gw/a/ws")
        );
        assert_eq!(
            route("ancien.exemple.org", "/", ""),
            to("https://zogmate.com/")
        );
        // Un nom inconnu, ou l'adresse IP : comme sans noms de domaine.
        for host in ["203.0.113.9", "", "é.fr"] {
            assert_eq!(route(host, "/app/", ""), serve("/app/"), "{host}");
        }
        for host in ["app.zogmate.com", "zogmate.com", "ancien.exemple.org"] {
            assert_eq!(route(host, "/healthz", ""), serve("/healthz"), "{host}");
        }
    }

    #[test]
    fn visitor_behind_a_proxy() {
        let head = |headers: &[(&str, &str)]| Head {
            method: "GET".into(),
            path: "/".into(),
            query: String::new(),
            headers: headers
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let local = ip("127.0.0.1");
        let seen = |headers: &[(&str, &str)], remote| visitor_address(&head(headers), remote, &[]);
        assert_eq!(
            seen(&[("X-Forwarded-For", "192.0.2.7")], local),
            Some(ip("192.0.2.7"))
        );
        // Le visiteur a écrit lui-même le début de la liste, ou X-Real-IP.
        assert_eq!(
            seen(&[("x-forwarded-for", "198.51.100.1, 192.0.2.7")], local),
            Some(ip("192.0.2.7"))
        );
        assert_eq!(
            seen(
                &[
                    ("X-Real-IP", "198.51.100.1"),
                    ("X-Forwarded-For", "198.51.100.2"),
                    ("X-Forwarded-For", "192.0.2.7"),
                ],
                local
            ),
            Some(ip("192.0.2.7"))
        );
        assert_eq!(
            seen(&[("X-Real-IP", "192.0.2.7")], local),
            Some(ip("192.0.2.7"))
        );
        // Rien, ou rien d'utilisable.
        assert_eq!(seen(&[], local), None);
        assert_eq!(seen(&[("X-Forwarded-For", "unknown")], local), None);
        // Sans relais de confiance, seule la connexion compte.
        let direct = ip("203.0.113.5");
        let forged = [("X-Forwarded-For", "192.0.2.7")];
        assert_eq!(seen(&forged, direct), Some(direct));
        assert_eq!(
            visitor_address(&head(&forged), direct, &[direct]),
            Some(ip("192.0.2.7"))
        );
    }

    #[test]
    fn private_addresses_are_refused() {
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.10",
            "172.16.0.1",
            "169.254.1.1",
            "0.0.0.0",
            "100.64.0.1",
            "::1",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.0.1",
            "::127.0.0.1",
            "64:ff9b::10.0.0.1",
            "64:ff9b:1::1",
            "2002:7f00:1::1",
            "198.18.0.1",
            "0.1.2.3",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in [
            "82.64.10.20",
            "8.8.8.8",
            "2001:4860:4860::8888",
            "64:ff9b::8.8.8.8",
        ] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn relayed_types_are_harmless() {
        for kept in ["image/png", "application/json; charset=utf-8", "text/plain"] {
            assert_eq!(relayed_type(kept), kept);
        }
        for changed in ["text/html", "text/javascript", "image/svg+xml", ""] {
            assert_eq!(relayed_type(changed), "application/octet-stream");
        }
    }

    #[test]
    fn site_paths_stay_inside_the_folder() {
        let root = Path::new("/srv/site");
        assert_eq!(site_file(root, "/"), Some(root.join("index.html")));
        assert_eq!(
            site_file(root, "/img/logo.png"),
            Some(root.join("img/logo.png"))
        );
        assert_eq!(
            site_file(root, "/docs/"),
            Some(root.join("docs/index.html"))
        );
        assert_eq!(site_file(root, "/../secret"), None);
        assert_eq!(site_file(root, "/%2e%2e/secret"), None);
        assert_eq!(site_file(root, "/.env"), None);
        assert_eq!(
            site_file(root, "/.well-known/assetlinks.json"),
            Some(root.join(".well-known/assetlinks.json"))
        );
        assert_eq!(site_file(root, "/.well-known/../secret"), None);
        assert_eq!(site_file(root, "/.well-known/.env"), None);
        assert_eq!(site_file(root, "/img/.well-known/a"), None);
        assert_eq!(site_file(root, "/a\\..\\b"), None);
    }

    #[test]
    fn a_page_without_its_slash_stays_on_the_site() {
        assert_eq!(with_slash("/en", ""), "/en/");
        assert_eq!(with_slash("/en/alias", "code=ABC"), "/en/alias/?code=ABC");
        assert_eq!(with_slash("//exemple.org", ""), "/exemple.org/");
    }

    #[test]
    fn gzip_only_when_accepted() {
        for yes in ["gzip", "br, GZIP;q=0.5", "deflate , gzip"] {
            assert!(takes_gzip(yes), "{yes}");
        }
        for no in ["", "br", "gzip;q=0", "x-gzip-other"] {
            assert!(!takes_gzip(no), "{no}");
        }
        assert_eq!(packed(Path::new("/s/a.js")), Path::new("/s/a.js.gz"));
    }
}

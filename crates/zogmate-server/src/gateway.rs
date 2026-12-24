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
//! * tout le reste                     fichiers du site (`--site`)
//!
//! La passerelle écoute en HTTP simple : placez-la derrière un serveur web
//! qui s'occupe du certificat (Caddy, nginx). Elle voit passer en clair ce
//! qu'elle relaie : c'est le prix d'une connexion sans avertissement.

use crate::names;
use crate::visitor::{self, parse_address};
use crate::web::{
    APP_JS, DESK_JS, EMOJI_JS, ICON_PNG, LANG_JS, PAGE_CSP, SECURITY_HEADERS, SHARE_JS, STYLE_CSS,
    WORKLET_JS, index_page,
};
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
/// Port d'un serveur quand l'adresse n'en donne pas.
const DEFAULT_PORT: u16 = 9987;
/// Marque ajoutée à la page : le client web sait qu'il passe par la passerelle.
const GATEWAY_META: &str = "<meta name=\"zogmate-gateway\" content=\"1\">";
/// Ce qu'un serveur relayé renvoie ne doit jamais s'exécuter comme une page
/// de la passerelle.
const RELAY_HEADERS: &str = "Content-Security-Policy: sandbox; default-src 'none'; \
img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'\r\n\
X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n";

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
}

impl Default for Options {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:8787".parse().expect("adresse fixe"),
            site: None,
            allow_private: false,
            max_connections: 2000,
            trusted_proxies: Vec::new(),
        }
    }
}

/// Serveur demandé par le visiteur.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// `Nom#CODE` : cherché dans l'annuaire, identité vérifiée par le code.
    Named(String),
    /// `hôte` ou `hôte:port`.
    Host(String, u16),
}

fn parse_target(text: &str) -> Result<Target, String> {
    let text = text.trim();
    if text.is_empty() || text.len() > 200 {
        return Err("indiquez le nom ou l'adresse du serveur".into());
    }
    if let Some(code) = names::parse_code(text) {
        return Ok(Target::Named(code));
    }
    if text.contains('#') {
        return Err("nom de serveur incomplet (il manque une partie du code)".into());
    }
    // Liens d'invitation collés tels quels.
    let text = text
        .trim_start_matches("zogmate://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    if let Ok(addr) = text.parse::<SocketAddr>() {
        return Ok(Target::Host(addr.ip().to_string(), addr.port()));
    }
    if let Ok(ip) = text.parse::<IpAddr>() {
        return Ok(Target::Host(ip.to_string(), DEFAULT_PORT));
    }
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => (
            host,
            port.parse::<u16>()
                .map_err(|_| "port invalide".to_string())?,
        ),
        None => (text, DEFAULT_PORT),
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
fn is_public(ip: IpAddr) -> bool {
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
                || o[0] >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                // fc00::/7 (adresses locales) et fe80::/10 (lien local)
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80)
        }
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

struct Gateway {
    options: Options,
    connector: TlsConnector,
    connections: AtomicUsize,
    /// Code de serveur → adresses trouvées dans l'annuaire.
    resolved: Mutex<HashMap<String, (Instant, Vec<SocketAddr>)>>,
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
        let head = match tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut stream)).await {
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
                let page = index_page(GATEWAY_META);
                let extra = format!("{PAGE_CSP}{cache}");
                respond(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    &extra,
                    page.as_bytes(),
                )
                .await
            }
            "/app/app.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    cache,
                    APP_JS.as_bytes(),
                )
                .await
            }
            "/app/emoji.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    "Cache-Control: max-age=86400\r\n",
                    EMOJI_JS.as_bytes(),
                )
                .await
            }
            "/app/worklet.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    cache,
                    WORKLET_JS.as_bytes(),
                )
                .await
            }
            "/app/desk.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    cache,
                    DESK_JS.as_bytes(),
                )
                .await
            }
            "/app/lang.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    cache,
                    LANG_JS.as_bytes(),
                )
                .await
            }
            "/app/share.js" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/javascript; charset=utf-8",
                    cache,
                    SHARE_JS.as_bytes(),
                )
                .await
            }
            "/app/style.css" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "text/css; charset=utf-8",
                    cache,
                    STYLE_CSS.as_bytes(),
                )
                .await
            }
            "/app/icon.png" if get => {
                respond(
                    &mut stream,
                    "200 OK",
                    "image/png",
                    "Cache-Control: max-age=86400\r\n",
                    ICON_PNG,
                )
                .await
            }
            path if path.starts_with("/app/gw/") => {
                let rest = path["/app/gw/".len()..].to_string();
                self.relay(stream, head, &rest, remote).await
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
        let data = match &file {
            Some(path) => tokio::fs::read(path).await.ok(),
            None => None,
        };
        match (file, data) {
            (Some(path), Some(data)) => {
                let mime = mime_of(&path);
                let extra = if mime.starts_with("text/html") {
                    "Cache-Control: no-cache\r\n"
                } else {
                    "Cache-Control: max-age=3600\r\n"
                };
                respond(stream, "200 OK", mime, extra, &data).await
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
            Target::Host(host, port) => tokio::net::lookup_host((host.as_str(), *port))
                .await
                .map_err(|_| "adresse de serveur introuvable".to_string())?
                .collect(),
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
                 visiteurs : les serveurs les verront tous avec la même. Avec nginx, ajoutez \
                 « proxy_set_header X-Forwarded-For $remote_addr; » puis rechargez-le."
            );
        }
        visitor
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
                    | "content-length"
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
        // L'adresse du visiteur, que le serveur ne voit pas lui-même. Celle que
        // le visiteur aurait écrite dans cet en-tête n'est pas reprise.
        request.push_str(&format!(
            "{}: {}\r\n",
            visitor::HEADER,
            match self.visitor(&head, remote) {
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
            for (name, value) in &headers {
                reply.push_str(&format!("{name}: {value}\r\n"));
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
                "content-type"
                | "content-disposition"
                | "content-range"
                | "accept-ranges"
                | "cache-control" => {}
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
        resolved: Mutex::new(HashMap::new()),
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
            Ok(Target::Host("82.64.10.20".into(), 9000))
        );
        assert_eq!(
            parse_target("82.64.10.20"),
            Ok(Target::Host("82.64.10.20".into(), DEFAULT_PORT))
        );
        assert_eq!(
            parse_target("https://Vocal.Exemple.org:9987/"),
            Ok(Target::Host("vocal.exemple.org".into(), 9987))
        );
        assert!(parse_target("").is_err());
        assert!(parse_target("Les-copains#K7").is_err());
        assert!(parse_target("hôte/chemin").is_err());
        assert!(parse_target("exemple.org:port").is_err());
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
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in ["82.64.10.20", "8.8.8.8", "2001:4860:4860::8888"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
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
        assert_eq!(site_file(root, "/a\\..\\b"), None);
    }
}

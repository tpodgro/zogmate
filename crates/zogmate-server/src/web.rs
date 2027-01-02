//! Client web : un petit serveur HTTPS intégré qui sert la page du client et
//! relie les navigateurs au serveur vocal par WebSocket.
//!
//! * `GET /`            page du client (fichiers embarqués dans l'exécutable)
//! * `GET /ws`          WebSocket : contrôle en JSON, voix et écran en binaire
//! * `GET /api/v1/bot` WebSocket des bots (voir `bots.rs`)
//! * `POST /upload`     envoi d'un fichier (jeton de session requis)
//! * `GET /file/<id>`   téléchargement d'un fichier (jeton de session requis)
//! * `GET /api/v1/…`    API publique, si elle est activée (voir `api.rs`)
//! * `GET /widget.js`   affiche l'activité du serveur sur un autre site
//!
//! Un navigateur n'a pas de certificat client : son identité est dérivée d'un
//! secret aléatoire qu'il conserve (`localStorage`).

use crate::api;
use crate::conn::{dispatch, store_upload};
use crate::detour;
use crate::link::{
    Link, SHARE_H264, SHARE_HELLO, SHARE_JPEG, SHARE_KEY, SHARE_START, SHARE_START_TO, SHARE_STOP,
    WEB_QUEUE, WEB_SCREEN, WEB_SHARE, WEB_VOICE, WebLink,
};
use crate::scenes;
use crate::state::{CLIENT_QUEUE, Server};
use crate::store;
use crate::visitor::{self, Gateways, Origin};
use crate::{chimes, voices};
use bytes::{Bytes, BytesMut};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio_rustls::TlsAcceptor;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use zogmate_proto::{
    ChannelId, ClientId, ClientMsg, MAX_CLIENT_FRAME, Reach, ServerMsg, StreamResponse,
    screen_frame_key,
};

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = concat!(
    include_str!("../web/app.js"),
    // Où est chaque son de notification dans son enregistrement.
    "\nconst SOUND_PLACES = ",
    include_str!("../../../assets/sons/sons.json"),
    ";\n",
);
/// Table des émojis du sélecteur (fabriquée par `tools/gen-emoji.py`).
const EMOJI_JS: &str = include_str!("../web/emoji.js");
/// Clé GIPHY fournie avec le serveur, fixée à la compilation. Sans elle, le
/// client web n'affiche pas la recherche de GIF.
const GIPHY_KEY: Option<&str> = option_env!("ZOGMATE_GIPHY_KEY");

/// La page d'accueil, avec la clé GIPHY si le serveur en a une. `head` est
/// ajouté au début de l'en-tête (la passerelle s'y annonce). Le lien vers le code
/// source vient de `repository` dans Cargo.toml.
pub(crate) fn index_page(head: &str) -> String {
    let key = GIPHY_KEY
        .map(str::trim)
        .filter(|k| k.len() >= 16 && k.chars().all(|c| c.is_ascii_alphanumeric()));
    let giphy = match key {
        Some(k) => format!("<meta name=\"zogmate-giphy\" content=\"{k}\">"),
        None => String::new(),
    };
    let version = concat!(
        "<meta name=\"zogmate-version\" content=\"",
        env!("CARGO_PKG_VERSION"),
        "\">"
    );
    INDEX_HTML
        .replacen("<head>", &format!("<head>\n{head}{version}{giphy}"), 1)
        .replacen("@SOURCE@", env!("CARGO_PKG_REPOSITORY"), 1)
}
const STYLE_CSS: &str = include_str!("../web/style.css");
const WORKLET_JS: &str = include_str!("../web/worklet.js");
const DESK_JS: &str = include_str!("../web/desk.js");
/// Textes de la page en anglais.
const LANG_JS: &str = include_str!("../web/lang.js");
const SHARE_JS: &str = include_str!("../web/share.js");
/// Le lobby autour du feu.
const LOBBY_JS: &str = include_str!("../web/lobby.js");
/// La tenue des flammes, et son catalogue, le même que dans l'application.
const SKIN_JS: &str = include_str!("../web/skin.js");
const WARDROBE_JS: &str = concat!(
    "const WARDROBE = ",
    include_str!("../../../assets/accessoires.json"),
    ";\nconst BADGES = ",
    include_str!("../../../assets/badges.json"),
    ";\nconst SPARKS_KEY = `",
    include_str!("../../../assets/sparks-cle-publique.txt"),
    "`.trim();"
);
/// Les objets débloqués.
const SPARKS_JS: &str = include_str!("../web/sparks.js");
/// Le décor en relief et les flammes en volume.
const SCENE_JS: &str = include_str!("../web/scene.js");
/// Le style de chaque jeu, le même que dans l'application, et de quoi l'appliquer.
const STYLES_JS: &str = concat!(
    "const GAME_STYLES = ",
    include_str!("../../../assets/jeux/styles.json"),
    ";\nconst GAME_TAPES = { refuge: ",
    include_str!("../../../assets/jeux/refuge-sons.json"),
    "};\n",
    include_str!("../web/styles.js"),
);
const GAMES_JS: &str = include_str!("../web/games.js");
const POKER_JS: &str = include_str!("../web/poker.js");
const CHEERS_JS: &str = include_str!("../web/cheers.js");
const TOSSES_JS: &str = include_str!("../web/tosses.js");
const CHORES_JS: &str = include_str!("../web/chores.js");
const REFUGE_JS: &str = include_str!("../web/refuge.js");
const MURMUR_JS: &str = include_str!("../web/murmur.js");
const VILLAGE_JS: &str = include_str!("../web/village.js");
const WOLVES_JS: &str = include_str!("../web/wolves.js");
const DECOR_JS: &str = include_str!("../web/decor.js");
const KEEP_JS: &str = include_str!("../web/keep.js");
const BELL_JS: &str = include_str!("../web/bell.js");
/// Le programme des flammes, le même que dans l'application.
const FLAME_GLSL: &str = include_str!("../../../assets/flamme.glsl");
/// Le feu de camp, partagé lui aussi.
const FIRE_GLSL: &str = include_str!("../../../assets/feu.glsl");
/// Clips des partages regardés.
const CLIP_JS: &str = include_str!("../web/clip.js");
/// Vérifie que le vocal marche, et redemande le micro.
const CHECK_JS: &str = include_str!("../web/check.js");
const TOUR_JS: &str = include_str!("../web/tour.js");
/// À poser sur un autre site : affiche les canaux et les connectés.
const WIDGET_JS: &str = include_str!("../web/widget.js");
/// Les badges du profil, les mêmes que dans l'application.
const BADGES: &[u8] = include_bytes!("../../../assets/badges.webp");
const ICON_PNG: &[u8] = include_bytes!("../web/icon.png");
/// Rubik, d'un seul fichier pour toutes les graisses ; les lettres rares à part.
const FONT: &[u8] = include_bytes!("../../../assets/polices/Rubik-Variable.woff2");
/// Les titres de Gribouille et du poker.
const FONT_DRAW: &[u8] = include_bytes!("../../../assets/polices/Atelier.woff2");
const FONT_POKER: &[u8] = include_bytes!("../../../assets/polices/Salle.woff2");
const FONT_TALE: &[u8] = include_bytes!("../../../assets/polices/Village.woff2");
const FONT_EXT: &[u8] = include_bytes!("../../../assets/polices/Rubik-Variable-ext.woff2");

/// Changement d'adresse du client web (passerelle seulement).
const MOTION_JS: &str = include_str!("../web/motion.js");
const PASSAGE_JS: &str = include_str!("../web/passage.js");
/// Envoie vers la passerelle (page du serveur seulement).
const DETOUR_JS: &str = include_str!("../web/detour.js");

/// Un fichier de la page.
pub(crate) struct Asset {
    pub mime: &'static str,
    pub cache: &'static str,
    pub body: &'static [u8],
}

/// Le fichier de la page qui porte ce nom.
pub(crate) fn asset(name: &str) -> Option<Asset> {
    const FRESH: &str = "Cache-Control: no-cache\r\n";
    const DAY: &str = "Cache-Control: max-age=86400\r\n";
    const MONTH: &str = "Cache-Control: max-age=2592000\r\n";
    const JS: &str = "text/javascript; charset=utf-8";
    let (mime, cache, body) = match name {
        "app.js" => (JS, FRESH, APP_JS.as_bytes()),
        "lobby.js" => (JS, FRESH, LOBBY_JS.as_bytes()),
        "scene.js" => (JS, FRESH, SCENE_JS.as_bytes()),
        "motion.js" => (JS, FRESH, MOTION_JS.as_bytes()),
        "styles.js" => (JS, FRESH, STYLES_JS.as_bytes()),
        "games.js" => (JS, FRESH, GAMES_JS.as_bytes()),
        "poker.js" => (JS, FRESH, POKER_JS.as_bytes()),
        "cheers.js" => (JS, FRESH, CHEERS_JS.as_bytes()),
        "tosses.js" => (JS, FRESH, TOSSES_JS.as_bytes()),
        "chores.js" => (JS, FRESH, CHORES_JS.as_bytes()),
        "refuge.js" => (JS, FRESH, REFUGE_JS.as_bytes()),
        "murmur.js" => (JS, FRESH, MURMUR_JS.as_bytes()),
        "village.js" => (JS, FRESH, VILLAGE_JS.as_bytes()),
        "wolves.js" => (JS, FRESH, WOLVES_JS.as_bytes()),
        "decor.js" => (JS, FRESH, DECOR_JS.as_bytes()),
        "keep.js" => (JS, FRESH, KEEP_JS.as_bytes()),
        "bell.js" => (JS, FRESH, BELL_JS.as_bytes()),
        "skin.js" => (JS, FRESH, SKIN_JS.as_bytes()),
        "sparks.js" => (JS, FRESH, SPARKS_JS.as_bytes()),
        "accessoires.js" => (JS, FRESH, WARDROBE_JS.as_bytes()),
        "flamme.glsl" => ("text/plain; charset=utf-8", FRESH, FLAME_GLSL.as_bytes()),
        "feu.glsl" => ("text/plain; charset=utf-8", FRESH, FIRE_GLSL.as_bytes()),
        "clip.js" => (JS, FRESH, CLIP_JS.as_bytes()),
        "check.js" => (JS, FRESH, CHECK_JS.as_bytes()),
        "widget.js" => (JS, FRESH, WIDGET_JS.as_bytes()),
        "tour.js" => (JS, FRESH, TOUR_JS.as_bytes()),
        "desk.js" => (JS, FRESH, DESK_JS.as_bytes()),
        "lang.js" => (JS, FRESH, LANG_JS.as_bytes()),
        "share.js" => (JS, FRESH, SHARE_JS.as_bytes()),
        "worklet.js" => (JS, FRESH, WORKLET_JS.as_bytes()),
        "emoji.js" => (JS, DAY, EMOJI_JS.as_bytes()),
        "style.css" => ("text/css; charset=utf-8", FRESH, STYLE_CSS.as_bytes()),
        "detour.js" => (JS, FRESH, DETOUR_JS.as_bytes()),
        "passage.js" => (JS, FRESH, PASSAGE_JS.as_bytes()),
        "icon.png" | "favicon.ico" => ("image/png", DAY, ICON_PNG),
        "badges.webp" => ("image/webp", DAY, BADGES),
        "rubik.woff2" => ("font/woff2", MONTH, FONT),
        "atelier.woff2" => ("font/woff2", MONTH, FONT_DRAW),
        "salle.woff2" => ("font/woff2", MONTH, FONT_POKER),
        "village.woff2" => ("font/woff2", MONTH, FONT_TALE),
        "rubik-ext.woff2" => ("font/woff2", MONTH, FONT_EXT),
        "lieux/places.json" => (
            "application/json; charset=utf-8",
            FRESH,
            scenes::PLAN.as_bytes(),
        ),
        _ => match name.strip_prefix("voix/") {
            Some(voice) => ("audio/mpeg", DAY, voices::file(voice)?),
            None => match name.strip_prefix("jeux/") {
                Some(plan) if plan.ends_with(".json") => (
                    "application/json; charset=utf-8",
                    FRESH,
                    scenes::game(plan)?,
                ),
                Some(tape) if tape.ends_with(".mp3") => ("audio/mpeg", DAY, scenes::game(tape)?),
                Some(image) => ("image/webp", DAY, scenes::game(image)?),
                None => match name.strip_prefix("sons/") {
                    Some(set) => ("audio/mpeg", MONTH, chimes::file(set)?),
                    None => match name.strip_prefix("outils/") {
                        Some(tool) => ("image/webp", DAY, scenes::tool(tool)?),
                        None => {
                            let image = scenes::image(name.strip_prefix("lieux/")?)?;
                            ("image/webp", MONTH, image)
                        }
                    },
                },
            },
        },
    };
    Some(Asset { mime, cache, body })
}

/// Connexions HTTP simultanées au maximum (protection mémoire).
const MAX_CONNECTIONS: usize = 1024;
/// Et pour un même foyer, pour qu'il n'occupe pas toute la place à lui seul. Une
/// passerelle de confiance, qui amène beaucoup de monde, n'y est pas tenue.
const MAX_PER_HOME: usize = 128;
/// Une image partagée par un navigateur, une fois ses morceaux réunis.
const MAX_WEB_PICTURE: usize = 8 * 1024 * 1024;
const MAX_HEAD: usize = 16 * 1024;
const HEAD_TIMEOUT: Duration = Duration::from_secs(20);

pub(crate) const SECURITY_HEADERS: &str = "X-Content-Type-Options: nosniff\r\n\
Referrer-Policy: no-referrer\r\n\
X-Frame-Options: DENY\r\n";
pub(crate) const PAGE_CSP: &str = "Content-Security-Policy: default-src 'self'; \
img-src 'self' blob: data: https://*.giphy.com; media-src 'self' blob:; \
connect-src 'self' wss: https://api.giphy.com https://*.giphy.com; style-src 'self' 'unsafe-inline'; \
frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n";

pub struct Web {
    server: Arc<Server>,
    /// Jeton de session → client connecté (pour les fichiers).
    tokens: Mutex<HashMap<String, ClientId>>,
    connections: AtomicUsize,
    homes: Mutex<HashMap<IpAddr, usize>>,
    gateways: Gateways,
    /// Pas de certificat reconnu : un détour par la passerelle évite l'avertissement.
    detour: bool,
    /// L'API publique est activée.
    public_api: bool,
}

type Stream = BufReader<tokio_rustls::server::TlsStream<TcpStream>>;

pub fn spawn(
    listener: TcpListener,
    tls: rustls::ServerConfig,
    server: Arc<Server>,
    gateways: Gateways,
    detour: bool,
    public_api: bool,
) {
    let acceptor = TlsAcceptor::from(Arc::new(tls));
    let web = Arc::new(Web {
        server,
        tokens: Mutex::new(HashMap::new()),
        connections: AtomicUsize::new(0),
        homes: Mutex::new(HashMap::new()),
        gateways,
        detour,
        public_api,
    });
    tokio::spawn(async move {
        loop {
            let Ok((tcp, remote)) = listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if web.connections.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
                continue;
            }
            let _ = tcp.set_nodelay(true);
            web.connections.fetch_add(1, Ordering::Relaxed);
            let web = web.clone();
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let mut tcp = tcp;
                let home = visitor::home(remote.ip());
                let local = tcp.local_addr().ok().map(|a| a.ip());
                let crowded = web.arrive(home) > MAX_PER_HOME;
                if (!crowded || web.gateways.trusts(remote.ip().to_canonical(), local).await)
                    && !web.plain_http(&mut tcp, local).await
                    && let Ok(Ok(tls)) =
                        tokio::time::timeout(HEAD_TIMEOUT, acceptor.accept(tcp)).await
                    && let Err(e) = web.clone().handle(BufReader::new(tls), remote).await
                {
                    tracing::debug!(%remote, "web : {e}");
                }
                web.leave(home);
                web.connections.fetch_sub(1, Ordering::Relaxed);
            });
        }
    });
}

struct Request {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 3 <= b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn read_request(stream: &mut (impl AsyncBufRead + Unpin)) -> Result<Option<Request>, String> {
    let mut head = String::new();
    let mut first = true;
    let mut req: Option<Request> = None;
    loop {
        let mut line = String::new();
        let n = (&mut *stream)
            .take((MAX_HEAD - head.len()) as u64 + 1)
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return if first {
                Ok(None)
            } else {
                Err("requête tronquée".into())
            };
        }
        head.push_str(&line);
        if head.len() > MAX_HEAD {
            return Err("en-têtes trop longs".into());
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if first {
            first = false;
            let mut parts = line.split(' ');
            let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
                return Err("requête invalide".into());
            };
            let (path, qs) = target.split_once('?').unwrap_or((target, ""));
            let query = qs
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_string(), percent_decode(v)))
                .collect();
            req = Some(Request {
                method: method.to_string(),
                path: path.to_string(),
                query,
                headers: HashMap::new(),
            });
        } else if line.is_empty() {
            return Ok(req);
        } else if let (Some(r), Some((k, v))) = (req.as_mut(), line.split_once(':')) {
            r.headers
                .insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
}

async fn respond(
    stream: &mut Stream,
    status: &str,
    content_type: &str,
    extra: &str,
    body: &[u8],
) -> Result<(), String> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{SECURITY_HEADERS}{extra}\r\n",
        body.len()
    );
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    for part in body.chunks(64 * 1024) {
        push(stream, part).await?;
    }
    stream.flush().await.map_err(|e| e.to_string())
}

/// Envoie un morceau. Un navigateur qui ne lit plus ne garde pas sa place.
async fn push(stream: &mut Stream, part: &[u8]) -> Result<(), String> {
    match tokio::time::timeout(Duration::from_secs(60), stream.write_all(part)).await {
        Ok(sent) => sent.map_err(|e| e.to_string()),
        Err(_) => Err("envoi interrompu".into()),
    }
}

async fn respond_error(stream: &mut Stream, status: &str, message: &str) -> Result<(), String> {
    respond(
        stream,
        status,
        "text/plain; charset=utf-8",
        "",
        message.as_bytes(),
    )
    .await
}

/// Types affichables directement par le navigateur sans risque de script.
pub(crate) fn inline_safe(mime: &str) -> bool {
    matches!(
        mime,
        "image/png"
            | "image/jpeg"
            | "image/gif"
            | "image/webp"
            | "image/bmp"
            | "video/mp4"
            | "video/webm"
            | "audio/mpeg"
            | "audio/ogg"
            | "audio/wav"
            | "audio/flac"
            | "audio/aac"
    )
}

impl Web {
    /// Une connexion de plus pour ce foyer. Renvoie combien il en a.
    fn arrive(&self, home: IpAddr) -> usize {
        let mut homes = self.homes.lock().unwrap_or_else(|e| e.into_inner());
        let n = homes.entry(home).or_default();
        *n += 1;
        *n
    }

    fn leave(&self, home: IpAddr) {
        let mut homes = self.homes.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = homes.get_mut(&home) {
            *n -= 1;
            if *n == 0 {
                homes.remove(&home);
            }
        }
    }

    /// Lien vers ce serveur par la passerelle, pour un navigateur qui l'ouvre à
    /// l'adresse `host`. Seulement si elle est sur cette machine, dont `local` est
    /// l'adresse (voir `detour.rs`).
    async fn detour(
        &self,
        host: Option<&String>,
        port: u16,
        local: Option<IpAddr>,
    ) -> Option<String> {
        let link = detour::link(host?, port).filter(|_| self.detour)?;
        detour::beside_gateway(local?).await.then_some(link)
    }

    /// Une adresse tapée sans `https://` arrive ici en clair. On répond où aller :
    /// avant tout certificat, donc sans avertissement. `false` : c'est du TLS.
    async fn plain_http(&self, tcp: &mut TcpStream, local: Option<IpAddr>) -> bool {
        let mut first = [0];
        match tokio::time::timeout(HEAD_TIMEOUT, tcp.peek(&mut first)).await {
            Ok(Ok(1)) if first[0].is_ascii_uppercase() => {}
            Ok(Ok(1)) => return false,
            _ => return true,
        }
        let mut stream = BufReader::new(tcp);
        let Ok(Ok(Some(req))) = tokio::time::timeout(HEAD_TIMEOUT, read_request(&mut stream)).await
        else {
            return true;
        };
        let host = req.headers.get("host");
        let page = matches!(req.path.as_str(), "/" | "/index.html");
        let way = self
            .detour(host, 80, local)
            .await
            .filter(|_| page)
            .or_else(|| {
                let safe = |c: char| c.is_ascii_alphanumeric() || ".-_:[]".contains(c);
                let host = host.filter(|h| !h.is_empty() && h.chars().all(safe))?;
                Some(format!("https://{host}/"))
            });
        let answer = match way {
            Some(url) if matches!(req.method.as_str(), "GET" | "HEAD") => {
                format!("302 Found\r\nLocation: {url}\r\nCache-Control: no-store")
            }
            _ => "400 Bad Request".into(),
        };
        let answer = format!(
            "HTTP/1.1 {answer}\r\n{SECURITY_HEADERS}Content-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = tokio::time::timeout(HEAD_TIMEOUT, async {
            stream.write_all(answer.as_bytes()).await?;
            stream.shutdown().await
        })
        .await;
        true
    }

    fn client_for(&self, req: &Request) -> Option<ClientId> {
        let token = req.query.get("t")?;
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(token)
            .copied()
    }

    async fn handle(self: Arc<Self>, mut stream: Stream, remote: SocketAddr) -> Result<(), String> {
        loop {
            let req = match tokio::time::timeout(HEAD_TIMEOUT, read_request(&mut stream)).await {
                Ok(Ok(Some(r))) => r,
                Ok(Ok(None)) | Err(_) => return Ok(()),
                Ok(Err(e)) => {
                    let _ = respond_error(&mut stream, "400 Bad Request", &e).await;
                    return Ok(());
                }
            };
            // Un corps n'est attendu que sur l'envoi de fichier. Ailleurs, on
            // répond et on ferme la connexion.
            let has_body = req
                .headers
                .get("content-length")
                .and_then(|v| v.parse::<u64>().ok())
                .is_some_and(|n| n > 0)
                || req.headers.contains_key("transfer-encoding");
            let is_upload = req.method == "POST" && req.path == "/upload";
            if has_body && !is_upload {
                let _ = respond_error(&mut stream, "400 Bad Request", "corps inattendu").await;
                return Ok(());
            }
            let cache = "Cache-Control: no-cache\r\n";
            match (req.method.as_str(), req.path.as_str()) {
                ("GET", "/") | ("GET", "/index.html") => {
                    let extra = format!("{PAGE_CSP}{cache}");
                    let local = stream.get_ref().get_ref().0.local_addr().ok();
                    let local = local.map(|a| a.ip());
                    let way = self.detour(req.headers.get("host"), 443, local).await;
                    let head = way.map_or_else(String::new, |url| {
                        format!(
                            "<meta name=\"zogmate-detour\" content=\"{url}\">\
                             <script src=\"detour.js\"></script>"
                        )
                    });
                    respond(
                        &mut stream,
                        "200 OK",
                        "text/html; charset=utf-8",
                        &extra,
                        index_page(&head).as_bytes(),
                    )
                    .await?
                }
                // Pour la page de connexion : où l'on arrive. Le nombre de
                // personnes ne se dit pas derrière un mot de passe.
                ("GET", "/info") => {
                    let settings = self.server.settings();
                    let locked = settings.password.as_ref().is_some_and(|p| !p.is_empty());
                    let online = (!locked).then(|| self.server.visible_count());
                    let body = serde_json::json!({
                        "name": settings.name,
                        "password": locked,
                        "online": online,
                    });
                    respond(
                        &mut stream,
                        "200 OK",
                        "application/json; charset=utf-8",
                        "Cache-Control: no-store\r\n",
                        body.to_string().as_bytes(),
                    )
                    .await?
                }
                ("GET", "/ws") => {
                    // Refuse les pages d'autres sites qui tenteraient d'utiliser ce serveur.
                    if let (Some(origin), Some(host)) =
                        (req.headers.get("origin"), req.headers.get("host"))
                        && origin.split("://").nth(1) != Some(host.as_str())
                    {
                        return respond_error(&mut stream, "403 Forbidden", "origine refusée")
                            .await;
                    }
                    let Some((ws, origin)) = self.websocket(stream, req, remote).await? else {
                        return Ok(());
                    };
                    return self.session(ws, origin).await;
                }
                ("GET", zogmate_proto::bots::BOT_PATH) => {
                    let Some((ws, origin)) = self.websocket(stream, req, remote).await? else {
                        return Ok(());
                    };
                    return crate::bots::session(self.server.clone(), ws, origin).await;
                }
                // Après le chemin des bots, qui commence pareil.
                (method, p) if let Some(route) = p.strip_prefix(api::PREFIX) => {
                    let (status, body) = self.api(method, route);
                    let extra = format!("{}Connection: close\r\n", api::HEADERS);
                    respond(&mut stream, status, api::JSON, &extra, &body).await?;
                    // Un site qui se rafraîchit ne garde pas une place prise.
                    return Ok(());
                }
                ("POST", "/upload") => {
                    if !self.upload(&mut stream, &req).await? {
                        // Corps non lu : la connexion ne peut pas être réutilisée.
                        return Ok(());
                    }
                }
                ("GET", p) if p.starts_with("/file/") => self.download(&mut stream, &req).await?,
                ("GET", p) if let Some(f) = asset(p.trim_start_matches('/')) => {
                    respond(&mut stream, "200 OK", f.mime, f.cache, f.body).await?
                }
                _ => respond_error(&mut stream, "404 Not Found", "introuvable").await?,
            }
        }
    }

    /// Répond à une demande faite à l'API : statut et corps en JSON.
    fn api(&self, method: &str, route: &str) -> (&'static str, Vec<u8>) {
        if !self.public_api {
            return ("404 Not Found", api::disabled());
        }
        match (method, route) {
            ("GET", api::SERVER) => match serde_json::to_vec(&self.server.overview()) {
                Ok(body) => ("200 OK", body),
                Err(e) => (
                    "500 Internal Server Error",
                    api::error("internal", &e.to_string()),
                ),
            },
            (_, api::SERVER) => (
                "405 Method Not Allowed",
                api::error("method_not_allowed", "lecture seule : utilise GET"),
            ),
            _ => (
                "404 Not Found",
                api::error("not_found", "cette adresse n'existe pas dans l'API"),
            ),
        }
    }

    /// Renvoie `false` si la connexion doit être fermée.
    async fn upload(&self, stream: &mut Stream, req: &Request) -> Result<bool, String> {
        let Some(id) = self.client_for(req) else {
            respond_error(stream, "403 Forbidden", "session invalide").await?;
            return Ok(false);
        };
        let Some(size) = req
            .headers
            .get("content-length")
            .and_then(|v| v.parse::<u64>().ok())
        else {
            respond_error(stream, "411 Length Required", "taille manquante").await?;
            return Ok(false);
        };
        if let Err(e) = self.server.check_upload(id, size) {
            respond_error(stream, "403 Forbidden", &e).await?;
            return Ok(false);
        }
        let name = req.query.get("name").cloned().unwrap_or_default();
        let mime = req.headers.get("content-type").cloned().unwrap_or_default();
        if let Err(e) = self.server.begin_upload(id, size) {
            respond_error(stream, "429 Too Many Requests", &e).await?;
            return Ok(false);
        }
        let stored = store_upload(&self.server, id, stream, name, size, mime).await;
        self.server.end_upload(id, size);
        match stored {
            Ok(info) => {
                let body = serde_json::to_vec(&info).map_err(|e| e.to_string())?;
                respond(stream, "200 OK", "application/json", "", &body).await?;
                Ok(true)
            }
            Err(e) => {
                let _ = respond_error(stream, "500 Internal Server Error", &e).await;
                Ok(false)
            }
        }
    }

    async fn download(&self, stream: &mut Stream, req: &Request) -> Result<(), String> {
        if self.client_for(req).is_none() {
            return respond_error(stream, "403 Forbidden", "session invalide").await;
        }
        let file_id = &req.path["/file/".len()..];
        let files = &self.server.files_dir;
        let (Some(info), Some((path, _))) = (
            store::read_file_info(files, file_id),
            store::file_paths(files, file_id),
        ) else {
            return respond_error(stream, "404 Not Found", "fichier introuvable").await;
        };
        let Ok(mut file) = tokio::fs::File::open(&path).await else {
            return respond_error(stream, "404 Not Found", "fichier introuvable").await;
        };
        let size = file.metadata().await.map(|m| m.len()).unwrap_or(info.size);
        let inline = inline_safe(&info.mime) && !req.query.contains_key("dl");
        // Nom de fichier encodé (RFC 5987) ; jamais d'affichage direct d'un
        // type capable d'exécuter du script sur l'origine du serveur.
        let encoded: String = info
            .name
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {size}\r\n\
Content-Disposition: {}; filename*=UTF-8''{encoded}\r\n\
Content-Security-Policy: default-src 'none'; sandbox\r\n\
Cache-Control: private, max-age=3600\r\n{SECURITY_HEADERS}\r\n",
            if inline {
                info.mime.as_str()
            } else {
                "application/octet-stream"
            },
            if inline { "inline" } else { "attachment" },
        );
        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut left = size;
        while left > 0 {
            let want = buf.len().min(left as usize);
            let n = file
                .read(&mut buf[..want])
                .await
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("fichier tronqué".into());
            }
            self.server.pace_file(n).await;
            push(stream, &buf[..n]).await?;
            left -= n as u64;
        }
        stream.flush().await.map_err(|e| e.to_string())
    }

    /// Passe la connexion en WebSocket. `None` : ce n'en était pas une demande,
    /// et on l'a dit.
    async fn websocket(
        &self,
        mut stream: Stream,
        req: Request,
        remote: SocketAddr,
    ) -> Result<Option<(WebSocketStream<Stream>, Origin)>, String> {
        let is_upgrade = req
            .headers
            .get("upgrade")
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
        let Some(key) = req.headers.get("sec-websocket-key").filter(|_| is_upgrade) else {
            respond_error(&mut stream, "400 Bad Request", "WebSocket attendu").await?;
            return Ok(None);
        };
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
Sec-WebSocket-Accept: {}\r\n\r\n",
            derive_accept_key(key.as_bytes())
        );
        stream
            .write_all(head.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        stream.flush().await.map_err(|e| e.to_string())?;
        let config = WebSocketConfig::default()
            .max_message_size(Some(64 * 1024))
            .max_frame_size(Some(64 * 1024));
        let ws = WebSocketStream::from_raw_socket(stream, Role::Server, Some(config)).await;
        let local = ws.get_ref().get_ref().get_ref().0.local_addr();
        let claimed = req.headers.get(&visitor::HEADER.to_ascii_lowercase());
        let origin = self
            .gateways
            .origin(
                remote.ip(),
                local.ok().map(|a| a.ip()),
                claimed.map(String::as_str),
            )
            .await;
        Ok(Some((ws, origin)))
    }

    async fn session(
        self: Arc<Self>,
        mut ws: WebSocketStream<Stream>,
        origin: Origin,
    ) -> Result<(), String> {
        #[derive(Deserialize)]
        struct Hello {
            nickname: String,
            password: Option<String>,
            secret: String,
        }
        let first = tokio::time::timeout(Duration::from_secs(15), ws.next())
            .await
            .map_err(|_| "délai de connexion dépassé")?;
        let Some(Ok(Message::Text(text))) = first else {
            return Err("premier message inattendu".into());
        };
        let hello: Hello = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let secret_ok = (32..=128).contains(&hello.secret.len())
            && hello.secret.bytes().all(|b| b.is_ascii_alphanumeric());

        let server = &self.server;
        let rejection = if !secret_ok {
            Some("identité du navigateur invalide".to_string())
        } else if let Err(locked) = server.password_gate(origin.ip) {
            Some(locked)
        } else if !server.password_ok(hello.password.as_deref()) {
            server.note_password(origin.ip, false);
            tokio::time::sleep(Duration::from_millis(800)).await;
            Some("mot de passe incorrect".to_string())
        } else {
            server.note_password(origin.ip, true);
            None
        };
        let identity: String = Sha256::digest(format!("zogmate-web:{}", hello.secret))
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();

        let (tx, mut rx) = mpsc::channel::<ServerMsg>(CLIENT_QUEUE);
        let (bin_tx, mut bin_rx) = mpsc::channel::<Bytes>(WEB_QUEUE);
        let (close_tx, mut close_rx) = watch::channel::<Option<String>>(None);
        let ip = origin.ip;
        let link = Link::Web(WebLink {
            origin,
            bin: bin_tx,
            close: close_tx,
        });
        let registered = match rejection {
            Some(r) => Err(r),
            None => server.register(
                &hello.nickname,
                identity.clone(),
                link,
                tx,
                zogmate_proto::PROTOCOL_VERSION,
            ),
        };
        let (id, greetings) = match registered {
            Ok(v) => v,
            Err(reason) => {
                let _ = send_json(&mut ws, &ServerMsg::Rejected { reason }).await;
                let _ = ws.close(None).await;
                return Ok(());
            }
        };
        let token = store::random_hex(16);
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(token.clone(), id);
        tracing::info!(%ip, id, nick = %server.nickname(id), client = "navigateur", "connexion");

        let result: Result<&str, String> = async {
            let session =
                serde_json::json!({ "Session": { "token": token, "identity": identity } });
            send_timed(&mut ws, Message::text(session.to_string())).await?;
            for g in &greetings {
                send_json(&mut ws, g).await?;
            }
            let mut idle = tokio::time::interval(Duration::from_secs(20));
            let mut last_seen = tokio::time::Instant::now();
            // Partage d'écran de ce navigateur.
            let (ctrl_tx, mut ctrl_rx) = mpsc::channel::<StreamResponse>(16);
            let mut sharing: Option<u64> = None;
            let mut picture = BytesMut::new();
            loop {
                tokio::select! {
                    msg = rx.recv() => {
                        let Some(msg) = msg else { return Ok("déconnexion") };
                        send_json(&mut ws, &msg).await?;
                    }
                    bin = bin_rx.recv() => {
                        let Some(bin) = bin else { return Ok("déconnexion") };
                        send_timed(&mut ws, Message::binary(bin)).await?;
                    }
                    Some(ask) = ctrl_rx.recv() => {
                        let order = match ask {
                            StreamResponse::KeyframeRequest => SHARE_KEY,
                            StreamResponse::H264(true) => SHARE_H264,
                            StreamResponse::H264(false) => SHARE_JPEG,
                            _ => continue,
                        };
                        send_share(&mut ws, order).await?;
                    }
                    _ = close_rx.changed() => {
                        let reason = close_rx.borrow().clone().unwrap_or_default();
                        let _ = send_json(&mut ws, &ServerMsg::Rejected { reason }).await;
                        return Ok("déconnexion");
                    }
                    _ = idle.tick() => {
                        if last_seen.elapsed() > Duration::from_secs(90) {
                            return Ok("connexion perdue");
                        }
                        // Le navigateur répond de lui-même à ce signal, même
                        // quand l'onglet est en arrière-plan et que ses
                        // minuteries sont ralenties : la connexion reste en vie.
                        send_timed(&mut ws, Message::Ping(Default::default())).await?;
                    }
                    incoming = ws.next() => {
                        last_seen = tokio::time::Instant::now();
                        match incoming {
                            Some(Ok(Message::Text(text))) => {
                                if text.len() > MAX_CLIENT_FRAME {
                                    return Err("message trop long".into());
                                }
                                let msg: ClientMsg = serde_json::from_str(&text)
                                    .map_err(|e| format!("message invalide : {e}"))?;
                                if let Err(message) = dispatch(server, id, msg) {
                                    server.reply(id, ServerMsg::Error { message });
                                }
                            }
                            Some(Ok(Message::Binary(data))) => match data[..] {
                                [WEB_VOICE, ..] => server.relay_voice(id, &data[1..]),
                                // Une image arrive en morceaux ; le dernier est marqué.
                                [WEB_SCREEN, last, ..] => {
                                    let Some(generation) = sharing else { continue };
                                    if picture.len() + data.len() > MAX_WEB_PICTURE {
                                        return Err("image trop grande".into());
                                    }
                                    picture.extend_from_slice(&data[2..]);
                                    if last != 0 {
                                        let frame = picture.split().freeze();
                                        if let Some(key) = screen_frame_key(&frame) {
                                            server.screen_frame(id, generation, frame, key);
                                        }
                                    }
                                }
                                [WEB_SHARE, SHARE_HELLO] => {
                                    server.hear_shares(id);
                                    send_share(&mut ws, SHARE_HELLO).await?;
                                }
                                [WEB_SHARE, SHARE_START] | [WEB_SHARE, SHARE_START_TO, _, _, _, _, _] => {
                                    picture.clear();
                                    let reach = share_reach(&data);
                                    match server.start_share(id, reach, ctrl_tx.clone()) {
                                        Ok(generation) => {
                                            sharing = Some(generation);
                                            send_share(&mut ws, SHARE_START).await?;
                                        }
                                        Err(message) => {
                                            server.reply(id, ServerMsg::Error { message });
                                            send_share(&mut ws, SHARE_STOP).await?;
                                        }
                                    }
                                }
                                [WEB_SHARE, SHARE_STOP] => {
                                    if let Some(generation) = sharing.take() {
                                        server.stop_share(id, generation);
                                    }
                                }
                                _ => {}
                            },
                            Some(Ok(Message::Close(_))) | None => return Ok("déconnexion"),
                            Some(Ok(_)) => {}
                            Some(Err(_)) => return Ok("connexion perdue"),
                        }
                    }
                }
            }
        }
        .await;

        let reason = match &result {
            Ok(r) => r,
            Err(e) => {
                tracing::debug!(id, "web : {e}");
                "connexion perdue"
            }
        };
        tracing::info!(%ip, id, "{reason}");
        self.tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&token);
        server.unregister(id, reason);
        let _ = tokio::time::timeout(Duration::from_secs(2), ws.close(None)).await;
        Ok(())
    }
}

/// À qui montrer un partage, dans une demande `SHARE_START_TO`.
fn share_reach(order: &[u8]) -> Option<(Reach, ChannelId)> {
    let [WEB_SHARE, SHARE_START_TO, all, channel @ ..] = order else {
        return None;
    };
    let reach = if *all == 1 {
        Reach::Server
    } else {
        Reach::Channel
    };
    Some((reach, u32::from_le_bytes(channel.try_into().ok()?)))
}

async fn send_share(ws: &mut WebSocketStream<Stream>, order: u8) -> Result<(), String> {
    send_timed(ws, Message::binary(vec![WEB_SHARE, order])).await
}

/// Envoi borné dans le temps : un navigateur qui ne lit plus est déconnecté
/// au lieu de bloquer sa session indéfiniment.
async fn send_timed(ws: &mut WebSocketStream<Stream>, msg: Message) -> Result<(), String> {
    match tokio::time::timeout(Duration::from_secs(20), ws.send(msg)).await {
        Ok(r) => r.map_err(|e| e.to_string()),
        Err(_) => Err("navigateur trop lent".into()),
    }
}

async fn send_json(ws: &mut WebSocketStream<Stream>, msg: &ServerMsg) -> Result<(), String> {
    let text = serde_json::to_string(msg).map_err(|e| e.to_string())?;
    send_timed(ws, Message::text(text)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque texte de la page passé à `tr` a sa traduction dans `lang.js`.
    #[test]
    fn the_page_is_fully_translated() {
        let keys: std::collections::HashSet<String> = LANG_JS
            .split("const EN_DYN")
            .next()
            .unwrap()
            .lines()
            .filter_map(|l| l.trim().strip_suffix(','))
            .filter_map(|l| serde_json::from_str::<[String; 2]>(l).ok())
            .map(|[fr, _]| fr)
            .collect();
        assert!(keys.len() > 800);
        let mut missing = Vec::new();
        for source in [
            APP_JS, CHECK_JS, CLIP_JS, DESK_JS, LOBBY_JS, TOUR_JS, KEEP_JS, BELL_JS, MOTION_JS,
            GAMES_JS, POKER_JS, CHEERS_JS, TOSSES_JS, CHORES_JS, REFUGE_JS, MURMUR_JS, VILLAGE_JS,
            WOLVES_JS,
        ] {
            let mut rest = source;
            while let Some(at) = rest.find("tr") {
                let before = rest[..at].chars().next_back();
                rest = &rest[at + 2..];
                if before.is_some_and(|c| c.is_alphanumeric() || "_$.".contains(c)) {
                    continue;
                }
                let text = rest.strip_prefix('(').unwrap_or(rest);
                let Some(quote) = text.chars().next().filter(|c| "'\"`".contains(*c)) else {
                    continue;
                };
                if (quote == '`') != (text.len() == rest.len()) {
                    continue;
                }
                if let Some(key) = key_of(&text[1..], quote)
                    && !keys.contains(&key)
                {
                    missing.push(key);
                }
            }
        }
        assert!(missing.is_empty(), "sans traduction : {missing:#?}");
    }

    /// Les scripts de la page partagent leurs noms : le même deux fois, et le second
    /// fichier ne se charge pas.
    #[test]
    fn scripts_do_not_clash() {
        let mut seen = std::collections::HashMap::new();
        for (file, source) in [
            ("lang", LANG_JS),
            ("app", APP_JS),
            ("check", CHECK_JS),
            ("clip", CLIP_JS),
            ("desk", DESK_JS),
            ("accessoires", WARDROBE_JS),
            ("skin", SKIN_JS),
            ("sparks", SPARKS_JS),
            ("lobby", LOBBY_JS),
            ("scene", SCENE_JS),
            ("styles", STYLES_JS),
            ("tosses", TOSSES_JS),
            ("decor", DECOR_JS),
            ("tour", TOUR_JS),
            ("keep", KEEP_JS),
            ("bell", BELL_JS),
            ("motion", MOTION_JS),
            ("games", GAMES_JS),
            ("poker", POKER_JS),
            ("cheers", CHEERS_JS),
            ("chores", CHORES_JS),
            ("refuge", REFUGE_JS),
            ("murmur", MURMUR_JS),
            ("village", VILLAGE_JS),
            ("wolves", WOLVES_JS),
        ] {
            for line in source.lines() {
                let line = line.strip_prefix("async ").unwrap_or(line);
                let named = ["const ", "let ", "function ", "class "];
                let Some(rest) = named.iter().find_map(|k| line.strip_prefix(k)) else {
                    continue;
                };
                let end = rest.find(|c: char| !c.is_alphanumeric() && !"_$".contains(c));
                let name = &rest[..end.unwrap_or(rest.len())];
                if let Some(other) = seen.insert(name, file).filter(|_| !name.is_empty()) {
                    panic!("« {name} » est dans {other}.js et dans {file}.js");
                }
            }
        }
    }

    /// La clé d'un texte : chaque `${…}` y devient `{}`.
    fn key_of(text: &str, quote: char) -> Option<String> {
        let mut key = String::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c == quote {
                return Some(key);
            } else if c == '\\' {
                key.push(match chars.next()? {
                    'n' => '\n',
                    c => c,
                });
            } else if quote == '`' && c == '$' && chars.peek() == Some(&'{') {
                key.push_str("{}");
                let mut depth = 0;
                for c in chars.by_ref() {
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    if depth == 0 {
                        break;
                    }
                }
            } else {
                key.push(c);
            }
        }
        None
    }

    #[test]
    fn decodes_percent_encoding() {
        assert_eq!(
            percent_decode("photo%20de%20vacances.png"),
            "photo de vacances.png"
        );
        assert_eq!(percent_decode("%C3%A9t%C3%A9+2026"), "été 2026");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }
}

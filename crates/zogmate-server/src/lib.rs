//! Serveur vocal Zogmate (bibliothèque : utilisée par l'exécutable et les tests).

pub mod alias;
pub mod api;
pub mod backup;
pub mod badge;
mod bots;
pub mod census;
pub mod chimes;
pub mod config;
mod conn;
pub mod detour;
pub mod direct;
mod door;
pub mod games;
pub mod gateway;
pub mod host;
pub mod limits;
pub mod link;
pub mod mailbox;
pub mod names;
pub mod scenes;
pub mod state;
pub mod store;
pub mod tls;
mod twitch;
pub mod upnp;
pub mod visitor;
pub mod voices;
mod web;

use anyhow::{Context, Result};
use state::Server;
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

pub struct Running {
    pub endpoint: quinn::Endpoint,
    pub server: Arc<Server>,
    pub addr: SocketAddr,
    pub fingerprint: String,
    /// Port TCP du client web, s'il est actif.
    pub web_port: Option<u16>,
    /// Le client web utilise un certificat reconnu (pas d'avertissement).
    pub web_trusted_cert: bool,
}

/// Ouvre un port libre en UDP et en TCP. `open` ouvre l'UDP sur le port demandé (0 :
/// au choix du système). Si son numéro est pris en TCP, c'est le TCP qui choisit :
/// Windows réserve des centaines de ports TCP à la suite, et l'UDP les donne un à un.
/// L'inverse arrive aussi : des ports voisins tous refusés en UDP, alors que le TCP les
/// donne à la suite. Après quelques essais, on tire donc au hasard, loin de là.
/// Si rien ne va, on garde le premier : la voix passe avant le client web.
fn open_on_both<T>(
    mut open: impl FnMut(u16) -> Result<(T, SocketAddr)>,
) -> Result<(T, SocketAddr, Option<std::net::TcpListener>)> {
    let (first, addr) = open(0)?;
    if let Ok(listener) = std::net::TcpListener::bind(addr) {
        return Ok((first, addr, Some(listener)));
    }
    // Les ports écartés restent ouverts, pour que le système en donne d'autres.
    let mut refused = Vec::new();
    for attempt in 0..40 {
        let wanted = if attempt < 8 { 0 } else { random_port() };
        let Ok(listener) = std::net::TcpListener::bind((addr.ip(), wanted)) else {
            continue;
        };
        let port = listener.local_addr()?.port();
        match open(port) {
            Ok((socket, addr)) if addr.port() == port => {
                return Ok((socket, addr, Some(listener)));
            }
            _ => refused.push(listener),
        }
    }
    Ok((first, addr, None))
}

/// Un port au hasard, hors de ceux des services connus. 0 si l'aléa manque : au choix
/// du système.
fn random_port() -> u16 {
    let mut raw = [0; 2];
    match getrandom::fill(&mut raw) {
        Ok(()) => 20_000 + u16::from_le_bytes(raw) % 45_000,
        Err(_) => 0,
    }
}

/// Démarre le serveur et renvoie immédiatement (les connexions sont traitées
/// en tâches de fond).
pub fn start(cfg: &config::Config, data_dir: &Path) -> Result<Running> {
    start_on(cfg, data_dir, None)
}

/// Comme [`start`], sur une prise UDP déjà ouverte s'il y en a une.
fn start_on(
    cfg: &config::Config,
    data_dir: &Path,
    socket: Option<Arc<dyn quinn::AsyncUdpSocket>>,
) -> Result<Running> {
    let (cert, key) = tls::load_or_generate(data_dir)?;
    let fingerprint = zogmate_proto::fingerprint(&cert);
    let server = Arc::new(Server::new(cfg, data_dir)?);
    let open = |port: u16| -> Result<(quinn::Endpoint, SocketAddr)> {
        let config = tls::server_config(cert.clone(), key.clone_key())?;
        if let Some(socket) = &socket {
            let endpoint = quinn::Endpoint::new_with_abstract_socket(
                quinn::EndpointConfig::default(),
                Some(config),
                socket.clone(),
                Arc::new(quinn::TokioRuntime),
            )?;
            let addr = endpoint.local_addr()?;
            return Ok((endpoint, addr));
        }
        let bind = SocketAddr::new(cfg.bind.ip(), port);
        let endpoint = quinn::Endpoint::server(config, bind).with_context(|| {
            format!(
                "impossible d'écouter sur {} (un autre serveur Zogmate tourne déjà ?)",
                bind
            )
        })?;
        let addr = endpoint.local_addr()?;
        Ok((endpoint, addr))
    };
    // Port laissé au choix du système : la voix (UDP) et le client web (TCP)
    // partagent le même numéro, qui doit donc être libre des deux côtés.
    let shared = cfg.web && cfg.web_port == 0 && cfg.bind.port() == 0;
    let (endpoint, addr, mut web_listener) = if shared {
        open_on_both(open)?
    } else {
        let (endpoint, addr) = open(cfg.bind.port())?;
        (endpoint, addr, None)
    };
    {
        let endpoint = endpoint.clone();
        let server = server.clone();
        let door = Arc::new(door::Door::default());
        tokio::spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                // Sans preuve possible, l'adresse vaut comme prouvée.
                let proven = incoming.remote_address_validated() || !incoming.may_retry();
                let from = incoming.remote_address().ip();
                let pending = match door.knock(from, proven, std::time::Instant::now()) {
                    door::Answer::Enter(pending) => pending,
                    door::Answer::Prove => {
                        let _ = incoming.retry();
                        continue;
                    }
                    door::Answer::Refuse => {
                        incoming.refuse();
                        continue;
                    }
                };
                let server = server.clone();
                tokio::spawn(async move {
                    let remote = incoming.remote_address();
                    if let Err(e) = conn::handle_connection(server, incoming, pending).await {
                        tracing::debug!(%remote, "connexion terminée : {e:#}");
                    }
                });
            }
        });
    }
    {
        // Personnes inactives : une vérification de temps en temps suffit.
        let server = Arc::downgrade(&server);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(15));
            loop {
                tick.tick().await;
                match server.upgrade() {
                    Some(server) => server.sweep_idle(),
                    None => return,
                }
            }
        });
    }
    {
        // Messages éphémères : effacés à la seconde près.
        let server = Arc::downgrade(&server);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(1));
            loop {
                tick.tick().await;
                match server.upgrade() {
                    Some(server) => {
                        server.erase_expired();
                        server.end_channel_bans();
                        server.announce_events();
                    }
                    None => return,
                }
            }
        });
    }
    {
        // Les parties en cours : leurs tours et leurs minuteurs.
        let server = Arc::downgrade(&server);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(150));
            loop {
                tick.tick().await;
                match server.upgrade() {
                    Some(server) => server.games_tick(),
                    None => return,
                }
            }
        });
    }
    {
        // Les pas de ceux qui se promènent au refuge.
        let server = Arc::downgrade(&server);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_millis(80));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                match server.upgrade() {
                    Some(server) => server.games_steps(),
                    None => return,
                }
            }
        });
    }
    {
        // Sauvegarde du jour, puis fichiers qui ne servent plus.
        let keep = cfg.backups;
        let data_dir = data_dir.to_path_buf();
        let server = Arc::downgrade(&server);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                tick.tick().await;
                let Some(server) = server.upgrade() else {
                    return;
                };
                let data_dir = data_dir.clone();
                let work = move || {
                    server.back_up(&data_dir, keep);
                    server.sweep_files();
                };
                let _ = tokio::task::spawn_blocking(work).await;
            }
        });
    }
    if cfg.twitch_lookup {
        tokio::spawn(twitch::watch(Arc::downgrade(&server)));
    }
    let mut web_port = None;
    let web_trusted_cert = cfg.web_cert.is_some();
    if cfg.web {
        let pem = match (&cfg.web_cert, &cfg.web_key) {
            (Some(c), Some(k)) => Some((Path::new(c), Path::new(k))),
            (None, None) => None,
            _ => anyhow::bail!("web_cert et web_key doivent être renseignés ensemble"),
        };
        let tls = tls::web_config(cert, key, pem)?;
        let port = if cfg.web_port == 0 {
            addr.port()
        } else {
            cfg.web_port
        };
        let bind = SocketAddr::new(cfg.bind.ip(), port);
        // Le client web est un plus : s'il ne peut pas démarrer, la voix fonctionne quand même.
        let listener = match web_listener.take() {
            Some(l) => Ok(l),
            None => std::net::TcpListener::bind(bind),
        };
        match listener.and_then(|l| {
            l.set_nonblocking(true)?;
            tokio::net::TcpListener::from_std(l)
        }) {
            Ok(listener) => {
                web_port = Some(port);
                server
                    .web_port
                    .store(port, std::sync::atomic::Ordering::Relaxed);
                let gateways = visitor::Gateways::new(&cfg.trusted_gateways);
                // Un certificat reconnu se passe de détour.
                let detour = !web_trusted_cert;
                let public_api = cfg.api.public;
                web::spawn(listener, tls, server.clone(), gateways, detour, public_api);
            }
            Err(e) => tracing::warn!("client web désactivé : port TCP {port} indisponible ({e})"),
        }
    }
    Ok(Running {
        endpoint,
        server,
        addr,
        fingerprint,
        web_port,
        web_trusted_cert,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_taken_in_tcp_is_skipped() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let taken = (taken.local_addr().unwrap(), taken);
        let mut asked = vec![];
        let (_, addr, listener) = open_on_both(|port| {
            asked.push(port);
            // L'UDP donne d'abord un port pris en TCP, puis échoue une fois.
            match asked.len() {
                1 => return Ok((None, taken.0)),
                2 => anyhow::bail!("pris en UDP"),
                _ => {}
            }
            let udp = std::net::UdpSocket::bind(("127.0.0.1", port))?;
            let addr = udp.local_addr()?;
            Ok((Some(udp), addr))
        })
        .unwrap();
        assert!(asked.len() >= 3 && asked[0] == 0);
        assert_eq!(asked.last(), Some(&addr.port()));
        assert_ne!(addr, taken.0);
        assert_eq!(listener.unwrap().local_addr().unwrap(), addr);

        // Aucun port libre des deux côtés : la voix démarre quand même.
        let (_, addr, listener) = open_on_both(|_| Ok(((), taken.0))).unwrap();
        assert_eq!(addr, taken.0);
        assert!(listener.is_none());
    }

    /// Windows donne les ports TCP à la suite, et toute une plage peut être refusée en
    /// UDP : on finit par chercher ailleurs.
    #[test]
    fn a_range_refused_in_udp_is_left() {
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let first = taken.local_addr().unwrap();
        let mut asked = 0;
        let (_, addr, listener) = open_on_both(|port| {
            asked += 1;
            match asked {
                1 => return Ok((None, first)),
                2..=16 => anyhow::bail!("plage réservée"),
                _ => {}
            }
            let udp = std::net::UdpSocket::bind(("127.0.0.1", port))?;
            let addr = udp.local_addr()?;
            Ok((Some(udp), addr))
        })
        .unwrap();
        assert!(addr.port() >= 20_000);
        assert_eq!(listener.unwrap().local_addr().unwrap(), addr);
    }
}

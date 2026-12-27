//! Serveur vocal Zogmate (bibliothèque : utilisée par l'exécutable et les tests).

pub mod backup;
pub mod config;
mod conn;
pub mod games;
pub mod gateway;
pub mod host;
pub mod link;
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

/// Démarre le serveur et renvoie immédiatement (les connexions sont traitées
/// en tâches de fond).
pub fn start(cfg: &config::Config, data_dir: &Path) -> Result<Running> {
    let (cert, key) = tls::load_or_generate(data_dir)?;
    let fingerprint = zogmate_proto::fingerprint(&cert);
    let server = Arc::new(Server::new(cfg, data_dir)?);
    let endpoint =
        quinn::Endpoint::server(tls::server_config(cert.clone(), key.clone_key())?, cfg.bind)
            .with_context(|| {
                format!(
                    "impossible d'écouter sur {} (un autre serveur Zogmate tourne déjà ?)",
                    cfg.bind
                )
            })?;
    let addr = endpoint.local_addr()?;
    {
        let endpoint = endpoint.clone();
        let server = server.clone();
        tokio::spawn(async move {
            while let Some(incoming) = endpoint.accept().await {
                let server = server.clone();
                tokio::spawn(async move {
                    let remote = incoming.remote_address();
                    if let Err(e) = conn::handle_connection(server, incoming).await {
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
        match std::net::TcpListener::bind(bind).and_then(|l| {
            l.set_nonblocking(true)?;
            tokio::net::TcpListener::from_std(l)
        }) {
            Ok(listener) => {
                web_port = Some(port);
                server
                    .web_port
                    .store(port, std::sync::atomic::Ordering::Relaxed);
                let gateways = visitor::Gateways::new(&cfg.trusted_gateways);
                web::spawn(listener, tls, server.clone(), gateways);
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

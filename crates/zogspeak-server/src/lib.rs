//! Serveur vocal ZOGSPEAK (bibliothèque : utilisée par l'exécutable et les tests).

pub mod config;
mod conn;
pub mod state;
pub mod store;
pub mod tls;
pub mod upnp;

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
}

/// Démarre le serveur et renvoie immédiatement (les connexions sont traitées
/// en tâches de fond).
pub fn start(cfg: &config::Config, data_dir: &Path) -> Result<Running> {
    let (cert, key) = tls::load_or_generate(data_dir)?;
    let fingerprint = zogspeak_proto::fingerprint(&cert);
    let server = Arc::new(Server::new(cfg, data_dir)?);
    let endpoint =
        quinn::Endpoint::server(tls::server_config(cert, key)?, cfg.bind).with_context(|| {
            format!(
                "impossible d'écouter sur {} (un autre serveur ZOGSPEAK tourne déjà ?)",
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
    Ok(Running {
        endpoint,
        server,
        addr,
        fingerprint,
    })
}

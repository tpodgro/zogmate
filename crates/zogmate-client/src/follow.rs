//! Écoute le registre des Sparks : une connexion WebSocket reste ouverte, et il
//! prévient dès que mon compte change (voir `zogmate_registre::follow`).
//!
//! Sans elle (réseau coupé, registre d'avant la 0.31.0), rien n'est perdu : le
//! solde se met à jour avec les autres demandes, et on réessaie de plus en plus
//! rarement.

use crate::net;
use anyhow::{Context, Result, bail};
use futures_util::{SinkExt, StreamExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{Connector, connect_async_tls_with_config};
use zogmate_registre::signed::{Action, Request};

const CONNECT: Duration = Duration::from_secs(20);
/// Le registre donne un signe de vie toutes les vingt-cinq secondes.
const SILENCE: Duration = Duration::from_secs(70);
const RETRY: Duration = Duration::from_secs(4);
/// Pas plus : pendant ce temps, un don reçu ne se voit pas.
const RETRY_MAX: Duration = Duration::from_secs(60);

/// La connexion se ferme quand il disparaît.
pub struct Follow {
    news: mpsc::Receiver<()>,
    _open: oneshot::Sender<()>,
}

impl Follow {
    /// `url` : celle des demandes, en `/sparks/v1`. `home` : dossier de l'identité.
    /// `wake` : appelé à chaque nouvelle.
    pub fn start(url: &str, home: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        let url = address(url);
        let (tx, news) = mpsc::channel();
        let (open, closed) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let runtime = match runtime {
                Ok(runtime) => runtime,
                Err(e) => return tracing::warn!("suivi des Sparks : {e}"),
            };
            let tell = move || {
                let _ = tx.send(());
                wake();
            };
            runtime.block_on(async {
                tokio::select! {
                    _ = closed => {}
                    _ = stay(&url, &home, &tell) => {}
                }
            });
            // Une recherche de nom en cours ne retient pas ce fil.
            runtime.shutdown_background();
        });
        Self { news, _open: open }
    }

    /// Mon compte a-t-il changé depuis la dernière fois ?
    pub fn changed(&self) -> bool {
        self.news.try_iter().count() > 0
    }
}

/// `https://…/sparks/v1` devient `wss://…/sparks/flux`.
fn address(url: &str) -> String {
    let base = url.strip_suffix("/sparks/v1").unwrap_or(url);
    let base = base.replacen("http", "ws", 1);
    format!("{base}{}", zogmate_registre::follow::PATH)
}

/// Reste connecté, et revient après chaque coupure.
async fn stay(url: &str, home: &Path, tell: &impl Fn()) {
    let (mut ahead, mut wait) = (0, RETRY);
    loop {
        let mut followed = false;
        let hear = || {
            followed = true;
            tell();
        };
        if let Err(e) = listen(url, home, &mut ahead, hear).await {
            tracing::debug!("suivi des Sparks : {e:#}");
        }
        if followed {
            wait = RETRY;
        }
        // Après un redémarrage du registre, tout le monde ne revient pas à la
        // même seconde.
        let mut dice = [0u8];
        let _ = getrandom::fill(&mut dice);
        tokio::time::sleep(wait.mul_f32(1.0 + f32::from(dice[0]) / 255.0)).await;
        wait = (wait * 2).min(RETRY_MAX);
    }
}

/// Les autorités du web, comme pour les demandes. Le chiffrement est nommé : deux
/// sont compilés, et rustls refuse de choisir.
fn tls() -> Result<Arc<rustls::ClientConfig>> {
    let ring = net::crypto_provider();
    let roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    let config = rustls::ClientConfig::builder_with_provider(ring)
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    Ok(Arc::new(config))
}

/// Une connexion, jusqu'à ce qu'elle tombe. `hear` est aussi appelé au début : le
/// compte a pu changer pendant la coupure.
async fn listen(url: &str, home: &Path, ahead: &mut i64, mut hear: impl FnMut()) -> Result<()> {
    // Une deuxième fois si mon horloge n'est pas à l'heure.
    for _ in 0..2 {
        let tls = Some(Connector::Rustls(tls()?));
        let connecting = connect_async_tls_with_config(url, None, true, tls);
        let (mut ws, _) = timeout(CONNECT, connecting).await.context("délai")??;
        let (cert, key) = net::load_or_create_identity(home)?;
        let now = zogmate_registre::now();
        let time = now.saturating_add_signed(*ahead);
        let hello = Request::sign(cert.as_ref(), key.secret_der(), time, Action::Follow)?;
        ws.send(Message::text(serde_json::to_string(&hello)?))
            .await?;
        loop {
            let message = timeout(SILENCE, ws.next()).await.context("silence")?;
            let text = match message.context("connexion fermée")?? {
                Message::Text(text) => text,
                Message::Close(_) => bail!("connexion fermée"),
                // Le signe de vie : la réponse part toute seule.
                _ => continue,
            };
            let said: serde_json::Value = serde_json::from_str(&text)?;
            match (said["error"].as_str(), said["time"].as_u64()) {
                (Some("clock"), Some(theirs)) => {
                    *ahead = theirs as i64 - now as i64;
                    break;
                }
                (Some(error), _) => bail!("refusé : {error}"),
                (None, _) => hear(),
            }
        }
    }
    bail!("horloge")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_next_to_the_requests() {
        let url = address("https://api.zogmate.com/sparks/v1");
        assert_eq!(url, "wss://api.zogmate.com/sparks/flux");
        let url = address("http://127.0.0.1:8788/sparks/v1");
        assert_eq!(url, "ws://127.0.0.1:8788/sparks/flux");
    }

    /// Le chiffrement se prépare sans faire tomber le fil, et un faux registre est
    /// refusé.
    #[tokio::test]
    async fn a_line_without_a_certificate_is_refused() {
        let fake = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = fake.local_addr().unwrap();
        tokio::spawn(async move { while fake.accept().await.is_ok() {} });
        let home = std::env::temp_dir();
        let url = format!("wss://{at}/sparks/flux");
        let heard = || panic!("rien à entendre");
        assert!(listen(&url, &home, &mut 0, heard).await.is_err());
    }
}

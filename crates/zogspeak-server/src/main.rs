//! Serveur vocal ZOGSPEAK.

mod config;
mod state;
mod tls;

use anyhow::{Context, Result};
use clap::Parser;
use state::{CLIENT_QUEUE, Server};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing_subscriber::EnvFilter;
use zogspeak_proto::{ClientId, ClientMsg, PROTOCOL_VERSION, ServerMsg, read_msg, write_msg};

#[derive(Parser, Debug)]
#[command(name = "zogspeak-server", version, about = "Serveur vocal ZOGSPEAK")]
struct Args {
    /// Fichier de configuration (créé s'il n'existe pas).
    #[arg(short, long, default_value = "zogspeak-server.toml")]
    config: PathBuf,
    /// Remplace l'adresse d'écoute de la config (ex. 0.0.0.0:9987).
    #[arg(short, long)]
    bind: Option<std::net::SocketAddr>,
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    // Deux threads suffisent largement : le relais voix est très peu coûteux.
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(run(Args::parse()))
}

async fn run(args: Args) -> Result<()> {
    let mut cfg = config::Config::load_or_create(&args.config)?;
    if let Some(b) = args.bind {
        cfg.bind = b;
    }
    let (cert, key) = tls::load_or_generate(cfg.data_dir.as_ref())?;
    let fp = zogspeak_proto::fingerprint(&cert);
    let endpoint = quinn::Endpoint::server(tls::server_config(cert, key)?, cfg.bind)
        .with_context(|| format!("impossible d'écouter sur {}", cfg.bind))?;
    let server = Arc::new(Server::new(&cfg)?);

    tracing::info!(
        "« {} » à l'écoute sur udp://{}",
        cfg.name,
        endpoint.local_addr()?
    );
    tracing::info!("empreinte du certificat : {fp}");

    loop {
        tokio::select! {
            incoming = endpoint.accept() => {
                let Some(incoming) = incoming else { break };
                let server = server.clone();
                tokio::spawn(async move {
                    let remote = incoming.remote_address();
                    if let Err(e) = handle_connection(server, incoming).await {
                        tracing::debug!(%remote, "connexion terminée : {e:#}");
                    }
                });
            }
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("arrêt demandé");
                break;
            }
        }
    }
    endpoint.close(0u32.into(), b"arret du serveur");
    endpoint.wait_idle().await;
    Ok(())
}

async fn handle_connection(server: Arc<Server>, incoming: quinn::Incoming) -> Result<()> {
    let conn = incoming.await?;
    let remote = conn.remote_address();

    // Le client doit ouvrir le flux de contrôle et dire bonjour rapidement.
    let (mut send, mut recv) = tokio::time::timeout(Duration::from_secs(10), conn.accept_bi())
        .await
        .context("délai de poignée de main dépassé")??;
    let hello: ClientMsg = tokio::time::timeout(Duration::from_secs(10), read_msg(&mut recv))
        .await
        .context("délai de Hello dépassé")??
        .context("flux fermé avant Hello")?;

    let ClientMsg::Hello {
        protocol,
        nickname,
        server_password,
        client_name,
    } = hello
    else {
        anyhow::bail!("premier message inattendu");
    };
    let reject = |reason: &str| ServerMsg::Rejected {
        reason: reason.to_string(),
    };
    if protocol != PROTOCOL_VERSION {
        write_msg(&mut send, &reject("version de protocole incompatible")).await?;
        let _ = send.finish();
        return Ok(());
    }
    if let Some(pw) = &server.password
        && server_password.as_deref() != Some(pw.as_str())
    {
        write_msg(&mut send, &reject("mot de passe incorrect")).await?;
        let _ = send.finish();
        tokio::time::sleep(Duration::from_millis(500)).await;
        return Ok(());
    }

    let (tx, mut rx) = mpsc::channel::<ServerMsg>(CLIENT_QUEUE);
    let (id, welcome) = match server.register(&nickname, conn.clone(), tx) {
        Ok(v) => v,
        Err(reason) => {
            write_msg(&mut send, &reject(&reason)).await?;
            let _ = send.finish();
            return Ok(());
        }
    };
    tracing::info!(%remote, id, nick = %server.nickname(id), client = %client_name, "connexion");
    write_msg(&mut send, &welcome).await?;

    // Tâche d'écriture : vide la file de messages vers le client.
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if write_msg(&mut send, &msg).await.is_err() {
                break;
            }
        }
    });

    // Tâche voix : relaie les datagrammes reçus.
    let voice = {
        let server = server.clone();
        let conn = conn.clone();
        tokio::spawn(async move {
            while let Ok(dgram) = conn.read_datagram().await {
                server.relay_voice(id, &dgram);
            }
        })
    };

    let result = control_loop(&server, id, &mut recv).await;
    // Fermeture volontaire par le client = déconnexion normale.
    let closed_by_client = matches!(
        conn.close_reason(),
        Some(quinn::ConnectionError::ApplicationClosed(_))
    );
    let reason = match result {
        Ok(()) => "déconnexion".to_string(),
        Err(_) if closed_by_client => "déconnexion".to_string(),
        Err(e) => {
            tracing::debug!(id, "fin du contrôle : {e:#}");
            "connexion perdue".to_string()
        }
    };

    tracing::info!(%remote, id, "{reason}");
    server.unregister(id, &reason);
    voice.abort();
    writer.abort();
    conn.close(0u32.into(), b"bye");
    tracing::debug!(clients = server.client_count(), "clients restants");
    Ok(())
}

async fn control_loop(server: &Server, id: ClientId, recv: &mut quinn::RecvStream) -> Result<()> {
    while let Some(msg) = read_msg::<ClientMsg>(recv).await? {
        let result = match msg {
            ClientMsg::Hello { .. } => Err("déjà connecté".to_string()),
            ClientMsg::JoinChannel { channel, password } => {
                server.join_channel(id, channel, password.as_deref())
            }
            ClientMsg::CreateChannel {
                name,
                parent,
                password,
            } => server.create_channel(id, &name, parent, password),
            ClientMsg::SetState { muted, deafened } => {
                server.set_state(id, muted, deafened);
                Ok(())
            }
            ClientMsg::Chat { target, text } => server.chat(id, target, &text),
            ClientMsg::Ping { nonce } => {
                server.reply(id, ServerMsg::Pong { nonce });
                Ok(())
            }
        };
        if let Err(message) = result {
            server.reply(id, ServerMsg::Error { message });
        }
    }
    Ok(())
}

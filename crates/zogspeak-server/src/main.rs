//! Serveur vocal ZOGSPEAK.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;
use zogspeak_server::{config, upnp};

#[derive(Parser, Debug)]
#[command(name = "zogspeak-server", version, about = "Serveur vocal ZOGSPEAK")]
struct Args {
    /// Fichier de configuration (créé s'il n'existe pas).
    #[arg(short, long)]
    config: Option<PathBuf>,
    /// Remplace l'adresse d'écoute de la config (ex. 0.0.0.0:9987).
    #[arg(short, long)]
    bind: Option<std::net::SocketAddr>,
    /// N'essaie pas d'ouvrir le port sur la box (UPnP).
    #[arg(long)]
    no_upnp: bool,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_target(false)
        .init();

    // Deux threads suffisent largement : le relais voix est très peu coûteux.
    let result = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|rt| rt.block_on(run(Args::parse())));
    if let Err(e) = result {
        eprintln!("\nERREUR : {e:#}");
        pause_if_double_clicked();
        std::process::exit(1);
    }
}

/// Sous Windows, si le serveur a été lancé par double-clic, la console se
/// fermerait avant qu'on puisse lire l'erreur.
fn pause_if_double_clicked() {
    #[cfg(windows)]
    {
        if std::env::var_os("PROMPT").is_none() {
            eprintln!("Appuyez sur Entrée pour fermer.");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
    }
}

async fn run(args: Args) -> Result<()> {
    let config_path = args.config.unwrap_or_else(config::default_config_path);
    let mut cfg = config::Config::load_or_create(&config_path)?;
    if let Some(b) = args.bind {
        cfg.bind = b;
    }
    let data_dir = cfg.data_path(&config_path);
    let running = zogspeak_server::start(&cfg, &data_dir)?;
    let port = running.addr.port();

    println!();
    println!("  ZOGSPEAK — « {} »", cfg.name);
    println!("  Configuration : {}", config_path.display());
    println!("  Données       : {}", data_dir.display());
    println!("  Empreinte     : {}", running.fingerprint);
    println!();

    // Adresses à communiquer.
    let local = upnp::local_ip_towards("1.1.1.1:53".parse().unwrap());
    let mut mapped = false;
    let mut public = None;
    if cfg.upnp && !args.no_upnp && local.is_some_and(is_private) {
        match tokio::task::spawn_blocking(move || upnp::map_port(port)).await? {
            Ok(m) => {
                mapped = true;
                public = m.external_ip;
                tokio::spawn(upnp::keep_alive(port));
            }
            Err(e) => tracing::debug!("UPnP : {e}"),
        }
    }
    println!("  Sur ce PC          : 127.0.0.1");
    if let Some(ip) = local {
        if is_private(ip) {
            println!("  Sur votre réseau   : {ip}{}", port_suffix(port));
        } else {
            println!("  Adresse à partager : {ip}{}", port_suffix(port));
        }
    }
    match (mapped, public) {
        (true, Some(ip)) => {
            println!(
                "  Depuis Internet    : {ip}{}   (port ouvert automatiquement)",
                port_suffix(port)
            )
        }
        (true, None) => println!("  Depuis Internet    : port ouvert automatiquement sur la box"),
        (false, _) if local.is_some_and(is_private) => {
            println!("  Depuis Internet    : redirigez le port UDP {port} de votre box vers ce PC")
        }
        _ => {}
    }
    if let Some(key) = running.server.privilege_key() {
        println!();
        println!("  CLÉ ADMINISTRATEUR (usage unique) : {key}");
        println!("  Dans le client : menu Serveur → « Utiliser une clé de privilège ».");
    }
    println!();
    println!("  Serveur démarré. Ctrl+C pour arrêter.");
    println!();

    shutdown_signal().await;
    tracing::info!("arrêt demandé");
    running
        .endpoint
        .close(0u32.into(), "arrêt du serveur".as_bytes());
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        running.endpoint.wait_idle(),
    )
    .await;
    if mapped {
        let _ = tokio::task::spawn_blocking(move || upnp::unmap_port(port)).await;
    }
    Ok(())
}

/// Attend Ctrl+C, ou SIGTERM sous Unix (systemd, Docker).
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

fn port_suffix(port: u16) -> String {
    if port == zogspeak_proto::DEFAULT_PORT {
        String::new()
    } else {
        format!(":{port}")
    }
}

fn is_private(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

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
    /// N'essaie pas d'ouvrir le port sur la box (UPnP, NAT-PMP).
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
    let behind_box = local.is_some_and(is_private);
    let web_port = running.web_port;
    println!("  Sur ce PC          : 127.0.0.1{}", port_suffix(port));
    if let Some(ip) = local {
        if behind_box {
            println!("  Sur votre réseau   : {ip}{}", port_suffix(port));
        } else {
            println!("  Adresse à partager : {ip}{}", port_suffix(port));
        }
    }

    // Ouverture automatique du port et adresse publique.
    let mut mapping: Option<upnp::Mapping> = None;
    let try_map = cfg.upnp && !args.no_upnp && behind_box;
    if try_map {
        println!("  Ouverture automatique du port sur la box...");
        match tokio::task::spawn_blocking(move || upnp::map_port(port, web_port)).await? {
            Ok(m) => mapping = Some(m),
            Err(e) => tracing::debug!("ouverture du port : {e}"),
        }
        tokio::spawn(upnp::keep_alive(port, web_port, mapping.is_some()));
    }
    let stun = cfg.stun_server.clone();
    let public = if cfg.public_ip_lookup && behind_box {
        tokio::task::spawn_blocking(move || upnp::public_ip(&stun)).await?
    } else {
        None
    };
    let box_ip = mapping.as_ref().and_then(|m| m.external_ip);
    // La box n'a pas elle-même d'adresse publique : l'opérateur partage une
    // adresse entre plusieurs abonnés (4G/5G, certaines offres fibre).
    let shared_address = match (box_ip, public) {
        (Some(b), Some(p)) => b != p,
        (Some(b), None) => is_private(b) || is_cgnat(b),
        _ => false,
    };
    let share_ip = public.or(box_ip).or(local.filter(|_| !behind_box));
    if behind_box {
        match (&mapping, share_ip) {
            (Some(m), Some(ip)) if !shared_address => println!(
                "  Depuis Internet    : {ip}{}   (port ouvert automatiquement, {})",
                port_suffix(port),
                m.method.label()
            ),
            (Some(m), None) => println!(
                "  Depuis Internet    : port ouvert automatiquement ({})",
                m.method.label()
            ),
            (Some(_), Some(ip)) => {
                println!("  Depuis Internet    : INACCESSIBLE avec cette connexion.");
                println!(
                    "    Le port est ouvert sur la box, mais votre opérateur partage l'adresse"
                );
                println!("    {ip} entre plusieurs abonnés (4G/5G ou fibre sans IP fixe).");
                println!(
                    "    Demandez une « IP fixe / full stack » à l'opérateur, ou hébergez sur un VPS."
                );
            }
            (None, _) if try_map => {
                let ip = share_ip
                    .map(|i| i.to_string())
                    .unwrap_or("votre adresse publique".into());
                println!("  Depuis Internet    : la box n'a pas accepté l'ouverture automatique.");
                println!("    Activez « UPnP » dans l'interface de la box : le serveur réessaie");
                println!("    tout seul toutes les 90 secondes, sans redémarrage.");
                println!("    Sinon, redirigez à la main le port UDP {port} vers ce PC.");
                println!("    Adresse à donner ensuite : {ip}{}", port_suffix(port));
            }
            (None, _) => {
                println!("  Depuis Internet    : ouverture automatique désactivée (upnp = false).")
            }
        }
    }
    if let Some(wp) = web_port {
        println!();
        let host = share_ip
            .filter(|_| !shared_address)
            .or(local)
            .map(|i| i.to_string())
            .unwrap_or("127.0.0.1".into());
        println!("  Depuis un navigateur : https://{host}:{wp}");
        if !running.web_trusted_cert {
            println!(
                "    (avertissement de sécurité à la première visite : « Paramètres avancés »"
            );
            println!(
                "     puis « Continuer ». Un certificat peut être fourni avec web_cert/web_key.)"
            );
        }
        if behind_box && mapping.as_ref().is_some_and(|m| !m.tcp) {
            println!(
                "    Le port TCP {wp} n'a pas pu être ouvert sur la box : accès web limité au réseau local."
            );
        }
    }
    if let Some(key) = running.server.privilege_key() {
        println!();
        println!("  CLÉ ADMINISTRATEUR (usage unique) : {key}");
        println!("  Dans le client : menu du serveur (☰) → « Utiliser une clé de privilège ».");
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
    if let Some(m) = mapping {
        let _ =
            tokio::task::spawn_blocking(move || upnp::unmap_port(port, web_port, m.method)).await;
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

/// Plage 100.64.0.0/10 réservée aux opérateurs (adresses partagées).
fn is_cgnat(ip: std::net::IpAddr) -> bool {
    matches!(ip, std::net::IpAddr::V4(v4) if v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
}

fn is_private(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        std::net::IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

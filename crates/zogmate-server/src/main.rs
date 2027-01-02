//! Serveur vocal Zogmate.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;
use zogmate_server::{backup, census, config, host};

#[derive(Parser, Debug)]
#[command(name = "zogmate-server", version, about = "Serveur vocal Zogmate")]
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
    /// Remet en place la sauvegarde de ce jour (ex. 2026-12-24), ou la dernière,
    /// puis s'arrête. Le serveur ne doit pas tourner pendant ce temps.
    #[arg(long, value_name = "JOUR", num_args = 0..=1, default_missing_value = "")]
    restore: Option<String>,
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            // La bibliothèque de l'annuaire annonce comme une erreur un premier
            // contact raté qu'elle rattrape seule : son état est résumé par nos
            // propres lignes « annuaire : ... ».
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,mainline=off")),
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
            eprintln!("Appuie sur Entrée pour fermer.");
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
    if let Some(day) = args.restore {
        let last = backup::list(&data_dir).pop();
        let day = Some(day).filter(|d| !d.is_empty()).or(last);
        let day = day.unwrap_or_default();
        let identity = backup::restore(&data_dir, &day)?;
        println!(
            "Sauvegarde du {day} remise en place dans {}.",
            data_dir.display()
        );
        println!("Ce qu'elle remplace est dans backups/avant-restauration.");
        if !identity {
            println!(
                "La clé de cette sauvegarde manque (backups/cles) : le serveur garde son identité actuelle."
            );
        }
        println!("Relance le serveur sans --restore.");
        return Ok(());
    }
    let running = zogmate_server::start(&cfg, &data_dir)?;
    let port = running.addr.port();

    println!();
    println!("  Zogmate — « {} »", cfg.name);
    println!("  Configuration : {}", config_path.display());
    println!("  Données       : {}", data_dir.display());
    println!("  Empreinte     : {}", running.fingerprint);
    println!();

    // Adresses à communiquer, ouverture automatique du port.
    let web_port = running.web_port;
    println!("  Sur ce PC          : 127.0.0.1{}", port_suffix(port));
    if cfg.upnp && !args.no_upnp {
        println!("  Recherche de l'adresse publique et ouverture du port sur la box...");
    }
    let reach = host::open(&cfg, &running, !args.no_upnp).await;
    let host::Reach {
        local,
        behind_box,
        mapping,
        tried_map: try_map,
        shared_address,
        share_ip,
        ..
    } = reach.clone();
    if let Some(ip) = local {
        if behind_box {
            println!("  Sur ton réseau   : {ip}{}", port_suffix(port));
        } else {
            println!("  Adresse à partager : {ip}{}", port_suffix(port));
        }
    }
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
                println!("    Le port est ouvert sur la box, mais ton opérateur partage l'adresse");
                println!("    {ip} entre plusieurs abonnés (4G/5G ou fibre sans IP fixe).");
                println!(
                    "    Demande une « IP fixe / full stack » à l'opérateur, ou héberge sur un VPS."
                );
            }
            (None, _) if try_map => {
                let ip = share_ip
                    .map(|i| i.to_string())
                    .unwrap_or("ton adresse publique".into());
                println!("  Depuis Internet    : la box n'a pas accepté l'ouverture automatique.");
                println!("    Active « UPnP » dans l'interface de la box : le serveur réessaie");
                println!("    tout seul toutes les 90 secondes, sans redémarrage.");
                println!("    Sinon, redirige à la main le port UDP {port} vers ce PC.");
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
        if cfg.api.public {
            println!("  API publique         : https://{host}:{wp}/api/v1/server");
        }
        if behind_box && mapping.as_ref().is_some_and(|m| !m.tcp) {
            println!(
                "    Le port TCP {wp} n'a pas pu être ouvert sur la box : accès web limité au réseau local."
            );
        }
    }
    if let Some((name, _)) = host::announce(&cfg, &running) {
        println!();
        println!("  Nom du serveur     : {name}");
        println!(
            "    À donner à la place de l'adresse IP : il suit le serveur si son adresse change."
        );
    }
    if let Some(name) = zogmate_server::badge::start(&cfg, &running, &data_dir, true) {
        println!();
        println!("  Alias demandé      : {name}");
        println!(
            "    Il s'ouvre après une semaine en ligne, avec au moins trois personnes passées."
        );
    }
    if cfg.count {
        println!();
        println!("  Compte des serveurs : ce serveur se signale au projet Zogmate, sans son nom.");
        println!("    Pour l'éviter : count = false dans la configuration (voir PRIVACY.md).");
    }
    census::start(&cfg, census::Place::of_program());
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
    host::close(&running, &reach).await;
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
    if port == zogmate_proto::DEFAULT_PORT {
        String::new()
    } else {
        format!(":{port}")
    }
}

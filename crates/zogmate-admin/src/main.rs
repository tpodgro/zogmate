//! `zogmate-admin` : le panel d'administration de Zogmate.
//!
//!   zogmate-admin acces  --origine https://admin.exemple.org
//!   zogmate-admin servir --origine https://admin.exemple.org

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use std::io::{IsTerminal, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use zogmate_admin::access::Access;
use zogmate_admin::mail::{Account, Trouble};
use zogmate_admin::panel::{Panel, Settings};

#[derive(Parser)]
#[command(
    name = "zogmate-admin",
    version,
    about = "Panel d'administration de Zogmate"
)]
struct Args {
    /// Dossier de l'accès et du journal du panel.
    #[arg(long, global = true, default_value = "/var/lib/zogmate-admin")]
    dossier: PathBuf,
    /// Adresse du panel dans le navigateur.
    #[arg(long, global = true, default_value = "https://admin.zogmate.com")]
    origine: String,
    #[command(subcommand)]
    ordre: Ordre,
}

#[derive(Subcommand)]
enum Ordre {
    /// Crée la clé d'accès et relie le téléphone.
    Acces {
        /// Remplace l'accès existant et ferme toutes les sessions.
        #[arg(long)]
        remplacer: bool,
    },
    /// Relie la boîte mail. Le mot de passe se donne sur l'entrée standard, jamais
    /// dans la commande : il resterait dans l'historique du terminal.
    Courrier {
        #[arg(long, default_value = "contact@zogmate.com")]
        adresse: String,
        /// Serveur de réception (IMAP, TLS).
        #[arg(long, default_value = "mail.infomaniak.com:993")]
        imap: String,
        /// Serveur d'envoi (SMTP, STARTTLS).
        #[arg(long, default_value = "mail.infomaniak.com:587")]
        smtp: String,
    },
    /// Lance le panel.
    Servir {
        /// Adresse d'écoute, à placer derrière un serveur web qui fournit le HTTPS.
        #[arg(long, default_value = "127.0.0.1:8789")]
        adresse: SocketAddr,
        #[arg(long, default_value = "127.0.0.1:8788")]
        registre: SocketAddr,
        /// Fichier admin.key du registre. Par défaut, celui que systemd confie.
        #[arg(long)]
        cle_registre: Option<PathBuf>,
        /// Service à surveiller sur cette machine, `Nom=port`. Peut se répéter.
        #[arg(long = "service", value_parser = service)]
        services: Vec<(String, u16)>,
    },
}

fn service(text: &str) -> Result<(String, u16), String> {
    text.rsplit_once('=')
        .and_then(|(name, port)| Some((name.to_string(), port.parse().ok()?)))
        .ok_or_else(|| "attendu : Nom=port".into())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let args = Args::parse();
    let origin = args.origine.trim_end_matches('/').to_string();
    match args.ordre {
        Ordre::Acces { remplacer } => acces(&args.dossier, &origin, remplacer),
        Ordre::Courrier {
            adresse,
            imap,
            smtp,
        } => courrier(&args.dossier, adresse, imap, smtp),
        Ordre::Servir {
            adresse,
            registre,
            cle_registre,
            services,
        } => {
            let key = cle_registre
                .or_else(|| {
                    let dir = std::env::var_os("CREDENTIALS_DIRECTORY")?;
                    Some(Path::new(&dir).join("admin.key"))
                })
                .context("indique --cle-registre")?;
            let registre_key = std::fs::read_to_string(&key)
                .with_context(|| format!("lecture de {}", key.display()))?;
            let panel = Arc::new(Panel::new(Settings {
                dir: args.dossier,
                origin,
                registre,
                registre_key,
                services,
                offers: zogmate_admin::offers::socket(),
            })?);
            tokio::runtime::Runtime::new()?.block_on(async {
                let listener = tokio::net::TcpListener::bind(adresse).await?;
                tracing::info!("panel sur http://{}", listener.local_addr()?);
                tokio::spawn(panel.clone().forward());
                zogmate_registre::http::listen(listener, move |r, peer| {
                    panel.clone().handle(r, peer)
                })
                .await;
                Ok(())
            })
        }
    }
}

fn courrier(dir: &Path, address: String, imap: String, smtp: String) -> Result<()> {
    let mut typed = String::new();
    std::io::stdin().read_line(&mut typed)?;
    let password = typed.trim_end_matches(['\r', '\n']).to_string();
    if password.is_empty() {
        bail!("mot de passe vide : rien n'a changé");
    }
    let account = Account {
        address,
        password,
        imap,
        smtp,
    };
    // La boîte n'est gardée que si elle s'ouvre et accepte d'envoyer.
    match account.check() {
        Ok(()) => account.save(dir)?,
        Err(Trouble::Refused) => bail!("adresse ou mot de passe refusé : rien n'a changé"),
        Err(Trouble::Down(e)) => return Err(e.context("boîte mail injoignable, rien n'a changé")),
        Err(e) => bail!("rien n'a changé ({})", e.code()),
    }
    println!("Boîte mail reliée : {}", account.address);
    Ok(())
}

fn acces(dir: &Path, origin: &str, replace: bool) -> Result<()> {
    if Access::path(dir).exists() && !replace {
        bail!("un accès existe déjà. Pour le remplacer : zogmate-admin acces --remplacer");
    }
    let (access, key) = Access::generate();
    let site = origin.split_once("://").map_or(origin, |(_, host)| host);
    let code = qrcode::QrCode::new(access.link(site)).context("dessin du QR code")?;
    let mut picture = code.render::<qrcode::render::unicode::Dense1x2>().build();
    if std::io::stdout().is_terminal() {
        // Noir sur blanc, quel que soit le thème du terminal.
        let lines = picture.lines().map(|l| format!("\x1b[30;107m{l}\x1b[0m"));
        picture = lines.collect::<Vec<_>>().join("\n");
    }
    println!(
        "\n1. Ta clé d'accès, à mettre dans ton gestionnaire de mots de passe.\n   \
         Elle ne sera plus jamais affichée :\n\n       {key}\n\n\
         2. Avec une application d'authentification (Aegis, Google Authenticator,\n   \
         2FAS, Bitwarden...), scanne ce QR code :\n\n{}\n\n   \
         ou tape ce secret : {}\n",
        picture,
        access.secret()
    );
    // L'accès n'est gardé que si le téléphone marche.
    for _ in 0..5 {
        print!("3. Tape le code à six chiffres affiché par ton téléphone : ");
        std::io::stdout().flush()?;
        let mut typed = String::new();
        if std::io::stdin().read_line(&mut typed)? == 0 {
            break;
        }
        if access
            .check_code(&typed, zogmate_registre::now(), 0)
            .is_some()
        {
            access.save(dir)?;
            println!("\nC'est bon. Ton accès est prêt pour {origin}");
            return Ok(());
        }
        println!(
            "   Ce n'est pas le bon code. Vérifie aussi l'heure du serveur (commande : date)."
        );
    }
    bail!("accès non créé : rien n'a changé");
}

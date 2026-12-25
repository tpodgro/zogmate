//! `zogmate-registre` : tient les Sparks de tout le monde.
//!
//!   zogmate-registre servir --dossier /var/lib/zogmate-registre
//!   zogmate-registre code creer alpha --utilisations 100 --jours 60
//!   zogmate-registre code creer vip --note "Tim"
//!   zogmate-registre code liste
//!   zogmate-registre code annuler 1a2b3c4d

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use zogmate_registre::http::{Admin, Service, serve};
use zogmate_registre::ledger::Ledger;
use zogmate_registre::rules::{Catalogue, DAY, Tier};
use zogmate_registre::signed::{Seal, write_private};

#[derive(Parser)]
#[command(
    name = "zogmate-registre",
    version,
    about = "Registre des Sparks de Zogmate"
)]
struct Args {
    /// Dossier du journal et des clés. À sauvegarder.
    #[arg(long, global = true, default_value = "/var/lib/zogmate-registre")]
    dossier: PathBuf,
    /// Adresse d'écoute, à placer derrière un serveur web qui fournit le HTTPS.
    #[arg(long, global = true, default_value = "127.0.0.1:8788")]
    adresse: SocketAddr,
    #[command(subcommand)]
    ordre: Ordre,
}

#[derive(Subcommand)]
enum Ordre {
    /// Lance le registre.
    Servir {
        /// Niveau de chaque objet, au format JSON.
        #[arg(long)]
        catalogue: Option<PathBuf>,
    },
    /// Gère les codes cadeaux (le registre doit tourner).
    Code {
        #[command(subcommand)]
        ordre: Code,
    },
}

#[derive(Subcommand)]
enum Code {
    /// Crée un code et l'affiche, une seule fois.
    Creer {
        palier: Palier,
        /// Nombre de personnes qui peuvent s'en servir.
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
        utilisations: u32,
        /// Durée de validité. Sans elle, le code n'expire pas.
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        jours: Option<u32>,
        /// Pour s'y retrouver dans la liste.
        #[arg(long, default_value = "")]
        note: String,
    },
    Liste,
    /// Annule un code, désigné par son identifiant dans la liste.
    Annuler {
        id: String,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Palier {
    Alpha,
    Vip,
    Ambassadeur,
    Moderateur,
    Admin,
}

impl From<Palier> for Tier {
    fn from(p: Palier) -> Self {
        match p {
            Palier::Alpha => Tier::Alpha,
            Palier::Vip => Tier::Vip,
            Palier::Ambassadeur => Tier::Ambassadeur,
            Palier::Moderateur => Tier::Moderateur,
            Palier::Admin => Tier::Admin,
        }
    }
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let args = Args::parse();
    match args.ordre {
        Ordre::Servir { catalogue } => servir(&args.dossier, args.adresse, catalogue),
        Ordre::Code { ordre } => code(&args.dossier, args.adresse, ordre),
    }
}

fn servir(dossier: &Path, adresse: SocketAddr, catalogue: Option<PathBuf>) -> Result<()> {
    std::fs::create_dir_all(dossier)
        .with_context(|| format!("création de {}", dossier.display()))?;
    let catalogue = match catalogue {
        Some(path) => Catalogue::parse(&std::fs::read_to_string(&path)?)
            .with_context(|| format!("catalogue {}", path.display()))?,
        None => Catalogue::default(),
    };
    let ledger = Ledger::open(&dossier.join("journal.jsonl"), catalogue)?;
    let seal = Seal::load_or_generate(dossier)?;
    let admin = dossier.join("admin.key");
    if !admin.exists() {
        write_private(&admin, zogmate_registre::random_code(52).as_bytes())?;
    }
    let key = std::fs::read_to_string(&admin).context("lecture de admin.key")?;
    tracing::info!("clé publique : {}", zogmate_registre::hex(&seal.public()));
    let service = Arc::new(Service::new(ledger, seal, key.trim().to_string()));
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = tokio::net::TcpListener::bind(adresse).await?;
        tracing::info!("registre sur http://{}", listener.local_addr()?);
        serve(listener, service).await;
        Ok(())
    })
}

fn code(dossier: &Path, adresse: SocketAddr, ordre: Code) -> Result<()> {
    let key = std::fs::read_to_string(dossier.join("admin.key"))
        .context("lecture de admin.key (avec sudo ?)")?;
    let order = match ordre {
        Code::Creer {
            palier,
            utilisations,
            jours,
            note,
        } => Admin::Make {
            tier: palier.into(),
            uses: utilisations,
            until: jours.map(|j| zogmate_registre::now() + u64::from(j) * DAY),
            note,
        },
        Code::Liste => Admin::List,
        Code::Annuler { id } => Admin::Revoke(id),
    };
    let body = serde_json::to_string(&order)?;
    let mut stream = std::net::TcpStream::connect(adresse)
        .with_context(|| format!("aucun registre ne répond sur {adresse}"))?;
    write!(
        stream,
        "POST /admin HTTP/1.1\r\nHost: registre\r\nX-Registre-Key: {}\r\nContent-Length: {}\r\n\r\n{body}",
        key.trim(),
        body.len()
    )?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let (head, body) = answer.split_once("\r\n\r\n").context("réponse illisible")?;
    let value: serde_json::Value = serde_json::from_str(body)?;
    if !head.starts_with("HTTP/1.1 200") {
        bail!("refusé : {}", value["error"].as_str().unwrap_or("?"));
    }
    match order {
        Admin::Make { .. } => println!("{}", value["code"].as_str().unwrap_or("?")),
        Admin::Revoke(_) => println!("Code annulé."),
        Admin::List => {
            for c in value.as_array().into_iter().flatten() {
                let ended = c["until"]
                    .as_u64()
                    .is_some_and(|t| t <= zogmate_registre::now());
                println!(
                    "{}  {:<12} {}/{}  {}{}",
                    c["id"].as_str().unwrap_or("?"),
                    c["tier"].as_str().unwrap_or("?"),
                    c["used"],
                    c["uses"],
                    c["note"].as_str().unwrap_or(""),
                    if c["revoked"] == true {
                        "  (annulé)"
                    } else if ended {
                        "  (expiré)"
                    } else {
                        ""
                    }
                );
            }
        }
    }
    Ok(())
}

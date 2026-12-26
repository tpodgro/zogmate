//! Passerelle web de Zogmate : sert le site et le client web, et relie les
//! navigateurs à n'importe quel serveur Zogmate. Voir `gateway.rs`.

use clap::Parser;
use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;
use zogmate_server::gateway::{self, Domains, Options};

#[derive(Parser)]
#[command(
    name = "zogmate-web",
    version,
    about = "Site et passerelle web de Zogmate : rejoindre un serveur depuis un navigateur"
)]
struct Args {
    /// Adresse d'écoute HTTP. À placer derrière un serveur web qui fournit
    /// le certificat (Caddy, nginx).
    #[arg(short, long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,
    /// Dossier du site à servir (page d'accueil, images). Sans lui, la
    /// racine renvoie vers le client web.
    #[arg(short, long)]
    site: Option<PathBuf>,
    /// Autorise les serveurs d'un réseau privé ou de cette machine. À
    /// n'utiliser que pour des essais : une passerelle publique ne doit pas
    /// donner accès au réseau de la machine qui l'héberge.
    #[arg(long)]
    allow_private: bool,
    /// Adresse d'un serveur web placé devant la passerelle sur une autre
    /// machine : elle croit alors l'adresse de visiteur qu'il transmet
    /// (X-Forwarded-For). Celui de cette machine est reconnu d'office.
    #[arg(long = "trusted-proxy", value_name = "IP")]
    trusted_proxies: Vec<std::net::IpAddr>,
    /// Nom de domaine du site, quand le client web a le sien.
    #[arg(long, value_name = "NOM", requires = "app_domain")]
    domain: Option<String>,
    /// Nom de domaine du client web, qui est alors à sa racine.
    #[arg(long, value_name = "NOM", requires = "domain")]
    app_domain: Option<String>,
    /// Ancien nom de domaine : il renvoie vers les nouveaux, et les
    /// navigateurs y récupèrent leur identité et leurs réglages.
    #[arg(long = "old-domain", value_name = "NOM", requires = "domain")]
    old_domains: Vec<String>,
    /// Nombre de connexions simultanées.
    #[arg(long, default_value_t = 2000)]
    max_connections: usize,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,mainline=off".into()),
        )
        .init();
    let args = Args::parse();
    if let Some(site) = &args.site
        && !site.join("index.html").exists()
    {
        anyhow::bail!("{} ne contient pas de index.html", site.display());
    }
    let domains = args.domain.zip(args.app_domain).map(|(site, app)| Domains {
        site,
        app,
        old: args.old_domains,
    });
    if let Some(d) = &domains {
        tracing::info!(
            "site : https://{}/   client web : https://{}/   anciennes adresses : {}",
            d.site,
            d.app,
            if d.old.is_empty() {
                "aucune".into()
            } else {
                d.old.join(", ")
            }
        );
    }
    let listener = tokio::net::TcpListener::bind(args.bind).await?;
    tracing::info!("passerelle web sur http://{}", listener.local_addr()?);
    tracing::info!(
        "client web : /app/   site : {}",
        match &args.site {
            Some(site) => site.display().to_string(),
            None => "aucun (la racine renvoie vers /app/)".into(),
        }
    );
    gateway::serve(
        listener,
        Options {
            bind: args.bind,
            site: args.site,
            allow_private: args.allow_private,
            max_connections: args.max_connections,
            trusted_proxies: args.trusted_proxies,
            domains,
        },
    )
    .await;
    Ok(())
}

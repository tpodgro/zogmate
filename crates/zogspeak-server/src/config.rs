use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::Path;

/// Configuration du serveur (fichier TOML).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Nom affiché aux clients.
    pub name: String,
    /// Message d'accueil.
    pub motd: String,
    /// Adresse d'écoute (UDP).
    pub bind: SocketAddr,
    /// Mot de passe du serveur (optionnel).
    pub password: Option<String>,
    /// Nombre maximum de clients connectés simultanément.
    pub max_clients: u32,
    /// Dossier où sont stockés le certificat et la clé.
    pub data_dir: String,
    /// Canaux permanents. Le premier est le canal par défaut.
    pub channels: Vec<ChannelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelConfig {
    pub name: String,
    #[serde(default)]
    pub topic: String,
    /// Nom du canal parent (doit être déclaré avant).
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub max_clients: Option<u32>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "Serveur ZOGSPEAK".into(),
            motd: "Bienvenue sur ZOGSPEAK !".into(),
            bind: SocketAddr::from(([0, 0, 0, 0], zogspeak_proto::DEFAULT_PORT)),
            password: None,
            max_clients: 64,
            data_dir: "zogspeak-data".into(),
            channels: vec![
                ChannelConfig {
                    name: "Accueil".into(),
                    topic: "Canal par défaut".into(),
                    parent: None,
                    password: None,
                    max_clients: None,
                },
                ChannelConfig {
                    name: "Jeux".into(),
                    topic: String::new(),
                    parent: None,
                    password: None,
                    max_clients: None,
                },
                ChannelConfig {
                    name: "Escouade 1".into(),
                    topic: String::new(),
                    parent: Some("Jeux".into()),
                    password: None,
                    max_clients: Some(5),
                },
                ChannelConfig {
                    name: "AFK".into(),
                    topic: "Absent".into(),
                    parent: None,
                    password: None,
                    max_clients: None,
                },
            ],
        }
    }
}

impl Config {
    /// Charge la config. Si le fichier n'existe pas, il est créé avec les valeurs par défaut.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("lecture de {}", path.display()))?;
            let cfg: Config =
                toml::from_str(&text).with_context(|| format!("analyse de {}", path.display()))?;
            if cfg.channels.is_empty() {
                anyhow::bail!("la configuration doit déclarer au moins un canal");
            }
            Ok(cfg)
        } else {
            let cfg = Config::default();
            let text = toml::to_string_pretty(&cfg)?;
            std::fs::write(path, text)
                .with_context(|| format!("écriture de {}", path.display()))?;
            tracing::info!("configuration par défaut créée : {}", path.display());
            Ok(cfg)
        }
    }
}

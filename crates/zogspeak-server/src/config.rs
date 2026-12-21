use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

/// Configuration du serveur (fichier TOML). Toutes les clés sont optionnelles.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Nom affiché aux clients.
    pub name: String,
    /// Message d'accueil.
    pub motd: String,
    /// Règlement : les nouveaux venus doivent l'accepter avant d'entrer.
    pub rules: String,
    /// Adresse d'écoute (UDP).
    pub bind: SocketAddr,
    /// Mot de passe du serveur (optionnel).
    pub password: Option<String>,
    /// Nombre maximum de clients (0 = illimité).
    pub max_clients: u32,
    /// Connexions simultanées maximum par adresse IP (0 = illimité).
    pub max_connections_per_ip: u32,
    /// Taille maximale d'un fichier envoyé, en Mo (0 = illimité).
    pub max_file_mb: u64,
    /// Nombre de messages d'historique conservés par canal.
    pub history_size: usize,
    /// Ouvre automatiquement le port sur la box (UPnP). Inutile sur un VPS.
    pub upnp: bool,
    /// Dossier des données (certificat, rôles, bannissements, fichiers, historique).
    /// Relatif au fichier de configuration.
    pub data_dir: String,
    /// Ce que les simples membres ont le droit de faire.
    pub permissions: MemberPermissions,
    /// Canaux permanents. Le premier est le canal par défaut.
    pub channels: Vec<ChannelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MemberPermissions {
    pub upload_files: bool,
    pub share_screen: bool,
    pub create_channels: bool,
}

impl Default for MemberPermissions {
    fn default() -> Self {
        Self {
            upload_files: true,
            share_screen: true,
            create_channels: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelConfig {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub topic: String,
    /// Nom du canal parent (doit être déclaré avant).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_clients: Option<u32>,
}

impl ChannelConfig {
    fn new(name: &str, parent: Option<&str>) -> Self {
        Self {
            name: name.into(),
            topic: String::new(),
            parent: parent.map(Into::into),
            password: None,
            max_clients: None,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "Serveur ZOGSPEAK".into(),
            motd: "Bienvenue sur ZOGSPEAK !".into(),
            rules: String::new(),
            bind: SocketAddr::from(([0, 0, 0, 0], zogspeak_proto::DEFAULT_PORT)),
            password: None,
            max_clients: 0,
            max_connections_per_ip: 0,
            max_file_mb: 0,
            history_size: 100,
            upnp: true,
            data_dir: "zogspeak-data".into(),
            permissions: MemberPermissions::default(),
            channels: vec![
                ChannelConfig::new("Accueil", None),
                ChannelConfig::new("Discussion", None),
                ChannelConfig::new("Jeux", None),
                ChannelConfig::new("Escouade 1", Some("Jeux")),
                ChannelConfig::new("Escouade 2", Some("Jeux")),
                ChannelConfig::new("AFK", None),
            ],
        }
    }
}

const HEADER: &str = "\
# Configuration du serveur ZOGSPEAK.
# Toutes les clés sont optionnelles. Redémarrez le serveur après modification.
#
#   password = \"secret\"            mot de passe pour entrer sur le serveur
#   rules = \"\"\"...\"\"\"              règlement à accepter avant d'entrer
#   max_clients = 0                 0 = illimité
#   max_file_mb = 0                 taille max des fichiers, 0 = illimité
#   upnp = true                     ouverture automatique du port sur la box
#
# Un canal peut avoir : topic, parent (nom d'un canal déclaré avant),
# password, max_clients.

";

impl Config {
    /// Charge la config. Si le fichier n'existe pas, il est créé avec les valeurs par défaut.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("lecture de {}", path.display()))?;
            let cfg: Config =
                toml::from_str(&text).with_context(|| format!("erreur dans {}", path.display()))?;
            if cfg.channels.is_empty() {
                anyhow::bail!("la configuration doit déclarer au moins un canal");
            }
            Ok(cfg)
        } else {
            let cfg = Config::default();
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir).ok();
            }
            let text = format!("{HEADER}{}", toml::to_string_pretty(&cfg)?);
            std::fs::write(path, text)
                .with_context(|| format!("écriture de {}", path.display()))?;
            tracing::info!("configuration par défaut créée : {}", path.display());
            Ok(cfg)
        }
    }

    /// Dossier des données, résolu par rapport au fichier de configuration.
    pub fn data_path(&self, config_file: &Path) -> PathBuf {
        let d = PathBuf::from(&self.data_dir);
        if d.is_absolute() {
            d
        } else {
            config_file.parent().unwrap_or(Path::new(".")).join(d)
        }
    }
}

/// Emplacement par défaut du fichier de configuration : le dossier courant
/// s'il est accessible en écriture (VPS, dossier portable), sinon le dossier
/// de données de l'utilisateur (installation dans « Program Files »).
pub fn default_config_path() -> PathBuf {
    const NAME: &str = "zogspeak-server.toml";
    let local = PathBuf::from(NAME);
    if local.exists() {
        return local;
    }
    let probe = PathBuf::from(".zogspeak-write-test");
    if std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return local;
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("ZOGSPEAK").join("server").join(NAME)
}

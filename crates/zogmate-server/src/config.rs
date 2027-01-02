use crate::limits::HostLimits;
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
    /// Alias court, attribué par le registre de Zogmate (voir [`crate::badge`]).
    pub alias: Option<String>,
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
    /// Nombre de messages conservés par canal, et dans l'onglet Global.
    pub history_size: usize,
    /// Nombre de sauvegardes quotidiennes gardées (0 = aucune sauvegarde).
    pub backups: usize,
    /// Ouvre automatiquement le port sur la box (UPnP, NAT-PMP). Inutile sur un VPS.
    pub upnp: bool,
    /// Cherche l'adresse publique à communiquer (une requête STUN au démarrage).
    pub public_ip_lookup: bool,
    /// Regarde si les chaînes Twitch des personnes connectées sont en direct.
    pub twitch_lookup: bool,
    /// Serveur STUN utilisé pour connaître l'adresse publique.
    pub stun_server: String,
    /// Publie l'adresse du serveur, chiffrée, dans l'annuaire décentralisé :
    /// on peut alors le rejoindre avec son nom (`Nom#CODE`) plutôt qu'une IP.
    pub announce: bool,
    /// Se signale pour le compte des serveurs allumés (voir [`crate::census`]).
    pub count: bool,
    /// Client web : permet de rejoindre le serveur depuis un navigateur (HTTPS).
    pub web: bool,
    /// Port TCP du client web (0 = même numéro que le port UDP).
    pub web_port: u16,
    /// Certificat TLS (PEM) pour le client web, par exemple Let's Encrypt.
    /// Sans certificat, le navigateur affiche un avertissement à la première visite.
    pub web_cert: Option<String>,
    /// Clé privée (PEM) associée à `web_cert`.
    pub web_key: Option<String>,
    /// Passerelle web vers laquelle envoyer les navigateurs quand le serveur n'a pas
    /// de `web_cert`, pour leur éviter l'avertissement. Vide : ils restent ici.
    pub web_gateway: String,
    /// Passerelles web de confiance (adresse IP ou nom de domaine) : le serveur
    /// croit l'adresse qu'elles annoncent pour chaque visiteur. Celle du projet
    /// et une passerelle installée sur la même machine sont reconnues d'office.
    pub trusted_gateways: Vec<String>,
    /// Dossier des données (certificat, rôles, bannissements, fichiers, historique).
    /// Relatif au fichier de configuration.
    pub data_dir: String,
    /// Ce que les simples membres ont le droit de faire.
    pub permissions: MemberPermissions,
    /// Ce que le serveur montre à d'autres programmes.
    pub api: ApiConfig,
    /// Plafonds de l'hébergeur (voir [`HostLimits`]).
    #[serde(skip_serializing_if = "HostLimits::is_none")]
    pub limits: HostLimits,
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

/// Accès au serveur pour d'autres programmes (voir [`crate::api`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApiConfig {
    /// Montre à tous, sans mot de passe, les canaux et les personnes connectées
    /// (`/api/v1/server`), pour les afficher sur un site.
    pub public: bool,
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
    /// Écoute ouverte : on peut l'écouter depuis un autre canal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_listen: bool,
    /// Canal textuel : on y écrit, on n'y entre pas en vocal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_only: bool,
}

impl ChannelConfig {
    pub fn new(name: &str, parent: Option<&str>) -> Self {
        Self {
            name: name.into(),
            topic: String::new(),
            parent: parent.map(Into::into),
            password: None,
            max_clients: None,
            open_listen: false,
            text_only: false,
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            name: "Serveur Zogmate".into(),
            alias: None,
            motd: "Bienvenue sur Zogmate !".into(),
            rules: String::new(),
            bind: SocketAddr::from(([0, 0, 0, 0], zogmate_proto::DEFAULT_PORT)),
            password: None,
            max_clients: 0,
            // Assez large pour un foyer (plusieurs personnes derrière la même
            // box), mais borne les connexions en masse depuis une seule adresse.
            max_connections_per_ip: 10,
            // Plafond par défaut d'un fichier envoyé (0 = sans limite). Évite
            // qu'un seul envoi remplisse le disque du serveur.
            max_file_mb: 100,
            history_size: 2000,
            backups: 7,
            upnp: true,
            public_ip_lookup: true,
            twitch_lookup: true,
            stun_server: "stun.l.google.com:19302".into(),
            announce: true,
            count: true,
            web: true,
            web_port: 0,
            web_cert: None,
            web_key: None,
            web_gateway: crate::visitor::OFFICIAL_GATEWAYS[0].into(),
            trusted_gateways: crate::visitor::OFFICIAL_GATEWAYS.map(String::from).to_vec(),
            data_dir: "zogmate-data".into(),
            permissions: MemberPermissions::default(),
            api: ApiConfig::default(),
            limits: HostLimits::default(),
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
# Configuration du serveur Zogmate.
# Toutes les clés sont optionnelles. Redémarre le serveur après modification.
#
#   alias = \"monserveur\"          nom court à taper pour entrer (voir le README)
#   password = \"secret\"            mot de passe pour entrer sur le serveur
#   rules = \"\"\"...\"\"\"              règlement à accepter avant d'entrer
#   max_clients = 0                 0 = illimité
#   max_file_mb = 0                 taille max des fichiers, 0 = illimité
#   upnp = true                     ouverture automatique du port sur la box
#   web = true                      accès depuis un navigateur (https://adresse:9987)
#   web_cert / web_key              certificat PEM (Let's Encrypt) pour le client web
#   web_gateway = \"\"                garde les navigateurs ici, au lieu d'app.zogmate.com
#   public_ip_lookup = true         affiche l'adresse publique (requête STUN)
#   twitch_lookup = true            signale les chaînes Twitch en direct
#   count = true                    compte ce serveur parmi ceux allumés (anonyme)
#   history_size = 2000             messages gardés par canal
#   backups = 7                     sauvegardes quotidiennes gardées, 0 = aucune
#
#   [api] public = true             montre canaux et connectés à tous, pour un site web
#
#   [limits]                        plafonds qu'aucun administrateur ne dépasse
#
# Un canal peut avoir : topic, parent (nom d'un canal déclaré avant),
# password, max_clients, open_listen (écoute ouverte), text_only (canal textuel).

";

impl Config {
    /// Charge la config. Si le fichier n'existe pas, il est créé avec les valeurs par défaut.
    pub fn load_or_create(path: &Path) -> Result<Self> {
        if path.exists() {
            let text = std::fs::read_to_string(path)
                .with_context(|| format!("lecture de {}", path.display()))?;
            let mut cfg: Config =
                toml::from_str(&text).with_context(|| format!("erreur dans {}", path.display()))?;
            if cfg.channels.is_empty() {
                anyhow::bail!("la configuration doit déclarer au moins un canal");
            }
            // L'ancienne valeur par défaut, écrite d'office dans le fichier : ce
            // n'était pas un choix.
            if cfg.history_size == 100 {
                cfg.history_size = Config::default().history_size;
            }
            Ok(cfg)
        } else {
            let cfg = Config::default();
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir).ok();
            }
            let text = format!("{HEADER}{}", toml::to_string_pretty(&cfg)?);
            // Lisible par les autres comptes : il ne contient encore aucun mot de
            // passe, et le service peut tourner sous un autre compte que celui-ci.
            std::fs::write(path, text)
                .with_context(|| format!("écriture de {}", path.display()))?;
            tracing::info!("configuration par défaut créée : {}", path.display());
            Ok(cfg)
        }
    }

    /// Enregistre la configuration (utilisé par l'application quand elle héberge).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).ok();
        }
        let text = format!("{HEADER}{}", toml::to_string_pretty(self)?);
        crate::store::write_private(path, text.as_bytes())
            .with_context(|| format!("écriture de {}", path.display()))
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
/// de données de l'utilisateur. Une version installée sous Windows y va
/// toujours : son dossier est remplacé par les mises à jour.
pub fn default_config_path() -> PathBuf {
    const NAME: &str = "zogmate-server.toml";
    let local = PathBuf::from(NAME);
    if local.exists() {
        return local;
    }
    let probe = PathBuf::from(".zogmate-write-test");
    let installed = Path::new("Desinstaller.exe").exists();
    if !installed && std::fs::write(&probe, b"").is_ok() {
        let _ = std::fs::remove_file(&probe);
        return local;
    }
    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Zogmate").join("server").join(NAME)
}

//! Réglages du client, enregistrés dans le dossier de configuration.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zogmate_client::audio::TransmitMode;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub address: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    /// Épinglé dans les favoris (jamais retiré automatiquement).
    #[serde(default)]
    pub favorite: bool,
    /// Serveur hébergé par cette application : s'y connecter le démarre.
    #[serde(default)]
    pub hosted: bool,
}

/// Un ami : identifié par son identité (clé publique), sans compte.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Friend {
    pub identity: String,
    pub name: String,
    /// Dernier serveur où il a été vu (adresse et nom), pour le rejoindre.
    #[serde(default)]
    pub last_server: String,
    #[serde(default)]
    pub last_server_name: String,
    /// Secondes Unix.
    #[serde(default)]
    pub last_seen: u64,
    /// Clé de rendez-vous de cet ami : sert à le retrouver sans serveur.
    #[serde(default)]
    pub rendezvous: String,
}

impl Friend {
    pub fn tag(&self) -> String {
        zogmate_proto::tag_of(&self.identity)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub nickname: String,
    pub servers: Vec<Bookmark>,
    pub mode: TransmitMode,
    pub vad_db: i32,
    pub volume: f32,
    pub denoise: bool,
    pub bitrate: i32,
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Code de touche virtuelle Windows pour « appuyer pour parler ».
    pub ptt_key: u32,
    pub share_height: u32,
    pub share_fps: u32,
    /// Partager le son avec l'écran (dernier choix).
    pub share_audio: bool,
    /// Disposition des partages regardés en même temps.
    pub stage_layout: super::stage::Layout,
    /// Part de la hauteur donnée aux partages, au-dessus du tchat.
    pub stage_height: f32,
    pub auto_download_images: bool,
    /// Règlements acceptés : empreinte du serveur -> condensé du règlement.
    pub accepted_rules: BTreeMap<String, String>,
    /// Identifiant du thème (voir `theme::THEMES`).
    pub theme: String,
    pub sounds: bool,
    pub sound_volume: f32,
    pub sound_presence: bool,
    pub sound_messages: bool,
    pub friends: Vec<Friend>,
    /// Panneau de droite (membres) visible.
    pub show_people: bool,
    /// Accepter les pokes des autres utilisateurs.
    pub accept_pokes: bool,
    /// Un poke reçu fait trembler la fenêtre.
    pub poke_shake: bool,
    /// Ma clé de rendez-vous, donnée à mes amis uniquement.
    pub rendezvous: String,
    /// Appels directs entre amis (ouvre un port pour être joignable).
    pub direct_calls: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let nickname = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .ok()
            .filter(|n| !n.is_empty() && n != "root")
            .unwrap_or_else(|| "Zoggeur".into());
        Self {
            nickname,
            servers: Vec::new(),
            mode: TransmitMode::Vad,
            vad_db: -45,
            volume: 1.0,
            denoise: true,
            bitrate: 48_000,
            input_device: None,
            output_device: None,
            ptt_key: 0xA3, // Ctrl droit
            share_height: 1080,
            share_fps: 15,
            share_audio: true,
            stage_layout: Default::default(),
            stage_height: 0.58,
            auto_download_images: true,
            accepted_rules: BTreeMap::new(),
            theme: "zogmate".into(),
            sounds: true,
            sound_volume: 0.8,
            sound_presence: true,
            sound_messages: true,
            friends: Vec::new(),
            show_people: true,
            accept_pokes: true,
            poke_shake: true,
            rendezvous: String::new(),
            direct_calls: true,
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        zogmate_client::net::config_dir().join("settings.toml")
    }

    pub fn load() -> Self {
        let migrated = zogmate_client::net::migrate_legacy_dir();
        let mut s: Self = std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default();
        if migrated {
            // Première ouverture sous le nouveau nom : on adopte ses couleurs.
            s.theme = "zogmate".into();
        }
        if s.rendezvous.len() != 40 {
            s.rendezvous = zogmate_client::net::random_hex(20);
            s.save();
        }
        s
    }

    pub fn save(&self) {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = toml::to_string_pretty(self) {
            let _ = std::fs::write(path, text);
        }
    }

    /// Mémorise un serveur (le plus récent en premier). Les favoris gardent
    /// leur place et ne sont jamais retirés automatiquement.
    pub fn remember_server(&mut self, address: &str, name: &str, password: Option<String>) {
        if let Some(b) = self.servers.iter_mut().find(|b| b.address == address) {
            b.name = name.into();
            b.password = password.clone();
            if b.favorite {
                return;
            }
        }
        let favorite = false;
        self.servers.retain(|b| b.address != address);
        let first_recent = self
            .servers
            .iter()
            .position(|b| !b.favorite)
            .unwrap_or(self.servers.len());
        self.servers.insert(
            first_recent,
            Bookmark {
                address: address.into(),
                name: name.into(),
                password,
                favorite,
                hosted: false,
            },
        );
        // Au plus 8 serveurs récents, en plus des favoris.
        let mut recents = 0;
        self.servers.retain(|b| {
            if b.favorite {
                return true;
            }
            recents += 1;
            recents <= 8
        });
    }

    pub fn is_favorite(&self, address: &str) -> bool {
        self.servers
            .iter()
            .any(|b| b.favorite && b.address == address)
    }

    /// Ajoute ou retire un serveur des favoris.
    pub fn set_favorite(&mut self, address: &str, name: &str, favorite: bool) {
        match self.servers.iter().position(|b| b.address == address) {
            Some(i) => {
                let mut b = self.servers.remove(i);
                b.favorite = favorite;
                let at = self
                    .servers
                    .iter()
                    .position(|x| !x.favorite)
                    .unwrap_or(self.servers.len());
                self.servers.insert(at, b);
            }
            None if favorite => {
                let at = self
                    .servers
                    .iter()
                    .position(|x| !x.favorite)
                    .unwrap_or(self.servers.len());
                self.servers.insert(
                    at,
                    Bookmark {
                        address: address.into(),
                        name: name.into(),
                        password: None,
                        favorite: true,
                        hosted: false,
                    },
                );
            }
            None => {}
        }
    }
}

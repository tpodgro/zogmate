//! Réglages du client, enregistrés dans le dossier de configuration.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zogspeak_client::audio::TransmitMode;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub address: String,
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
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
    pub auto_download_images: bool,
    /// Règlements acceptés : empreinte du serveur -> condensé du règlement.
    pub accepted_rules: BTreeMap<String, String>,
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
            auto_download_images: true,
            accepted_rules: BTreeMap::new(),
        }
    }
}

impl Settings {
    fn path() -> PathBuf {
        zogspeak_client::net::config_dir().join("settings.toml")
    }

    pub fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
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

    /// Mémorise un serveur (le plus récent en premier).
    pub fn remember_server(&mut self, address: &str, name: &str, password: Option<String>) {
        self.servers.retain(|b| b.address != address);
        self.servers.insert(
            0,
            Bookmark {
                address: address.into(),
                name: name.into(),
                password,
            },
        );
        self.servers.truncate(12);
    }
}

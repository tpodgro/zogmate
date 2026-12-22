//! Données persistantes du serveur : rôles, bannissements, clé de privilège,
//! canaux créés par les administrateurs, historique du chat, fichiers.

use crate::visitor::Origin;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use zogmate_proto::{BanInfo, ChatMessage, FileInfo, Reaction, Role};

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Chaîne hexadécimale aléatoire (source : générateur du système).
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("générateur aléatoire du système indisponible");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleEntry {
    pub role: Role,
    pub nickname: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedChannel {
    pub name: String,
    pub parent: Option<String>,
    pub password: Option<String>,
}

/// Un canal de la disposition enregistrée (voir `Persist::layout`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutChannel {
    pub name: String,
    /// Rang du canal parent dans la liste (toujours avant celui-ci).
    pub parent: Option<usize>,
    #[serde(default)]
    pub topic: String,
    pub password: Option<String>,
    pub max_clients: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open_listen: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Persist {
    /// Disposition complète des canaux permanents, dès qu'elle a été
    /// modifiée depuis l'application : elle prime alors sur le fichier de
    /// configuration et sur `channels`.
    layout: Option<Vec<LayoutChannel>>,
    /// Clé à usage unique donnant le rôle administrateur.
    privilege_key: Option<String>,
    roles: BTreeMap<String, RoleEntry>,
    bans: Vec<BanInfo>,
    channels: Vec<SavedChannel>,
    next_message_id: u64,
    /// Réglages modifiés depuis l'application (priment sur le fichier de configuration).
    #[serde(default)]
    settings: Option<zogmate_proto::ServerSettings>,
}

#[derive(Serialize, Deserialize)]
struct HistoryLine {
    channel: String,
    msg: ChatMessage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<Reaction>,
}

pub struct Store {
    dir: PathBuf,
    persist: Persist,
    history: HashMap<String, VecDeque<ChatMessage>>,
    history_size: usize,
    history_file: Option<std::fs::File>,
    /// Réactions par message (historique et messages récents).
    reactions: HashMap<u64, Vec<Reaction>>,
}

impl Store {
    pub fn open(dir: &Path, history_size: usize) -> Result<Self> {
        std::fs::create_dir_all(dir.join("files"))
            .with_context(|| format!("création de {}", dir.display()))?;
        let state_path = dir.join("server-state.json");
        let mut persist: Persist = match std::fs::read_to_string(&state_path) {
            Ok(t) => serde_json::from_str(&t)
                .with_context(|| format!("{} est corrompu", state_path.display()))?,
            Err(_) => Persist::default(),
        };
        persist.next_message_id = persist.next_message_id.max(1);

        // Historique : on recharge, on ne garde que les N derniers messages par
        // canal, et on réécrit le fichier pour qu'il ne grossisse pas sans fin.
        let hist_path = dir.join("history.jsonl");
        let mut history: HashMap<String, VecDeque<ChatMessage>> = HashMap::new();
        let mut reactions: HashMap<u64, Vec<Reaction>> = HashMap::new();
        if let Ok(text) = std::fs::read_to_string(&hist_path) {
            for line in text.lines() {
                if let Ok(h) = serde_json::from_str::<HistoryLine>(line) {
                    persist.next_message_id = persist.next_message_id.max(h.msg.id + 1);
                    if !h.reactions.is_empty() {
                        reactions.insert(h.msg.id, h.reactions);
                    }
                    let q = history.entry(h.channel).or_default();
                    q.push_back(h.msg);
                    if q.len() > history_size
                        && let Some(old) = q.pop_front()
                    {
                        reactions.remove(&old.id);
                    }
                }
            }
        }
        let mut store = Self {
            dir: dir.to_path_buf(),
            persist,
            history,
            history_size,
            history_file: None,
            reactions,
        };
        write_atomic(&hist_path, store.history_text().as_bytes())?;
        store.history_file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&hist_path)
            .ok();
        store.save();
        Ok(store)
    }

    fn save(&mut self) {
        let path = self.dir.join("server-state.json");
        match serde_json::to_vec_pretty(&self.persist) {
            Ok(data) => {
                if let Err(e) = write_atomic(&path, &data) {
                    tracing::error!("impossible d'enregistrer {} : {e}", path.display());
                }
            }
            Err(e) => tracing::error!("sérialisation de l'état : {e}"),
        }
    }

    // ---- Clé de privilège ----

    /// Crée la clé d'administration s'il n'y a encore aucun administrateur.
    pub fn ensure_privilege_key(&mut self) -> Option<String> {
        let has_admin = self.persist.roles.values().any(|r| r.role == Role::Admin);
        if has_admin {
            if self.persist.privilege_key.take().is_some() {
                self.save();
            }
            return None;
        }
        if self.persist.privilege_key.is_none() {
            self.persist.privilege_key = Some(random_hex(12));
            self.save();
        }
        self.persist.privilege_key.clone()
    }

    pub fn redeem_privilege_key(&mut self, key: &str, identity: &str, nickname: &str) -> bool {
        let ok = self
            .persist
            .privilege_key
            .as_deref()
            .is_some_and(|k| zogmate_proto::ct_eq(k, key.trim()));
        if ok {
            self.persist.privilege_key = None;
            self.set_role(identity, nickname, Role::Admin);
        }
        ok
    }

    // ---- Rôles ----

    pub fn role_of(&self, identity: &str) -> Role {
        self.persist
            .roles
            .get(identity)
            .map(|r| r.role)
            .unwrap_or_default()
    }

    pub fn set_role(&mut self, identity: &str, nickname: &str, role: Role) {
        if role == Role::Member {
            self.persist.roles.remove(identity);
        } else {
            self.persist.roles.insert(
                identity.to_string(),
                RoleEntry {
                    role,
                    nickname: nickname.to_string(),
                },
            );
        }
        self.save();
    }

    // ---- Bannissements ----

    pub fn find_ban(&mut self, identity: &str, origin: &Origin) -> Option<BanInfo> {
        let t = now();
        let before = self.persist.bans.len();
        self.persist.bans.retain(|b| b.until.is_none_or(|u| u > t));
        if self.persist.bans.len() != before {
            self.save();
        }
        let ip = origin.ip.to_string();
        self.persist
            .bans
            .iter()
            .find(|b| {
                b.identity.as_deref() == Some(identity)
                    || b.ip.is_some() && (b.ip == origin.ban || b.ip.as_ref() == Some(&ip))
            })
            .cloned()
    }

    pub fn add_ban(&mut self, ban: BanInfo) {
        self.persist.bans.push(ban);
        self.save();
    }

    pub fn bans(&self) -> Vec<BanInfo> {
        self.persist.bans.clone()
    }

    pub fn remove_ban(&mut self, index: usize) -> bool {
        if index < self.persist.bans.len() {
            self.persist.bans.remove(index);
            self.save();
            true
        } else {
            false
        }
    }

    // ---- Canaux créés par les administrateurs ----

    pub fn layout(&self) -> Option<Vec<LayoutChannel>> {
        self.persist.layout.clone()
    }

    pub fn save_layout(&mut self, layout: Vec<LayoutChannel>) {
        self.persist.layout = Some(layout);
        self.save();
    }

    pub fn saved_channels(&self) -> Vec<SavedChannel> {
        self.persist.channels.clone()
    }

    pub fn save_channel(&mut self, ch: SavedChannel) {
        self.persist.channels.push(ch);
        self.save();
    }

    pub fn forget_channel(&mut self, name: &str, parent: Option<&str>) {
        self.persist
            .channels
            .retain(|c| !(c.name == name && c.parent.as_deref() == parent));
        self.save();
    }

    // ---- Historique ----

    pub fn next_message_id(&mut self) -> u64 {
        let id = self.persist.next_message_id;
        self.persist.next_message_id += 1;
        id
    }

    pub fn push_history(&mut self, channel: &str, msg: &ChatMessage) {
        if self.history_size == 0 {
            return;
        }
        let q = self.history.entry(channel.to_string()).or_default();
        q.push_back(msg.clone());
        if q.len() > self.history_size
            && let Some(old) = q.pop_front()
        {
            self.reactions.remove(&old.id);
        }
        if let Some(f) = self.history_file.as_mut()
            && let Ok(mut line) = serde_json::to_string(&HistoryLine {
                channel: channel.to_string(),
                msg: msg.clone(),
                reactions: Vec::new(),
            })
        {
            line.push('\n');
            let _ = f.write_all(line.as_bytes());
        }
    }

    pub fn settings(&self) -> Option<zogmate_proto::ServerSettings> {
        self.persist.settings.clone()
    }

    pub fn set_settings(&mut self, s: zogmate_proto::ServerSettings) {
        self.persist.settings = Some(s);
        self.save();
    }

    /// Identité de l'auteur d'un message archivé.
    pub fn history_author(&self, id: u64) -> Option<String> {
        self.history
            .values()
            .flat_map(|q| q.iter())
            .find(|m| m.id == id)
            .map(|m| m.from_identity.clone())
    }

    /// Retire un message de l'historique (mémoire et fichier).
    pub fn remove_history(&mut self, id: u64) {
        self.reactions.remove(&id);
        let mut found = false;
        for q in self.history.values_mut() {
            let before = q.len();
            q.retain(|m| m.id != id);
            found |= q.len() != before;
        }
        if found {
            self.rewrite_history();
        }
    }

    /// Canal (clé d'historique) d'un message gardé dans l'historique.
    pub fn history_channel(&self, id: u64) -> Option<String> {
        self.history
            .iter()
            .find(|(_, q)| q.iter().any(|m| m.id == id))
            .map(|(c, _)| c.clone())
    }

    pub fn reactions(&self, id: u64) -> Vec<Reaction> {
        self.reactions.get(&id).cloned().unwrap_or_default()
    }

    /// Change les réactions d'un message. `live` : messages récents encore
    /// connus hors historique ; les réactions des autres sont oubliées.
    pub fn set_reactions(&mut self, id: u64, list: Vec<Reaction>, live: &[u64]) {
        if list.is_empty() {
            self.reactions.remove(&id);
        } else {
            self.reactions.insert(id, list);
        }
        let in_history: std::collections::HashSet<u64> = self
            .history
            .values()
            .flat_map(|q| q.iter().map(|m| m.id))
            .collect();
        self.reactions
            .retain(|k, _| in_history.contains(k) || live.contains(k));
        if in_history.contains(&id) {
            self.rewrite_history();
        }
    }

    /// Tout l'historique, une ligne JSON par message, du plus ancien au plus récent.
    fn history_text(&self) -> String {
        let mut all: Vec<(&String, &ChatMessage)> = self
            .history
            .iter()
            .flat_map(|(c, q)| q.iter().map(move |m| (c, m)))
            .collect();
        all.sort_by_key(|(_, m)| m.id);
        let mut out = String::new();
        for (channel, msg) in all {
            if let Ok(line) = serde_json::to_string(&HistoryLine {
                channel: channel.clone(),
                msg: msg.clone(),
                reactions: self.reactions(msg.id),
            }) {
                out.push_str(&line);
                out.push('\n');
            }
        }
        out
    }

    fn rewrite_history(&mut self) {
        let path = self.dir.join("history.jsonl");
        self.history_file = None;
        if write_atomic(&path, self.history_text().as_bytes()).is_ok() {
            self.history_file = std::fs::OpenOptions::new().append(true).open(&path).ok();
        }
    }

    pub fn history(&self, channel: &str) -> Vec<ChatMessage> {
        self.history
            .get(channel)
            .map(|q| {
                q.iter()
                    .map(|m| ChatMessage {
                        from: 0,
                        ..m.clone()
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    // ---- Fichiers ----

    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }
}

/// Chemins d'un fichier stocké. L'identifiant est validé : jamais de chemin
/// fourni par un client.
pub fn file_paths(files_dir: &Path, id: &str) -> Option<(PathBuf, PathBuf)> {
    if !zogmate_proto::valid_file_id(id) {
        return None;
    }
    Some((files_dir.join(id), files_dir.join(format!("{id}.json"))))
}

pub fn read_file_info(files_dir: &Path, id: &str) -> Option<FileInfo> {
    let (data, meta) = file_paths(files_dir, id)?;
    if !data.exists() {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(meta).ok()?).ok()
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

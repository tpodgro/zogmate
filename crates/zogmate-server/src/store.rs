//! Données persistantes du serveur : rôles, bannissements, clé de privilège,
//! canaux créés par les administrateurs, historique du chat, fichiers.

use crate::visitor::Origin;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zogmate_proto::card::{Card, CardBody};
use zogmate_proto::rights::{Access, Person, Rights, Staff};
use zogmate_proto::sparks::Proof;
use zogmate_proto::{
    BanInfo, Banner, ChatMessage, CustomRole, FileInfo, Look, Profile, Reaction, Role, RoleKey,
};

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
    /// Rôle ajouté (0 = aucun).
    #[serde(default)]
    pub custom: RoleKey,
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
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_only: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<Banner>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lock: Option<Vec<RoleKey>>,
    /// Privé : invisible à ceux qui ne peuvent pas entrer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_text: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_voice: bool,
    /// Pas de chuchotements venus d'un autre canal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_whispers: bool,
    /// Canal des personnes inactives.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub afk: bool,
    #[serde(default, skip_serializing_if = "Access::is_empty")]
    pub access: Access,
    /// Personnes bannies de ce canal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bans: Vec<BanInfo>,
    /// Identités à qui le mot de passe n'est plus demandé.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub known: BTreeSet<String>,
    /// Lieu du canal (0 = automatique).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub place: u8,
    /// Ce lieu s'impose à tout le monde.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub place_locked: bool,
    /// Protection face aux rôles qui ignorent verrou, mot de passe ou limite.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub guard: u8,
    /// Taille de l'écran du lobby, en pour cent (0 = au choix de chacun).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub screen_size: u8,
}

/// Ce bannissement dure-t-il encore ?
pub fn in_force(b: &BanInfo) -> bool {
    b.until.is_none_or(|u| u > now())
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Profil gardé, et quand il a servi pour la dernière fois.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SavedProfile {
    profile: Profile,
    #[serde(default)]
    look: Look,
    /// Chaîne Twitch (vide = aucune).
    #[serde(default)]
    twitch: String,
    /// Silhouette choisie (0 = automatique).
    #[serde(default, skip_serializing_if = "is_zero")]
    shape: u8,
    /// Tenue de sa flamme (voir `zogmate_proto::skin`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skin: Vec<u8>,
    /// Preuve de ce qu'elle a débloqué (voir `zogmate_proto::sparks`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof: Option<Proof>,
    seen: u64,
}

/// Profils gardés : au-delà, les plus anciens sont oubliés.
const MAX_PROFILES: usize = 400;

/// Un bot. Son jeton n'est gardé que par son empreinte.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedBot {
    pub identity: String,
    pub name: String,
    pub token_hash: String,
    #[serde(default)]
    pub reads_all: bool,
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
    /// Marque du serveur, tirée au hasard une fois pour toutes, qui figure
    /// dans les liens vers les messages.
    tag: String,
    banner: Option<Banner>,
    /// Messages épinglés par canal (clé d'historique, ou `GLOBAL`).
    pins: BTreeMap<String, Vec<ChatMessage>>,
    profiles: Vec<SavedProfile>,
    custom_roles: Vec<CustomRole>,
    /// Droits réglés à part de `RolePerms`, par rôle.
    rights: BTreeMap<RoleKey, Rights>,
    /// Force d'entrée des rôles où elle a été réglée.
    entry_powers: BTreeMap<RoleKey, u8>,
    /// Les modérateurs n'ignorent plus d'office les mots de passe : le droit a
    /// été retiré, une fois, des réglages enregistrés avant.
    passwords_hold: bool,
    /// Icônes des rôles qui n'ont pas celle d'origine.
    role_icons: BTreeMap<RoleKey, String>,
    /// Minutes d'inactivité avant le déplacement (0 = jamais).
    afk_minutes: u16,
    /// Minutes d'inactivité avant la déconnexion (0 = jamais).
    idle_kick: u16,
    /// Pokes par minute d'une même personne (0 = sans limite), si c'est réglé.
    poke_limit: Option<u16>,
    /// Messages éphémères ou sensibles.
    marks: BTreeMap<u64, Mark>,
    /// Sondages et évènements, par message.
    cards: BTreeMap<u64, SavedCard>,
    bots: Vec<SavedBot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedCard {
    card: Card,
    /// Les participants ont été prévenus du début de l'évènement.
    #[serde(default)]
    told: bool,
}

/// Ce qu'un message a de particulier.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    /// Heure (Unix) à laquelle il s'efface (0 = jamais).
    pub expires: u64,
    pub sensitive: bool,
    /// Fichier à effacer avec lui, même s'il n'est plus dans l'historique.
    pub file: Option<String>,
}

/// Clé des messages (archivés ou épinglés) de l'onglet Global. Un nom de canal ne peut pas
/// être vide, il n'y a donc pas de confusion possible.
pub const GLOBAL: &str = "";

/// Un fichier que plus rien ne cite est effacé après ce délai : un message privé
/// ou d'un canal temporaire n'est pas archivé, son fichier reste lisible un mois.
const ORPHAN_AFTER: Duration = Duration::from_secs(30 * 24 * 3600);

/// Lignes inutiles tolérées dans le fichier de l'historique, en plus d'une par
/// message archivé, avant de le réécrire.
const SPARE_LINES: usize = 5_000;

/// Une ligne de l'historique. Le même message peut revenir plus loin avec de
/// nouvelles réactions : la dernière ligne l'emporte.
#[derive(Serialize, Deserialize)]
struct HistoryLine {
    channel: String,
    msg: ChatMessage,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reactions: Vec<Reaction>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    edited: bool,
}

impl Persist {
    /// Avant le protocole 32, les modérateurs avaient d'office le droit d'ignorer
    /// les mots de passe, et enregistrer n'importe quel droit le notait ici.
    fn hold_passwords(&mut self) {
        if std::mem::replace(&mut self.passwords_hold, true) {
            return;
        }
        for (key, rights) in &mut self.rights {
            let staff = *key == Role::Moderator as RoleKey
                || (self.custom_roles.iter()).any(|r| r.id == *key && r.base == Role::Moderator);
            if staff {
                *rights &= !zogmate_proto::rights::NO_PASSWORD;
            }
        }
    }
}

pub struct Store {
    dir: PathBuf,
    persist: Persist,
    history: HashMap<String, VecDeque<ChatMessage>>,
    history_size: usize,
    history_file: Option<std::fs::File>,
    /// Lignes du fichier de l'historique, dont celles qui ne servent plus.
    history_lines: usize,
    /// Réactions par message (historique et messages récents).
    reactions: HashMap<u64, Vec<Reaction>>,
    /// Messages de l'historique modifiés par leur auteur.
    edited: HashSet<u64>,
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
        if persist.tag.is_empty() {
            persist.tag = random_hex(4);
        }
        persist.hold_passwords();

        // Historique : on recharge, on ne garde que les N derniers messages par
        // canal, et on réécrit le fichier pour qu'il ne grossisse pas sans fin.
        let hist_path = dir.join("history.jsonl");
        let mut lines: BTreeMap<u64, HistoryLine> = BTreeMap::new();
        if let Ok(text) = std::fs::read_to_string(&hist_path) {
            for line in text.lines() {
                if let Ok(h) = serde_json::from_str::<HistoryLine>(line) {
                    lines.insert(h.msg.id, h);
                }
            }
        }
        if let Some((last, _)) = lines.last_key_value() {
            persist.next_message_id = persist.next_message_id.max(last + 1);
        }
        let mut history: HashMap<String, VecDeque<ChatMessage>> = HashMap::new();
        let mut reactions: HashMap<u64, Vec<Reaction>> = HashMap::new();
        let mut edited: HashSet<u64> = HashSet::new();
        for (id, h) in lines {
            if !h.reactions.is_empty() {
                reactions.insert(id, h.reactions);
            }
            if h.edited {
                edited.insert(id);
            }
            let q = history.entry(h.channel).or_default();
            q.push_back(h.msg);
            if q.len() > history_size
                && let Some(old) = q.pop_front()
            {
                reactions.remove(&old.id);
                edited.remove(&old.id);
            }
        }
        let mut store = Self {
            dir: dir.to_path_buf(),
            persist,
            history,
            history_size,
            history_file: None,
            history_lines: 0,
            reactions,
            edited,
        };
        write_atomic(&hist_path, store.history_text(|_| true).as_bytes())?;
        store.history_file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&hist_path)
            .ok();
        store.history_lines = store.archived();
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

    /// Rôle précis : celui ajouté s'il existe encore, sinon celui d'origine.
    pub fn key_of(&self, identity: &str) -> RoleKey {
        let Some(entry) = self.persist.roles.get(identity) else {
            return 0;
        };
        match self.custom_role(entry.custom) {
            Some(r) => r.id,
            None => entry.role as RoleKey,
        }
    }

    pub fn custom_roles(&self) -> &[CustomRole] {
        &self.persist.custom_roles
    }

    pub fn custom_role(&self, key: RoleKey) -> Option<&CustomRole> {
        self.persist.custom_roles.iter().find(|r| r.id == key)
    }

    pub fn set_custom_roles(&mut self, roles: Vec<CustomRole>) {
        self.persist.custom_roles = roles;
        // Un rôle supprimé rend son rôle de base à ceux qui l'avaient. Son
        // numéro peut resservir : il ne doit rester à personne.
        let left: HashSet<RoleKey> = self.persist.custom_roles.iter().map(|r| r.id).collect();
        self.persist
            .rights
            .retain(|k, _| *k < zogmate_proto::FIRST_CUSTOM_ROLE || left.contains(k));
        self.persist
            .entry_powers
            .retain(|k, _| *k < zogmate_proto::FIRST_CUSTOM_ROLE || left.contains(k));
        self.persist
            .role_icons
            .retain(|k, _| *k < zogmate_proto::FIRST_CUSTOM_ROLE || left.contains(k));
        self.persist.roles.retain(|_, e| {
            if !left.contains(&e.custom) {
                e.custom = 0;
            }
            e.custom != 0 || e.role != Role::Member
        });
        self.save();
    }

    pub fn rights(&self, key: RoleKey) -> Option<Rights> {
        self.persist.rights.get(&key).copied()
    }

    pub fn set_rights(&mut self, list: &[(RoleKey, Rights)]) {
        self.persist.rights.extend(list.iter().copied());
        self.save();
    }

    /// Force d'entrée d'un rôle, réglée ou d'office.
    pub fn entry_power(&self, key: RoleKey) -> u8 {
        let set = self.persist.entry_powers.get(&key).copied();
        set.unwrap_or(zogmate_proto::rights::ENTRY_POWER)
    }

    pub fn set_entry_powers(&mut self, list: &[(RoleKey, u8)]) {
        self.persist.entry_powers.extend(list.iter().copied());
        self.save();
    }

    pub fn role_icons(&self) -> Vec<(RoleKey, String)> {
        let list = self.persist.role_icons.iter();
        list.map(|(k, icon)| (*k, icon.clone())).collect()
    }

    pub fn set_role_icons(&mut self, list: Vec<(RoleKey, String)>) {
        self.persist.role_icons = list.into_iter().collect();
        self.save();
    }

    /// Tous ceux qui ont un rôle, les plus importants d'abord.
    pub fn staff(&self) -> Vec<Staff> {
        let mut list: Vec<(&String, &RoleEntry)> = self.persist.roles.iter().collect();
        list.sort_by_key(|(_, e)| (std::cmp::Reverse(e.role), e.nickname.to_lowercase()));
        list.truncate(1000);
        list.into_iter()
            .map(|(identity, e)| Staff {
                person: Person {
                    identity: identity.clone(),
                    name: e.nickname.clone(),
                },
                role: self.key_of(identity),
            })
            .collect()
    }

    pub fn afk_minutes(&self) -> u16 {
        self.persist.afk_minutes
    }

    pub fn set_afk_minutes(&mut self, minutes: u16) {
        self.persist.afk_minutes = minutes;
        self.save();
    }

    pub fn idle_kick(&self) -> u16 {
        self.persist.idle_kick
    }

    pub fn set_idle_kick(&mut self, minutes: u16) {
        self.persist.idle_kick = minutes;
        self.save();
    }

    pub fn poke_limit(&self) -> u16 {
        let limit = self.persist.poke_limit;
        limit.unwrap_or(zogmate_proto::POKES_PER_MINUTE)
    }

    pub fn set_poke_limit(&mut self, limit: u16) {
        self.persist.poke_limit = Some(limit);
        self.save();
    }

    pub fn set_role(&mut self, identity: &str, nickname: &str, role: Role) {
        self.set_role_key(identity, nickname, role, 0);
    }

    pub fn set_role_key(&mut self, identity: &str, nickname: &str, role: Role, custom: RoleKey) {
        if role == Role::Member && custom == 0 {
            self.persist.roles.remove(identity);
        } else {
            self.persist.roles.insert(
                identity.to_string(),
                RoleEntry {
                    role,
                    custom,
                    nickname: nickname.to_string(),
                },
            );
        }
        self.save();
    }

    // ---- Bots ----

    pub fn bots(&self) -> &[SavedBot] {
        &self.persist.bots
    }

    pub fn bot(&self, identity: &str) -> Option<&SavedBot> {
        self.persist.bots.iter().find(|b| b.identity == identity)
    }

    /// Ajoute ce bot, ou remplace celui qui a la même identité.
    pub fn save_bot(&mut self, bot: SavedBot) {
        // L'équipe affiche le nom noté avec le rôle.
        if let Some(entry) = self.persist.roles.get_mut(&bot.identity) {
            entry.nickname = bot.name.clone();
        }
        let bots = &mut self.persist.bots;
        match bots.iter_mut().find(|b| b.identity == bot.identity) {
            Some(b) => *b = bot,
            None => bots.push(bot),
        }
        self.save();
    }

    /// Retire ce bot, et son rôle avec lui.
    pub fn remove_bot(&mut self, identity: &str) {
        self.persist.bots.retain(|b| b.identity != identity);
        self.persist.roles.remove(identity);
        self.save();
    }

    // ---- Bannissements ----

    pub fn find_ban(&mut self, identity: &str, origin: &Origin) -> Option<BanInfo> {
        let before = self.persist.bans.len();
        self.persist.bans.retain(in_force);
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

    /// Bannissements encore en cours.
    pub fn bans(&self) -> Vec<BanInfo> {
        let all = self.persist.bans.iter();
        all.filter(|b| in_force(b)).cloned().collect()
    }

    pub fn lift_ban(&mut self, ban: &BanInfo) -> bool {
        let at = self.persist.bans.iter().position(|b| b == ban);
        if let Some(i) = at {
            self.persist.bans.remove(i);
            self.save();
        }
        at.is_some()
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

    /// Archive un message. Renvoie le fichier de celui qui sort de l'historique
    /// pour lui faire place : à passer à [`Store::release_files`].
    pub fn push_history(&mut self, channel: &str, msg: &ChatMessage) -> Option<String> {
        if self.history_size == 0 {
            return None;
        }
        let q = self.history.entry(channel.to_string()).or_default();
        q.push_back(msg.clone());
        let old = (q.len() > self.history_size)
            .then(|| q.pop_front())
            .flatten();
        self.append_history(channel, msg);
        let old = old?;
        self.reactions.remove(&old.id);
        self.edited.remove(&old.id);
        old.file.map(|f| f.id)
    }

    /// Ajoute une ligne au fichier de l'historique.
    fn append_history(&mut self, channel: &str, msg: &ChatMessage) {
        let line = serde_json::to_string(&HistoryLine {
            channel: channel.to_string(),
            msg: msg.clone(),
            reactions: self.reactions(msg.id),
            edited: self.edited.contains(&msg.id),
        });
        if let Some(f) = self.history_file.as_mut()
            && let Ok(mut line) = line
        {
            line.push('\n');
            let _ = f.write_all(line.as_bytes());
            self.history_lines += 1;
        }
        // Messages sortis de l'historique et réactions remplacées restent dans le
        // fichier : on le réécrit sans eux, sans attendre le prochain démarrage.
        if self.history_lines > 2 * self.archived() + SPARE_LINES {
            self.rewrite_history();
        }
    }

    /// Messages archivés.
    fn archived(&self) -> usize {
        self.history.values().map(VecDeque::len).sum()
    }

    pub fn settings(&self) -> Option<zogmate_proto::ServerSettings> {
        self.persist.settings.clone()
    }

    pub fn set_settings(&mut self, s: zogmate_proto::ServerSettings) {
        self.persist.settings = Some(s);
        self.save();
    }

    /// Un message archivé ou épinglé, et la clé de son canal.
    pub fn find_message(&self, id: u64) -> Option<(&str, &ChatMessage)> {
        let mut archived = self.history.iter();
        let found = archived.find_map(|(c, q)| Some((c.as_str(), find_in(q, id)?)));
        found.or_else(|| {
            let mut pins = self.persist.pins.iter();
            pins.find_map(|(c, l)| Some((c.as_str(), l.iter().find(|m| m.id == id)?)))
        })
    }

    /// Change le texte d'un message, dans l'historique comme dans les messages
    /// épinglés. Vrai s'il était épinglé.
    pub fn edit_message(&mut self, id: u64, text: &str) -> bool {
        let mut archived = false;
        for m in self.history.values_mut().flatten().filter(|m| m.id == id) {
            m.text = text.to_string();
            archived = true;
        }
        if archived {
            self.edited.insert(id);
            self.rewrite_history();
        }
        let mut pinned = false;
        for m in self.persist.pins.values_mut().flatten() {
            if m.id == id {
                m.text = text.to_string();
                pinned = true;
            }
        }
        if pinned {
            self.save();
        }
        pinned
    }

    pub fn is_edited(&self, id: u64) -> bool {
        self.edited.contains(&id)
    }

    /// Un canal a changé de nom ou de place : son historique et ses messages
    /// épinglés suivent, comme ceux de ses sous-canaux.
    pub fn rename_channel(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        let below = format!("{old}/");
        let moved = |key: &str| {
            if key == old {
                Some(new.to_string())
            } else {
                key.strip_prefix(&below).map(|rest| format!("{new}/{rest}"))
            }
        };
        let keys: Vec<String> = self.history.keys().cloned().collect();
        let mut changed = false;
        let mut taken = Vec::new();
        for key in keys {
            if let Some(to) = moved(&key)
                && let Some(q) = self.history.remove(&key)
            {
                taken.push((to, q));
                changed = true;
            }
        }
        self.history.extend(taken);
        if changed {
            self.rewrite_history();
        }
        let pins = std::mem::take(&mut self.persist.pins);
        self.persist.pins = pins
            .into_iter()
            .map(|(key, list)| (moved(&key).unwrap_or(key), list))
            .collect();
        self.save();
    }

    /// Un canal est supprimé : son historique et ses messages épinglés aussi.
    /// Renvoie leurs fichiers, à passer à [`Store::release_files`] ou à
    /// [`Store::keep_a_while`].
    pub fn drop_channel(&mut self, key: &str) -> Vec<String> {
        let mut files = Vec::new();
        if let Some(q) = self.history.remove(key) {
            for m in q {
                self.reactions.remove(&m.id);
                self.edited.remove(&m.id);
                files.extend(m.file.map(|f| f.id));
            }
            self.rewrite_history();
        }
        if let Some(pins) = self.persist.pins.remove(key) {
            files.extend(pins.into_iter().filter_map(|m| Some(m.file?.id)));
            self.save();
        }
        files
    }

    // ---- Messages éphémères et sensibles ----

    pub fn mark(&self, id: u64) -> Option<&Mark> {
        self.persist.marks.get(&id)
    }

    /// Tous les messages encore connus : historique, épingles, et `live`.
    fn known(&self, live: &[u64]) -> HashSet<u64> {
        self.history
            .values()
            .flatten()
            .chain(self.persist.pins.values().flatten())
            .map(|m| m.id)
            .chain(live.iter().copied())
            .collect()
    }

    /// `live` : messages récents encore connus hors historique ; les marques
    /// permanentes des messages oubliés partent avec eux.
    pub fn set_mark(&mut self, id: u64, mark: Mark, live: &[u64]) {
        let known = self.known(live);
        self.persist
            .marks
            .retain(|k, m| m.expires > 0 || known.contains(k));
        self.persist.marks.insert(id, mark);
        self.save();
    }

    // ---- Sondages et évènements ----

    pub fn card(&self, id: u64) -> Option<&Card> {
        self.persist.cards.get(&id).map(|c| &c.card)
    }

    pub fn add_card(&mut self, id: u64, card: Card, live: &[u64]) {
        let known = self.known(live);
        self.persist.cards.retain(|k, _| known.contains(k));
        self.persist
            .cards
            .insert(id, SavedCard { card, told: false });
        self.save();
    }

    /// Change un sondage ou un évènement encore connu.
    pub fn change_card(&mut self, id: u64, change: impl FnOnce(&mut Card)) -> Option<Card> {
        let saved = self.persist.cards.get_mut(&id)?;
        let before = saved.card.clone();
        change(&mut saved.card);
        let after = saved.card.clone();
        if after != before {
            self.save();
        }
        Some(after)
    }

    pub fn drop_card(&mut self, id: u64) {
        if self.persist.cards.remove(&id).is_some() {
            self.save();
        }
    }

    /// Évènements qui viennent de commencer. Chacun n'est rendu qu'une fois, et
    /// pas s'il a commencé pendant que le serveur était éteint depuis longtemps.
    pub fn started_events(&mut self, now: u64) -> Vec<(u64, Card)> {
        let mut out = Vec::new();
        let mut changed = false;
        for (id, c) in &mut self.persist.cards {
            let CardBody::Event(e) = &c.card.body else {
                continue;
            };
            if c.told || e.start > now {
                continue;
            }
            c.told = true;
            changed = true;
            if now - e.start < 900 {
                out.push((*id, c.card.clone()));
            }
        }
        if changed {
            self.save();
        }
        out
    }

    /// Messages dont l'heure est passée.
    pub fn expired(&self, now: u64) -> Vec<u64> {
        let marks = self.persist.marks.iter();
        marks
            .filter(|(_, m)| m.expires > 0 && m.expires <= now)
            .map(|(id, _)| *id)
            .collect()
    }

    /// Oublie la marque d'un message effacé. Renvoie son fichier.
    pub fn drop_mark(&mut self, id: u64) -> Option<String> {
        let mark = self.persist.marks.remove(&id)?;
        self.save();
        mark.file
    }

    // ---- Messages épinglés ----

    pub fn pins(&self, key: &str) -> Vec<ChatMessage> {
        self.persist.pins.get(key).cloned().unwrap_or_default()
    }

    pub fn set_pins(&mut self, key: &str, list: Vec<ChatMessage>) {
        if list.is_empty() {
            self.persist.pins.remove(key);
        } else {
            self.persist.pins.insert(key.to_string(), list);
        }
        self.save();
    }

    // ---- Personnalisation ----

    pub fn tag(&self) -> &str {
        &self.persist.tag
    }

    pub fn profiles(&self) -> impl Iterator<Item = &Profile> {
        self.persist.profiles.iter().map(|p| &p.profile)
    }

    pub fn looks(&self) -> impl Iterator<Item = &Look> {
        let all = self.persist.profiles.iter().map(|p| &p.look);
        all.filter(|l| !l.is_empty())
    }

    /// Chaînes Twitch : identité, chaîne.
    pub fn twitch(&self) -> impl Iterator<Item = (&str, &str)> {
        let all = self.persist.profiles.iter();
        all.map(|p| (p.profile.identity.as_str(), p.twitch.as_str()))
            .filter(|(_, channel)| !channel.is_empty())
    }

    /// Enregistre une chaîne Twitch. Renvoie faux si elle n'a pas changé.
    pub fn set_twitch(&mut self, identity: &str, twitch: String) -> bool {
        let old = self.saved_profile(identity);
        if old.twitch == twitch {
            return false;
        }
        self.keep_profile(SavedProfile { twitch, ..old });
        true
    }

    /// Silhouettes choisies : identité, numéro.
    pub fn shapes(&self) -> impl Iterator<Item = (&str, u8)> {
        let all = self.persist.profiles.iter();
        all.map(|p| (p.profile.identity.as_str(), p.shape))
            .filter(|(_, shape)| *shape != 0)
    }

    /// Enregistre une silhouette. Renvoie faux si elle n'a pas changé.
    pub fn set_shape(&mut self, identity: &str, shape: u8) -> bool {
        let old = self.saved_profile(identity);
        if old.shape == shape {
            return false;
        }
        self.keep_profile(SavedProfile { shape, ..old });
        true
    }

    /// Tenues choisies, par identité.
    pub fn skins(&self) -> impl Iterator<Item = (&str, &[u8])> {
        let all = self.persist.profiles.iter();
        all.map(|p| (p.profile.identity.as_str(), p.skin.as_slice()))
            .filter(|(_, skin)| !skin.is_empty())
    }

    /// Enregistre une tenue. Renvoie faux si elle n'a pas changé.
    pub fn set_skin(&mut self, identity: &str, skin: Vec<u8>) -> bool {
        let old = self.saved_profile(identity);
        if old.skin == skin {
            return false;
        }
        self.keep_profile(SavedProfile { skin, ..old });
        true
    }

    /// Preuves d'objets débloqués.
    pub fn proofs(&self) -> impl Iterator<Item = &Proof> {
        self.persist
            .profiles
            .iter()
            .filter_map(|p| p.proof.as_ref())
    }

    pub fn proof(&self, identity: &str) -> Option<&Proof> {
        self.proofs().find(|p| p.identity == identity)
    }

    /// Enregistre une preuve (vide = oubliée). Renvoie faux si elle n'a pas changé.
    pub fn set_proof(&mut self, proof: Proof) -> bool {
        let old = self.saved_profile(&proof.identity);
        let new = (!proof.body.is_empty()).then(|| proof.clone());
        if old.proof == new {
            return false;
        }
        self.keep_profile(SavedProfile { proof: new, ..old });
        true
    }

    /// Enregistre un profil (vide = oublié). Renvoie faux s'il n'a pas changé.
    pub fn set_profile(&mut self, profile: Profile) -> bool {
        let old = self.saved_profile(&profile.identity);
        if old.profile == profile {
            return false;
        }
        self.keep_profile(SavedProfile { profile, ..old });
        true
    }

    /// Enregistre une apparence. Renvoie faux si elle n'a pas changé.
    pub fn set_look(&mut self, look: Look) -> bool {
        let old = self.saved_profile(&look.identity);
        if old.look == look {
            return false;
        }
        self.keep_profile(SavedProfile { look, ..old });
        true
    }

    fn saved_profile(&self, identity: &str) -> SavedProfile {
        let mut all = self.persist.profiles.iter();
        let known = all.find(|p| p.profile.identity == identity).cloned();
        let mut saved = known.unwrap_or_default();
        // Un profil d'avant la 0.19 n'a pas d'apparence.
        saved.profile.identity = identity.to_string();
        saved.look.identity = identity.to_string();
        saved
    }

    fn keep_profile(&mut self, mut saved: SavedProfile) {
        let list = &mut self.persist.profiles;
        list.retain(|p| p.profile.identity != saved.profile.identity);
        let p = &saved.profile;
        if p.avatar.is_some()
            || !p.about.is_empty()
            || !saved.look.is_empty()
            || !saved.twitch.is_empty()
            || saved.shape != 0
            || !saved.skin.is_empty()
            || saved.proof.is_some()
        {
            saved.seen = now();
            list.push(saved);
        }
        if list.len() > MAX_PROFILES
            && let Some(i) = (0..list.len()).min_by_key(|&i| list[i].seen)
        {
            list.remove(i);
        }
        self.save();
    }

    /// Cette personne vient de passer : son profil reste.
    pub fn touch_profile(&mut self, identity: &str) {
        let mut all = self.persist.profiles.iter_mut();
        if let Some(p) = all.find(|p| p.profile.identity == identity) {
            // Enregistré avec la prochaine modification : rien ne presse.
            p.seen = now();
        }
    }

    pub fn banner(&self) -> Option<Banner> {
        self.persist.banner.clone()
    }

    pub fn set_banner(&mut self, banner: Option<Banner>) {
        self.persist.banner = banner;
        self.save();
    }

    /// Retire un message de l'historique (mémoire et fichier) et des sauvegardes.
    pub fn remove_history(&mut self, id: u64) {
        self.reactions.remove(&id);
        self.edited.remove(&id);
        let mut found = false;
        for q in self.history.values_mut() {
            let before = q.len();
            q.retain(|m| m.id != id);
            found |= q.len() != before;
        }
        if found {
            self.rewrite_history();
        }
        if found || self.persist.pins.values().flatten().any(|m| m.id == id) {
            crate::backup::forget_message(&self.dir, id);
        }
    }

    pub fn reactions(&self, id: u64) -> Vec<Reaction> {
        self.reactions.get(&id).cloned().unwrap_or_default()
    }

    /// Change les réactions d'un message.
    pub fn set_reactions(&mut self, id: u64, list: Vec<Reaction>) {
        if list.is_empty() {
            self.reactions.remove(&id);
        } else {
            self.reactions.insert(id, list);
        }
        let archived = self
            .history
            .iter()
            .find_map(|(key, q)| Some((key.clone(), find_in(q, id)?.clone())));
        if let Some((key, msg)) = archived {
            self.append_history(&key, &msg);
        }
    }

    /// Un message n'est plus parmi les récents : ses réactions ne servent plus,
    /// sauf s'il est archivé.
    pub fn forget_recent(&mut self, id: u64) {
        if self.reactions.contains_key(&id) && self.find_message(id).is_none() {
            self.reactions.remove(&id);
        }
    }

    /// Tout l'historique, une ligne JSON par message, du plus ancien au plus récent.
    fn history_text(&self, keep: impl Fn(&ChatMessage) -> bool) -> String {
        let mut all: Vec<(&String, &ChatMessage)> = self
            .history
            .iter()
            .flat_map(|(c, q)| q.iter().map(move |m| (c, m)))
            .collect();
        all.sort_by_key(|(_, m)| m.id);
        let mut out = String::new();
        for (channel, msg) in all.into_iter().filter(|(_, m)| keep(m)) {
            if let Ok(line) = serde_json::to_string(&HistoryLine {
                channel: channel.clone(),
                msg: msg.clone(),
                reactions: self.reactions(msg.id),
                edited: self.edited.contains(&msg.id),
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
        // Même si la réécriture échoue, l'ancien fichier est entier : on continue
        // à y écrire, et on n'y revient qu'après d'autres messages.
        if let Err(e) = write_atomic(&path, self.history_text(|_| true).as_bytes()) {
            tracing::error!("impossible de réécrire {} : {e}", path.display());
        }
        self.history_lines = self.archived();
        self.history_file = std::fs::OpenOptions::new().append(true).open(&path).ok();
    }

    /// Messages archivés d'avant `before` (tous si `None`), du plus ancien au plus
    /// récent : au plus `count`, et pas plus de `max_text` octets de texte. Dit
    /// aussi s'il en reste de plus anciens.
    pub fn history(
        &self,
        channel: &str,
        before: Option<u64>,
        count: usize,
        max_text: usize,
    ) -> (Vec<ChatMessage>, bool) {
        let Some(q) = self.history.get(channel) else {
            return (Vec::new(), false);
        };
        let end = before.map_or(q.len(), |b| q.partition_point(|m| m.id < b));
        let mut room = max_text;
        let fits = |m: &&ChatMessage| {
            let fits = m.text.len() <= room;
            room = room.saturating_sub(m.text.len());
            fits
        };
        let kept = q.range(..end).rev().take(count).take_while(fits).count();
        let list = q.range(end - kept..end).map(|m| ChatMessage {
            from: 0,
            ..m.clone()
        });
        (list.collect(), end > kept)
    }

    /// Cherche `words` (déjà passés par [`fold`]) dans au plus `scan` messages d'un
    /// canal, en remontant depuis `before`. Renvoie les messages trouvés, du plus
    /// récent au plus ancien, et d'où reprendre (`None` : tout est lu).
    pub fn search(
        &self,
        channel: &str,
        words: &[String],
        before: u64,
        scan: usize,
    ) -> (Vec<ChatMessage>, Option<u64>) {
        let Some(q) = self.history.get(channel) else {
            return (Vec::new(), None);
        };
        let end = q.partition_point(|m| m.id < before);
        let start = end.saturating_sub(scan);
        let found = q.range(start..end).rev().filter(|m| {
            let mut text = fold(&m.text);
            if let Some(f) = &m.file {
                text.push(' ');
                text.push_str(&fold(&f.name));
            }
            words.iter().all(|w| text.contains(w))
        });
        let found = found.map(|m| ChatMessage {
            from: 0,
            ..m.clone()
        });
        let next = (start > 0).then(|| q[start].id);
        (found.collect(), next)
    }

    // ---- Fichiers ----

    pub fn files_dir(&self) -> PathBuf {
        self.dir.join("files")
    }

    /// Fichiers cités par un message archivé.
    fn archived_files(&self) -> impl Iterator<Item = &str> {
        let all = self.history.values().flatten();
        all.filter_map(|m| Some(m.file.as_ref()?.id.as_str()))
    }

    /// Efface ces fichiers, sauf ceux qui servent encore : autre message, message
    /// épinglé, image de profil, bannière... `recent` : fichiers des messages
    /// récents qui ne sont pas archivés.
    pub fn release_files(&self, files: Vec<String>, recent: &HashSet<&str>) {
        if files.is_empty() {
            return;
        }
        let Ok(state) = serde_json::to_string(&self.persist) else {
            return;
        };
        for id in files {
            let used = recent.contains(id.as_str())
                || state.contains(&id)
                || self.archived_files().any(|f| f == id);
            if !used && let Some((data, meta)) = file_paths(&self.files_dir(), &id) {
                let _ = std::fs::remove_file(data);
                let _ = std::fs::remove_file(meta);
            }
        }
    }

    /// Ces fichiers ne sont plus cités, mais une sauvegarde peut les ramener : le
    /// délai avant leur effacement repart de maintenant.
    pub fn keep_a_while(&self, files: Vec<String>) {
        for id in files {
            if let Some((data, meta)) = file_paths(&self.files_dir(), &id) {
                for path in [data, meta] {
                    if let Ok(f) = std::fs::File::options().append(true).open(path) {
                        let _ = f.set_modified(std::time::SystemTime::now());
                    }
                }
            }
        }
    }

    /// Efface les fichiers que plus rien ne cite depuis longtemps, et les envois
    /// restés en plan. Renvoie leur nombre.
    pub fn sweep_files(&self, recent: &HashSet<&str>) -> usize {
        let Ok(state) = serde_json::to_string(&self.persist) else {
            return 0;
        };
        // Tout ce qui, dans l'état, ressemble à un numéro de fichier.
        let cited = state.split('"').filter(|t| zogmate_proto::valid_file_id(t));
        let cited: HashSet<&str> = cited.chain(self.archived_files()).collect();
        let Ok(dir) = std::fs::read_dir(self.files_dir()) else {
            return 0;
        };
        let mut swept = 0;
        for entry in dir.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let id = name.split('.').next().unwrap_or_default();
            let used = recent.contains(id) || cited.contains(id);
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > ORPHAN_AFTER));
            if !zogmate_proto::valid_file_id(id) || used || !old {
                continue;
            }
            if std::fs::remove_file(entry.path()).is_ok() && name == id {
                swept += 1;
            }
        }
        swept
    }

    // ---- Sauvegarde ----

    /// Ce qui va dans une sauvegarde : l'état et l'historique, sans les messages
    /// éphémères, qui ne doivent survivre nulle part.
    pub fn snapshot(&self) -> Result<(Vec<u8>, String)> {
        let state = serde_json::to_vec_pretty(&self.persist)?;
        let brief = |m: &ChatMessage| self.mark(m.id).is_some_and(|k| k.expires > 0);
        Ok((state, self.history_text(|m| !brief(m))))
    }
}

/// Message `id` d'une file rangée par numéro.
fn find_in(q: &VecDeque<ChatMessage>, id: u64) -> Option<&ChatMessage> {
    q.get(q.partition_point(|m| m.id < id))
        .filter(|m| m.id == id)
}

/// Texte tel qu'on le compare dans une recherche : sans majuscules ni accents.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => out.push('a'),
            'ç' => out.push('c'),
            'è' | 'é' | 'ê' | 'ë' => out.push('e'),
            'ì' | 'í' | 'î' | 'ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => out.push('o'),
            'ù' | 'ú' | 'û' | 'ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'œ' => out.push_str("oe"),
            'æ' => out.push_str("ae"),
            '’' => out.push('\''),
            // Accent posé à part, comme les écrit macOS.
            '\u{300}'..='\u{36f}' => {}
            _ => out.push(c),
        }
    }
    out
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

/// Écrit un fichier que seul ce compte de l'ordinateur peut lire, dès sa création.
/// Sous Windows, ce sont les droits du dossier qui comptent.
pub fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    // Le fichier existait peut-être déjà, ouvert à tous.
    #[cfg(unix)]
    file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    file.write_all(data)
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension("tmp");
    write_private(&tmp, data)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::rights::{NO_LIMIT, NO_PASSWORD};

    /// Le fichier de l'historique ne grossit pas sans fin, et rien de ce qui est
    /// gardé ne s'y perd.
    #[test]
    fn the_history_file_stays_short() {
        let dir = std::env::temp_dir().join(format!("zogmate-histoire-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut store = Store::open(&dir, 10).unwrap();
        let most = SPARE_LINES + 2 * 10 + 1;
        for id in 1..=(2 * most as u64) {
            let msg = ChatMessage {
                id,
                time: 0,
                from: 0,
                from_name: "Alice".into(),
                from_identity: String::new(),
                target: zogmate_proto::ChatTarget::Server,
                text: format!("message {id}"),
                file: None,
            };
            store.push_history("Accueil", &msg);
        }
        let text = std::fs::read_to_string(dir.join("history.jsonl")).unwrap();
        assert!(text.lines().count() <= most);
        let before = store.history_text(|_| true);
        drop(store);
        let again = Store::open(&dir, 10).unwrap();
        assert_eq!(again.history_text(|_| true), before);
        assert_eq!(before.lines().count(), 10);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Le droit d'ignorer les mots de passe est retiré une fois aux modérateurs.
    /// Rendu ensuite par un administrateur, il reste.
    #[test]
    fn moderators_lose_the_old_password_right_once() {
        let both = NO_PASSWORD | NO_LIMIT;
        let mut old: Persist =
            serde_json::from_str(&format!(r#"{{"rights":{{"0":{both},"1":{both}}}}}"#)).unwrap();
        old.hold_passwords();
        assert_eq!((old.rights[&0], old.rights[&1]), (both, NO_LIMIT));
        old.rights.insert(1, both);
        let text = serde_json::to_string(&old).unwrap();
        let mut again: Persist = serde_json::from_str(&text).unwrap();
        again.hold_passwords();
        assert_eq!(again.rights[&1], both);
    }
}

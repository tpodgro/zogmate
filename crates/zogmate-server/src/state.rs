//! État partagé du serveur : canaux, clients, rôles, relais voix et écran.

mod bots;
pub mod desk;
mod glance;
mod table;

pub use bots::ELSEWHERE;

use crate::config::Config;
use crate::limits::{self, Flow, HostLimits, Second};
use crate::link::{self, Link};
use crate::store::{self, SavedChannel, Store, now};
use crate::visitor::Origin;
use anyhow::{Result, bail};
use bytes::Bytes;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use zogmate_proto::alias::Chosen;
use zogmate_proto::card::{Card, CardBody, GOING, MAYBE};
use zogmate_proto::rights::{self, Access, ChannelAccess, Rights};
use zogmate_proto::sparks::Proof;
use zogmate_proto::{
    BanInfo, Banner, BannerRef, ChannelExtra, ChannelId, ChannelInfo, ChannelRule, ChannelSilence,
    ChatMessage, ChatTarget, ClientId, ClientInfo, ClientMsg, CustomRole, FIRST_CUSTOM_ROLE, Look,
    MAX_CHAT, MAX_SEARCH, Marks, OpenShare, Permissions, Profile, Reach, Role, RoleKey, RolePerms,
    ScreenStreamHeader, ServerMsg, ServerSettings, StreamResponse, TwitchLink, VoiceUp, ct_eq,
    sanitize_name,
};

mod overview;
mod veil;

/// File d'envoi bornée par client : un client trop lent est déconnecté au
/// lieu de faire grossir la mémoire du serveur.
pub const CLIENT_QUEUE: usize = 1024;
pub const MAX_NICK: usize = 32;
pub const MAX_CHANNEL_NAME: usize = 40;

/// Nom de canal nettoyé pour l'affichage. « / » et « \ » sont réservés : ils
/// séparent les noms dans le chemin d'un canal ([`Server::channel_key`]).
fn clean_channel_name(name: &str) -> Option<String> {
    let name = sanitize_name(name, MAX_CHANNEL_NAME)?;
    (!name.contains(['/', '\\'])).then_some(name)
}
/// Texte envoyé d'un coup avec l'historique d'un canal : au-delà, les plus
/// anciens messages restent sur le serveur (une trame tient dans 1 Mo).
const MAX_HISTORY_TEXT: usize = 600 * 1024;
/// Messages envoyés à l'ouverture d'un canal, puis à chaque fois qu'on remonte.
const HISTORY_PAGE: usize = 100;
/// Résultats d'une recherche envoyés d'un coup.
const SEARCH_PAGE: usize = 50;
/// Messages parcourus d'affilée par une recherche avant de laisser passer la
/// voix, qui attend le même verrou.
const SEARCH_STEP: usize = 500;
/// Longueur d'un message épinglé, en caractères.
const MAX_PIN: usize = 2000;
/// Images en attente par spectateur avant de sauter jusqu'à la prochaine image clé.
const VIEWER_QUEUE: usize = 8;
/// Une image complète revient au moins à ce rythme tant que l'image bouge : un clip
/// commence par l'une d'elles.
const KEY_EVERY: Duration = Duration::from_secs(10);
/// Anti-flood du chat : rafale de 6 messages puis 1 message par seconde.
const CHAT_BURST: f32 = 6.0;
/// Anti-flood général (toutes les commandes de contrôle) : une rafale large,
/// jamais atteinte par un usage humain.
const ACTION_BURST: f32 = 40.0;
/// Jetons d'action rendus par seconde.
const ACTION_PER_SEC: f32 = 25.0;
/// Nombre de messages récents gardés en mémoire (modification, suppression, liens).
const RECENT_MESSAGES: usize = 5000;
/// Paquets voix max par seconde et par client (50 en usage normal).
const VOICE_PER_SEC: u32 = 120;
/// Taille d'un paquet de voix, au plus. Opus reste sous 1275 octets, comme un
/// datagramme QUIC, mais un navigateur passe par un WebSocket.
const MAX_VOICE: usize = 4096;

struct Viewer {
    tx: mpsc::Sender<Bytes>,
    /// Depuis quand il regarde.
    since: Instant,
    synced: bool,
    /// Sait lire le H.264.
    h264: bool,
}

struct Share {
    generation: u64,
    viewers: HashMap<ClientId, Viewer>,
    ctrl: mpsc::Sender<StreamResponse>,
    reader: Option<tokio::task::AbortHandle>,
    last_key_request: Option<Instant>,
    /// Dernière image complète reçue.
    last_key: Option<Instant>,
    /// Ce qu'on a dit à celui qui partage : le H.264 est-il permis ? `None` :
    /// son application ne connaît pas la question.
    h264: Option<bool>,
    /// À qui il se montre. `None` : son application ne demande rien, et ceux qui
    /// peuvent entrer dans le canal le voient.
    reach: Option<Reach>,
    /// Canal fermé depuis lequel on a voulu le montrer à tout le serveur. Dans un
    /// autre canal fermé, il se referme (voir [`Server::narrow_shares_locked`]).
    sealed: Option<ChannelId>,
    /// Ce que son auteur envoie.
    flow: Flow,
}

impl Share {
    /// Choisit à qui il se montre. `from` : le canal où ce choix a été fait ;
    /// `here` : celui où est son auteur, et s'il est fermé.
    fn aim(&mut self, reach: Reach, from: ChannelId, here: ChannelId, closed: bool) {
        let elsewhere = closed && from != here;
        self.reach = Some(if elsewhere { Reach::Channel } else { reach });
        self.sealed = (closed && !elsewhere).then_some(here);
    }

    /// Le H.264 n'est permis que si tous ceux qui regardent le lisent. Prévient
    /// celui qui partage quand cela change.
    fn choose_codec(&mut self) {
        let all = self.viewers.values().all(|v| v.h264);
        if self.h264.is_some_and(|h| h != all)
            && self.ctrl.try_send(StreamResponse::H264(all)).is_ok()
        {
            self.h264 = Some(all);
        }
    }

    fn request_keyframe(&mut self) {
        if self
            .last_key_request
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.last_key_request = Some(Instant::now());
        let _ = self.ctrl.try_send(StreamResponse::KeyframeRequest);
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        if let Some(r) = self.reader.take() {
            r.abort();
        }
    }
}

struct Client {
    info: ClientInfo,
    /// Un programme, pas une personne (voir `state/bots.rs`).
    bot: bool,
    /// Rôle précis (`info.role` n'en donne que la base).
    key: RoleKey,
    link: Link,
    tx: mpsc::Sender<ServerMsg>,
    origin: Origin,
    chat_tokens: f32,
    /// Sa dernière réaction dans une partie.
    cheered: Option<Instant>,
    /// Le dernier objet qu'il a lancé sur un joueur.
    threw: Option<Instant>,
    chat_last: Instant,
    /// Anti-flood général (voir [`Server::allow_action`]).
    act_tokens: f32,
    act_last: Instant,
    voice_count: u32,
    voice_window: Instant,
    share_count: u32,
    share_window: Instant,
    /// Envois de fichiers en cours (plafonnés pour borner l'usage du disque).
    uploads: u32,
    /// Page web qui joue aussi le son des partages (les anciennes l'ignorent).
    hears_shares: bool,
    /// Sait lire les partages en H.264.
    h264: bool,
    share: Option<Share>,
    /// Son partage emporte les voix de son canal.
    share_voices: bool,
    /// Pas de chuchotements pendant que cette personne partage son écran.
    share_no_whispers: bool,
    leave_reason: Option<String>,
    accept_pokes: bool,
    /// Ma limite de pokes, à la place de celle du serveur (0 = sans limite).
    poke_limit: Option<u16>,
    /// Pokes reçus depuis moins de `POKE_WINDOW` : l'identité de qui, et quand.
    pokes: Vec<(String, Instant)>,
    /// Version du protocole comprise par ce client : on ne lui envoie que les
    /// messages qu'elle connaît.
    protocol: u32,
    /// Canaux dont il lit le tchat sans y être.
    reading: HashSet<ChannelId>,
    /// Bot : canaux où on lui a parlé. Il peut y répondre sans y entrer.
    called_in: HashSet<ChannelId>,
    /// Bot : ses commandes, sans « ! » et en minuscules. Elles et leurs réponses
    /// ne se montrent qu'à la personne qui les écrit.
    commands: HashSet<String>,
    /// Personnes qui m'ont écrit en privé alors que je ne les vois pas : je peux
    /// leur répondre.
    talks: HashSet<ClientId>,
    /// Canaux protégés dont il a déjà donné le mot de passe.
    unlocked: HashSet<ChannelId>,
    /// Destinataire de mes chuchotements.
    whisper: Option<ClientId>,
    /// Canal ouvert que j'écoute en plus du mien.
    listening: Option<ChannelId>,
    /// Canal dont je regarde la partie sans y être.
    watching: Option<ChannelId>,
    /// Droits de son rôle, sans les réglages des canaux.
    rights: Rights,
    /// Force d'entrée de son rôle.
    entry: u8,
    /// Arrivée sur le serveur, et dernière fois que la personne a parlé,
    /// écrit ou agi.
    since: Instant,
    active: Instant,
    /// Inactive depuis assez longtemps pour que sa flamme dorme.
    asleep: bool,
    /// Canaux et personnes qui lui sont cachés (voir `veil.rs`).
    veil: std::cell::RefCell<veil::Veil>,
}

impl Client {
    /// Quelqu'un qui arrive, avant d'avoir rien fait.
    #[allow(clippy::too_many_arguments)]
    fn new(
        info: ClientInfo,
        bot: bool,
        key: RoleKey,
        link: Link,
        tx: mpsc::Sender<ServerMsg>,
        protocol: u32,
        rights: Rights,
        entry: u8,
    ) -> Self {
        let now_i = Instant::now();
        let origin = link.origin();
        Self {
            info,
            bot,
            key,
            link,
            tx,
            origin,
            chat_tokens: CHAT_BURST,
            cheered: None,
            threw: None,
            chat_last: now_i,
            act_tokens: ACTION_BURST,
            act_last: now_i,
            voice_count: 0,
            voice_window: now_i,
            share_count: 0,
            share_window: now_i,
            uploads: 0,
            hears_shares: false,
            h264: false,
            share: None,
            share_voices: false,
            share_no_whispers: false,
            leave_reason: None,
            accept_pokes: true,
            poke_limit: None,
            pokes: Vec::new(),
            protocol,
            reading: HashSet::new(),
            called_in: HashSet::new(),
            commands: HashSet::new(),
            talks: HashSet::new(),
            unlocked: HashSet::new(),
            whisper: None,
            listening: None,
            watching: None,
            rights,
            entry,
            since: now_i,
            active: now_i,
            asleep: false,
            veil: Default::default(),
        }
    }

    /// Voit-il les messages de ce canal ?
    fn sees(&self, channel: ChannelId) -> bool {
        self.info.channel == channel || self.reading.contains(&channel)
    }

    /// Le canal dont il a la table de jeu sous les yeux.
    fn table_channel(&self) -> ChannelId {
        self.watching.unwrap_or(self.info.channel)
    }

    /// Son identité à cette table. Qui regarde d'ailleurs n'y est personne : ni
    /// cartes, ni mots du gérant.
    fn table_name(&self) -> &str {
        if self.watching.is_some() {
            return "";
        }
        &self.info.identity
    }

    /// Est-ce un autre appareil du même compte ?
    fn is_twin(&self, other: &Client) -> bool {
        self.info.id != other.info.id
            && !self.info.identity.is_empty()
            && self.info.identity == other.info.identity
    }

    /// Partage-t-il son écran sans vouloir qu'on lui chuchote ?
    fn refuses_whispers(&self) -> bool {
        self.share_no_whispers && self.info.sharing
    }

    /// Montre-t-il son écran à tout le serveur ?
    fn shows_all(&self) -> bool {
        let reach = self.share.as_ref().and_then(|s| s.reach);
        reach == Some(Reach::Server)
    }

    /// Son rôle lui donne-t-il ce droit ?
    fn may(&self, right: Rights) -> bool {
        self.rights & right != 0
    }
}

/// Protocole des droits précis et de l'accès réglé canal par canal.
const V16: u32 = 16;
/// Protocole des icônes de rôles et des apparences.
const V17: u32 = 17;
/// Protocole des voix jointes à un partage.
const V18: u32 = 18;
/// Chaînes Twitch.
const V19: u32 = 19;
/// Protocole de la recherche, de l'historique à la demande et du H.264.
const V20: u32 = 20;
/// Protocole des silhouettes et des lieux.
const V21: u32 = 21;
/// Protocole de la durée des messages privés.
const V24: u32 = 24;
/// Protocole des tenues.
const V25: u32 = 25;
/// Première version à savoir régler la déconnexion des personnes inactives.
const V26: u32 = 26;
/// Première version à transmettre les preuves des Sparks.
const V27: u32 = 27;
/// Protocole de la scène verrouillée et de la taille de l'écran.
const V28: u32 = 28;
/// Première version à montrer les personnes endormies.
const V29: u32 = 29;
/// Protocole des jeux.
const V30: u32 = 30;
/// Protocole des canaux privés.
const V31: u32 = 31;
/// Animation de qui se fait poker, force d'entrée des rôles et protection des canaux.
const V32: u32 = 32;
/// Protocole des réactions pendant les jeux.
const V33: u32 = 33;
/// Protocole des recaves et du cashgame.
const V34: u32 = 34;
/// Protocole du refuge (« Qui a soufflé ? »).
const V35: u32 = 35;
/// Protocole des bots et des chuchotements réglés canal par canal.
const V36: u32 = 36;
/// Protocole qui dit qui a déplacé quelqu'un ou l'a rendu muet.
const V37: u32 = 37;
/// Protocole de la limite de pokes.
const V38: u32 = 38;
/// Protocole de la pause des jeux.
const V39: u32 = 39;
/// Durée sur laquelle les pokes d'une même personne se comptent.
const POKE_WINDOW: Duration = Duration::from_secs(60);
/// Protocole des partages montrés à tout le serveur, ou à leur seul canal.
const V40: u32 = 40;
/// Protocole des bannissements d'un canal.
const V41: u32 = 41;
/// Les cartes de « Qui a soufflé ? », et le mode test des jeux.
const V42: u32 = 42;
/// Protocole du « Loup-garou ».
const V43: u32 = 43;
/// Protocole des places de spectateurs.
const V44: u32 = 44;
/// Protocole des objets lancés sur un joueur.
const V45: u32 = 45;
/// Protocole des salles de poker.
const V49: u32 = 49;
/// Protocole des places payées d'un tournoi.
const V50: u32 = 50;
/// Protocole des chuchotements refusés pendant un partage.
const V51: u32 = 51;
/// Protocole des mises hors poker.
const V52: u32 = 52;
/// Protocole de l'alias du serveur.
const V53: u32 = 53;
/// Protocole de l'alias dans les invitations.
const V54: u32 = 54;
/// Au plus une taille d'écran par canal dans ce délai, tant qu'on tire le coin.
const SCREEN_PACE: Duration = Duration::from_millis(30);

/// Qui voit un message.
enum Seen {
    All,
    Channel(ChannelId),
    /// Message privé : le destinataire, son identité s'il est encore là (ses
    /// autres appareils l'ont reçu aussi), et celle de l'auteur.
    Pair(ClientId, Option<String>, String),
}

impl Seen {
    fn by(&self, c: &Client) -> bool {
        match self {
            Seen::All => true,
            Seen::Channel(ch) => c.sees(*ch),
            Seen::Pair(to, reader, author) => {
                let identity = &c.info.identity;
                c.info.id == *to || identity == author || reader.as_ref() == Some(identity)
            }
        }
    }

    /// Comme [`Self::by`], ou un bot, pour ce qu'il a écrit là où il n'est pas.
    fn followed_by(&self, c: &Client, author: &str) -> bool {
        self.by(c) || c.bot && c.info.identity == author
    }

    /// Clé de stockage des messages épinglés de cet endroit.
    fn pins_key(&self, st: &Inner) -> Option<String> {
        match self {
            Seen::All => Some(store::GLOBAL.to_string()),
            Seen::Channel(ch) => Some(Server::channel_key(st, *ch)),
            Seen::Pair(..) => None,
        }
    }
}

struct Channel {
    info: ChannelInfo,
    password: Option<String>,
    /// Écoute ouverte aux personnes des autres canaux.
    open: bool,
    /// Canal textuel : on y écrit, on n'y entre pas.
    text_only: bool,
    banner: Option<Banner>,
    /// Description, affichée à côté du tchat.
    about: String,
    /// Lieu où l'on se retrouve (0 = automatique), et s'il s'impose à tous.
    place: u8,
    place_locked: bool,
    /// Taille de l'écran du lobby, en pour cent (0 = au choix de chacun), et
    /// quand elle a bougé.
    screen_size: u8,
    screen_moved: Option<Instant>,
    /// « Ne pas déranger » : ni poke, ni chuchotement venu d'un autre canal.
    quiet: bool,
    /// Verrouillé : les seuls rôles qui peuvent entrer, avec les
    /// administrateurs.
    lock: Option<Vec<RoleKey>>,
    /// Privé : ceux qui ne peuvent pas entrer ne le voient pas, ni qui s'y
    /// trouve. Toujours verrouillé.
    hidden: bool,
    /// Protection (0 à 100) face aux rôles qui ignorent le verrou, le mot de
    /// passe ou le nombre de places.
    guard: u8,
    /// Pas de messages, sauf de l'équipe.
    no_text: bool,
    /// Pas de voix.
    no_voice: bool,
    /// Pas de chuchotements venus d'un autre canal. « Ne pas déranger » les
    /// refuse aussi.
    no_whispers: bool,
    /// Canal où vont les personnes inactives.
    afk: bool,
    /// Administrateurs du canal, invités, et droits changés ici.
    access: Access,
    /// Personnes bannies d'ici, pour un temps ou pour toujours.
    bans: Vec<BanInfo>,
    /// Identités qui ont donné le mot de passe actuel, ou étaient là quand il a
    /// été posé : on ne le leur redemande pas après une coupure.
    known: BTreeSet<String>,
}

/// Au plus tant d'identités retenues par canal.
const MAX_KNOWN: usize = 5000;

impl Channel {
    /// Retient que cette personne connaît le mot de passe. Vrai si c'est neuf.
    fn learn(&mut self, identity: &str) -> bool {
        self.password.is_some()
            && !identity.is_empty()
            && self.known.len() < MAX_KNOWN
            && self.known.insert(identity.to_string())
    }

    /// Son rôle ignore-t-il ce qui ferme ce canal ? `right` : un de
    /// [`rights::BYPASS`], qui ne suffit que si sa force dépasse la protection.
    fn bypassed(&self, c: &Client, right: Rights) -> bool {
        c.info.role == Role::Admin || c.may(right) && Permissions::overcomes(c.entry, self.guard)
    }

    /// Peut-il entrer, mot de passe mis à part ?
    fn lets_in(&self, c: &Client) -> bool {
        let id = &c.info.identity;
        if c.info.role == Role::Admin || self.access.is_admin(id) {
            return true;
        }
        if self.ban_on(id).is_some() {
            return false;
        }
        if self.access.is_welcome(id) {
            return true;
        }
        match &self.lock {
            Some(keys) => keys.contains(&c.key) || self.bypassed(c, rights::NO_LOCK),
            None => c.may(rights::ENTER),
        }
    }

    /// Le bannissement en cours de cette personne, ici.
    fn ban_on(&self, identity: &str) -> Option<&BanInfo> {
        self.bans
            .iter()
            .find(|b| b.identity.as_deref() == Some(identity) && crate::store::in_force(b))
    }

    /// Peut-il entrer sans donner le mot de passe ?
    fn trusts(&self, c: &Client) -> bool {
        self.password.is_none()
            || self.bypassed(c, rights::NO_PASSWORD)
            || c.unlocked.contains(&self.info.id)
            || self.known.contains(&c.info.identity)
            || self.access.is_welcome(&c.info.identity)
    }

    /// Ce qu'il a le droit de faire dans ce canal.
    fn rights(&self, c: &Client) -> Rights {
        self.access.rights(c.key, &c.info.identity, c.rights)
    }

    /// Peut-il régler ce canal ? Son administrateur, ou qui gère les canaux
    /// sur ce serveur, à condition de pouvoir y entrer : sans son mot de passe,
    /// il suffirait sinon de l'enlever.
    fn managed_by(&self, c: &Client) -> bool {
        let right = if self.info.permanent {
            rights::CHANNELS
        } else {
            rights::CHANNELS | rights::TEMPORARY
        };
        c.info.role == Role::Admin
            || self.access.is_admin(&c.info.identity)
            || c.may(right) && self.lets_in(c) && self.trusts(c)
    }
}

struct Inner {
    clients: HashMap<ClientId, Client>,
    /// Ceux qui règlent le serveur sans y être (voir `state/desk.rs`).
    desks: HashMap<ClientId, Client>,
    channels: BTreeMap<ChannelId, Channel>,
    next_client: ClientId,
    next_channel: ChannelId,
    default_channel: ChannelId,
    share_generation: u64,
    store: Store,
    /// Derniers messages, pour les modifier, les supprimer ou les retrouver.
    /// Le texte des messages privés n'est pas gardé.
    recent: std::collections::VecDeque<ChatMessage>,
    /// Identités rendues muettes, jusqu'au redémarrage du serveur.
    muzzled: HashSet<String>,
    /// Chaînes Twitch en direct.
    twitch_live: Vec<String>,
    /// Essais de mot de passe ratés par adresse IP (serveur et canaux), pour
    /// ralentir le forçage. Voir [`Server::gate_locked`].
    guesses: HashMap<Door, Guess>,
    /// Octets envoyés en fichiers aujourd'hui par chaque foyer, et quel jour.
    sent_today: (u64, HashMap<IpAddr, u64>),
    /// La partie de chaque canal, et la dernière liste envoyée.
    games: BTreeMap<ChannelId, table::Game>,
    games_told: Option<ServerMsg>,
    /// Images parties pendant la seconde en cours.
    screens_out: Second,
    /// Dernière vérification du débit des partages.
    trimmed: Instant,
}

/// Un mot de passe vu d'un foyer (voir [`crate::visitor::home`]) : celui d'un
/// canal, ou celui du serveur.
type Door = (IpAddr, Option<ChannelId>);

/// Essais de mot de passe ratés récents depuis une adresse.
struct Guess {
    fails: u32,
    /// Jusqu'à cet instant, les essais de cette adresse sont refusés.
    until: Instant,
}

impl Inner {
    fn sees(&self, id: ClientId, channel: ChannelId) -> bool {
        self.clients.get(&id).is_some_and(|c| c.sees(channel))
    }

    /// A-t-on parlé à ce bot dans ce canal ?
    fn called_to(&self, c: &Client, channel: ChannelId) -> bool {
        c.called_in.contains(&channel) && self.channels.contains_key(&channel)
    }

    /// Droits de cette personne dans ce canal.
    fn rights_in(&self, c: &Client, channel: ChannelId) -> Rights {
        self.channels
            .get(&channel)
            .map_or(c.rights, |ch| ch.rights(c))
    }

    /// Droits de cette personne pour un message vu par `seen`.
    fn rights_at(&self, c: &Client, seen: &Seen) -> Rights {
        match seen {
            Seen::Channel(ch) => self.rights_in(c, *ch),
            _ => c.rights,
        }
    }

    /// Vérifie que cette personne peut régler ce canal.
    /// Qui règle un canal en fait sortir qui il veut, sauf un administrateur.
    fn may_oust(&self, actor: ClientId, target: &Client) -> bool {
        let here = target.info.channel;
        target.info.role != Role::Admin
            && self.check_manager(actor, here).is_ok()
            && !self
                .channels
                .get(&here)
                .is_some_and(|ch| ch.access.is_admin(&target.info.identity))
    }

    fn check_manager(&self, id: ClientId, channel: ChannelId) -> Res {
        let ch = self.channels.get(&channel).ok_or("canal inconnu")?;
        if self.actor(id).is_some_and(|c| ch.managed_by(c)) {
            Ok(())
        } else {
            Err("tu n'as pas le droit de régler ce canal".into())
        }
    }
}

/// Un message épinglé n'est montré que par son début : cinquante messages au
/// plus long ne tiendraient pas dans une trame.
fn short_pin(mut m: ChatMessage) -> ChatMessage {
    if let Some((end, _)) = m.text.char_indices().nth(MAX_PIN) {
        m.text.truncate(end);
    }
    m
}

const NO_SERVER: &str = "ton rôle ne peut pas modifier le serveur";
const NO_LINKS: &str = "ton rôle ne permet pas d'envoyer de lien ici";
const NO_TEXT: &str = "les messages sont désactivés dans ce canal";
const BOT_STAYS: &str = "un bot ne s'exclut pas d'un canal";
const LOCKED: &str = "ce canal est verrouillé : tu n'as pas le droit d'y entrer";

fn ban_reason(reason: &str) -> String {
    let short: String = reason.chars().take(200).collect();
    short.trim().to_string()
}

/// Ce que lit une personne bannie de `place`.
fn banned_text(place: &str, ban: &BanInfo) -> String {
    let left = ban.until.map(|u| match u.saturating_sub(now()) {
        s @ 0..60 => format!(" (encore {} s)", s.max(1)),
        s @ 60..3600 => format!(" (encore {} min)", s.div_ceil(60)),
        s @ 3600..172_800 => format!(" (encore {} h)", s.div_ceil(3600)),
        s => format!(" (encore {} j)", s.div_ceil(86_400)),
    });
    let reason = match ban.reason.as_str() {
        "" => "sans motif",
        r => r,
    };
    format!(
        "tu es banni de {place}{} : {reason}",
        left.unwrap_or_default()
    )
}

pub struct Server {
    /// Réglages modifiables à chaud par un administrateur.
    settings: std::sync::RwLock<ServerSettings>,
    /// Rôles ajoutés par les administrateurs.
    custom: std::sync::RwLock<Vec<CustomRole>>,
    pub max_connections_per_ip: u32,
    limits: HostLimits,
    /// Place réservée aux fichiers en cours d'envoi, en octets.
    incoming: Mutex<u64>,
    /// Fichiers envoyés aux gens pendant la seconde en cours.
    files_out: Mutex<Second>,
    pub files_dir: PathBuf,
    /// Port TCP du client web, renseigné au démarrage (0 = désactivé).
    pub web_port: std::sync::atomic::AtomicU16,
    /// Salon privé (appels directs) : seules ces identités peuvent entrer.
    /// `None` pour un serveur ordinaire, ouvert à tous.
    lounge: std::sync::RwLock<Option<std::collections::HashSet<String>>>,
    /// Appels entrants en attente (salon privé), lus par l'application.
    rings: Mutex<Vec<Ring>>,
    /// Quelqu'un vient de donner sa chaîne Twitch.
    twitch_changed: std::sync::Arc<tokio::sync::Notify>,
    /// Alias du serveur (voir [`crate::badge`]).
    alias: Mutex<Chosen>,
    alias_changed: tokio::sync::Notify,
    /// Ceux qui regardent sans entrer, par foyer (voir `state/glance.rs`).
    glances: Mutex<HashMap<IpAddr, u32>>,
    inner: Mutex<Inner>,
}

/// Un ami fait sonner ce salon : il propose de rejoindre l'appel `ticket`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ring {
    pub identity: String,
    pub nickname: String,
    pub ticket: String,
}

type Res = Result<(), String>;

const FULL: &str =
    "ce serveur n'a plus de place pour les fichiers : supprime d'anciens messages qui en ont";
const CROWDED: &str = "ce serveur a atteint son débit maximum : réessaie quand moins de personnes \
                       regardent, ou demande un stream plus léger";
/// Un partage peut dépasser un instant le débit permis, le temps d'une image complète.
const PEAK: f64 = 2.0;

impl Server {
    pub fn new(cfg: &Config, data_dir: &Path) -> Result<Self> {
        let store = Store::open(data_dir, cfg.history_size)?;
        let mut inner = Inner {
            clients: HashMap::new(),
            channels: BTreeMap::new(),
            next_client: 1,
            next_channel: 1,
            default_channel: 1,
            share_generation: 0,
            store,
            recent: Default::default(),
            muzzled: HashSet::new(),
            twitch_live: Vec::new(),
            desks: HashMap::new(),
            guesses: HashMap::new(),
            sent_today: Default::default(),
            games: BTreeMap::new(),
            games_told: None,
            screens_out: Second::new(Instant::now()),
            trimmed: Instant::now(),
        };
        let mut by_name: HashMap<String, ChannelId> = HashMap::new();
        // Disposition modifiée depuis l'application : elle remplace les
        // canaux du fichier de configuration.
        let layout = inner.store.layout().filter(|l| !l.is_empty());
        if let Some(layout) = &layout {
            let mut ids: Vec<ChannelId> = Vec::new();
            for (rank, ch) in layout.iter().enumerate() {
                let id = inner.next_channel;
                inner.next_channel += 1;
                let parent = ch.parent.and_then(|p| ids.get(p).copied());
                ids.push(id);
                inner.channels.insert(
                    id,
                    Channel {
                        info: ChannelInfo {
                            id,
                            parent,
                            name: ch.name.clone(),
                            topic: ch.topic.clone(),
                            permanent: true,
                            has_password: ch.password.is_some(),
                            max_clients: ch.max_clients,
                            position: rank as u32,
                        },
                        password: ch.password.clone(),
                        open: ch.open_listen,
                        text_only: ch.text_only,
                        banner: ch.banner.clone(),
                        about: ch.about.clone(),
                        place: ch.place,
                        place_locked: ch.place_locked,
                        screen_size: ch.screen_size,
                        screen_moved: None,
                        quiet: ch.quiet,
                        lock: ch.lock.clone().or(ch.hidden.then(Vec::new)),
                        hidden: ch.hidden,
                        guard: ch.guard.min(zogmate_proto::MAX_POWER),
                        no_text: ch.no_text,
                        no_voice: ch.no_voice,
                        no_whispers: ch.no_whispers,
                        afk: ch.afk,
                        // Avant, une exclusion durait : on oublie celles qui restent.
                        access: Access {
                            banned: Vec::new(),
                            ..ch.access.clone()
                        },
                        bans: ch.bans.clone(),
                        known: ch.known.clone(),
                    },
                );
            }
        }
        let from_file: &[crate::config::ChannelConfig] =
            if layout.is_some() { &[] } else { &cfg.channels };
        for ch in from_file {
            let parent = match &ch.parent {
                Some(p) => match by_name.get(p) {
                    Some(id) => Some(*id),
                    None => {
                        bail!(
                            "canal « {} » : parent « {p} » inconnu (déclare-le avant)",
                            ch.name
                        )
                    }
                },
                None => None,
            };
            let Some(name) = sanitize_name(&ch.name, MAX_CHANNEL_NAME) else {
                bail!("nom de canal vide");
            };
            let id = inner.next_channel;
            inner.next_channel += 1;
            by_name.insert(ch.name.clone(), id);
            inner.channels.insert(
                id,
                Channel {
                    info: ChannelInfo {
                        id,
                        parent,
                        name,
                        topic: ch.topic.clone(),
                        permanent: true,
                        has_password: ch.password.is_some(),
                        max_clients: ch.max_clients,
                        position: id,
                    },
                    password: ch.password.clone(),
                    open: ch.open_listen,
                    text_only: ch.text_only,
                    banner: None,
                    about: String::new(),
                    place: 0,
                    place_locked: false,
                    screen_size: 0,
                    screen_moved: None,
                    quiet: false,
                    lock: None,
                    hidden: false,
                    guard: 0,
                    no_text: false,
                    no_voice: false,
                    no_whispers: false,
                    afk: false,
                    access: Access::default(),
                    bans: Vec::new(),
                    known: BTreeSet::new(),
                },
            );
        }
        // Canaux permanents créés par les administrateurs depuis le client.
        for saved in inner
            .store
            .saved_channels()
            .into_iter()
            .filter(|_| layout.is_none())
        {
            let parent = saved.parent.as_ref().and_then(|p| by_name.get(p).copied());
            if saved.parent.is_some() && parent.is_none() || by_name.contains_key(&saved.name) {
                continue;
            }
            let id = inner.next_channel;
            inner.next_channel += 1;
            by_name.insert(saved.name.clone(), id);
            inner.channels.insert(
                id,
                Channel {
                    info: ChannelInfo {
                        id,
                        parent,
                        name: saved.name.clone(),
                        topic: String::new(),
                        permanent: true,
                        has_password: saved.password.is_some(),
                        max_clients: None,
                        position: id,
                    },
                    password: saved.password.clone(),
                    open: false,
                    text_only: false,
                    banner: None,
                    about: String::new(),
                    place: 0,
                    place_locked: false,
                    screen_size: 0,
                    screen_moved: None,
                    quiet: false,
                    lock: None,
                    hidden: false,
                    guard: 0,
                    no_text: false,
                    no_voice: false,
                    no_whispers: false,
                    afk: false,
                    access: Access::default(),
                    bans: Vec::new(),
                    known: BTreeSet::new(),
                },
            );
        }
        // On arrive dans le premier canal où l'on peut parler.
        let voice = inner.channels.values().find(|c| !c.text_only);
        inner.default_channel = match voice {
            Some(c) => c.info.id,
            None => *inner.channels.keys().next().expect("au moins un canal"),
        };
        let default = inner.default_channel;
        if let Some(c) = inner.channels.get_mut(&default) {
            c.text_only = false;
        }
        let files_dir = inner.store.files_dir();
        // Les réglages modifiés depuis l'application priment sur le fichier.
        let mut settings = inner.store.settings().unwrap_or_else(|| ServerSettings {
            name: cfg.name.clone(),
            motd: cfg.motd.clone(),
            rules: cfg.rules.trim().to_string(),
            password: cfg.password.clone(),
            max_clients: cfg.max_clients,
            max_file_mb: cfg.max_file_mb,
            member: RolePerms {
                upload: cfg.permissions.upload_files,
                screen_share: cfg.permissions.share_screen,
                create_channels: cfg.permissions.create_channels,
                ..RolePerms::default()
            },
            ..ServerSettings::default()
        });
        settings.sanitize();
        cfg.limits.bound(&mut settings);
        Ok(Self {
            settings: std::sync::RwLock::new(settings),
            custom: std::sync::RwLock::new(inner.store.custom_roles().to_vec()),
            max_connections_per_ip: cfg.max_connections_per_ip,
            limits: cfg.limits,
            incoming: Mutex::new(0),
            files_out: Mutex::new(Second::new(Instant::now())),
            files_dir,
            web_port: std::sync::atomic::AtomicU16::new(0),
            lounge: std::sync::RwLock::new(None),
            rings: Mutex::new(Vec::new()),
            glances: Default::default(),
            twitch_changed: Default::default(),
            alias: Default::default(),
            alias_changed: Default::default(),
            inner: Mutex::new(inner),
        })
    }

    /// Copie des réglages courants.
    pub fn settings(&self) -> ServerSettings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Image du serveur, si elle existe encore et convient.
    fn icon_of(&self, settings: &ServerSettings) -> Option<zogmate_proto::FileInfo> {
        let info = store::read_file_info(&self.files_dir, settings.icon.as_deref()?)?;
        (info.is_image() && info.size <= zogmate_proto::MAX_ICON_BYTES).then_some(info)
    }

    /// Applique de nouveaux réglages (hébergeur ou administrateur) et prévient tout le monde.
    /// Vrai si les plafonds de l'hébergeur les ont changés.
    pub fn apply_settings(&self, mut new: ServerSettings) -> bool {
        new.sanitize();
        let bounded = self.limits.bound(&mut new);
        // L'image doit être un fichier image déjà envoyé, de taille raisonnable.
        if self.icon_of(&new).is_none() {
            new.icon = None;
        }
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = new.clone();
        let mut st = self.lock();
        st.store.set_settings(self.limits.kept(new.clone()));
        Self::broadcast_locked(
            &st,
            &ServerMsg::ServerInfo {
                name: new.name.clone(),
                motd: new.motd.clone(),
                roles: new.roles.clone(),
                icon: self.icon_of(&new),
            },
        );
        for c in st.everyone() {
            Self::send_to(
                c,
                &ServerMsg::Permissions(Self::perms_of(&new, &self.role_perms(c.key))),
            );
        }
        self.refresh_rights_locked(&mut st);
        bounded
    }

    pub fn get_settings(&self, actor: ClientId) -> Res {
        let st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::SERVER) {
            return Err("ton rôle ne peut pas voir les réglages du serveur".into());
        }
        if a.protocol >= V53 {
            Self::send_to(a, &ServerMsg::Alias(self.alias()));
        }
        Self::send_to(a, &ServerMsg::Settings(self.settings()));
        Ok(())
    }

    /// L'alias du serveur, et où il en est.
    pub fn alias(&self) -> Chosen {
        self.alias.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Retient l'alias et le montre à ceux qui règlent le serveur.
    pub fn show_alias(&self, new: Chosen) {
        let st = self.lock();
        let old = std::mem::replace(
            &mut *self.alias.lock().unwrap_or_else(|e| e.into_inner()),
            new.clone(),
        );
        let open = new.clone().open();
        if old.open() != open {
            Self::broadcast_since(&st, V54, &ServerMsg::OpenAlias(open));
        }
        let bosses = st.everyone().filter(|c| c.may(rights::SERVER));
        for c in bosses.filter(|c| c.protocol >= V53) {
            Self::send_to(c, &ServerMsg::Alias(new.clone()));
        }
    }

    /// Attend qu'un autre alias soit choisi.
    pub async fn alias_soon(&self) {
        self.alias_changed.notified().await;
    }

    pub fn set_alias(&self, actor: ClientId, name: Option<String>) -> Res {
        {
            let st = self.lock();
            let Some(a) = st.actor(actor) else {
                return Ok(());
            };
            if !a.may(rights::SERVER) {
                return Err(NO_SERVER.into());
            }
        }
        let wanted = name.filter(|n| !n.trim().is_empty());
        let name = match &wanted {
            None => None,
            Some(n) => Some(
                zogmate_proto::alias::clean(n)
                    .ok_or("un alias a 3 à 24 lettres sans accent, chiffres ou tirets")?,
            ),
        };
        let old = self.alias();
        if !old.able {
            return Err("ce serveur ne peut pas avoir d'alias : il n'est pas publié".into());
        }
        if old.name != name {
            self.show_alias(Chosen {
                name,
                standing: None,
                able: true,
            });
            self.alias_changed.notify_one();
        }
        Ok(())
    }

    pub fn update_settings(&self, actor: ClientId, mut new: ServerSettings) -> Res {
        {
            let st = self.lock();
            let Some(a) = st.actor(actor) else {
                return Ok(());
            };
            if !a.may(rights::SERVER) {
                return Err(NO_SERVER.into());
            }
            // Les rôles restent l'affaire des administrateurs.
            if a.info.role < Role::Admin {
                let old = self.settings();
                new.roles = old.roles;
                new.member = old.member;
                new.moderator = old.moderator;
            }
        }
        let message = if self.apply_settings(new) {
            "Réglages enregistrés, dans la limite fixée par l'hébergeur de ce serveur."
        } else {
            "Réglages du serveur enregistrés."
        };
        let message = message.into();
        self.reply(actor, ServerMsg::Notice { message });
        Ok(())
    }

    /// Passe en salon privé : seules les identités données (les amis du
    /// propriétaire) peuvent entrer ou faire sonner. Les invités déjà admis
    /// par `allow` le restent.
    pub fn set_lounge(&self, friends: std::collections::HashSet<String>) {
        let mut lounge = self.lounge.write().unwrap_or_else(|e| e.into_inner());
        let mut set = friends;
        if let Some(old) = lounge.as_ref() {
            set.extend(old.iter().filter(|i| i.starts_with('+')).cloned());
        }
        *lounge = Some(set);
    }

    /// Cette identité a-t-elle le droit d'entrer ?
    pub fn admits(&self, identity: &str) -> bool {
        match self
            .lounge
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            None => true,
            Some(set) => set.contains(identity) || set.contains(&format!("+{identity}")),
        }
    }

    /// Un participant invite quelqu'un dans le salon privé.
    pub fn allow(&self, actor: ClientId, identity: &str) -> Res {
        if !self.lock().clients.contains_key(&actor) {
            return Err("non connecté".into());
        }
        let valid = identity.len() == 64 && identity.bytes().all(|b| b.is_ascii_hexdigit());
        let mut lounge = self.lounge.write().unwrap_or_else(|e| e.into_inner());
        match lounge.as_mut() {
            Some(set) if valid => {
                if set.len() < 500 {
                    set.insert(format!("+{}", identity.to_ascii_lowercase()));
                }
                Ok(())
            }
            Some(_) => Err("identité invalide".into()),
            None => Err("les invitations ne concernent que les appels directs".into()),
        }
    }

    /// Un ami fait sonner le salon (sans y entrer). `from` : l'adresse d'où il
    /// nous a joints. S'il invite chez lui, c'est par là qu'on est sûr de le
    /// retrouver, sa box étant déjà ouverte pour nous.
    pub fn ring(
        &self,
        identity: String,
        nickname: &str,
        ticket: &str,
        from: Option<std::net::SocketAddr>,
    ) -> Res {
        if self
            .lounge
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_none()
        {
            return Err("ce serveur ne reçoit pas d'appels directs".into());
        }
        let nickname: String = nickname.trim().chars().take(32).collect();
        if ticket.len() > 600 || nickname.is_empty() {
            return Err("appel invalide".into());
        }
        let ticket = match (ticket.strip_prefix(&format!("appel:{identity}@")), from) {
            (Some(list), Some(from)) => {
                let from = std::net::SocketAddr::new(from.ip().to_canonical(), from.port());
                let others = list.split(',').filter(|a| *a != from.to_string());
                let all: Vec<String> = [from.to_string()]
                    .into_iter()
                    .chain(others.map(str::to_string))
                    .collect();
                format!("appel:{identity}@{}", all.join(","))
            }
            _ => ticket.to_string(),
        };
        let mut rings = self.rings.lock().unwrap_or_else(|e| e.into_inner());
        rings.retain(|r| r.identity != identity);
        if rings.len() < 20 {
            rings.push(Ring {
                identity,
                nickname,
                ticket,
            });
        }
        Ok(())
    }

    /// Appels entrants reçus depuis la dernière lecture.
    pub fn take_rings(&self) -> Vec<Ring> {
        std::mem::take(&mut *self.rings.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Donne le rôle administrateur à une identité (le propriétaire qui héberge).
    pub fn set_owner(&self, identity: &str, nickname: &str) {
        let mut st = self.lock();
        st.store.set_role(identity, nickname, Role::Admin);
        let ids: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| c.info.identity == identity)
            .map(|c| c.info.id)
            .collect();
        for id in ids {
            self.apply_role_locked(&mut st, id, Role::Admin as RoleKey);
        }
    }

    /// Identités des personnes connectées, sans les bots.
    pub fn people(&self) -> Vec<String> {
        let st = self.lock();
        let people = st.clients.values().filter(|c| !c.bot);
        people.map(|c| c.info.identity.clone()).collect()
    }

    /// Personnes connectées et nom de leur canal (pour l'écran d'hébergement).
    pub fn snapshot(&self) -> Vec<(ClientInfo, String)> {
        let st = self.lock();
        st.clients
            .values()
            .map(|c| {
                let ch = st
                    .channels
                    .get(&c.info.channel)
                    .map(|c| c.info.name.clone())
                    .unwrap_or_default();
                (c.info.clone(), ch)
            })
            .collect()
    }

    pub fn password_ok(&self, given: Option<&str>) -> bool {
        match &self.settings().password {
            Some(pw) => given.is_some_and(|g| ct_eq(g, pw)),
            None => true,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // Un panic dans une section critique ne doit pas bloquer tout le serveur.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Clé d'administration à usage unique (tant qu'aucun administrateur n'existe).
    pub fn privilege_key(&self) -> Option<String> {
        self.lock().store.ensure_privilege_key()
    }

    /// Droits d'un rôle, d'origine ou ajouté.
    fn role_perms(&self, key: RoleKey) -> RolePerms {
        let custom = self.custom.read().unwrap_or_else(|e| e.into_inner());
        match custom.iter().find(|r| r.id == key) {
            Some(r) => r.perms,
            None => self.settings().perms(match key {
                1 => Role::Moderator,
                2 => Role::Admin,
                _ => Role::Member,
            }),
        }
    }

    /// Tous les droits d'un rôle.
    fn rights_of(&self, st: &Inner, key: RoleKey) -> Rights {
        let base = match st.store.custom_role(key) {
            Some(r) => r.base,
            None if key == Role::Admin as RoleKey => Role::Admin,
            None if key == Role::Moderator as RoleKey => Role::Moderator,
            None => Role::Member,
        };
        rights::of_role(base, self.role_perms(key), st.store.rights(key))
    }

    fn role_rights_msg(&self, st: &Inner) -> ServerMsg {
        let customs = st.store.custom_roles().iter().map(|r| r.id);
        ServerMsg::RoleRights(
            (0..=Role::Admin as RoleKey)
                .chain(customs)
                .map(|key| (key, self.rights_of(st, key)))
                .collect(),
        )
    }

    /// Recalcule les droits de chacun après un changement de réglages, et
    /// arrête ce qui n'est plus permis.
    fn refresh_rights_locked(&self, st: &mut Inner) {
        let fresh: Vec<(ClientId, Rights, u8)> = st
            .everyone()
            .map(|c| {
                let entry = st.store.entry_power(c.key);
                (c.info.id, self.rights_of(st, c.key), entry)
            })
            .collect();
        for (id, rights, entry) in fresh {
            if let Some(c) = st.actor_mut(id) {
                c.rights = rights;
                c.entry = entry;
            }
        }
        Self::broadcast_since(st, V16, &self.role_rights_msg(st));
        Self::broadcast_since(st, V32, &Self::entry_powers_msg(st));
        self.enforce_locked(st);
    }

    /// Arrête les lectures, écoutes et partages qui ne sont plus permis.
    /// Personne ne change de canal.
    fn enforce_locked(&self, st: &mut Inner) {
        let mut shares = Vec::new();
        for c in st.clients.values() {
            if c.share.is_some() && st.rights_in(c, c.info.channel) & rights::SHARE == 0 {
                shares.push(c.info.id);
            }
        }
        for id in shares {
            Self::stop_share_locked(st, id);
        }
        let mut lost: Vec<(ClientId, ChannelId)> = Vec::new();
        for c in st.clients.values() {
            let read = c.reading.iter().copied().filter(|id| {
                *id != c.info.channel
                    && !(st.opens(c, *id) && st.channels.get(id).is_some_and(|ch| ch.trusts(c)))
            });
            lost.extend(read.map(|channel| (c.info.id, channel)));
        }
        for (id, channel) in lost {
            if let Some(c) = st.clients.get_mut(&id) {
                c.reading.remove(&channel);
                c.unlocked.remove(&channel);
                Self::send_to(c, &ServerMsg::ReadEnded { channel });
            }
        }
        Self::check_listeners_locked(st);
    }

    /// Règle les droits précis des rôles.
    pub fn set_role_rights(&self, actor: ClientId, list: Vec<(RoleKey, Rights)>) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if a.info.role < Role::Admin {
            return Err("seul un administrateur peut modifier les rôles".into());
        }
        let list: Vec<(RoleKey, Rights)> = list
            .into_iter()
            .filter(|(k, _)| *k <= Role::Moderator as RoleKey || st.store.custom_role(*k).is_some())
            .map(|(k, r)| (k, r & rights::ALL & !rights::LEGACY))
            .collect();
        st.store.set_rights(&list);
        self.refresh_rights_locked(&mut st);
        Ok(())
    }

    fn entry_powers_msg(st: &Inner) -> ServerMsg {
        let customs = st.store.custom_roles().iter().map(|r| r.id);
        let keys = (0..=Role::Moderator as RoleKey).chain(customs);
        ServerMsg::EntryPowers(keys.map(|k| (k, st.store.entry_power(k))).collect())
    }

    /// Règle la force d'entrée des rôles.
    pub fn set_entry_powers(&self, actor: ClientId, list: Vec<(RoleKey, u8)>) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if a.info.role < Role::Admin {
            return Err("seul un administrateur peut modifier les rôles".into());
        }
        let list: Vec<(RoleKey, u8)> = list
            .into_iter()
            .filter(|(k, _)| *k <= Role::Moderator as RoleKey || st.store.custom_role(*k).is_some())
            .map(|(k, power)| (k, power.min(zogmate_proto::MAX_POWER)))
            .collect();
        st.store.set_entry_powers(&list);
        self.refresh_rights_locked(&mut st);
        Ok(())
    }

    fn guards_msg(st: &Inner) -> ServerMsg {
        let guarded = st.channels.values().filter(|c| c.guard > 0);
        ServerMsg::ChannelGuards(guarded.map(|c| (c.info.id, c.guard)).collect())
    }

    /// Règle la protection d'un canal.
    pub fn set_channel_guard(&self, actor: ClientId, channel: ChannelId, guard: u8) -> Res {
        let guard = guard.min(zogmate_proto::MAX_POWER);
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let inside = Self::private_guests_locked(&st, channel);
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.guard == guard {
            return Ok(());
        }
        ch.guard = guard;
        let permanent = ch.info.permanent;
        self.keep_manager_locked(&mut st, actor, channel);
        self.dismiss_locked(&mut st, channel, inside);
        Self::broadcast_since(&st, V16, &Self::accesses_msg(&st));
        Self::broadcast_since(&st, V32, &Self::guards_msg(&st));
        self.enforce_locked(&mut st);
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Choisit les icônes des rôles.
    pub fn set_role_icons(&self, actor: ClientId, list: Vec<(RoleKey, String)>) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if a.info.role < Role::Admin {
            return Err("seul un administrateur peut modifier les rôles".into());
        }
        let mut list = zogmate_proto::sanitize_role_icons(list);
        list.retain(|(k, _)| *k <= Role::Admin as RoleKey || st.store.custom_role(*k).is_some());
        st.store.set_role_icons(list);
        Self::broadcast_since(&st, V17, &ServerMsg::RoleIcons(st.store.role_icons()));
        Ok(())
    }

    /// Change la couleur de mon pseudo et ma pastille.
    pub fn set_look(&self, id: ClientId, mut look: Look) -> Res {
        look.sanitize();
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        look.identity = c.info.identity.clone();
        if st.store.set_look(look.clone()) {
            Self::broadcast_since(&st, V17, &ServerMsg::Looks(vec![look]));
        }
        Ok(())
    }

    /// Change ma silhouette et mon visage.
    pub fn set_shape(&self, id: ClientId, shape: u8) -> Res {
        let (body, face) = zogmate_proto::split_shape(shape);
        if body > zogmate_proto::SHAPES || face > zogmate_proto::FACES {
            return Err("cette silhouette n'existe pas".into());
        }
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        let identity = c.info.identity.clone();
        if st.store.set_shape(&identity, shape) {
            Self::broadcast_since(&st, V21, &ServerMsg::Shapes(vec![(identity, shape)]));
        }
        Ok(())
    }

    /// Change la tenue de ma flamme.
    pub fn set_skin(&self, id: ClientId, skin: Vec<u8>) -> Res {
        let Some(skin) = zogmate_proto::skin::tidy(skin) else {
            return Err("cette tenue n'existe pas".into());
        };
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        let identity = c.info.identity.clone();
        if st.store.set_skin(&identity, skin.clone()) {
            // Une version d'avant ne sait pas lire les seconds objets.
            for c in st.clients.values().filter(|c| c.protocol >= V25) {
                let skin = zogmate_proto::skin::for_protocol(&skin, c.protocol);
                Self::send_to(c, &ServerMsg::Skins(vec![(identity.clone(), skin)]));
            }
        }
        Ok(())
    }

    /// Garde ma preuve d'objets débloqués et la donne aux autres.
    pub fn set_receipt(&self, id: ClientId, body: String, signature: String) -> Res {
        if !zogmate_proto::sparks::plausible(&body, &signature) {
            return Err("cette preuve est illisible".into());
        }
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        let proof = Proof {
            identity: c.info.identity.clone(),
            body,
            signature,
        };
        if st.store.set_proof(proof.clone()) {
            Self::broadcast_since(&st, V27, &ServerMsg::Receipts(vec![proof]));
        }
        Ok(())
    }

    /// Change le lieu d'un canal.
    pub fn set_place(&self, actor: ClientId, channel: ChannelId, place: u8) -> Res {
        if place > zogmate_proto::PLACES {
            return Err("ce lieu n'existe pas".into());
        }
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.place == place {
            return Ok(());
        }
        ch.place = place;
        let permanent = ch.info.permanent;
        Self::broadcast_since(&st, V21, &Self::places_msg(&st));
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Impose le lieu d'un canal à tout le monde, ou rend le choix à chacun.
    pub fn lock_place(&self, actor: ClientId, channel: ChannelId, locked: bool) -> Res {
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.place_locked == locked {
            return Ok(());
        }
        ch.place_locked = locked;
        let permanent = ch.info.permanent;
        Self::broadcast_since(&st, V28, &Self::locked_places_msg(&st));
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Change la taille de l'écran du lobby chez tout le monde. Tant que le coin
    /// est tiré (`moving`), rien n'est écrit sur le disque.
    pub fn set_screen_size(
        &self,
        actor: ClientId,
        channel: ChannelId,
        size: u8,
        moving: bool,
    ) -> Res {
        if !(zogmate_proto::SMALLEST_SCREEN..=100).contains(&size) {
            return Err("cette taille n'existe pas".into());
        }
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if moving && ch.screen_moved.is_some_and(|t| t.elapsed() < SCREEN_PACE) {
            return Ok(());
        }
        let changed = ch.screen_size != size;
        ch.screen_size = size;
        ch.screen_moved = moving.then(Instant::now);
        let permanent = ch.info.permanent;
        if changed {
            let msg = ServerMsg::ScreenSizes(vec![(channel, size)]);
            Self::broadcast_since(&st, V28, &msg);
        }
        if permanent && !moving {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    fn locked_places_msg(st: &Inner) -> ServerMsg {
        let locked = st.channels.values().filter(|c| c.place_locked);
        ServerMsg::LockedPlaces(locked.map(|c| c.info.id).collect())
    }

    fn places_msg(st: &Inner) -> ServerMsg {
        let chosen = st.channels.values().filter(|c| c.place != 0);
        ServerMsg::Places(chosen.map(|c| (c.info.id, c.place)).collect())
    }

    /// Change ma chaîne Twitch.
    pub fn set_twitch(&self, id: ClientId, text: &str) -> Res {
        let channel = match text.trim() {
            "" => String::new(),
            t => {
                zogmate_proto::twitch_channel(t).ok_or("ce n'est pas le nom d'une chaîne Twitch")?
            }
        };
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        let identity = c.info.identity.clone();
        if st.store.set_twitch(&identity, channel.clone()) {
            let link = TwitchLink { identity, channel };
            Self::broadcast_since(&st, V19, &ServerMsg::Twitch(vec![link]));
            self.twitch_changed.notify_one();
        }
        Ok(())
    }

    /// Chaînes des personnes connectées, sans doublon.
    pub fn twitch_channels(&self) -> Vec<String> {
        let st = self.lock();
        let here = |identity: &str| st.clients.values().any(|c| c.info.identity == identity);
        let mut all: Vec<String> = st
            .store
            .twitch()
            .filter(|(identity, _)| here(identity))
            .map(|(_, channel)| channel.to_string())
            .collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Attend que quelqu'un donne sa chaîne.
    pub fn twitch_soon(&self) -> impl Future<Output = ()> + use<> {
        let changed = self.twitch_changed.clone();
        async move { changed.notified().await }
    }

    /// Annonce les chaînes en direct, si la liste a changé.
    pub fn set_twitch_live(&self, live: Vec<String>) {
        let mut st = self.lock();
        if st.twitch_live != live {
            st.twitch_live = live.clone();
            Self::broadcast_since(&st, V19, &ServerMsg::TwitchLive(live));
        }
    }

    fn accesses_msg(st: &Inner) -> ServerMsg {
        ServerMsg::ChannelAccesses(
            st.channels
                .values()
                .map(|c| {
                    let on = c.bans.iter().filter(|b| crate::store::in_force(b));
                    let banned = on.filter_map(|b| {
                        Some(rights::Person {
                            identity: b.identity.clone()?,
                            name: b.nickname.clone(),
                        })
                    });
                    let access = Access {
                        banned: banned.collect(),
                        ..c.access.clone()
                    };
                    let channel = c.info.id;
                    ChannelAccess { channel, access }
                })
                .filter(|a| !a.access.is_empty())
                .collect(),
        )
    }

    /// Règle les administrateurs, les invités et les droits d'un canal.
    ///
    /// Une application d'avant y met aussi des personnes exclues. Exclure ne
    /// dure pas : elles sortent une fois, et rien n'en est retenu. Bannir passe par
    /// [`Self::ban_from_channel`].
    pub fn set_channel_access(&self, actor: ClientId, wanted: ChannelAccess) -> Res {
        let channel = wanted.channel;
        let mut access = wanted.access;
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let mut expelled = std::mem::take(&mut access.banned);
        // Les bannis reviennent tels quels de ce qu'on lui a envoyé.
        if let Some(ch) = st.channels.get(&channel) {
            expelled.retain(|p| ch.ban_on(&p.identity).is_none());
        }
        access.sanitize(|k| k <= Role::Moderator as RoleKey || st.store.custom_role(k).is_some());
        if expelled.iter().any(|p| st.store.bot(&p.identity).is_some()) {
            return Err(BOT_STAYS.into());
        }
        if channel == st.default_channel && !expelled.is_empty() {
            return Err("personne ne peut être exclu du canal d'accueil".into());
        }
        let mine = st.actor(actor).map_or(0, |a| st.rights_in(a, channel));
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        // Ces applications retirent de ses invités celui qu'elles excluent.
        for p in ch.access.guests.iter() {
            let id = &p.identity;
            if expelled.iter().any(|e| e.identity == *id) && !access.is_welcome(id) {
                access.guests.push(p.clone());
            }
        }
        // On n'accorde pas chez soi un droit qu'on n'a pas.
        let before = |key| {
            let rule = ch.access.rules.iter().find(|r| r.role == key);
            rule.map_or(0, |r| r.allow)
        };
        if access
            .rules
            .iter()
            .any(|r| r.allow & !before(r.role) & !mine != 0)
        {
            return Err("tu n'as pas ce droit : tu ne peux pas l'accorder".into());
        }
        if ch.access == access {
            self.expel_locked(&mut st, actor, channel, &expelled);
            return Ok(());
        }
        let inside = Self::private_guests_locked(&st, channel);
        if let Some(ch) = st.channels.get_mut(&channel) {
            ch.access = access;
        }
        self.keep_manager_locked(&mut st, actor, channel);
        self.dismiss_locked(&mut st, channel, inside);
        Self::broadcast_since(&st, V16, &Self::accesses_msg(&st));
        self.enforce_locked(&mut st);
        if st.channels.get(&channel).is_some_and(|c| c.info.permanent) {
            Self::save_layout_locked(&mut st);
        }
        self.expel_locked(&mut st, actor, channel, &expelled);
        Ok(())
    }

    /// Fait sortir ces personnes du canal, une fois : elles peuvent y revenir.
    fn expel_locked(
        &self,
        st: &mut Inner,
        actor: ClientId,
        channel: ChannelId,
        people: &[rights::Person],
    ) {
        let home = st.default_channel;
        let out: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| {
                c.info.channel == channel
                    && people.iter().any(|p| p.identity == c.info.identity)
                    && st.may_oust(actor, c)
                    && Self::check_rivals(st, actor, c.info.id).is_ok()
            })
            .map(|c| c.info.id)
            .collect();
        for id in out {
            let _ = self.join_locked(st, id, home, None, true, Some(actor));
        }
    }

    /// Bannit quelqu'un d'un canal, pour `seconds` ou pour toujours. Un nouveau
    /// bannissement remplace celui qu'il avait.
    pub fn ban_from_channel(
        &self,
        actor: ClientId,
        channel: ChannelId,
        person: rights::Person,
        reason: &str,
        seconds: Option<u32>,
    ) -> Res {
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        if channel == st.default_channel {
            return Err("personne ne peut être banni du canal d'accueil".into());
        }
        if !rights::valid_identity(&person.identity) {
            return Err("utilisateur inconnu".into());
        }
        let (Some(a), Some(ch)) = (st.actor(actor), st.channels.get(&channel)) else {
            return Ok(());
        };
        if a.info.identity == person.identity {
            return Err("tu ne peux pas te bannir toi-même".into());
        }
        if Self::rivals(&st, &a.info.identity, &person.identity) {
            return Err(table::RIVALS.into());
        }
        if st.store.bot(&person.identity).is_some() {
            return Err(BOT_STAYS.into());
        }
        if st.store.key_of(&person.identity) == Role::Admin as RoleKey {
            return Err("un administrateur est intouchable".into());
        }
        if ch.access.is_admin(&person.identity) {
            return Err("cette personne administre ce canal : retire-lui d'abord ce rôle".into());
        }
        let others = ch.bans.iter();
        let mut bans: Vec<BanInfo> = others
            .filter(|b| crate::store::in_force(b))
            .filter(|b| b.identity.as_ref() != Some(&person.identity))
            .cloned()
            .collect();
        if bans.len() >= rights::MAX_PEOPLE {
            return Err("trop de personnes sont déjà bannies de ce canal".into());
        }
        let ban = BanInfo {
            identity: Some(person.identity.clone()),
            ip: None,
            nickname: sanitize_name(&person.name, 32).unwrap_or_else(|| "?".into()),
            reason: ban_reason(reason),
            by: a.info.nickname.clone(),
            until: seconds.map(|s| now() + u64::from(s.max(1))),
        };
        let text = banned_text("ce canal", &ban);
        bans.push(ban);
        // Il sort d'abord : ceux qui restent le voient partir ailleurs.
        let inside: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| c.info.channel == channel && c.info.identity == person.identity)
            .map(|c| c.info.id)
            .collect();
        self.expel_locked(&mut st, actor, channel, &[person]);
        for c in inside.iter().filter_map(|id| st.clients.get(id)) {
            let message = text.clone();
            Self::send_to(c, &ServerMsg::Error { message });
        }
        if let Some(ch) = st.channels.get_mut(&channel) {
            ch.bans = bans;
        }
        self.bans_changed(&mut st, &[channel]);
        Ok(())
    }

    pub fn unban_from_channel(&self, actor: ClientId, channel: ChannelId, identity: &str) -> Res {
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        if let Some(ch) = st.channels.get_mut(&channel) {
            ch.bans.retain(|b| b.identity.as_deref() != Some(identity));
        }
        self.bans_changed(&mut st, &[channel]);
        Ok(())
    }

    pub fn list_channel_bans(&self, actor: ClientId, channel: ChannelId) -> Res {
        let st = self.lock();
        st.check_manager(actor, channel)?;
        if let (Some(a), Some(ch)) = (st.actor(actor), st.channels.get(&channel)) {
            Self::send_to(a, &Self::channel_bans_msg(ch));
        }
        Ok(())
    }

    fn channel_bans_msg(ch: &Channel) -> ServerMsg {
        let on = ch.bans.iter().filter(|b| crate::store::in_force(b));
        ServerMsg::ChannelBans {
            channel: ch.info.id,
            bans: on.cloned().collect(),
        }
    }

    /// Rouvre les canaux à ceux dont le bannissement vient de se terminer.
    pub fn end_channel_bans(&self) {
        let mut st = self.lock();
        let mut ended = Vec::new();
        for ch in st.channels.values_mut() {
            let before = ch.bans.len();
            ch.bans.retain(crate::store::in_force);
            if ch.bans.len() != before {
                ended.push(ch.info.id);
            }
        }
        if !ended.is_empty() {
            self.bans_changed(&mut st, &ended);
        }
    }

    /// Dit à tous qui est banni, et à ceux qui règlent ces canaux pourquoi.
    fn bans_changed(&self, st: &mut Inner, channels: &[ChannelId]) {
        Self::broadcast_since(st, V16, &Self::accesses_msg(st));
        self.enforce_locked(st);
        let mut kept = false;
        for ch in channels.iter().filter_map(|id| st.channels.get(id)) {
            kept |= ch.info.permanent;
            let msg = Self::channel_bans_msg(ch);
            let bosses = st.everyone().filter(|c| ch.managed_by(c));
            for c in bosses.filter(|c| c.protocol >= V41) {
                Self::send_to(c, &msg);
            }
        }
        if kept {
            Self::save_layout_locked(st);
        }
    }

    /// Celui qui règle un canal ne s'enferme pas dehors : s'il vient de perdre
    /// le droit de le régler, il en devient administrateur.
    fn keep_manager_locked(&self, st: &mut Inner, actor: ClientId, channel: ChannelId) {
        if st.check_manager(actor, channel).is_ok() {
            return;
        }
        let Some(me) = st.actor(actor).map(Self::person) else {
            return;
        };
        if let Some(ch) = st.channels.get_mut(&channel) {
            ch.access.guests.retain(|p| p.identity != me.identity);
            ch.access.admins.push(me);
        }
    }

    fn person(c: &Client) -> rights::Person {
        rights::Person {
            identity: c.info.identity.clone(),
            name: c.info.nickname.clone(),
        }
    }

    fn muzzled_msg(st: &Inner) -> ServerMsg {
        let muzzled = |c: &&Client| st.muzzled.contains(&c.info.identity);
        ServerMsg::Muzzled(
            st.clients
                .values()
                .filter(muzzled)
                .map(|c| c.info.id)
                .collect(),
        )
    }

    /// Rend quelqu'un muet, ou lui rend la parole.
    pub fn muzzle(&self, actor: ClientId, target: ClientId, on: bool) -> Res {
        let mut st = self.lock();
        if !st.actor(actor).is_some_and(|a| a.may(rights::MUZZLE)) {
            return Err("ton rôle ne permet pas de rendre quelqu'un muet".into());
        }
        let by = self.check_power(&st, actor, target, |p| (true, p.kick_power))?;
        let Some(t) = st.clients.get(&target) else {
            return Ok(());
        };
        let identity = t.info.identity.clone();
        let changed = if on {
            st.muzzled.insert(identity)
        } else {
            st.muzzled.remove(&identity)
        };
        if changed {
            Self::broadcast_since(&st, V16, &Self::muzzled_msg(&st));
            if let Some(t) = st.clients.get(&target) {
                let message = if on {
                    format!("{by} t'a rendu muet : personne ne t'entend.")
                } else {
                    format!("{by} t'a rendu la parole.")
                };
                Self::send_to(t, &ServerMsg::Notice { message });
                let here = t.info.channel;
                let near = st
                    .clients
                    .values()
                    .filter(|c| c.protocol >= V37 && c.info.channel == here && c.info.id != target);
                for c in near {
                    let by = (st.actor(actor)).map(|a| Self::name_for(&st, c, a));
                    let by = by.unwrap_or_default();
                    let client = target;
                    Self::send_to(c, &ServerMsg::MuzzledBy { client, by, on });
                }
            }
        }
        Ok(())
    }

    pub fn send_staff(&self, actor: ClientId) -> Res {
        let st = self.lock();
        if let Some(a) = st.actor(actor) {
            if !a.may(rights::ROLES) {
                return Err("ton rôle ne permet pas de donner des rôles".into());
            }
            Self::send_to(a, &ServerMsg::Staff(st.store.staff()));
        }
        Ok(())
    }

    fn permissions_for(&self, key: RoleKey) -> Permissions {
        Self::perms_of(&self.settings(), &self.role_perms(key))
    }

    fn perms_of(s: &ServerSettings, r: &RolePerms) -> Permissions {
        Permissions {
            manage_channels: r.manage_channels,
            global_chat: r.global_chat,
            kick_power: r.kick_power,
            ban_power: r.ban_power,
            move_power: r.move_power,
            max_ban_hours: r.max_ban_hours,
            upload: r.upload,
            screen_share: r.screen_share,
            create_channels: r.create_channels,
            poke: r.poke,
            move_users: r.move_users,
            kick: r.kick,
            ban: r.ban,
            delete_messages: r.delete_messages,
            max_file_bytes: s.max_file_mb.saturating_mul(1024 * 1024),
        }
    }

    // -----------------------------------------------------------------------
    // Connexion / déconnexion
    // -----------------------------------------------------------------------

    /// Enregistre un nouveau client. Renvoie son id et les messages d'accueil.
    pub fn register(
        &self,
        nickname: &str,
        identity: String,
        link: Link,
        tx: mpsc::Sender<ServerMsg>,
        protocol: u32,
    ) -> Result<(ClientId, Vec<ServerMsg>), String> {
        let origin = link.origin();
        let mut st = self.lock();
        // Un administrateur l'a créé : ni limite de places, ni bannissement de
        // l'adresse où il tourne.
        let bot = st.store.bot(&identity).is_some();
        if !bot && let Some(ban) = st.store.find_ban(&identity, &origin) {
            return Err(banned_text("ce serveur", &ban));
        }
        let settings = self.settings();
        let people = st.clients.values().filter(|c| !c.bot).count() as u32;
        if !bot && settings.max_clients > 0 && people >= settings.max_clients {
            return Err("serveur plein".into());
        }
        let most = self.limits.max_clients as usize;
        if most > 0 && st.clients.len() >= most {
            return Err("serveur plein".into());
        }
        if !bot && self.max_connections_per_ip > 0 {
            let group = crate::visitor::net_key(origin.ip);
            let same = st
                .clients
                .values()
                .filter(|c| !c.bot && crate::visitor::net_key(c.origin.ip) == group)
                .count() as u32;
            if same >= self.max_connections_per_ip {
                return Err("trop de connexions depuis cette adresse".into());
            }
        }
        let Some(base) = sanitize_name(nickname, MAX_NICK) else {
            return Err("pseudo invalide".into());
        };
        // Pseudo unique : on ajoute un suffixe si besoin.
        let mut nick = base.clone();
        let mut n = 2;
        while st
            .clients
            .values()
            .any(|c| c.info.nickname.to_lowercase() == nick.to_lowercase())
        {
            nick = format!("{base} ({n})");
            n += 1;
        }
        let id = st.next_client;
        st.next_client = st.next_client.wrapping_add(1).max(1);
        let role = st.store.role_of(&identity);
        let key = st.store.key_of(&identity);
        st.store.touch_profile(&identity);
        let rights = self.rights_of(&st, key);
        let entry = st.store.entry_power(key);
        let info = ClientInfo {
            id,
            nickname: nick,
            channel: st.default_channel,
            // Un bot écrit, il ne parle ni n'écoute.
            muted: bot,
            deafened: bot,
            role,
            sharing: false,
            identity,
        };
        Self::broadcast_locked(&st, &ServerMsg::ClientJoined(info.clone()));
        if key >= FIRST_CUSTOM_ROLE {
            Self::broadcast_locked(&st, &ServerMsg::RoleKeys(vec![(id, key)]));
        }
        let c = Client::new(info, bot, key, link, tx, protocol, rights, entry);
        st.clients.insert(id, c);
        // Avant la première annonce : elle ne doit rien dire de ce qui lui est caché.
        if let Some(c) = st.clients.get(&id) {
            c.veil.replace(st.veil_of(c));
        }

        let clients = st.clients.values().map(|c| c.info.clone()).collect();
        let welcome = self.welcome_msg(&st, id, key, clients);
        if st
            .clients
            .get(&id)
            .is_some_and(|c| st.muzzled.contains(&c.info.identity))
        {
            Self::broadcast_since(&st, V16, &Self::muzzled_msg(&st));
        }
        let default = st.default_channel;
        let mut out = vec![welcome, ServerMsg::Cards(Vec::new()), Self::extras_msg(&st)];
        let pins = st.store.pins(store::GLOBAL).into_iter().map(short_pin);
        let pins: Vec<ChatMessage> = pins.collect();
        out.extend(Self::traits_msgs(&st, &pins));
        out.push(ServerMsg::Pins {
            channel: None,
            messages: pins,
        });
        if protocol >= V20 {
            out.extend(Self::older_msgs(&st, None, None));
        }
        out.extend(Self::history_msgs(&st, default));
        let profiles: Vec<Profile> = st.store.profiles().cloned().collect();
        out.extend(
            profiles
                .chunks(100)
                .map(|p| ServerMsg::Profiles(p.to_vec())),
        );
        out.push(ServerMsg::CustomRoles(st.store.custom_roles().to_vec()));
        if protocol >= V36 {
            out.push(Self::bot_identities_msg(&st));
        }
        if protocol >= V16 {
            out.push(self.role_rights_msg(&st));
        }
        if protocol >= V32 {
            out.push(Self::entry_powers_msg(&st));
        }
        if protocol >= V17 {
            out.push(ServerMsg::RoleIcons(st.store.role_icons()));
            let looks: Vec<Look> = st.store.looks().cloned().collect();
            out.extend(looks.chunks(200).map(|l| ServerMsg::Looks(l.to_vec())));
        }
        // Même vides, ces listes disent ce que le serveur connaît.
        let scenery = Self::scenery(&st).into_iter();
        out.extend(scenery.filter(|(v, _)| protocol >= *v).map(|(_, m)| m));
        if protocol >= V19 {
            let links = st.store.twitch().map(|(identity, channel)| TwitchLink {
                identity: identity.into(),
                channel: channel.into(),
            });
            let links: Vec<TwitchLink> = links.collect();
            out.extend(links.chunks(200).map(|l| ServerMsg::Twitch(l.to_vec())));
        }
        if protocol >= V26 {
            // Même à zéro, il dit que ce serveur connaît ce réglage.
            out.push(ServerMsg::IdleKick(st.store.idle_kick()));
        }
        if protocol >= V54 {
            out.push(ServerMsg::OpenAlias(self.alias().open()));
        }
        if protocol >= V38 {
            out.push(ServerMsg::PokeLimit(st.store.poke_limit()));
        }
        if protocol >= V21 {
            let shapes: Vec<(String, u8)> =
                st.store.shapes().map(|(i, s)| (i.to_string(), s)).collect();
            out.extend(shapes.chunks(500).map(|l| ServerMsg::Shapes(l.to_vec())));
        }
        if protocol >= V25 {
            let skins: Vec<(String, Vec<u8>)> = st
                .store
                .skins()
                .map(|(i, s)| (i.into(), zogmate_proto::skin::for_protocol(s, protocol)))
                .collect();
            out.extend(skins.chunks(500).map(|l| ServerMsg::Skins(l.to_vec())));
        }
        if protocol >= V27 {
            let proofs: Vec<Proof> = st.store.proofs().cloned().collect();
            out.extend(proofs.chunks(40).map(|l| ServerMsg::Receipts(l.to_vec())));
        }
        if protocol >= V30 {
            let identity = st.clients.get(&id).map(|c| c.info.identity.clone());
            Self::moved_games(&mut st, id, &identity.unwrap_or_default());
            out.extend(Self::show_game(&st, id));
        }
        // En dernier : le client sait alors tout du serveur.
        out.push(ServerMsg::Described { reserved: [0; 2] });
        Ok((id, Self::veil_welcome(&st, id, out)))
    }

    /// Le serveur tel qu'on le décrit à `id`, qui arrive avec le rôle `key`.
    fn welcome_msg(
        &self,
        st: &Inner,
        id: ClientId,
        key: RoleKey,
        clients: Vec<ClientInfo>,
    ) -> ServerMsg {
        let settings = self.settings();
        ServerMsg::Welcome {
            protocol: zogmate_proto::PROTOCOL_VERSION,
            your_id: id,
            server_name: settings.name.clone(),
            motd: settings.motd.clone(),
            rules: settings.rules.clone(),
            roles: settings.roles.clone(),
            channels: st.channels.values().map(|c| c.info.clone()).collect(),
            clients,
            permissions: Self::perms_of(&settings, &self.role_perms(key)),
            web_port: self.web_port.load(std::sync::atomic::Ordering::Relaxed),
            icon: self.icon_of(&settings),
        }
    }

    pub fn unregister(&self, id: ClientId, reason: &str) {
        let mut st = self.lock();
        Self::detach_screen_locked(&mut st, id);
        let Some(client) = st.clients.remove(&id) else {
            return;
        };
        for c in st.clients.values_mut() {
            c.talks.remove(&id);
        }
        let reason = client
            .leave_reason
            .clone()
            .unwrap_or_else(|| reason.to_string());
        Self::broadcast_locked(&st, &ServerMsg::ClientLeft { id, reason });
        Self::moved_games(&mut st, id, &client.info.identity);
        Self::cleanup_channel_locked(&mut st, client.info.channel);
    }

    pub fn nickname(&self, id: ClientId) -> String {
        self.lock()
            .clients
            .get(&id)
            .map(|c| c.info.nickname.clone())
            .unwrap_or_default()
    }

    // -----------------------------------------------------------------------
    // Canaux
    // -----------------------------------------------------------------------

    fn open_channels_msg(st: &Inner) -> ServerMsg {
        ServerMsg::OpenChannels {
            ids: st
                .channels
                .values()
                .filter(|c| c.open)
                .map(|c| c.info.id)
                .collect(),
        }
    }

    /// Envoie aux clients qui comprennent au moins ce protocole.
    fn broadcast_since(st: &Inner, protocol: u32, msg: &ServerMsg) {
        Self::announce(st, protocol, msg);
    }

    /// Arrête l'écoute de ceux qui n'ont plus le droit d'écouter leur canal
    /// (fermé, supprimé, ou rejoint pour de bon).
    fn check_listeners_locked(st: &mut Inner) {
        let stale: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| {
                c.listening.is_some_and(|l| {
                    l == c.info.channel
                        || !st
                            .channels
                            .get(&l)
                            .is_some_and(|ch| Self::may_listen(ch, c) && st.shows(c, l))
                })
            })
            .map(|c| c.info.id)
            .collect();
        for id in stale {
            if let Some(c) = st.clients.get_mut(&id) {
                c.listening = None;
            }
            Self::broadcast_locked(
                st,
                &ServerMsg::Listening {
                    client: id,
                    channel: None,
                },
            );
        }
        Self::check_viewers_locked(st);
    }

    fn may_listen(ch: &Channel, c: &Client) -> bool {
        ch.open && ch.lets_in(c) && ch.rights(c) & rights::LISTEN != 0
    }

    /// Choisit à qui vont mes chuchotements.
    pub fn set_whisper(&self, id: ClientId, target: Option<ClientId>) -> Res {
        let mut st = self.lock();
        // Là où on ne peut pas lui chuchoter, sa voix ne part même pas.
        let known = target.filter(|t| {
            let (Some(me), Some(to)) = (st.clients.get(&id), st.clients.get(t)) else {
                return false;
            };
            // Un seul de ses appareils qui l'entend suffit.
            let twins = st.twins(*t);
            let others = twins.iter().filter_map(|t| st.clients.get(t));
            *t != id
                && std::iter::once(to)
                    .chain(others)
                    .any(|c| c.info.id != id && st.hears_whisper(c, me))
        });
        // Une réponse à chaque demande, même si la personne vient de partir :
        // le client attend de savoir à qui va sa voix.
        let target = known;
        if let Some(c) = st.clients.get_mut(&id) {
            c.whisper = target;
            Self::send_to(c, &ServerMsg::WhisperTo { target });
        }
        Ok(())
    }

    /// Choisit à qui vont mes chuchotements, quand je ne vois pas cette personne.
    /// La réponse ne dit pas si elle est là.
    pub fn set_whisper_away(&self, id: ClientId, identity: String) -> Res {
        let mut st = self.lock();
        let mut all = st.clients.values();
        let there = all.find(|c| c.info.identity == identity && c.info.id != id);
        let there = there.map(|c| c.info.id);
        if let Some(c) = st.clients.get_mut(&id) {
            c.whisper = there;
            Self::send_to(c, &ServerMsg::WhisperAway { identity });
        }
        Ok(())
    }

    fn no_whispers_msg(st: &Inner) -> ServerMsg {
        let shut = st.channels.values().filter(|c| c.no_whispers);
        ServerMsg::NoWhispers(shut.map(|c| c.info.id).collect())
    }

    /// Permet ou non de chuchoter, d'un autre canal, aux personnes de celui-ci.
    pub fn set_channel_whispers(&self, id: ClientId, channel: ChannelId, allowed: bool) -> Res {
        let mut st = self.lock();
        st.check_manager(id, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.no_whispers != allowed {
            return Ok(());
        }
        ch.no_whispers = !allowed;
        let permanent = ch.info.permanent;
        Self::broadcast_since(&st, V36, &Self::no_whispers_msg(&st));
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Ouvre ou ferme l'écoute d'un canal depuis les autres canaux.
    pub fn set_open_listen(&self, id: ClientId, channel: ChannelId, open: bool) -> Res {
        let mut st = self.lock();
        st.check_manager(id, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.open == open {
            return Ok(());
        }
        ch.open = open;
        let permanent = ch.info.permanent;
        let msg = Self::open_channels_msg(&st);
        Self::broadcast_locked(&st, &msg);
        Self::check_listeners_locked(&mut st);
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Écoute un canal ouvert en plus du sien, ou arrête.
    pub fn listen(&self, id: ClientId, channel: Option<ChannelId>) -> Res {
        let mut st = self.lock();
        let Some(me) = st.clients.get(&id) else {
            return Ok(());
        };
        if let Some(ch) = channel {
            if !st.channels.get(&ch).is_some_and(|c| c.open) {
                return Err("ce canal n'est pas en écoute ouverte".into());
            }
            if !st.opens(me, ch) {
                return Err(LOCKED.into());
            }
            if !st
                .channels
                .get(&ch)
                .is_some_and(|c| Self::may_listen(c, me))
            {
                return Err("ton rôle ne permet pas d'écouter ce canal".into());
            }
            if me.info.channel == ch {
                return Err("tu es déjà dans ce canal".into());
            }
        }
        if me.listening == channel {
            return Ok(());
        }
        // L'écoute d'un autre canal arrête les partages d'écran qu'on y regardait.
        let old = me.listening;
        if let Some(c) = st.clients.get_mut(&id) {
            c.listening = channel;
        }
        if let Some(old) = old {
            for c in st.clients.values_mut().filter(|c| c.info.channel == old) {
                if let Some(share) = c.share.as_mut()
                    && share.reach != Some(Reach::Server)
                {
                    share.viewers.remove(&id);
                }
            }
        }
        Self::broadcast_locked(
            &st,
            &ServerMsg::Listening {
                client: id,
                channel,
            },
        );
        Ok(())
    }

    /// Ce qu'on reçoit en ouvrant un canal : ses derniers messages et ceux qui
    /// y sont épinglés.
    fn history_msgs(st: &Inner, channel: ChannelId) -> Vec<ServerMsg> {
        let key = Self::channel_key(st, channel);
        // Les numéros de canaux changent d'un démarrage à l'autre.
        let here = |mut m: ChatMessage| {
            m.target = ChatTarget::Channel(channel);
            m
        };
        let (messages, _) = st.store.history(&key, None, HISTORY_PAGE, MAX_HISTORY_TEXT);
        let messages = messages.into_iter().map(here).collect();
        let mut out = Self::archived_msgs(st, messages, |messages| ServerMsg::History {
            channel,
            messages,
        });
        let pins = st.store.pins(&key).into_iter().map(here).map(short_pin);
        let pins: Vec<ChatMessage> = pins.collect();
        out.extend(Self::traits_msgs(st, &pins));
        out.push(ServerMsg::Pins {
            channel: Some(channel),
            messages: pins,
        });
        out
    }

    /// Messages éphémères ou sensibles de cette liste.
    fn marks_msg(st: &Inner, messages: &[ChatMessage]) -> Option<ServerMsg> {
        let now = now();
        let marks: Vec<(u64, Marks)> = messages
            .iter()
            .filter_map(|m| Some((m.id, st.store.mark(m.id)?)))
            .map(|(id, m)| {
                let left = m.expires.saturating_sub(now).max(1) as u32;
                let marks = Marks {
                    lifetime: if m.expires > 0 { left } else { 0 },
                    sensitive: m.sensitive,
                };
                (id, marks)
            })
            .collect();
        (!marks.is_empty()).then_some(ServerMsg::Marked(marks))
    }

    /// Ce qu'il faut savoir de ces messages avant de les recevoir : marques,
    /// sondages et évènements.
    fn traits_msgs(st: &Inner, messages: &[ChatMessage]) -> Vec<ServerMsg> {
        let mut out: Vec<ServerMsg> = Self::marks_msg(st, messages).into_iter().collect();
        let cards: Vec<(u64, Card)> = messages
            .iter()
            .filter_map(|m| Some((m.id, st.store.card(m.id)?.clone())))
            .collect();
        // Dix par dix : un sondage très suivi porte beaucoup de pseudos.
        out.extend(cards.chunks(10).map(|c| ServerMsg::Cards(c.to_vec())));
        out
    }

    /// Messages archivés à envoyer : ce qu'ils ont de particulier, la liste
    /// elle-même (`wrap`), puis lesquels ont été modifiés et leurs réactions.
    fn archived_msgs(
        st: &Inner,
        messages: Vec<ChatMessage>,
        wrap: impl FnOnce(Vec<ChatMessage>) -> ServerMsg,
    ) -> Vec<ServerMsg> {
        let mut out = Self::traits_msgs(st, &messages);
        let ids: Vec<u64> = messages.iter().map(|m| m.id).collect();
        out.push(wrap(messages));
        let edited = ids.iter().copied().filter(|&id| st.store.is_edited(id));
        let edited: Vec<u64> = edited.collect();
        if !edited.is_empty() {
            out.push(ServerMsg::Edited { ids: edited });
        }
        for id in ids {
            let reactions = st.store.reactions(id);
            if !reactions.is_empty() {
                out.push(ServerMsg::Reactions { id, reactions });
            }
        }
        out
    }

    /// Une page de l'historique d'un canal, ou de l'onglet Global (`None`).
    fn older_msgs(st: &Inner, channel: Option<ChannelId>, before: Option<u64>) -> Vec<ServerMsg> {
        let key = match channel {
            Some(ch) => Self::channel_key(st, ch),
            None => store::GLOBAL.to_string(),
        };
        let (mut messages, more) = st
            .store
            .history(&key, before, HISTORY_PAGE, MAX_HISTORY_TEXT);
        for m in &mut messages {
            // Les numéros de canaux changent d'un démarrage à l'autre.
            m.target = channel.map_or(ChatTarget::Server, ChatTarget::Channel);
        }
        Self::archived_msgs(st, messages, |messages| ServerMsg::Older {
            channel,
            messages,
            more,
        })
    }

    /// Peut-il lire ce canal, là, sans rien demander ?
    fn may_read(st: &Inner, c: &Client, channel: ChannelId) -> bool {
        c.sees(channel)
            || st.opens(c, channel) && st.channels.get(&channel).is_some_and(|ch| ch.trusts(c))
    }

    /// Envoie les messages d'avant `before`.
    pub fn load_older(&self, id: ClientId, channel: Option<ChannelId>, before: u64) -> Res {
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        if !Self::take_tokens(c, 0.25) {
            return Err("doucement : réessaie dans quelques secondes".into());
        }
        let Some(c) = st.clients.get(&id) else {
            return Ok(());
        };
        if channel.is_some_and(|ch| !c.sees(ch)) {
            return Err("tu n'es pas dans ce canal".into());
        }
        for m in Self::older_msgs(&st, channel, Some(before)) {
            Self::send_to(c, &m);
        }
        Ok(())
    }

    /// Cherche des mots dans les messages archivés que cette personne peut lire.
    pub fn search(
        &self,
        id: ClientId,
        text: &str,
        channel: Option<ChannelId>,
        before: Option<u64>,
    ) -> Res {
        let text: String = text.trim().chars().take(MAX_SEARCH).collect();
        let words: Vec<String> = store::fold(&text)
            .split_whitespace()
            .map(str::to_string)
            .collect();
        if words.is_empty() {
            return Err("écris au moins un mot à chercher".into());
        }
        let places: Vec<(String, ChatTarget)> = {
            let mut st = self.lock();
            let Some(c) = st.clients.get_mut(&id) else {
                return Ok(());
            };
            if !Self::take_tokens(c, 1.0) {
                return Err("doucement : réessaie dans quelques secondes".into());
            }
            let Some(c) = st.clients.get(&id) else {
                return Ok(());
            };
            let asked = st.channels.keys().copied();
            let asked = asked.filter(|ch| channel.is_none_or(|only| only == *ch));
            let mut places: Vec<(String, ChatTarget)> = asked
                .filter(|&ch| Self::may_read(&st, c, ch))
                .map(|ch| (Self::channel_key(&st, ch), ChatTarget::Channel(ch)))
                .collect();
            if channel.is_none() {
                places.push((store::GLOBAL.to_string(), ChatTarget::Server));
            }
            places
        };
        let mut found: Vec<ChatMessage> = Vec::new();
        for (key, target) in places {
            let mut from = before.or(Some(u64::MAX));
            let mut here = 0;
            while let Some(at) = from
                && here <= SEARCH_PAGE
            {
                let (list, next) = self.lock().store.search(&key, &words, at, SEARCH_STEP);
                here += list.len();
                from = next;
                found.extend(list.into_iter().map(|m| ChatMessage {
                    target: target.clone(),
                    ..m
                }));
            }
        }
        found.sort_by_key(|m| std::cmp::Reverse(m.id));
        let mut more = found.len() > SEARCH_PAGE;
        found.truncate(SEARCH_PAGE);
        let mut room = MAX_HISTORY_TEXT;
        let fits = found.iter().take_while(|m| {
            let fits = m.text.len() <= room;
            room = room.saturating_sub(m.text.len());
            fits
        });
        let fits = fits.count();
        more |= fits < found.len();
        found.truncate(fits);
        let st = self.lock();
        if let Some(c) = st.clients.get(&id) {
            // Un message a pu être supprimé entre-temps.
            found.retain(|m| st.store.find_message(m.id).is_some());
            let out = Self::archived_msgs(&st, found, |messages| ServerMsg::SearchResults {
                text,
                messages,
                more,
            });
            for m in &out {
                Self::send_to(c, m);
            }
        }
        Ok(())
    }

    /// Envoie un message de tchat, précédé de ce qu'il a de particulier.
    fn send_chat(st: &Inner, c: &Client, msg: &ChatMessage) {
        for traits in Self::traits_msgs(st, std::slice::from_ref(msg)) {
            Self::send_to(c, &traits);
        }
        Self::send_to(c, &ServerMsg::Chat(msg.clone()));
    }

    /// Fichiers cités par les messages récents. Ceux d'un message privé ou d'un
    /// canal temporaire ne sont connus que là.
    fn recent_files(st: &Inner) -> HashSet<&str> {
        let all = st.recent.iter();
        all.filter_map(|m| Some(m.file.as_ref()?.id.as_str()))
            .collect()
    }

    /// Efface les fichiers que plus rien ne cite.
    pub fn sweep_files(&self) {
        let st = self.lock();
        let n = st.store.sweep_files(&Self::recent_files(&st));
        if n > 0 {
            tracing::info!("{n} fichier(s) qui ne servaient plus effacé(s)");
        }
    }

    /// Sauvegarde du jour, si elle n'existe pas encore.
    pub fn back_up(&self, data_dir: &Path, keep: usize) {
        if keep == 0 || crate::backup::done_today(data_dir) {
            return;
        }
        let st = self.lock();
        let done = st
            .store
            .snapshot()
            .and_then(|(state, history)| crate::backup::write(data_dir, &state, &history, keep));
        match done {
            Ok(()) => tracing::info!("sauvegarde du jour enregistrée"),
            Err(e) => tracing::error!("sauvegarde impossible : {e:#}"),
        }
    }

    /// Efface les messages éphémères dont l'heure est passée.
    pub fn erase_expired(&self) {
        let mut st = self.lock();
        for id in st.store.expired(now()) {
            let seen = Self::find_locked(&st, id).map(|(_, seen)| seen);
            Self::erase_locked(&mut st, id, seen);
        }
    }

    /// Prévient les participants connectés d'un évènement qui commence.
    pub fn announce_events(&self) {
        let mut st = self.lock();
        for (_, card) in st.store.started_events(now()) {
            let CardBody::Event(e) = &card.body else {
                continue;
            };
            let out = ServerMsg::Notice {
                message: format!("« {} » commence maintenant.", e.name),
            };
            let coming = |c: &&Client| {
                [GOING, MAYBE]
                    .iter()
                    .any(|&i| card.votes[usize::from(i)].by.contains(&c.info.identity))
            };
            for c in st.clients.values().filter(coming) {
                Self::send_to(c, &out);
            }
        }
    }

    /// Clé stable d'un canal pour l'historique : son chemin « Parent/Nom ».
    fn channel_key(st: &Inner, id: ChannelId) -> String {
        let mut parts = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur.and_then(|c| st.channels.get(&c)) {
            parts.push(c.info.name.clone());
            cur = c.info.parent;
            if parts.len() > 16 {
                break;
            }
        }
        parts.reverse();
        parts.join("/")
    }

    /// Refuse les essais de mot de passe d'une adresse qui en a trop ratés
    /// récemment (forçage). À n'appeler que lorsqu'un mot de passe va être
    /// vérifié.
    fn gate_locked(st: &Inner, door: Door) -> Res {
        if let Some(g) = st.guesses.get(&door) {
            let left = g.until.saturating_duration_since(Instant::now());
            if !left.is_zero() {
                return Err(format!(
                    "trop d'essais de mot de passe : réessaie dans {} s",
                    left.as_secs() + 1
                ));
            }
        }
        Ok(())
    }

    /// Note un essai de mot de passe. En cas de succès, l'adresse repart de
    /// zéro ; sinon le délai avant le prochain essai croît (back-off).
    fn note_password_locked(st: &mut Inner, door: Door, ok: bool) {
        if ok {
            st.guesses.remove(&door);
            return;
        }
        let now = Instant::now();
        // Borne la mémoire : oublie les adresses dont le délai est écoulé.
        if st.guesses.len() > 4096 {
            st.guesses.retain(|_, g| g.until > now);
        }
        let g = st.guesses.entry(door).or_insert(Guess {
            fails: 0,
            until: now,
        });
        g.fails = g.fails.saturating_add(1);
        // Les deux premiers ratés sont gratuits (fautes de frappe) ; ensuite
        // 1, 2, 4… secondes, plafonné à 5 minutes.
        let wait = if g.fails <= 2 {
            0
        } else {
            (1u64 << (g.fails - 3).min(8)).min(300)
        };
        g.until = now + Duration::from_secs(wait);
    }

    /// Refuse l'entrée d'une adresse qui force le mot de passe du serveur.
    pub fn password_gate(&self, ip: IpAddr) -> Res {
        Self::gate_locked(&self.lock(), (crate::visitor::home(ip), None))
    }

    /// Note un essai de mot de passe serveur depuis `ip`.
    pub fn note_password(&self, ip: IpAddr, ok: bool) {
        let door = (crate::visitor::home(ip), None);
        Self::note_password_locked(&mut self.lock(), door, ok);
    }

    /// Vérifie le mot de passe d'un canal, avec ralentissement du forçage par
    /// adresse. À n'appeler que quand le canal a un mot de passe et que la
    /// personne n'y a pas déjà accès.
    fn check_channel_password(
        st: &mut Inner,
        id: ClientId,
        channel: ChannelId,
        given: Option<&str>,
    ) -> Res {
        let Some(pw) = st.channels.get(&channel).and_then(|c| c.password.clone()) else {
            return Ok(());
        };
        let ip = (st.clients.get(&id)).map(|c| crate::visitor::home(c.origin.ip));
        if let Some(ip) = ip {
            Self::gate_locked(st, (ip, Some(channel)))?;
        }
        let ok = given.is_some_and(|p| ct_eq(p, &pw));
        // Sans mot de passe, ce n'est pas un essai.
        if let Some(ip) = ip
            && given.is_some()
        {
            Self::note_password_locked(st, (ip, Some(channel)), ok);
        }
        if ok {
            let identity = st.clients.get(&id).map(|c| c.info.identity.clone());
            if let Some(ch) = st.channels.get_mut(&channel)
                && identity.is_some_and(|i| ch.learn(&i))
                && ch.info.permanent
            {
                Self::save_layout_locked(st);
            }
            Ok(())
        } else {
            Err(zogmate_proto::WRONG_CHANNEL_PASSWORD.into())
        }
    }

    /// Lit le tchat d'un canal sans y entrer, ou arrête.
    pub fn read_channel(
        &self,
        id: ClientId,
        channel: ChannelId,
        open: bool,
        password: Option<&str>,
    ) -> Res {
        let mut st = self.lock();
        if !open {
            if let Some(c) = st.clients.get_mut(&id) {
                c.reading.remove(&channel);
            }
            return Ok(());
        }
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        let lets_in = st.clients.get(&id).is_some_and(|c| st.opens(c, channel));
        let needs_password =
            ch.password.is_some() && !st.clients.get(&id).is_some_and(|c| ch.trusts(c));
        if !lets_in && !st.sees(id, channel) {
            return Err(LOCKED.into());
        }
        if needs_password {
            Self::check_channel_password(&mut st, id, channel, password)?;
        }
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        if !c.reading.contains(&channel) && c.reading.len() >= zogmate_proto::MAX_READING {
            return Err("trop de canaux ouverts à la fois".into());
        }
        c.unlocked.insert(channel);
        // Déjà reçu : rien à renvoyer.
        if c.info.channel == channel && !c.reading.contains(&channel) {
            c.reading.insert(channel);
            return Ok(());
        }
        c.reading.insert(channel);
        let history = Self::history_msgs(&st, channel);
        if let Some(c) = st.clients.get(&id) {
            for m in &history {
                Self::send_to(c, m);
            }
        }
        Ok(())
    }

    /// Fin de la lecture d'un canal supprimé, ou dont le mot de passe a changé
    /// (`keep` : ceux qui gardent l'accès).
    fn end_reading(st: &mut Inner, channel: ChannelId, keep: impl Fn(&Client) -> bool) {
        for c in st.clients.values_mut() {
            if keep(c) {
                continue;
            }
            c.unlocked.remove(&channel);
            if c.reading.remove(&channel) && c.info.channel != channel {
                Self::send_to(c, &ServerMsg::ReadEnded { channel });
            }
        }
    }

    pub fn join_channel(&self, id: ClientId, channel: ChannelId, password: Option<&str>) -> Res {
        let mut st = self.lock();
        self.join_locked(&mut st, id, channel, password, false, None)
    }

    /// `by` : celui qui l'y envoie, s'il n'y va pas de lui-même.
    fn join_locked(
        &self,
        st: &mut Inner,
        id: ClientId,
        channel: ChannelId,
        password: Option<&str>,
        force: bool,
        by: Option<ClientId>,
    ) -> Res {
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        if ch.text_only {
            return Err("ce canal est textuel : on y écrit sans y entrer".into());
        }
        // On retient tout ce qu'il faut du canal avant de toucher à l'état :
        // le contrôle de mot de passe mute `st` et ne peut donc pas garder une
        // référence au canal en même temps.
        let max_clients = ch.info.max_clients;
        let lets_in = st.clients.get(&id).is_some_and(|c| st.opens(c, channel));
        let unlimited = st.clients.get(&id).is_some_and(|c| {
            // Un bot n'occupe pas de place : un canal plein ne l'arrête pas.
            c.bot || ch.access.is_welcome(&c.info.identity) || ch.bypassed(c, rights::NO_LIMIT)
        });
        let needs_password =
            ch.password.is_some() && !st.clients.get(&id).is_some_and(|c| ch.trusts(c));
        if !force {
            let inside = st.clients.get(&id).map(|c| c.info.channel) == Some(channel);
            let home = channel == st.default_channel;
            if !inside && !home && !lets_in {
                let me = st.clients.get(&id).filter(|c| st.shows(c, channel));
                let ban = me.and_then(|c| ch.ban_on(&c.info.identity));
                return Err(ban.map_or(LOCKED.into(), |b| banned_text("ce canal", b)));
            }
            if needs_password {
                Self::check_channel_password(st, id, channel, password)?;
            }
        }
        if !force
            && !unlimited
            && let Some(max) = max_clients
        {
            let n = st
                .clients
                .values()
                .filter(|c| !c.bot && c.info.channel == channel)
                .count() as u32;
            if n >= max {
                return Err("canal plein".into());
            }
        }
        let Some(client) = st.clients.get(&id) else {
            return Err("client inconnu".into());
        };
        let old = client.info.channel;
        if old == channel {
            return Ok(());
        }
        let already_reading = client.reading.contains(&channel);
        let by = by.filter(|b| *b != id);
        let mover = by.and_then(|b| st.actor(b));
        if let Some(mover) = mover {
            // Seulement à qui le voit partir et arriver : pour les autres, il
            // se connecte ou se déconnecte.
            let near = st.clients.values().filter(|c| {
                c.info.id != id
                    && (c.info.channel == old || c.info.channel == channel)
                    && st.shows(c, old)
                    && st.shows(c, channel)
            });
            for c in near {
                let by = Self::name_for(st, c, mover);
                Self::send_moved_by(c, id, old, by);
            }
        }
        // Lui sait toujours qui l'a déplacé.
        let mover = mover.map(|m| m.info.nickname.clone());
        if let Some(c) = st.clients.get_mut(&id) {
            c.info.channel = channel;
            c.unlocked.insert(channel);
        }
        Self::broadcast_locked(st, &ServerMsg::ClientMoved { id, channel });
        // Le partage d'écran peut ne pas être permis là où il arrive.
        if let Some(c) = st.clients.get(&id)
            && c.share.is_some()
            && st.rights_in(c, channel) & rights::SHARE == 0
        {
            Self::stop_share_locked(st, id);
        }
        Self::check_listeners_locked(st);
        if let Some(identity) = st.clients.get(&id).map(|c| c.info.identity.clone()) {
            Self::moved_games(st, id, &identity);
            for m in Self::show_game(st, id) {
                if let Some(c) = st.clients.get(&id) {
                    Self::send_to(c, &m);
                }
            }
        }
        // Celui qui lisait déjà ce canal en a déjà l'historique.
        if let Some(c) = st.clients.get(&id)
            && !already_reading
        {
            for m in Self::history_msgs(st, channel) {
                Self::send_to(c, &m);
            }
        }
        // Après l'historique, qui remplace ce que le canal affichait.
        if let (Some(c), Some(by)) = (st.clients.get(&id), mover) {
            Self::send_moved_by(c, id, old, by);
        }
        Self::cleanup_channel_locked(st, old);
        Ok(())
    }

    fn send_moved_by(c: &Client, client: ClientId, from: ChannelId, by: String) {
        if c.protocol >= V37 {
            Self::send_to(c, &ServerMsg::MovedBy { client, from, by });
        }
    }

    /// Le pseudo de `who` tel qu'on peut le dire à `c` : vide s'il ne le voit pas.
    fn name_for(st: &Inner, c: &Client, who: &Client) -> String {
        if st.meets(c, who) {
            who.info.nickname.clone()
        } else {
            String::new()
        }
    }

    pub fn create_channel(
        &self,
        id: ClientId,
        name: &str,
        parent: Option<ChannelId>,
        password: Option<String>,
        permanent: bool,
    ) -> Res {
        self.create(id, name, parent, password, permanent, false, None)
    }

    /// Crée un canal textuel. Personne n'y entre : il est toujours permanent.
    pub fn create_text_channel(
        &self,
        id: ClientId,
        name: &str,
        parent: Option<ChannelId>,
        password: Option<String>,
    ) -> Res {
        self.create(id, name, parent, password, true, true, None)
    }

    /// Crée un canal privé : `guests`, l'auteur et les administrateurs du
    /// serveur le voient et y entrent. Il l'est dès sa naissance : personne
    /// d'autre n'en apprend l'existence.
    #[allow(clippy::too_many_arguments)]
    pub fn create_private_channel(
        &self,
        id: ClientId,
        name: &str,
        parent: Option<ChannelId>,
        password: Option<String>,
        permanent: bool,
        text_only: bool,
        guests: Vec<rights::Person>,
    ) -> Res {
        let permanent = permanent || text_only;
        self.create(
            id,
            name,
            parent,
            password,
            permanent,
            text_only,
            Some(guests),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn create(
        &self,
        id: ClientId,
        name: &str,
        parent: Option<ChannelId>,
        password: Option<String>,
        permanent: bool,
        text_only: bool,
        guests: Option<Vec<rights::Person>>,
    ) -> Res {
        let Some(name) = clean_channel_name(name) else {
            return Err("nom de canal invalide (le « / » n'est pas autorisé)".into());
        };
        let password = password.filter(|p| !p.is_empty());
        let mut st = self.lock();
        let Some(actor) = st.actor(id) else {
            return Ok(());
        };
        if !actor.may(rights::CREATE | rights::CHANNELS) {
            return Err("tu n'as pas le droit de créer des canaux".into());
        }
        if permanent && !actor.may(rights::CHANNELS) {
            return Err("ton rôle ne peut pas créer de canal permanent".into());
        }
        let hidden = guests.is_some();
        // Un canal temporaire appartient à qui l'a créé. Un canal privé aussi,
        // sauf si son auteur y entre déjà partout.
        let owner =
            (!permanent || hidden && actor.info.role != Role::Admin).then(|| Self::person(actor));
        let mut access = Access {
            admins: owner.into_iter().collect(),
            guests: guests.unwrap_or_default(),
            ..Access::default()
        };
        access.sanitize(|_| false);
        if st.channels.len() >= 2000 {
            return Err("trop de canaux".into());
        }
        if let Some(p) = parent
            && !st.channels.contains_key(&p)
        {
            return Err("canal parent inconnu".into());
        }
        if st
            .channels
            .values()
            .any(|c| c.info.parent == parent && c.info.name.to_lowercase() == name.to_lowercase())
        {
            return Err("un canal porte déjà ce nom".into());
        }
        let new_id = st.next_channel;
        st.next_channel += 1;
        let info = ChannelInfo {
            id: new_id,
            parent,
            name: name.clone(),
            topic: String::new(),
            permanent,
            has_password: password.is_some(),
            max_clients: None,
            position: st
                .channels
                .values()
                .filter(|c| c.info.parent == parent)
                .map(|c| c.info.position + 1)
                .max()
                .unwrap_or(0),
        };
        st.channels.insert(
            new_id,
            Channel {
                info: info.clone(),
                password: password.clone(),
                open: false,
                text_only,
                banner: None,
                about: String::new(),
                place: 0,
                place_locked: false,
                screen_size: 0,
                screen_moved: None,
                quiet: false,
                lock: hidden.then(Vec::new),
                hidden,
                guard: 0,
                no_text: false,
                no_voice: false,
                no_whispers: false,
                afk: false,
                access,
                bans: Vec::new(),
                known: BTreeSet::new(),
            },
        );
        // Son auteur connaît le mot de passe qu'il vient de choisir.
        if let Some(c) = st.actor_mut(id) {
            c.unlocked.insert(new_id);
            let identity = c.info.identity.clone();
            if let Some(ch) = st.channels.get_mut(&new_id) {
                ch.learn(&identity);
            }
        }
        Self::cover_new_locked(&st, new_id);
        Self::broadcast_locked(&st, &ServerMsg::ChannelCreated(info));
        if hidden {
            Self::broadcast_locked(&st, &Self::rules_msg(&st));
            Self::broadcast_since(&st, V31, &Self::hidden_msg(&st));
        }
        Self::broadcast_since(&st, V16, &Self::accesses_msg(&st));
        if text_only {
            Self::broadcast_locked(&st, &Self::extras_msg(&st));
        }
        if permanent {
            let parent_name = parent
                .and_then(|p| st.channels.get(&p))
                .map(|c| c.info.name.clone());
            st.store.save_channel(SavedChannel {
                name,
                parent: parent_name,
                password,
            });
            Self::save_layout_locked(&mut st);
        } else {
            // Le créateur rejoint directement son canal temporaire.
            self.join_locked(&mut st, id, new_id, None, true, None)?;
        }
        Ok(())
    }

    pub fn delete_channel(&self, id: ClientId, channel: ChannelId) -> Res {
        let mut st = self.lock();
        st.check_manager(id, channel)?;
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        if channel == st.default_channel {
            return Err("le canal d'accueil ne peut pas être supprimé".into());
        }
        if st
            .actor(id)
            .is_some_and(|c| Self::gambles_in(&st, &c.info.identity, channel))
        {
            return Err(table::IN_PLAY.into());
        }
        // L'administrateur d'un canal permanent le règle, mais ne le supprime pas.
        let manage = st.actor(id).is_some_and(|c| c.may(rights::CHANNELS));
        if ch.info.permanent && !manage {
            return Err("ton rôle ne peut pas supprimer un canal permanent".into());
        }
        if st.channels.values().any(|c| c.info.parent == Some(channel)) {
            return Err("supprime d'abord les sous-canaux".into());
        }
        let name = ch.info.name.clone();
        let parent_name = ch
            .info
            .parent
            .and_then(|p| st.channels.get(&p))
            .map(|c| c.info.name.clone());
        let permanent = ch.info.permanent;
        let default = st.default_channel;
        let members: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| c.info.channel == channel)
            .map(|c| c.info.id)
            .collect();
        // On rend le canal permanent le temps de le vider, pour éviter une
        // double suppression par le nettoyage automatique.
        if let Some(c) = st.channels.get_mut(&channel) {
            c.info.permanent = true;
        }
        for m in members {
            let _ = self.join_locked(&mut st, m, default, None, true, Some(id));
        }
        let key = Self::channel_key(&st, channel);
        // Une sauvegarde peut ramener ce canal : ses fichiers attendent un peu.
        let files = st.store.drop_channel(&key);
        st.store.keep_a_while(files);
        Self::forget_channel_messages(&mut st, channel);
        Self::end_reading(&mut st, channel, |_| false);
        st.channels.remove(&channel);
        Self::broadcast_locked(&st, &ServerMsg::ChannelDeleted { id: channel });
        Self::check_listeners_locked(&mut st);
        if permanent {
            st.store.forget_channel(&name, parent_name.as_deref());
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Canaux de même parent, dans l'ordre d'affichage.
    fn siblings_locked(st: &Inner, parent: Option<ChannelId>) -> Vec<ChannelId> {
        let mut list: Vec<(u32, ChannelId)> = st
            .channels
            .values()
            .filter(|c| c.info.parent == parent)
            .map(|c| (c.info.position, c.info.id))
            .collect();
        list.sort();
        list.into_iter().map(|(_, id)| id).collect()
    }

    /// Enregistre la disposition des canaux permanents (parents d'abord).
    fn save_layout_locked(st: &mut Inner) {
        let mut layout: Vec<store::LayoutChannel> = Vec::new();
        let mut todo: Vec<(Option<ChannelId>, Option<usize>)> = vec![(None, None)];
        while let Some((parent, rank)) = todo.pop() {
            for id in Self::siblings_locked(st, parent) {
                let ch = &st.channels[&id];
                if !ch.info.permanent {
                    continue;
                }
                layout.push(store::LayoutChannel {
                    name: ch.info.name.clone(),
                    parent: rank,
                    topic: ch.info.topic.clone(),
                    password: ch.password.clone(),
                    max_clients: ch.info.max_clients,
                    open_listen: ch.open,
                    text_only: ch.text_only,
                    banner: ch.banner.clone(),
                    about: ch.about.clone(),
                    place: ch.place,
                    place_locked: ch.place_locked,
                    screen_size: ch.screen_size,
                    quiet: ch.quiet,
                    lock: ch.lock.clone(),
                    hidden: ch.hidden,
                    guard: ch.guard,
                    no_text: ch.no_text,
                    no_voice: ch.no_voice,
                    no_whispers: ch.no_whispers,
                    afk: ch.afk,
                    access: ch.access.clone(),
                    bans: ch.bans.clone(),
                    known: ch.known.clone(),
                });
                todo.push((Some(id), Some(layout.len() - 1)));
            }
        }
        st.store.save_layout(layout);
    }

    /// Modifie le nom, le sujet, le mot de passe et le nombre de places d'un canal.
    #[allow(clippy::too_many_arguments)]
    pub fn edit_channel(
        &self,
        id: ClientId,
        channel: ChannelId,
        name: &str,
        topic: &str,
        password: Option<String>,
        keep_password: bool,
        max_clients: Option<u32>,
    ) -> Res {
        let Some(name) = clean_channel_name(name) else {
            return Err("nom de canal invalide (le « / » n'est pas autorisé)".into());
        };
        let topic: String = topic
            .trim()
            .chars()
            .filter(|c| !c.is_control() && !zogmate_proto::is_deceptive(*c))
            .take(200)
            .collect();
        let mut st = self.lock();
        st.check_manager(id, channel)?;
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        let parent = ch.info.parent;
        if st.channels.values().any(|c| {
            c.info.id != channel
                && c.info.parent == parent
                && c.info.name.to_lowercase() == name.to_lowercase()
        }) {
            return Err("un canal porte déjà ce nom".into());
        }
        let old_key = Self::channel_key(&st, channel);
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        ch.info.name = name;
        ch.info.topic = topic;
        let mut locked = false;
        if !keep_password {
            let password = password.filter(|p| !p.is_empty());
            locked = password.is_some() && password != ch.password;
            if password != ch.password {
                ch.known.clear();
            }
            ch.password = password;
            ch.info.has_password = ch.password.is_some();
        }
        ch.info.max_clients = max_clients.filter(|&n| n > 0).map(|n| n.min(9999));
        let (info, permanent) = (ch.info.clone(), ch.info.permanent);
        let new_key = Self::channel_key(&st, channel);
        st.store.rename_channel(&old_key, &new_key);
        Self::broadcast_locked(&st, &ServerMsg::ChannelUpdated(info));
        if locked {
            // Nouveau mot de passe : ceux qui lisaient de l'extérieur doivent le
            // donner, sauf celui qui vient de le choisir.
            for c in st
                .clients
                .values_mut()
                .filter(|c| c.info.channel != channel && c.info.id != id)
            {
                c.unlocked.remove(&channel);
            }
            let inside = |c: &&Client| c.info.channel == channel || c.info.id == id;
            let there = st.clients.values().filter(inside);
            let there: Vec<String> = there.map(|c| c.info.identity.clone()).collect();
            if let Some(ch) = st.channels.get_mut(&channel) {
                for identity in there {
                    ch.learn(&identity);
                }
            }
            self.enforce_locked(&mut st);
        }
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Déplace un canal sous `parent`, juste avant `before` (à la fin sinon).
    pub fn move_channel(
        &self,
        id: ClientId,
        channel: ChannelId,
        parent: Option<ChannelId>,
        before: Option<ChannelId>,
    ) -> Res {
        let mut st = self.lock();
        let Some(actor) = st.clients.get(&id) else {
            return Ok(());
        };
        if !actor.may(rights::CHANNELS) {
            return Err("ton rôle ne peut pas déplacer un canal".into());
        }
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        let (name, permanent) = (ch.info.name.to_lowercase(), ch.info.permanent);
        // Pas dans lui-même ni dans un de ses sous-canaux.
        let mut cur = parent;
        while let Some(p) = cur {
            if p == channel {
                return Err("un canal ne peut pas être placé dans lui-même".into());
            }
            let Some(c) = st.channels.get(&p) else {
                return Err("canal parent inconnu".into());
            };
            if permanent && !c.info.permanent {
                return Err("un canal permanent ne peut pas aller dans un canal temporaire".into());
            }
            cur = c.info.parent;
        }
        let home = st.is_within(st.default_channel, channel);
        if home && parent.is_some_and(|p| st.is_private(p)) {
            return Err("le canal d'accueil ne peut pas aller dans un canal privé".into());
        }
        if st.channels.values().any(|c| {
            c.info.id != channel && c.info.parent == parent && c.info.name.to_lowercase() == name
        }) {
            return Err("un canal porte déjà ce nom à cet endroit".into());
        }
        let old_key = Self::channel_key(&st, channel);
        let mut order = Self::siblings_locked(&st, parent);
        order.retain(|&c| c != channel);
        let at = before
            .and_then(|b| order.iter().position(|&c| c == b))
            .unwrap_or(order.len());
        order.insert(at, channel);
        for (rank, cid) in order.into_iter().enumerate() {
            let Some(c) = st.channels.get_mut(&cid) else {
                continue;
            };
            let moved = cid == channel && c.info.parent != parent;
            if moved || c.info.position != rank as u32 {
                c.info.parent = if cid == channel {
                    parent
                } else {
                    c.info.parent
                };
                c.info.position = rank as u32;
                let info = c.info.clone();
                Self::broadcast_locked(&st, &ServerMsg::ChannelUpdated(info));
            }
        }
        let new_key = Self::channel_key(&st, channel);
        st.store.rename_channel(&old_key, &new_key);
        // Entré dans un canal privé, il se ferme à ceux qui ne le voient plus.
        self.enforce_locked(&mut st);
        Self::save_layout_locked(&mut st);
        Ok(())
    }

    /// Oublie les messages récents d'un canal supprimé. Renvoie leurs fichiers.
    fn forget_channel_messages(st: &mut Inner, channel: ChannelId) -> Vec<String> {
        let mut files = Vec::new();
        st.recent.retain_mut(|m| {
            let gone = m.target == ChatTarget::Channel(channel);
            if gone {
                files.extend(m.file.take().map(|f| f.id));
            }
            !gone
        });
        files
    }

    /// Supprime un canal temporaire devenu vide (et sans sous-canaux).
    fn cleanup_channel_locked(st: &mut Inner, channel: ChannelId) {
        let mut current = Some(channel);
        while let Some(id) = current {
            let Some(ch) = st.channels.get(&id) else {
                return;
            };
            if ch.info.permanent
                || st.clients.values().any(|c| c.info.channel == id)
                || st.channels.values().any(|c| c.info.parent == Some(id))
            {
                return;
            }
            let parent = ch.info.parent;
            let key = Self::channel_key(st, id);
            let mut files = st.store.drop_channel(&key);
            files.extend(Self::forget_channel_messages(st, id));
            st.store.release_files(files, &Self::recent_files(st));
            Self::end_reading(st, id, |_| false);
            st.channels.remove(&id);
            Self::broadcast_locked(st, &ServerMsg::ChannelDeleted { id });
            Self::check_listeners_locked(st);
            current = parent;
        }
    }

    // -----------------------------------------------------------------------
    // État, chat, voix
    // -----------------------------------------------------------------------

    pub fn set_state(&self, id: ClientId, muted: bool, deafened: bool) {
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return;
        };
        // Couper le son coupe aussi le micro, mais c'est le client qui s'en charge.
        if c.info.muted == muted && c.info.deafened == deafened {
            return;
        }
        c.info.muted = muted;
        c.info.deafened = deafened;
        Self::broadcast_locked(
            &st,
            &ServerMsg::ClientState {
                id,
                muted,
                deafened,
            },
        );
    }

    pub fn chat(
        &self,
        from: ClientId,
        target: ChatTarget,
        text: &str,
        file: Option<String>,
        marks: Marks,
    ) -> Res {
        self.post(from, target, text, file, marks, None, None)
    }

    /// Envoie un sondage ou un évènement.
    pub fn chat_card(
        &self,
        from: ClientId,
        target: ChatTarget,
        body: CardBody,
        marks: Marks,
    ) -> Res {
        if matches!(target, ChatTarget::Client(_)) {
            return Err("un sondage ou un évènement s'envoie dans un canal".into());
        }
        let body = body
            .sanitized()
            .ok_or("il manque quelque chose à ce sondage ou à cet évènement")?;
        let text = body.summary();
        self.post(from, target, &text, None, marks, Some(body), None)
    }

    /// Mes réponses à un sondage (une fois pour toutes) ou à un évènement.
    pub fn vote(&self, actor: ClientId, id: u64, choices: &[u8]) -> Res {
        let mut st = self.lock();
        let Some(a) = st.clients.get_mut(&actor) else {
            return Ok(());
        };
        Self::take_chat_token(a)?;
        let (identity, nickname) = (a.info.identity.clone(), a.info.nickname.clone());
        let seen = Self::card_place(&st, actor, id)?;
        if st.store.card(id).is_some_and(|c| c.closed(now())) {
            return Err("ce sondage est terminé".into());
        }
        if st.store.card(id).is_some_and(|c| c.locked(&identity)) {
            return Err("tu as déjà voté : un vote est définitif".into());
        }
        let change = |c: &mut Card| c.vote(&identity, &nickname, choices);
        Self::update_card(&mut st, id, &seen, change);
        Ok(())
    }

    /// Termine un sondage : son auteur, ou qui peut supprimer les messages.
    pub fn close_poll(&self, actor: ClientId, id: u64) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        let identity = a.info.identity.clone();
        let seen = Self::card_place(&st, actor, id)?;
        let may_all = st.rights_at(a, &seen) & rights::DELETE != 0;
        let mine = Self::find_locked(&st, id).is_some_and(|(m, _)| m.from_identity == identity);
        if !mine && !may_all {
            return Err("seul son auteur peut terminer ce sondage".into());
        }
        let now = now();
        Self::update_card(&mut st, id, &seen, |c| {
            if matches!(c.body, CardBody::Poll(_)) && !c.closed(now) {
                c.ends = now;
            }
        });
        Ok(())
    }

    /// Où se trouve ce sondage ou cet évènement, si ce client le voit.
    fn card_place(st: &Inner, actor: ClientId, id: u64) -> Result<Seen, String> {
        let (_, seen) = Self::find_locked(st, id)
            .filter(|_| st.store.card(id).is_some())
            .ok_or("message introuvable (trop ancien)")?;
        if !st.actor(actor).is_some_and(|c| seen.by(c)) {
            return Err("tu ne vois pas ce message".into());
        }
        Ok(seen)
    }

    fn update_card(st: &mut Inner, id: u64, seen: &Seen, change: impl FnOnce(&mut Card)) {
        let Some(card) = st.store.change_card(id, change) else {
            return;
        };
        let out = ServerMsg::Cards(vec![(id, card)]);
        for c in st.clients.values() {
            if seen.by(c) {
                Self::send_to(c, &out);
            }
        }
    }

    /// `only` : la seule personne à qui le montrer, dans un canal ou dans Global.
    #[allow(clippy::too_many_arguments)]
    fn post(
        &self,
        from: ClientId,
        target: ChatTarget,
        text: &str,
        file: Option<String>,
        marks: Marks,
        card: Option<CardBody>,
        only: Option<ClientId>,
    ) -> Res {
        let text = zogmate_proto::clean_message(text, MAX_CHAT);
        if text.is_empty() && file.is_none() {
            return Ok(());
        }
        let file = match file {
            Some(id) => Some(
                store::read_file_info(&self.files_dir, &id)
                    .ok_or_else(|| "fichier inconnu".to_string())?,
            ),
            None => None,
        };
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        // Anti-flood (seau à jetons).
        Self::take_chat_token(sender)?;
        let Some(sender) = st.clients.get(&from) else {
            return Ok(());
        };
        let from_name = sender.info.nickname.clone();
        let from_identity = sender.info.identity.clone();
        let may = match target {
            ChatTarget::Channel(ch) if !sender.sees(ch) && !st.called_to(sender, ch) => {
                return Err("tu n'es pas dans ce canal".into());
            }
            ChatTarget::Channel(ch) => {
                Self::check_write(&st, ch, sender)?;
                st.rights_in(sender, ch)
            }
            ChatTarget::Server if !sender.may(rights::GLOBAL) => {
                return Err("ton rôle ne peut pas écrire dans le tchat global".into());
            }
            // Un bot est là pour qu'on lui parle et qu'il réponde, quel que soit le rôle.
            ChatTarget::Client(to)
                if to != from
                    && !sender.bot
                    && !sender.may(rights::PRIVATE)
                    && !st.clients.get(&to).is_some_and(|c| c.bot) =>
            {
                return Err("ton rôle ne permet pas d'envoyer de message privé".into());
            }
            _ => sender.rights,
        };
        if may & rights::LINKS == 0 && rights::has_link(&text) {
            return Err(NO_LINKS.into());
        }
        if file.is_some() && may & rights::UPLOAD == 0 {
            return Err("ton rôle ne permet pas d'envoyer de fichier ici".into());
        }
        if card.is_some() && may & rights::CARDS == 0 {
            return Err("ton rôle ne permet pas de créer un sondage ou un évènement ici".into());
        }
        let aside = match only {
            Some(to) => {
                let dest = st.clients.get(&to).ok_or("destinataire déconnecté")?;
                if matches!(target, ChatTarget::Channel(ch) if !dest.sees(ch)) {
                    return Err("cette personne n'est plus dans ce canal".into());
                }
                vec![to]
            }
            None if file.is_none() && card.is_none() => Self::asked_bots(&st, sender, &text),
            None => Vec::new(),
        };
        // Un message privé l'est déjà.
        let aside = match target {
            ChatTarget::Client(_) => Vec::new(),
            _ => aside,
        };

        let mut msg = ChatMessage {
            id: 0,
            time: now(),
            from,
            from_name,
            from_identity,
            target: target.clone(),
            text,
            file,
        };
        msg.id = st.store.next_message_id();
        let mut kept = msg.clone();
        // Sa suite (modification, suppression, réaction) ne regarde qu'eux.
        if let Some(&to) = aside.first() {
            kept.target = ChatTarget::Client(to);
        }
        if matches!(kept.target, ChatTarget::Client(_)) {
            kept.text.clear();
            // Du fichier, seulement de quoi l'effacer avec le message.
            if let Some(f) = &mut kept.file {
                f.name.clear();
            }
        }
        st.recent.push_back(kept);
        if st.recent.len() > RECENT_MESSAGES
            && let Some(old) = st.recent.pop_front()
        {
            st.store.forget_recent(old.id);
        }
        if marks != Marks::default() {
            let lifetime = marks.lifetime.min(zogmate_proto::MAX_LIFETIME);
            let mark = store::Mark {
                expires: if lifetime > 0 {
                    msg.time + u64::from(lifetime)
                } else {
                    0
                },
                sensitive: marks.sensitive,
                file: (lifetime > 0)
                    .then(|| msg.file.as_ref().map(|f| f.id.clone()))
                    .flatten(),
            };
            let live: Vec<u64> = st.recent.iter().map(|m| m.id).collect();
            st.store.set_mark(msg.id, mark, &live);
        }
        if let Some(body) = card {
            let mut card = Card::new(body, msg.time);
            if matches!(card.body, CardBody::Event(_)) {
                // Celui qui organise vient, sauf s'il dit le contraire.
                card.vote(&msg.from_identity, &msg.from_name, &[GOING]);
            }
            let live: Vec<u64> = st.recent.iter().map(|m| m.id).collect();
            st.store.add_card(msg.id, card, &live);
        }
        if !aside.is_empty() {
            Self::send_aside_locked(&mut st, &aside, &msg);
            return Ok(());
        }
        match target {
            ChatTarget::Server => {
                Self::archive_locked(&mut st, store::GLOBAL, &msg);
                for c in st.clients.values() {
                    Self::send_chat(&st, c, &msg);
                }
            }
            ChatTarget::Channel(ch) => {
                if st.channels.get(&ch).is_some_and(|c| c.info.permanent) {
                    let key = Self::channel_key(&st, ch);
                    Self::archive_locked(&mut st, &key, &msg);
                }
                let hears = |c: &&Client| c.sees(ch) || c.info.id == from;
                for c in st.clients.values().filter(hears) {
                    Self::send_chat(&st, c, &msg);
                }
                Self::call_bots_locked(&mut st, ch, &msg);
                // Une personne taguée ailleurs est prévenue, si elle peut venir lire.
                if msg.text.contains('@')
                    && let Some(place) = st.channels.get(&ch)
                {
                    let away: Vec<&Client> = st
                        .clients
                        .values()
                        .filter(|c| !c.sees(ch) && st.opens(c, ch))
                        .filter(|c| place.trusts(c))
                        .collect();
                    let names: Vec<&str> = away.iter().map(|c| c.info.nickname.as_str()).collect();
                    let mut told: Vec<usize> = zogmate_proto::find_mentions(&msg.text, &names)
                        .into_iter()
                        .map(|(_, i)| i)
                        .collect();
                    told.sort_unstable();
                    told.dedup();
                    for i in told {
                        let out = ServerMsg::Mentioned {
                            id: msg.id,
                            channel: ch,
                            from_name: msg.from_name.clone(),
                        };
                        Self::send_to(away[i], &out);
                    }
                }
                // Les autres savent seulement qu'il s'y passe quelque chose.
                let place = st.channels.get(&ch);
                for c in st.clients.values().filter(|c| {
                    !c.sees(ch)
                        && place.is_some_and(|p| {
                            st.opens(c, ch)
                                && (p.password.is_none()
                                    || c.unlocked.contains(&ch)
                                    || p.known.contains(&c.info.identity))
                        })
                }) {
                    Self::send_to(c, &ServerMsg::Activity { channel: ch });
                }
            }
            ChatTarget::Client(to) => {
                let Some(dest) = st.clients.get(&to) else {
                    return Err("destinataire déconnecté".into());
                };
                // D'un de mes appareils à un autre, rien à recopier ailleurs.
                let between = dest.info.identity != msg.from_identity;
                let mut reached = vec![to];
                if between {
                    reached.extend(st.twins(to));
                }
                // Sur chacun de ses appareils, le message lui est adressé.
                for &id in &reached {
                    if let Some(c) = st.clients.get(&id) {
                        let mut msg = msg.clone();
                        msg.target = ChatTarget::Client(id);
                        Self::send_chat(&st, c, &msg);
                    }
                }
                for id in reached {
                    let (dest, sender) = (st.clients.get(&id), st.clients.get(&from));
                    let unseen = dest.zip(sender).is_some_and(|(d, s)| !st.meets(d, s));
                    if unseen && let Some(dest) = st.clients.get_mut(&id) {
                        dest.talks.insert(from);
                    }
                }
                if to != from
                    && let Some(s) = st.clients.get(&from)
                {
                    Self::send_chat(&st, s, &msg);
                }
                // Sur mes autres appareils, c'est aussi moi qui l'ai écrit.
                if between && let Some(dest) = st.clients.get(&to) {
                    for c in st.twins(from).iter().filter_map(|id| st.clients.get(id)) {
                        if st.meets(c, dest) {
                            let mut msg = msg.clone();
                            msg.from = c.info.id;
                            Self::send_chat(&st, c, &msg);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Archive un message, et efface le fichier de celui qui lui laisse sa place.
    fn archive_locked(st: &mut Inner, key: &str, msg: &ChatMessage) {
        if let Some(file) = st.store.push_history(key, msg) {
            // Le message sorti de l'historique est encore parmi les récents : ce
            // n'est pas lui qui retient son fichier.
            for m in &mut st.recent {
                if m.file.as_ref().is_some_and(|f| f.id == file) {
                    m.file = None;
                }
            }
            st.store.release_files(vec![file], &Self::recent_files(st));
        }
    }

    /// Supprime un message : le sien, ou n'importe lequel avec le droit adéquat.
    pub fn delete_message(&self, actor: ClientId, id: u64) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        let identity = a.info.identity.clone();
        let Some((msg, seen)) = Self::find_locked(&st, id) else {
            return Err("message introuvable (trop ancien)".into());
        };
        // On ne modère que ce qu'on peut lire.
        let reads = match &seen {
            Seen::Channel(ch) => Self::may_read(&st, a, *ch),
            seen => seen.by(a),
        };
        let may_all = reads && st.rights_at(a, &seen) & rights::DELETE != 0;
        if msg.from_identity != identity && !may_all {
            return Err("tu ne peux supprimer que tes propres messages".into());
        }
        Self::erase_locked(&mut st, id, Some(seen));
        Ok(())
    }

    /// Retire un message de partout. `seen` : où il se trouve, si on le sait
    /// encore.
    fn erase_locked(st: &mut Inner, id: u64, seen: Option<Seen>) {
        let known = Self::find_locked(st, id).and_then(|(m, _)| m.file);
        let mut files: Vec<String> = known.into_iter().map(|f| f.id).collect();
        st.recent.retain(|m| m.id != id);
        st.store.remove_history(id);
        let out = ServerMsg::MessageDeleted { id };
        // Message privé : seuls les deux interlocuteurs sont prévenus. Sinon
        // tout le monde l'est, car certains l'ont pu lire puis changer de canal.
        let pair = seen.as_ref().filter(|s| matches!(s, Seen::Pair(..)));
        for c in st.clients.values() {
            if pair.is_none_or(|s| s.by(c)) {
                Self::send_to(c, &out);
            }
        }
        if let Some(seen) = seen
            && let Some(key) = seen.pins_key(st)
        {
            let mut pins = st.store.pins(&key);
            let before = pins.len();
            pins.retain(|m| m.id != id);
            if pins.len() != before {
                st.store.set_pins(&key, pins);
                Self::send_pins(st, &seen);
            }
        }
        files.extend(st.store.drop_mark(id));
        st.store.drop_card(id);
        // En dernier : son fichier n'est plus cité nulle part.
        st.store.release_files(files, &Self::recent_files(st));
    }

    /// Retrouve un message encore connu, et qui le voit.
    fn find_locked(st: &Inner, id: u64) -> Option<(ChatMessage, Seen)> {
        if let Some(m) = st.recent.iter().rev().find(|m| m.id == id) {
            let seen = match &m.target {
                ChatTarget::Server => Seen::All,
                ChatTarget::Channel(ch) => Seen::Channel(*ch),
                ChatTarget::Client(to) => {
                    let reader = st.clients.get(to).map(|c| c.info.identity.clone());
                    Seen::Pair(*to, reader, m.from_identity.clone())
                }
            };
            return Some((m.clone(), seen));
        }
        let (key, m) = st.store.find_message(id)?;
        let mut m = m.clone();
        m.from = 0;
        if key == store::GLOBAL {
            m.target = ChatTarget::Server;
            return Some((m, Seen::All));
        }
        let ch = st
            .channels
            .keys()
            .copied()
            .find(|&c| Self::channel_key(st, c) == key)?;
        m.target = ChatTarget::Channel(ch);
        Some((m, Seen::Channel(ch)))
    }

    /// Change le texte d'un de ses messages.
    pub fn edit_message(&self, actor: ClientId, id: u64, text: &str) -> Res {
        let text = zogmate_proto::clean_message(text, MAX_CHAT);
        let mut st = self.lock();
        let Some(a) = st.clients.get_mut(&actor) else {
            return Ok(());
        };
        Self::take_chat_token(a)?;
        let identity = a.info.identity.clone();
        let Some((msg, seen)) = Self::find_locked(&st, id) else {
            return Err("message introuvable (trop ancien)".into());
        };
        if msg.from_identity != identity {
            return Err("tu ne peux modifier que tes propres messages".into());
        }
        if st.store.card(id).is_some() {
            return Err("un sondage ou un évènement ne se modifie pas".into());
        }
        if let Some(a) = st.actor(actor) {
            if let Seen::Channel(ch) = seen {
                Self::check_write(&st, ch, a)?;
            }
            if st.rights_at(a, &seen) & rights::LINKS == 0 && rights::has_link(&text) {
                return Err(NO_LINKS.into());
            }
        }
        // Le contenu d'un message privé n'est pas gardé ici : l'application
        // sait s'il portait un fichier.
        let private = matches!(seen, Seen::Pair(..));
        if text.is_empty() && msg.file.is_none() && !private {
            return Err("un message ne peut pas être vide : supprime-le plutôt".into());
        }
        if !private && msg.text == text {
            return Ok(());
        }
        if !private && let Some(m) = st.recent.iter_mut().find(|m| m.id == id) {
            m.text = text.clone();
        }
        let pinned = st.store.edit_message(id, &text);
        let out = ServerMsg::MessageEdited { id, text };
        for c in st.clients.values() {
            if seen.followed_by(c, &msg.from_identity) {
                Self::send_to(c, &out);
            }
        }
        if pinned {
            Self::send_pins(&st, &seen);
        }
        Ok(())
    }

    /// Change son pseudo en restant connecté.
    pub fn set_nickname(&self, id: ClientId, nickname: &str) -> Res {
        let Some(nick) = sanitize_name(nickname, MAX_NICK) else {
            return Err("pseudo invalide".into());
        };
        let mut st = self.lock();
        let lower = nick.to_lowercase();
        if st
            .clients
            .values()
            .any(|c| c.info.id != id && c.info.nickname.to_lowercase() == lower)
        {
            return Err("ce pseudo est déjà pris sur ce serveur".into());
        }
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        if c.info.nickname == nick {
            return Ok(());
        }
        if !c.may(rights::NICKNAME) {
            return Err("ton rôle ne permet pas de changer de pseudo".into());
        }
        Self::take_chat_token(c)?;
        c.info.nickname = nick;
        let info = c.info.clone();
        Self::broadcast_locked(&st, &ServerMsg::ClientUpdated(info));
        // Ceux qui ne le voient pas lisent son pseudo sur son partage.
        if st.clients.get(&id).is_some_and(|c| c.shows_all()) {
            Self::tell_reaches(&st);
        }
        Ok(())
    }

    /// Envoie la liste à jour des messages épinglés à ceux qui voient l'endroit.
    fn send_pins(st: &Inner, seen: &Seen) {
        let Some(key) = seen.pins_key(st) else {
            return;
        };
        let channel = match seen {
            Seen::Channel(ch) => Some(*ch),
            _ => None,
        };
        let pins = st.store.pins(&key).into_iter().map(short_pin);
        let mut messages: Vec<ChatMessage> = pins.collect();
        for m in &mut messages {
            m.target = channel.map_or(ChatTarget::Server, ChatTarget::Channel);
        }
        for c in st.clients.values() {
            if seen.by(c) {
                for traits in Self::traits_msgs(st, &messages) {
                    Self::send_to(c, &traits);
                }
                let messages = messages.clone();
                Self::send_to(c, &ServerMsg::Pins { channel, messages });
            }
        }
    }

    /// Épingle ou détache un message (ceux qui peuvent supprimer les messages
    /// des autres, ou gérer les canaux).
    pub fn pin_message(&self, actor: ClientId, id: u64, pinned: bool) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        let Some((mut msg, seen)) = Self::find_locked(&st, id) else {
            return Err("message introuvable (trop ancien)".into());
        };
        if st.rights_at(a, &seen) & rights::PIN == 0 {
            return Err("ton rôle ne permet pas d'épingler un message".into());
        }
        if !st.actor(actor).is_some_and(|c| seen.by(c)) {
            return Err("tu ne vois pas ce message".into());
        }
        let Some(key) = seen.pins_key(&st) else {
            return Err("un message privé ne s'épingle pas".into());
        };
        let mut pins = st.store.pins(&key);
        let there = pins.iter().position(|m| m.id == id);
        match (pinned, there) {
            (true, None) => {
                if pins.len() >= zogmate_proto::MAX_PINS {
                    return Err("trop de messages épinglés ici : détaches-en un d'abord".into());
                }
                msg.from = 0;
                pins.push(msg);
                pins.sort_by_key(|m| m.id);
            }
            (false, Some(i)) => {
                pins.remove(i);
            }
            _ => return Ok(()),
        }
        st.store.set_pins(&key, pins);
        Self::send_pins(&st, &seen);
        Ok(())
    }

    /// Dit où se trouve un message et ce qu'il contient, si ce client a le
    /// droit de le lire.
    pub fn locate_message(&self, actor: ClientId, id: u64) {
        let st = self.lock();
        let Some(a) = st.actor(actor) else {
            return;
        };
        let message = Self::find_locked(&st, id)
            .filter(|(_, seen)| match seen {
                Seen::All => true,
                Seen::Channel(ch) => Self::may_read(&st, a, *ch),
                Seen::Pair(..) => false,
            })
            .map(|(m, _)| m);
        let list: Vec<ChatMessage> = message.into_iter().collect();
        for traits in Self::traits_msgs(&st, &list) {
            Self::send_to(a, &traits);
        }
        let message = list.into_iter().next();
        Self::send_to(a, &ServerMsg::Found { id, message });
    }

    // -----------------------------------------------------------------------
    // Personnalisation
    // -----------------------------------------------------------------------

    fn extras_msg(st: &Inner) -> ServerMsg {
        ServerMsg::Extras {
            tag: st.store.tag().to_string(),
            banner: st.store.banner(),
            channels: st
                .channels
                .values()
                .filter(|c| c.text_only || c.banner.is_some())
                .map(|c| ChannelExtra {
                    id: c.info.id,
                    text_only: c.text_only,
                    banner: c.banner.clone(),
                })
                .collect(),
        }
    }

    /// Vérifie une bannière : une image déjà envoyée, pas trop lourde, et un
    /// lien vers une page web.
    fn check_banner(&self, wanted: Option<BannerRef>) -> Result<Option<Banner>, String> {
        let Some(wanted) = wanted else {
            return Ok(None);
        };
        let image = store::read_file_info(&self.files_dir, &wanted.file)
            .filter(|f| f.is_image())
            .ok_or("l'image de la bannière est introuvable")?;
        if image.size > zogmate_proto::MAX_BANNER_BYTES {
            return Err("l'image de la bannière est trop lourde (4 Mo au plus)".into());
        }
        let link = zogmate_proto::clean_link(&wanted.link)
            .ok_or("le lien de la bannière doit commencer par https://")?;
        Ok(Some(Banner { image, link }))
    }

    pub fn set_channel_extra(
        &self,
        actor: ClientId,
        channel: ChannelId,
        text_only: bool,
        banner: Option<BannerRef>,
    ) -> Res {
        let banner = self.check_banner(banner)?;
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let manage = st.actor(actor).is_some_and(|a| a.may(rights::CHANNELS));
        let default = st.default_channel;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Err("canal inconnu".into());
        };
        if ch.text_only != text_only && !manage {
            return Err("ton rôle ne peut pas changer le type d'un canal".into());
        }
        if text_only && !ch.info.permanent {
            return Err("un canal textuel doit être permanent".into());
        }
        if text_only && channel == default {
            return Err(
                "le canal d'accueil doit rester vocal : on y arrive en se connectant".into(),
            );
        }
        if ch.text_only == text_only && ch.banner == banner {
            return Ok(());
        }
        ch.banner = banner;
        let emptied = text_only && !ch.text_only;
        if emptied {
            // Plus personne ne peut y rester : on passe par le canal d'accueil.
            ch.open = false;
            let members: Vec<ClientId> = st
                .clients
                .values()
                .filter(|c| c.info.channel == channel)
                .map(|c| c.info.id)
                .collect();
            for m in members {
                let _ = self.join_locked(&mut st, m, default, None, true, Some(actor));
            }
            Self::check_listeners_locked(&mut st);
            Self::broadcast_locked(&st, &Self::open_channels_msg(&st));
        }
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        ch.text_only = text_only;
        let permanent = ch.info.permanent;
        Self::broadcast_locked(&st, &Self::extras_msg(&st));
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Change mon image de profil et mon texte, visibles sur ce serveur.
    pub fn set_profile(&self, id: ClientId, avatar: Option<String>, about: &str) -> Res {
        let avatar = match avatar {
            None => None,
            Some(file) => {
                let image = store::read_file_info(&self.files_dir, &file)
                    .filter(|f| f.is_image())
                    .ok_or("l'image de profil est introuvable")?;
                if image.size > zogmate_proto::MAX_AVATAR_BYTES {
                    return Err("l'image de profil est trop lourde (512 Ko au plus)".into());
                }
                Some(image)
            }
        };
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return Ok(());
        };
        Self::take_chat_token(c)?;
        let max = if c.bot {
            zogmate_proto::MAX_BOT_ABOUT
        } else {
            zogmate_proto::MAX_ABOUT
        };
        let profile = Profile {
            identity: c.info.identity.clone(),
            avatar,
            about: zogmate_proto::clean_text(about, max),
        };
        if st.store.set_profile(profile.clone()) {
            Self::broadcast_locked(&st, &ServerMsg::Profiles(vec![profile]));
        }
        Ok(())
    }

    /// Note que cette personne est active.
    pub fn touch(&self, id: ClientId) {
        let mut st = self.lock();
        if let Some(c) = st.clients.get_mut(&id) {
            c.active = Instant::now();
            if std::mem::take(&mut c.asleep) {
                Self::broadcast_since(&st, V29, &Self::asleep_msg(&st));
            }
        }
    }

    fn asleep_msg(st: &Inner) -> ServerMsg {
        let asleep = st.clients.values().filter(|c| c.asleep);
        ServerMsg::Asleep(asleep.map(|c| c.info.id).collect())
    }

    /// Dit à `actor` depuis quand quelqu'un est connecté, et inactif.
    pub fn presence(&self, actor: ClientId, client: ClientId) {
        let st = self.lock();
        if let (Some(a), Some(c)) = (st.actor(actor), st.clients.get(&client)) {
            Self::send_to(
                a,
                &ServerMsg::Presence {
                    client,
                    connected: c.since.elapsed().as_secs(),
                    idle: c.active.elapsed().as_secs(),
                },
            );
        }
    }

    pub fn set_channel_about(&self, actor: ClientId, channel: ChannelId, about: &str) -> Res {
        let about = zogmate_proto::clean_text(about, zogmate_proto::MAX_CHANNEL_ABOUT);
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.about == about {
            return Ok(());
        }
        ch.about = about.clone();
        let permanent = ch.info.permanent;
        Self::broadcast_locked(&st, &ServerMsg::ChannelAbout { channel, about });
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Règles des canaux et personnes inactives
    // -----------------------------------------------------------------------

    fn rules_msg(st: &Inner) -> ServerMsg {
        ServerMsg::ChannelRules(
            st.channels
                .values()
                .filter(|c| c.quiet || c.lock.is_some())
                .map(|c| ChannelRule {
                    channel: c.info.id,
                    quiet: c.quiet,
                    lock: c.lock.clone(),
                })
                .collect(),
        )
    }

    fn silences_msg(st: &Inner) -> ServerMsg {
        ServerMsg::ChannelSilences(
            st.channels
                .values()
                .filter(|c| c.no_text || c.no_voice)
                .map(|c| ChannelSilence {
                    channel: c.info.id,
                    text: c.no_text,
                    voice: c.no_voice,
                })
                .collect(),
        )
    }

    /// Cette personne peut-elle écrire dans ce canal ?
    fn check_write(st: &Inner, channel: ChannelId, c: &Client) -> Res {
        // On lui a parlé ici : il répond, quels que soient les réglages du canal.
        if st.called_to(c, channel) {
            return Ok(());
        }
        let may = st.rights_in(c, channel);
        if may & rights::WRITE == 0 {
            return Err("ton rôle ne permet pas d'écrire dans ce canal".into());
        }
        let silent = st.channels.get(&channel).is_some_and(|ch| ch.no_text);
        if silent && may & rights::NO_SILENCE == 0 {
            return Err(NO_TEXT.into());
        }
        Ok(())
    }

    /// Interdit les messages ou la voix dans un canal.
    pub fn set_channel_silence(&self, actor: ClientId, s: ChannelSilence) -> Res {
        let mut st = self.lock();
        st.check_manager(actor, s.channel)?;
        let Some(ch) = st.channels.get_mut(&s.channel) else {
            return Ok(());
        };
        if (ch.no_text, ch.no_voice) == (s.text, s.voice) {
            return Ok(());
        }
        (ch.no_text, ch.no_voice) = (s.text, s.voice);
        let permanent = ch.info.permanent;
        Self::broadcast_locked(&st, &Self::silences_msg(&st));
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// « Ne pas déranger » et verrou d'un canal.
    pub fn set_channel_rule(&self, actor: ClientId, rule: ChannelRule) -> Res {
        let channel = rule.channel;
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let default = st.default_channel;
        // Seuls des rôles qui existent, sans doublon.
        let lock = rule.lock.map(|mut keys| {
            keys.sort_unstable();
            keys.dedup();
            keys.retain(|k| *k <= 1 || st.store.custom_role(*k).is_some());
            keys
        });
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if lock.is_some() && channel == default {
            return Err(
                "le canal d'accueil ne peut pas être verrouillé : on y arrive en se connectant"
                    .into(),
            );
        }
        if ch.quiet == rule.quiet && ch.lock == lock {
            return Ok(());
        }
        let permanent = ch.info.permanent;
        let inside = Self::private_guests_locked(&st, channel);
        if let Some(ch) = st.channels.get_mut(&channel) {
            ch.quiet = rule.quiet;
            ch.lock = lock;
            // Ouvert à tous, un canal n'a plus rien de privé.
            ch.hidden &= ch.lock.is_some();
        }
        self.keep_manager_locked(&mut st, actor, channel);
        self.dismiss_locked(&mut st, channel, inside);
        Self::broadcast_locked(&st, &Self::rules_msg(&st));
        Self::broadcast_since(&st, V16, &Self::accesses_msg(&st));
        Self::broadcast_since(&st, V31, &Self::hidden_msg(&st));
        // Ceux qui sont dedans restent ; ceux qui lisaient ou écoutaient de
        // l'extérieur s'arrêtent là s'ils ne peuvent plus entrer.
        self.enforce_locked(&mut st);
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    fn afk_msg(st: &Inner) -> ServerMsg {
        ServerMsg::Afk {
            minutes: st.store.afk_minutes(),
            channel: st.channels.values().find(|c| c.afk).map(|c| c.info.id),
        }
    }

    /// Règle le déplacement des personnes inactives.
    pub fn set_afk(&self, actor: ClientId, minutes: u16, channel: Option<ChannelId>) -> Res {
        const NAME: &str = "AFK";
        {
            let st = self.lock();
            let Some(a) = st.actor(actor) else {
                return Ok(());
            };
            if !a.may(rights::SERVER) {
                return Err(NO_SERVER.into());
            }
            if let Some(ch) = channel {
                match st.channels.get(&ch) {
                    None => return Err("canal inconnu".into()),
                    Some(c) if c.text_only || !c.info.permanent => {
                        return Err("le canal AFK doit être un canal vocal permanent".into());
                    }
                    Some(_) if st.is_private(ch) => {
                        return Err("le canal AFK ne peut pas être privé".into());
                    }
                    Some(_) => {}
                }
            }
        }
        let named = |st: &Inner| {
            st.channels
                .values()
                .find(|c| c.info.name == NAME && c.info.permanent && !c.text_only && !c.hidden)
                .map(|c| c.info.id)
        };
        let mut channel = channel;
        if minutes > 0 && channel.is_none() {
            channel = named(&self.lock());
            if channel.is_none() {
                self.create_channel(actor, NAME, None, None, true)?;
                channel = named(&self.lock());
            }
        }
        let mut st = self.lock();
        st.store.set_afk_minutes(minutes.min(24 * 60));
        let mut moved = false;
        for c in st.channels.values_mut() {
            let afk = Some(c.info.id) == channel;
            moved |= c.afk != afk;
            c.afk = afk;
        }
        if moved {
            Self::save_layout_locked(&mut st);
        }
        Self::broadcast_locked(&st, &Self::afk_msg(&st));
        Ok(())
    }

    /// Règle la déconnexion des personnes inactives (0 = jamais).
    pub fn set_idle_kick(&self, actor: ClientId, minutes: u16) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::SERVER) {
            return Err(NO_SERVER.into());
        }
        st.store.set_idle_kick(minutes.min(24 * 60));
        Self::broadcast_since(&st, V26, &ServerMsg::IdleKick(st.store.idle_kick()));
        Ok(())
    }

    /// Endort, déplace ou déconnecte les personnes inactives depuis trop longtemps.
    pub fn sweep_idle(&self) {
        self.sleep_idle(Duration::from_secs(zogmate_proto::SLEEP_MINUTES * 60));
        let (afk, kick) = {
            let st = self.lock();
            (st.store.afk_minutes(), st.store.idle_kick())
        };
        // D'abord les départs : inutile de déplacer quelqu'un qui s'en va.
        if kick > 0 {
            self.kick_idle(Duration::from_secs(kick as u64 * 60));
        }
        if afk > 0 {
            self.move_idle(Duration::from_secs(afk as u64 * 60));
        }
    }

    /// Personnes inactives depuis `limit`. Celles qui partagent leur écran ou
    /// en regardent un n'en font jamais partie.
    fn idle_locked(st: &Inner, limit: Duration) -> Vec<ClientId> {
        let watching: HashSet<ClientId> = st
            .clients
            .values()
            .filter_map(|c| c.share.as_ref())
            .flat_map(|s| s.viewers.iter())
            .filter(|(_, v)| !v.tx.is_closed())
            .map(|(id, _)| *id)
            .collect();
        st.clients
            .values()
            .filter(|c| {
                !c.bot
                    && c.share.is_none()
                    && !watching.contains(&c.info.id)
                    && c.active.elapsed() >= limit
            })
            .map(|c| c.info.id)
            .collect()
    }

    /// Endort les personnes inactives depuis `limit`, et le dit à tous si cela
    /// change quelque chose.
    pub fn sleep_idle(&self, limit: Duration) {
        let mut st = self.lock();
        let idle: HashSet<ClientId> = Self::idle_locked(&st, limit).into_iter().collect();
        let mut changed = false;
        for (id, c) in &mut st.clients {
            let asleep = idle.contains(id);
            changed |= c.asleep != asleep;
            c.asleep = asleep;
        }
        if changed {
            Self::broadcast_since(&st, V29, &Self::asleep_msg(&st));
        }
    }

    pub fn kick_idle(&self, limit: Duration) {
        let mut st = self.lock();
        let minutes = st.store.idle_kick();
        let text = format!("inactivité de {minutes} min");
        for id in Self::idle_locked(&st, limit) {
            if let Some(c) = st.clients.get_mut(&id) {
                c.leave_reason = Some(text.clone());
                // Comme une expulsion : l'application ne revient pas d'elle-même.
                c.link.close(2, &text);
            }
        }
    }

    pub fn move_idle(&self, limit: Duration) {
        let mut st = self.lock();
        let minutes = st.store.afk_minutes();
        let Some(afk) = st.channels.values().find(|c| c.afk).map(|c| c.info.id) else {
            return;
        };
        let idle = Self::idle_locked(&st, limit);
        let name = st.channels[&afk].info.name.clone();
        for id in idle {
            if st.clients.get(&id).is_some_and(|c| c.info.channel != afk)
                && self.join_locked(&mut st, id, afk, None, true, None).is_ok()
                && let Some(c) = st.clients.get(&id)
            {
                Self::send_to(
                    c,
                    &ServerMsg::Notice {
                        message: format!(
                            "Tu as été déplacé dans « {name} » après {minutes} min d'inactivité."
                        ),
                    },
                );
            }
        }
    }

    pub fn set_server_banner(&self, actor: ClientId, banner: Option<BannerRef>) -> Res {
        let banner = self.check_banner(banner)?;
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::SERVER) {
            return Err(NO_SERVER.into());
        }
        if st.store.banner() == banner {
            return Ok(());
        }
        st.store.set_banner(banner);
        Self::broadcast_locked(&st, &Self::extras_msg(&st));
        Ok(())
    }

    /// Ajoute ou retire la réaction `emoji` de `actor` sur un message qu'il
    /// voit, et prévient ceux qui voient ce message.
    pub fn react(&self, actor: ClientId, id: u64, emoji: &str) -> Res {
        if !zogmate_proto::valid_reaction(emoji) {
            return Err("réaction invalide".into());
        }
        let mut st = self.lock();
        let Some(a) = st.clients.get_mut(&actor) else {
            return Ok(());
        };
        // Même seau à jetons que les messages : pas d'avalanche de réactions.
        if !Self::take_tokens(a, 0.5) {
            return Err("tu réagis trop vite".into());
        }
        let identity = a.info.identity.clone();
        let nickname = a.info.nickname.clone();
        let Some((msg, seen)) = Self::find_locked(&st, id) else {
            return Err("message introuvable (trop ancien)".into());
        };
        let reaches = |c: &Client| {
            let called = matches!(seen, Seen::Channel(ch) if st.called_to(c, ch));
            called || seen.by(c)
        };
        if !st.actor(actor).is_some_and(reaches) {
            return Err("tu ne vois pas ce message".into());
        }
        let mut list = st.store.reactions(id);
        // Retirer une réaction reste toujours permis.
        let mine = list
            .iter()
            .any(|r| r.emoji == emoji && r.by.contains(&identity));
        let may = st
            .actor(actor)
            .is_some_and(|c| st.rights_at(c, &seen) & rights::REACT != 0);
        if !mine && !may {
            return Err("ton rôle ne permet pas de réagir ici".into());
        }
        match list.iter().position(|r| r.emoji == emoji) {
            Some(i) => {
                let r = &mut list[i];
                if let Some(j) = r.by.iter().position(|b| *b == identity) {
                    r.by.remove(j);
                    if j < r.names.len() {
                        r.names.remove(j);
                    }
                } else {
                    r.by.push(identity);
                    r.names.push(nickname);
                }
                if r.by.is_empty() {
                    list.remove(i);
                }
            }
            None => {
                if list.len() >= zogmate_proto::MAX_REACTIONS {
                    return Err("trop de réactions différentes sur ce message".into());
                }
                list.push(zogmate_proto::Reaction {
                    emoji: emoji.to_string(),
                    by: vec![identity],
                    names: vec![nickname],
                });
            }
        }
        st.store.set_reactions(id, list.clone());
        let out = ServerMsg::Reactions {
            id,
            reactions: list,
        };
        for c in st
            .clients
            .values()
            .filter(|c| seen.followed_by(c, &msg.from_identity))
        {
            Self::send_to(c, &out);
        }
        Ok(())
    }

    /// Poke : signal sonore et visuel chez le destinataire. Lui, son canal et
    /// l'expéditeur voient sa flamme s'animer.
    pub fn poke(&self, from: ClientId, to: ClientId, message: &str, voice: u8, style: u8) -> Res {
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        let near = sender.info.channel;
        // Un poke coûte plus cher qu'un message : pas de harcèlement.
        let elapsed = sender.chat_last.elapsed().as_secs_f32();
        sender.chat_last = Instant::now();
        sender.chat_tokens = (sender.chat_tokens + elapsed).min(CHAT_BURST);
        if !sender.may(rights::POKE) {
            return Err("ton rôle ne permet pas d'envoyer de poke sur ce serveur".into());
        }
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        if sender.chat_tokens < 3.0 {
            return Err("doucement sur les pokes : réessaie dans quelques secondes".into());
        }
        sender.chat_tokens -= 3.0;
        let identity = sender.info.identity.clone();
        let limit = st.store.poke_limit();
        let Some(t) = st.clients.get(&to) else {
            return Err("utilisateur déconnecté".into());
        };
        if from == to {
            return Ok(());
        }
        if t.info.sharing {
            return Err(format!(
                "{} partage son écran : pas de poke pendant un stream",
                t.info.nickname
            ));
        }
        if t.info.channel != near && st.channels.get(&t.info.channel).is_some_and(|c| c.quiet) {
            return Err(format!(
                "{} est dans un canal « Ne pas déranger »",
                t.info.nickname
            ));
        }
        if !t.accept_pokes {
            return Err(format!("{} n'accepte pas les pokes", t.info.nickname));
        }
        // Compté par identité : se reconnecter ne remet rien à zéro.
        let Some(t) = st.clients.get_mut(&to) else {
            return Ok(());
        };
        t.pokes.retain(|(_, at)| at.elapsed() < POKE_WINDOW);
        let limit = usize::from(t.poke_limit.unwrap_or(limit));
        if limit > 0 && t.pokes.iter().filter(|(by, _)| *by == identity).count() >= limit {
            return Err(format!(
                "{} a reçu assez de pokes de ta part : réessaie dans une minute",
                t.info.nickname
            ));
        }
        t.pokes.push((identity, Instant::now()));
        let Some(t) = st.clients.get(&to) else {
            return Ok(());
        };
        let message: String = message.trim().chars().take(100).collect();
        let voice = if message.is_empty() || voice > zogmate_proto::POKE_VOICES {
            0
        } else {
            voice
        };
        Self::send_to(
            t,
            &ServerMsg::Poke {
                from,
                message,
                voice,
            },
        );
        let there = t.info.channel;
        for c in st
            .clients
            .values()
            .filter(|c| c.protocol >= V32 && (c.info.channel == there || c.info.id == from))
        {
            // Qui poke depuis un canal privé ne se montre pas aux autres.
            let known = st.clients.get(&from).is_some_and(|f| st.meets(c, f));
            let (from, style) = if known { (from, style) } else { (0, 0) };
            let poked = ServerMsg::Poked {
                client: to,
                from,
                style,
            };
            Self::send_to(c, &poked);
        }
        Ok(())
    }

    pub fn set_prefs(&self, id: ClientId, accept_pokes: bool) {
        if let Some(c) = self.lock().clients.get_mut(&id) {
            c.accept_pokes = accept_pokes;
        }
    }

    /// Ma limite de pokes. Rien : celle du serveur.
    pub fn limit_pokes(&self, id: ClientId, limit: Option<u16>) {
        if let Some(c) = self.lock().clients.get_mut(&id) {
            c.poke_limit = limit.map(|n| n.min(zogmate_proto::MOST_POKES));
        }
    }

    /// Règle la limite de pokes du serveur (0 = sans limite).
    pub fn set_poke_limit(&self, actor: ClientId, limit: u16) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::SERVER) {
            return Err(NO_SERVER.into());
        }
        st.store
            .set_poke_limit(limit.min(zogmate_proto::MOST_POKES));
        Self::broadcast_since(&st, V38, &ServerMsg::PokeLimit(st.store.poke_limit()));
        Ok(())
    }

    /// La page web de `id` sait jouer le son des partages.
    pub fn hear_shares(&self, id: ClientId) {
        if let Some(c) = self.lock().clients.get_mut(&id) {
            c.hears_shares = true;
        }
    }

    /// L'application de `id` sait lire les partages en H.264, ou non.
    pub fn set_h264(&self, id: ClientId, can: bool) {
        let mut st = self.lock();
        if let Some(c) = st.clients.get_mut(&id) {
            c.h264 = can;
        }
        // Y compris pour ce qu'il regarde déjà : un lecteur qui vient de
        // lâcher attend des images en JPEG.
        for share in st.clients.values_mut().filter_map(|c| c.share.as_mut()) {
            if let Some(v) = share.viewers.get_mut(&id) {
                v.h264 = can;
                v.synced = false;
                share.choose_codec();
                share.request_keyframe();
            }
        }
    }

    /// Relaie un paquet voix vers les autres membres du canal.
    /// Appelé pour chaque datagramme : doit rester très rapide.
    pub fn relay_voice(&self, from: ClientId, datagram: &[u8]) {
        if datagram.len() > MAX_VOICE {
            return;
        }
        let Some(up) = VoiceUp::decode(datagram) else {
            return;
        };
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return;
        };
        if up.flags & zogmate_proto::VOICE_FLAG_SHARE != 0 {
            // Son d'un partage d'écran : uniquement pour ses spectateurs,
            // indépendamment du micro (coupé ou non) de l'émetteur.
            if sender.share_window.elapsed() >= Duration::from_secs(1) {
                sender.share_window = Instant::now();
                sender.share_count = 0;
            }
            sender.share_count += 1;
            if sender.share_count > VOICE_PER_SEC {
                return;
            }
            let Some(share) = sender.share.as_ref() else {
                return;
            };
            let viewers: Vec<ClientId> = share.viewers.keys().copied().collect();
            let packet = VoiceUp::relay(from, datagram);
            // Son coupé, on n'entend plus les voix, mais toujours le partage
            // qu'on regarde : il a son propre volume.
            for v in viewers {
                if let Some(c) = st.clients.get(&v)
                    && (c.hears_shares || matches!(c.link, Link::Quic(_)))
                {
                    c.link.send_voice(&packet);
                }
            }
            return;
        }
        // Micro coupé, seule passe la voix destinée aux spectateurs du partage.
        let streamed = up.flags & zogmate_proto::VOICE_FLAG_STREAM != 0;
        if sender.info.muted && !streamed {
            return;
        }
        if sender.voice_window.elapsed() >= Duration::from_secs(1) {
            sender.voice_window = Instant::now();
            sender.voice_count = 0;
        }
        sender.voice_count += 1;
        if sender.voice_count > VOICE_PER_SEC {
            return;
        }
        sender.active = Instant::now();
        let woke = std::mem::take(&mut sender.asleep);
        let ch = sender.info.channel;
        let whisper = sender.whisper.filter(|_| sender.may(rights::WHISPER));
        if woke {
            Self::broadcast_since(&st, V29, &Self::asleep_msg(&st));
        }
        // Rendu muet, ou sans le droit de parler ici. Un chuchotement ne passe
        // pas par le canal.
        let whispering = !streamed && up.flags & zogmate_proto::VOICE_FLAG_WHISPER != 0;
        let silent = st.clients.get(&from).is_none_or(|c| {
            !st.muzzled.is_empty() && st.muzzled.contains(&c.info.identity)
                || !whispering && st.rights_in(c, ch) & rights::SPEAK == 0
        });
        if silent {
            return;
        }
        let packet = VoiceUp::relay(from, datagram);
        if streamed {
            let Some(me) = st.clients.get(&from) else {
                return;
            };
            // Comme micro ouvert : d'un autre canal, on n'entend que si le
            // partage en emporte les voix. Le son coupé n'y change rien : c'est
            // le son du stream, qui a son propre volume.
            for v in me.share.iter().flat_map(|s| s.viewers.keys()) {
                if let Some(c) = st.clients.get(v)
                    && (c.info.channel == ch || c.listening == Some(ch) || me.share_voices)
                    && !c.bot
                {
                    c.link.send_voice(&packet);
                }
            }
            return;
        }
        if whispering {
            // Chuchotement : à la seule personne choisie, où qu'elle soit. Avec
            // le même compte sur deux appareils, rien ne dit lequel elle a
            // devant elle : les deux le reçoivent.
            let (Some(to), Some(me)) = (
                whisper.and_then(|w| st.clients.get(&w)),
                st.clients.get(&from),
            ) else {
                return;
            };
            for c in st.clients.values() {
                if (c.info.id == to.info.id || c.is_twin(to))
                    && c.info.id != from
                    && !c.info.deafened
                    && st.hears_whisper(c, me)
                    && (c.info.channel != ch || Self::game_hears(&st, ch, c, me))
                {
                    c.link.send_voice(&packet);
                }
            }
            return;
        }
        if st.channels.get(&ch).is_some_and(|c| c.no_voice) {
            return;
        }
        // Partages de ce canal, et s'ils en emportent les voix.
        let shares: Vec<(&Client, &Share)> = st
            .clients
            .values()
            .filter(|c| c.info.channel == ch)
            .filter_map(|c| Some((c, c.share.as_ref()?)))
            .collect();
        let Some(me) = st.clients.get(&from) else {
            return;
        };
        // Un partage montré à tout le serveur n'emporte, vers ceux qui ne
        // pourraient pas entrer ici, que la voix de son auteur.
        let through = |c: &Client| {
            shares.iter().any(|(sharer, s)| {
                sharer.share_voices
                    && s.viewers.contains_key(&c.info.id)
                    && (sharer.info.id == from || Self::may_visit(&st, c, ch))
            })
        };
        // Son coupé, on n'entend plus que les voix du stream qu'on regarde :
        // celles du canal où il a lieu.
        let open = |c: &Client| {
            let watches = |(_, s): &(&Client, &Share)| s.viewers.contains_key(&c.info.id);
            !c.info.deafened || !c.bot && shares.iter().any(watches)
        };
        for c in st.clients.values() {
            if c.info.id != from
                && (c.info.channel == ch || c.listening == Some(ch) || through(c))
                && open(c)
                && Self::game_hears(&st, ch, c, me)
            {
                // Échec = client saturé ou parti : on jette le paquet, c'est de la voix.
                c.link.send_voice(&packet);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Modération
    // -----------------------------------------------------------------------

    pub fn use_privilege_key(&self, id: ClientId, key: &str) -> Res {
        let mut st = self.lock();
        let Some(c) = st.clients.get(&id) else {
            return Ok(());
        };
        let (identity, nick) = (c.info.identity.clone(), c.info.nickname.clone());
        if !st.store.redeem_privilege_key(key, &identity, &nick) {
            return Err("clé de privilège invalide ou déjà utilisée".into());
        }
        tracing::info!(
            id,
            nick,
            "clé de privilège utilisée : nouvel administrateur"
        );
        self.apply_role_locked(&mut st, id, Role::Admin as RoleKey);
        Ok(())
    }

    fn apply_role_locked(&self, st: &mut Inner, id: ClientId, key: RoleKey) {
        let custom = st.store.custom_role(key).cloned();
        let role = match &custom {
            Some(r) => r.base,
            None if key == Role::Admin as RoleKey => Role::Admin,
            None if key == Role::Moderator as RoleKey => Role::Moderator,
            None => Role::Member,
        };
        let label = match &custom {
            Some(r) => format!("« {} »", r.style.name),
            None => role.label().to_string(),
        };
        let fresh = self.rights_of(st, key);
        let entry = st.store.entry_power(key);
        let Some(c) = st.clients.get_mut(&id) else {
            return;
        };
        c.info.role = role;
        c.key = key;
        c.rights = fresh;
        c.entry = entry;
        let info = c.info.clone();
        Self::send_to(c, &ServerMsg::Permissions(self.permissions_for(key)));
        Self::send_to(
            c,
            &ServerMsg::Notice {
                message: format!("Tu es maintenant {label}."),
            },
        );
        Self::broadcast_locked(st, &ServerMsg::ClientUpdated(info));
        Self::broadcast_locked(st, &ServerMsg::RoleKeys(vec![(id, key)]));
        // Un canal verrouillé peut ne plus lui être ouvert.
        self.enforce_locked(st);
    }

    /// Remplace les rôles ajoutés. Ceux qui avaient un rôle supprimé
    /// reprennent son rôle de base.
    pub fn set_custom_roles(&self, actor: ClientId, roles: Vec<CustomRole>) -> Res {
        let roles = zogmate_proto::sanitize_custom_roles(roles);
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if a.info.role < Role::Admin {
            return Err("seul un administrateur peut modifier le serveur".into());
        }
        if st.store.custom_roles() == roles {
            return Ok(());
        }
        st.store.set_custom_roles(roles.clone());
        *self.custom.write().unwrap_or_else(|e| e.into_inner()) = roles.clone();
        // Un verrou ne garde pas de rôle disparu : son numéro peut resservir.
        let mut relocked = false;
        for lock in st.channels.values_mut().filter_map(|c| c.lock.as_mut()) {
            let before = lock.len();
            lock.retain(|k| *k < FIRST_CUSTOM_ROLE || roles.iter().any(|r| r.id == *k));
            relocked |= lock.len() != before;
        }
        for ch in st.channels.values_mut() {
            let rules = &mut ch.access.rules;
            let before = rules.len();
            rules.retain(|r| r.role < FIRST_CUSTOM_ROLE || roles.iter().any(|c| c.id == r.role));
            relocked |= rules.len() != before;
        }
        Self::broadcast_locked(&st, &ServerMsg::CustomRoles(roles.clone()));
        if relocked {
            Self::save_layout_locked(&mut st);
            Self::broadcast_locked(&st, &Self::rules_msg(&st));
            Self::broadcast_since(&st, V16, &Self::accesses_msg(&st));
        }
        let holders: Vec<(ClientId, RoleKey, Role)> = st
            .clients
            .values()
            .filter(|c| c.key >= FIRST_CUSTOM_ROLE)
            .map(|c| (c.info.id, c.key, c.info.role))
            .collect();
        for (id, key, base) in holders {
            if !roles.iter().any(|r| r.id == key) {
                self.apply_role_locked(&mut st, id, base as RoleKey);
            } else if let Some(c) = st.clients.get(&id) {
                Self::send_to(c, &ServerMsg::Permissions(self.permissions_for(key)));
            }
        }
        self.refresh_rights_locked(&mut st);
        Ok(())
    }

    /// Vérifie que `actor` a le droit demandé et une force supérieure à la
    /// protection du rôle de la cible. `allowed` rend le droit et la force.
    fn check_power(
        &self,
        st: &Inner,
        actor: ClientId,
        target: ClientId,
        allowed: fn(&Permissions) -> (bool, u8),
    ) -> Result<String, String> {
        let Some(a) = st.actor(actor) else {
            return Err("client inconnu".into());
        };
        let Some(t) = st.clients.get(&target) else {
            return Err("utilisateur déconnecté".into());
        };
        let settings = self.settings();
        let (granted, power) = allowed(&Self::perms_of(&settings, &self.role_perms(a.key)));
        if !granted {
            return Err("permission refusée".into());
        }
        if actor != target {
            if t.info.role == Role::Admin {
                return Err("un administrateur est intouchable".into());
            }
            let protection = self.role_perms(t.key).protection;
            if !Permissions::overcomes(power, protection) {
                return Err(format!(
                    "ta force ({power}) ne dépasse pas la protection de ce rôle ({protection})"
                ));
            }
        }
        Ok(a.info.nickname.clone())
    }

    /// Un joueur n'écarte pas celui contre qui il joue des Sparks.
    fn check_rivals(st: &Inner, actor: ClientId, target: ClientId) -> Res {
        let name = |id| st.actor(id).map(|c| c.info.identity.as_str());
        match (name(actor), name(target)) {
            (Some(a), Some(t)) if Self::rivals(st, a, t) => Err(table::RIVALS.into()),
            _ => Ok(()),
        }
    }

    pub fn kick(&self, actor: ClientId, target: ClientId, reason: &str) -> Res {
        let mut st = self.lock();
        let by = self.check_power(&st, actor, target, |p| (p.kick, p.kick_power))?;
        Self::check_rivals(&st, actor, target)?;
        if st.clients.get(&target).is_some_and(|t| t.bot) {
            return Err(bots::KEPT.into());
        }
        let reason: String = reason.chars().take(200).collect();
        let text = if reason.trim().is_empty() {
            format!("expulsé par {by}")
        } else {
            format!("expulsé par {by} : {}", reason.trim())
        };
        if let Some(t) = st.clients.get_mut(&target) {
            t.leave_reason = Some(text.clone());
            t.link.close(2, &text);
        }
        Ok(())
    }

    pub fn ban(
        &self,
        actor: ClientId,
        target: ClientId,
        reason: &str,
        seconds: Option<u64>,
    ) -> Res {
        let mut st = self.lock();
        let by = self.check_power(&st, actor, target, |p| (p.ban, p.ban_power))?;
        Self::check_rivals(&st, actor, target)?;
        if actor == target {
            return Err("tu ne peux pas te bannir toi-même".into());
        }
        // Le bannir viserait aussi l'adresse où il tourne, parfois celle d'un
        // administrateur.
        if st.clients.get(&target).is_some_and(|t| t.bot) {
            return Err("un bot ne se bannit pas : un administrateur peut le supprimer".into());
        }
        let limit = st
            .actor(actor)
            .map(|a| self.permissions_for(a.key).max_ban_hours)
            .unwrap_or(0);
        if limit > 0 && seconds.is_none_or(|s| s > u64::from(limit) * 3600) {
            return Err(format!("ton rôle ne peut pas bannir plus de {limit} h"));
        }
        let reason = ban_reason(reason);
        let Some(t) = st.clients.get_mut(&target) else {
            return Ok(());
        };
        let text = format!(
            "banni par {by} : {}",
            if reason.is_empty() {
                "sans motif"
            } else {
                &reason
            }
        );
        let identity = t.info.identity.clone();
        let ban_ip = t.origin.ban.clone();
        let ban = BanInfo {
            identity: Some(identity.clone()),
            ip: ban_ip.clone(),
            nickname: t.info.nickname.clone(),
            reason,
            by,
            until: seconds.map(|s| now() + s.max(1)),
        };
        st.store.add_ban(ban);
        // Déconnecte toutes les sessions de cette personne (même identité, ou
        // même adresse bannie), pas seulement la connexion visée. Chez soi, on
        // partage la même adresse : ceux que `actor` ne pourrait pas bannir, et
        // lui-même, restent.
        let sessions: Vec<ClientId> = st
            .clients
            .iter()
            .filter(|(cid, c)| {
                let may = |p: &Permissions| (p.ban, p.ban_power);
                c.info.identity == identity
                    || (ban_ip.is_some()
                        && !c.bot
                        && c.origin.ban == ban_ip
                        && **cid != actor
                        && self.check_power(&st, actor, **cid, may).is_ok())
            })
            .map(|(cid, _)| *cid)
            .collect();
        for cid in sessions {
            if let Some(c) = st.clients.get_mut(&cid) {
                c.leave_reason = Some(text.clone());
                c.link.close(3, &text);
            }
        }
        Ok(())
    }

    pub fn list_bans(&self, actor: ClientId) -> Res {
        let st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::BAN) {
            return Err("permission refusée".into());
        }
        Self::send_to(a, &ServerMsg::Bans(st.store.bans()));
        Ok(())
    }

    pub fn lift_ban(&self, actor: ClientId, ban: &BanInfo) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::BAN) {
            return Err("permission refusée".into());
        }
        st.store.lift_ban(ban);
        if let Some(a) = st.actor(actor) {
            Self::send_to(a, &ServerMsg::Bans(st.store.bans()));
        }
        Ok(())
    }

    /// Celle des applications d'avant le protocole 41.
    pub fn unban(&self, actor: ClientId, index: u32) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::BAN) {
            return Err("permission refusée".into());
        }
        let ban = st.store.bans().into_iter().nth(index as usize);
        if !ban.is_some_and(|b| st.store.lift_ban(&b)) {
            return Err("bannissement introuvable".into());
        }
        if let Some(a) = st.actor(actor) {
            Self::send_to(a, &ServerMsg::Bans(st.store.bans()));
        }
        Ok(())
    }

    pub fn move_client(&self, actor: ClientId, target: ClientId, channel: ChannelId) -> Res {
        let mut st = self.lock();
        if actor == target {
            // Se déplacer soi-même, c'est rejoindre le canal.
            return self.join_locked(&mut st, actor, channel, None, false, None);
        }
        // Le déplacer, ce serait le sortir d'un canal, ou le cacher aux autres
        // dans un canal privé.
        if st.clients.get(&target).is_some_and(|t| t.bot) {
            return Err("un bot ne se déplace pas : il répond dans tous les canaux".into());
        }
        Self::check_rivals(&st, actor, target)?;
        let ousted = channel == st.default_channel
            && st
                .clients
                .get(&target)
                .is_some_and(|t| st.may_oust(actor, t));
        if !ousted {
            self.check_power(&st, actor, target, |p| (p.move_users, p.move_power))?;
        }
        if let (Some(a), Some(ch)) = (st.actor(actor), st.channels.get(&channel))
            && channel != st.default_channel
        {
            if !(ch.lets_in(a) && st.shows(a, channel)) {
                return Err(LOCKED.into());
            }
            if !ch.trusts(a) {
                return Err("ce canal demande un mot de passe : entre-le d'abord".into());
            }
        }
        // Bannir du canal veut dire que personne ne l'y ramène.
        if let (Some(t), Some(ch)) = (st.clients.get(&target), st.channels.get(&channel))
            && ch.ban_on(&t.info.identity).is_some()
            && !ch.lets_in(t)
        {
            return Err(
                "cette personne est bannie de ce canal : lève d'abord son bannissement, dans ses réglages".into(),
            );
        }
        self.join_locked(&mut st, target, channel, None, true, Some(actor))
    }

    pub fn set_role(&self, actor: ClientId, target: ClientId, role: Role) -> Res {
        self.assign_role(actor, target, role as RoleKey)
    }

    pub fn assign_role(&self, actor: ClientId, target: ClientId, key: RoleKey) -> Res {
        let identity = match self.lock().clients.get(&target) {
            Some(t) => t.info.identity.clone(),
            None => return Err("utilisateur déconnecté".into()),
        };
        self.assign_identity(actor, &identity, key)
    }

    /// Donne un rôle à une identité, connectée ou non.
    pub fn assign_identity(&self, actor: ClientId, identity: &str, key: RoleKey) -> Res {
        let mut st = self.lock();
        let Some(a) = st.actor(actor) else {
            return Ok(());
        };
        if !a.may(rights::ROLES) {
            return Err("ton rôle ne permet pas de donner des rôles".into());
        }
        if a.info.identity == identity {
            return Err("tu ne peux pas changer ton propre rôle".into());
        }
        let current = st.store.key_of(identity);
        // Sans être administrateur, on ne touche qu'à des rôles qui n'ont rien
        // de plus que le sien.
        if a.info.role < Role::Admin {
            let mine = self.role_perms(a.key).protection;
            let within = |k: RoleKey| {
                self.rights_of(&st, k) & !a.rights == 0 && self.role_perms(k).protection <= mine
            };
            if !within(current) || !within(key) {
                return Err("ce rôle a plus de droits que le tien".into());
            }
        }
        let online = st.clients.values().find(|c| c.info.identity == identity);
        let nick = match online {
            Some(t) => t.info.nickname.clone(),
            None => {
                let known = st.store.staff();
                match known.into_iter().find(|s| s.person.identity == identity) {
                    Some(s) => s.person.name,
                    None => match st.store.bot(identity) {
                        Some(b) => b.name.clone(),
                        None => return Err("utilisateur déconnecté".into()),
                    },
                }
            }
        };
        let identity = identity.to_string();
        match st.store.custom_role(key).map(|r| r.base) {
            Some(base) => st.store.set_role_key(&identity, &nick, base, key),
            None => {
                let role = match key {
                    0 => Role::Member,
                    1 => Role::Moderator,
                    2 => Role::Admin,
                    _ => return Err("ce rôle n'existe plus".into()),
                };
                st.store.set_role(&identity, &nick, role);
            }
        }
        // Le rôle suit l'identité : toutes ses connexions sont mises à jour.
        let ids: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| c.info.identity == identity)
            .map(|c| c.info.id)
            .collect();
        for id in ids {
            self.apply_role_locked(&mut st, id, key);
        }
        if let Some(a) = st.actor(actor).filter(|a| a.protocol >= V16) {
            Self::send_to(a, &ServerMsg::Staff(st.store.staff()));
        }
        if st.store.bot(&identity).is_some() {
            Self::send_bots(&st, actor);
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Amis (le serveur ne fait que relayer : la liste d'amis reste chez le client)
    // -----------------------------------------------------------------------

    fn take_chat_token(c: &mut Client) -> Res {
        if Self::take_tokens(c, 1.0) {
            Ok(())
        } else {
            Err("tu envoies des messages trop vite".into())
        }
    }

    /// Anti-flood général, appelé pour chaque commande de contrôle (voir
    /// [`crate::conn::dispatch`]). Un seau à jetons large : invisible pour un
    /// humain.
    pub fn allow_action(&self, id: ClientId) -> Res {
        let mut st = self.lock();
        let Some(c) = st.actor_mut(id) else {
            return Ok(());
        };
        let elapsed = c.act_last.elapsed().as_secs_f32();
        c.act_last = Instant::now();
        c.act_tokens = (c.act_tokens + elapsed * ACTION_PER_SEC).min(ACTION_BURST);
        if c.act_tokens >= 1.0 {
            c.act_tokens -= 1.0;
            Ok(())
        } else {
            Err("tu agis trop vite : attends un instant".into())
        }
    }

    /// Anti-flood (seau à jetons) : faux si cette personne va trop vite.
    fn take_tokens(c: &mut Client, cost: f32) -> bool {
        let elapsed = c.chat_last.elapsed().as_secs_f32();
        c.chat_last = Instant::now();
        c.chat_tokens = (c.chat_tokens + elapsed).min(CHAT_BURST);
        let enough = c.chat_tokens >= cost;
        if enough {
            c.chat_tokens -= cost;
        }
        enough
    }

    pub fn friend_request(&self, from: ClientId, to: ClientId, rendezvous: String) -> Res {
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        Self::take_chat_token(sender)?;
        let Some(t) = st.clients.get(&to) else {
            return Err("utilisateur déconnecté".into());
        };
        if from != to {
            Self::send_to(t, &ServerMsg::FriendRequest { from, rendezvous });
        }
        Ok(())
    }

    /// Transmet à `to` combien de temps `from` accepte de garder leurs messages
    /// privés. Rien n'en est retenu ici. Pour un bot, le serveur répond à sa place.
    pub fn keep_private(&self, from: ClientId, to: ClientId, days: u16, forget: Vec<u64>) -> Res {
        if days > zogmate_proto::MAX_KEEP_DAYS || forget.len() > zogmate_proto::MAX_FORGET {
            return Err("durée de sauvegarde invalide".into());
        }
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        // À la connexion, il en part un par interlocuteur présent.
        if !Self::take_tokens(sender, 0.1) {
            return Err("tu envoies des messages trop vite".into());
        }
        let identity = sender.info.identity.clone();
        // Ceux que le serveur connaît encore : leur fichier part avec eux.
        let known: Vec<(u64, Seen)> = forget
            .iter()
            .filter_map(|&id| Self::find_locked(&st, id))
            .filter(|(m, seen)| m.from_identity == identity && matches!(seen, Seen::Pair(..)))
            .map(|(m, seen)| (m.id, seen))
            .collect();
        for (id, seen) in known {
            Self::erase_locked(&mut st, id, Some(seen));
        }
        let Some(t) = st
            .clients
            .get(&to)
            .filter(|t| t.protocol >= V24 && from != to)
        else {
            return Ok(());
        };
        if !t.bot {
            let out = ServerMsg::KeepPrivate { from, days, forget };
            Self::send_to(t, &out);
            if t.info.identity != identity {
                let twins = st.twins(to);
                for c in twins.iter().filter_map(|id| st.clients.get(id)) {
                    if c.protocol >= V24 {
                        Self::send_to(c, &out);
                    }
                }
            }
        } else if let Some(me) = st.clients.get(&from) {
            // Un bot n'a personne pour répondre : il accepte toujours la durée
            // qu'on lui propose.
            let forget = Vec::new();
            let from = to;
            Self::send_to(me, &ServerMsg::KeepPrivate { from, days, forget });
        }
        Ok(())
    }

    pub fn friend_answer(
        &self,
        from: ClientId,
        to: ClientId,
        accept: bool,
        rendezvous: String,
    ) -> Res {
        let mut st = self.lock();
        let Some(sender) = st.clients.get_mut(&from) else {
            return Ok(());
        };
        Self::take_chat_token(sender)?;
        if let Some(t) = st.clients.get(&to)
            && from != to
        {
            Self::send_to(
                t,
                &ServerMsg::FriendAnswer {
                    from,
                    accept,
                    rendezvous,
                },
            );
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Fichiers
    // -----------------------------------------------------------------------

    pub fn check_upload(&self, id: ClientId, size: u64) -> Res {
        let st = self.lock();
        let Some(c) = st.actor(id) else {
            return Err("client inconnu".into());
        };
        // Un canal peut l'accorder à lui seul : l'envoi du message décide.
        let somewhere = |ch: &Channel| c.sees(ch.info.id) && ch.rights(c) & rights::UPLOAD != 0;
        if !c.may(rights::UPLOAD) && !st.channels.values().any(somewhere) {
            return Err("ton rôle ne permet pas d'envoyer de fichier".into());
        }
        let max_mb = self.settings().max_file_mb;
        if max_mb > 0 && size > max_mb.saturating_mul(1024 * 1024) {
            return Err(format!("fichier trop volumineux (maximum {max_mb} Mo)"));
        }
        Ok(())
    }

    /// Nombre d'envois de fichiers simultanés autorisés par personne.
    const MAX_UPLOADS: u32 = 3;

    /// Fichiers de la taille maximale qu'un même foyer peut envoyer en un jour.
    /// Sans taille maximale, l'hôte n'a pas voulu de limite.
    const UPLOADS_PER_DAY: u64 = 50;

    /// Réserve un créneau d'envoi (borne les envois simultanés d'une même
    /// personne, et ce qu'un foyer envoie en un jour). À appairer
    /// avec [`Server::end_upload`].
    pub fn begin_upload(&self, id: ClientId, size: u64) -> Res {
        let max = self.settings().max_file_mb.saturating_mul(1024 * 1024);
        // Gardé jusqu'à la fin : deux envois à la fois ne prennent pas la même place.
        let mut incoming = self.incoming.lock().unwrap_or_else(|e| e.into_inner());
        let room = self.limits.storage();
        let taken = room.map_or(0, |_| limits::stored(&self.files_dir));
        let mut st = self.lock();
        let st = &mut *st;
        let here = st.clients.get_mut(&id);
        let Some(c) = here.or_else(|| st.desks.get_mut(&id)) else {
            return Err("client inconnu".into());
        };
        if c.uploads >= Self::MAX_UPLOADS {
            return Err("trop d'envois en même temps : attends qu'ils finissent".into());
        }
        if room.is_some_and(|room| taken.saturating_add(*incoming).saturating_add(size) > room) {
            return Err(FULL.into());
        }
        let today = now() / 86_400;
        if st.sent_today.0 != today {
            st.sent_today = (today, HashMap::new());
        }
        let home = crate::visitor::home(c.origin.ip);
        let sent = st.sent_today.1.entry(home).or_default();
        let total = sent.saturating_add(size);
        if max > 0 && total > max.saturating_mul(Self::UPLOADS_PER_DAY) {
            return Err("tu as envoyé beaucoup de fichiers aujourd'hui : reviens demain".into());
        }
        *sent = total;
        *incoming += size;
        c.uploads += 1;
        Ok(())
    }

    /// Libère un créneau d'envoi réservé par [`Server::begin_upload`].
    pub fn end_upload(&self, id: ClientId, size: u64) {
        {
            let mut incoming = self.incoming.lock().unwrap_or_else(|e| e.into_inner());
            *incoming = incoming.saturating_sub(size);
        }
        let mut st = self.lock();
        if let Some(c) = st.actor_mut(id) {
            c.uploads = c.uploads.saturating_sub(1);
        }
    }

    /// Attend son tour pour envoyer `bytes` d'un fichier à quelqu'un : les partages
    /// d'écran passent d'abord, mais les fichiers avancent toujours un peu.
    pub async fn pace_file(&self, bytes: usize) {
        let Some(out) = self.limits.out() else {
            return;
        };
        loop {
            let now = Instant::now();
            let room = (out - Self::screens_rate(&self.lock(), now)).max(out / 10.0);
            let ready = {
                let mut sent = self.files_out.lock().unwrap_or_else(|e| e.into_inner());
                sent.take(bytes, room, now)
            };
            if ready {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    // -----------------------------------------------------------------------
    // Partage d'écran
    // -----------------------------------------------------------------------

    /// Démarre un partage. `asked` : à qui le montrer, et le canal où ce choix a
    /// été fait. Renvoie un numéro de génération à repasser aux autres appels
    /// (protège contre les courses arrêt/redémarrage).
    pub fn start_share(
        &self,
        id: ClientId,
        asked: Option<(Reach, ChannelId)>,
        ctrl: mpsc::Sender<StreamResponse>,
    ) -> Result<u64, String> {
        let mut st = self.lock();
        st.share_generation += 1;
        let generation = st.share_generation;
        let allowed = st
            .clients
            .get(&id)
            .is_some_and(|c| st.rights_in(c, c.info.channel) & rights::SHARE != 0);
        let here = st.clients.get(&id).map_or(0, |c| c.info.channel);
        let closed = st.is_closed(here);
        let Some(c) = st.clients.get_mut(&id) else {
            return Err("client inconnu".into());
        };
        if !allowed {
            return Err("ton rôle ne permet pas de partager ton écran ici".into());
        }
        let mut share = Share {
            generation,
            viewers: HashMap::new(),
            ctrl,
            reader: None,
            last_key_request: None,
            last_key: None,
            h264: (c.protocol >= V20).then_some(false),
            reach: None,
            sealed: None,
            flow: Flow::new(Instant::now()),
        };
        share.choose_codec();
        if let Some((reach, from)) = asked {
            share.aim(reach, from, here, closed);
        }
        let old = c.share.replace(share);
        c.info.sharing = true;
        let refuses = c.share_no_whispers;
        let info = c.info.clone();
        // Avant l'annonce du partage : chacun sait alors s'il peut le regarder.
        if asked.is_some() || old.is_some_and(|s| s.reach.is_some()) {
            Self::tell_reaches(&st);
        }
        if refuses {
            Self::tell_share_no_whispers(&st);
        }
        Self::broadcast_locked(&st, &ServerMsg::ClientUpdated(info));
        Self::tell_viewers(&st, id);
        Ok(generation)
    }

    pub fn set_share_reader(
        &self,
        id: ClientId,
        generation: u64,
        handle: tokio::task::AbortHandle,
    ) {
        let mut st = self.lock();
        match st.clients.get_mut(&id).and_then(|c| c.share.as_mut()) {
            Some(s) if s.generation == generation => s.reader = Some(handle),
            _ => handle.abort(),
        }
    }

    pub fn stop_share(&self, id: ClientId, generation: u64) {
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return;
        };
        if c.share.as_ref().is_some_and(|s| s.generation == generation) {
            Self::stop_share_locked(&mut st, id);
        }
    }

    fn stop_share_locked(st: &mut Inner, id: ClientId) {
        let Some(c) = st.clients.get_mut(&id) else {
            return;
        };
        if let Some(share) = c.share.take() {
            c.info.sharing = false;
            let refused = c.share_no_whispers;
            let info = c.info.clone();
            Self::broadcast_locked(st, &ServerMsg::ClientUpdated(info));
            if refused {
                Self::tell_share_no_whispers(st);
            }
            if share.reach.is_some() {
                Self::tell_reaches(st);
            }
        }
    }

    fn share_reaches_msg(st: &Inner) -> ServerMsg {
        let (mut open, mut narrow) = (Vec::new(), Vec::new());
        for c in st.clients.values() {
            match c.share.as_ref().and_then(|s| s.reach) {
                Some(Reach::Server) => open.push(OpenShare {
                    sharer: c.info.id,
                    nickname: c.info.nickname.clone(),
                    identity: c.info.identity.clone(),
                }),
                Some(Reach::Channel) => narrow.push(c.info.id),
                None => {}
            }
        }
        open.sort_unstable_by_key(|s| s.sharer);
        narrow.sort_unstable();
        ServerMsg::ShareReaches { open, narrow }
    }

    fn tell_reaches(st: &Inner) {
        Self::broadcast_since(st, V40, &Self::share_reaches_msg(st));
    }

    /// Montre le partage en cours de `id` à tout le serveur, ou à son seul canal.
    /// `from` : le canal où ce choix a été fait.
    pub fn set_share_reach(&self, id: ClientId, reach: Reach, from: ChannelId) -> Res {
        let mut st = self.lock();
        let here = st.clients.get(&id).map_or(0, |c| c.info.channel);
        let closed = st.is_closed(here);
        let Some(share) = st.clients.get_mut(&id).and_then(|c| c.share.as_mut()) else {
            return Ok(());
        };
        share.aim(reach, from, here, closed);
        Self::tell_reaches(&st);
        Self::check_viewers_locked(&mut st);
        Ok(())
    }

    /// Un partage montré à tout le serveur se referme sur son canal quand ce
    /// canal devient privé, verrouillé ou protégé, ou que son auteur arrive dans
    /// un canal qui l'est : il n'a pas choisi de se montrer depuis là.
    fn narrow_shares_locked(st: &mut Inner) {
        let mut narrowed = Vec::new();
        let mut unsealed = Vec::new();
        for c in st.clients.values() {
            let Some(share) = c.share.as_ref() else {
                continue;
            };
            if share.reach != Some(Reach::Server) {
                continue;
            }
            if !st.is_closed(c.info.channel) {
                unsealed.push(c.info.id);
            } else if share.sealed != Some(c.info.channel) {
                narrowed.push(c.info.id);
            }
        }
        for id in unsealed {
            if let Some(share) = st.clients.get_mut(&id).and_then(|c| c.share.as_mut()) {
                share.sealed = None;
            }
        }
        for id in &narrowed {
            if let Some(share) = st.clients.get_mut(id).and_then(|c| c.share.as_mut()) {
                share.reach = Some(Reach::Channel);
            }
        }
        if !narrowed.is_empty() {
            Self::tell_reaches(st);
        }
    }

    /// Arrête le partage de `id` et le retire des spectateurs des autres.
    fn detach_screen_locked(st: &mut Inner, id: ClientId) {
        Self::stop_share_locked(st, id);
        let mut left = Vec::new();
        for c in st.clients.values_mut() {
            if let Some(s) = c.share.as_mut()
                && s.viewers.remove(&id).is_some()
            {
                left.push(c.info.id);
            }
        }
        for sharer in left {
            Self::tell_viewers(st, sharer);
        }
    }

    fn viewers_msg(sharer: &Client) -> Option<ServerMsg> {
        let share = sharer.share.as_ref()?;
        let mut viewers: Vec<ClientId> = share.viewers.keys().copied().collect();
        viewers.sort_unstable();
        Some(ServerMsg::Viewers {
            sharer: sharer.info.id,
            viewers,
        })
    }

    fn voiced_shares_msg(st: &Inner) -> ServerMsg {
        let with = st.clients.values().filter(|c| c.share_voices);
        ServerMsg::VoicedShares(with.map(|c| c.info.id).collect())
    }

    /// Joint les voix de son canal au partage de `id`, pour ceux qui le
    /// regardent d'ailleurs. Tout le monde le sait : ce sont leurs voix.
    pub fn set_share_voices(&self, id: ClientId, on: bool) -> Res {
        let mut st = self.lock();
        if let Some(c) = st.clients.get_mut(&id)
            && c.share_voices != on
        {
            c.share_voices = on;
            Self::broadcast_since(&st, V18, &Self::voiced_shares_msg(&st));
        }
        Ok(())
    }

    fn share_no_whispers_msg(st: &Inner) -> ServerMsg {
        let shut = st.clients.values().filter(|c| c.refuses_whispers());
        ServerMsg::ShareNoWhispers(shut.map(|c| c.info.id).collect())
    }

    fn tell_share_no_whispers(st: &Inner) {
        Self::broadcast_since(st, V51, &Self::share_no_whispers_msg(st));
    }

    /// Accepte ou non qu'on chuchote à `id` pendant ses partages.
    pub fn set_share_whispers(&self, id: ClientId, on: bool) {
        let mut st = self.lock();
        if let Some(c) = st.clients.get_mut(&id)
            && c.share_no_whispers == on
        {
            c.share_no_whispers = !on;
            if c.info.sharing {
                Self::tell_share_no_whispers(&st);
            }
        }
    }

    /// Dit à tous qui regarde maintenant ce partage.
    fn tell_viewers(st: &Inner, sharer: ClientId) {
        if let Some(msg) = st.clients.get(&sharer).and_then(Self::viewers_msg) {
            Self::broadcast_locked(st, &msg);
        }
    }

    /// Distribue une image aux spectateurs. Un spectateur trop lent saute
    /// jusqu'à la prochaine image clé au lieu de ralentir tout le monde.
    pub fn screen_frame(&self, id: ClientId, generation: u64, frame: Bytes, keyframe: bool) {
        let mut st = self.lock();
        let st = &mut *st;
        let out = self.limits.out();
        let now = Instant::now();
        if let Some(out) = out {
            Self::trim_viewers(st, out, now);
        }
        let Some(share) = st.clients.get_mut(&id).and_then(|c| c.share.as_mut()) else {
            return;
        };
        if share.generation != generation {
            return;
        }
        share.flow.add(frame.len(), now);
        let mut need_key = false;
        let before = share.viewers.len();
        share.viewers.retain(|_, v| !v.tx.is_closed());
        let changed = share.viewers.len() != before;
        share.choose_codec();
        let h264 = zogmate_proto::screen_frame_h264(&frame);
        for v in share.viewers.values_mut() {
            if h264 && !v.h264 {
                // Il attend la première image dans l'autre format.
                v.synced = false;
                need_key = true;
                continue;
            }
            if !v.synced && !keyframe {
                need_key = true;
                continue;
            }
            // Un pic trop fort : l'image est perdue, comme pour une connexion lente.
            let fits = out.is_none_or(|out| st.screens_out.take(frame.len(), out * PEAK, now));
            match fits && v.tx.try_send(frame.clone()).is_ok() {
                true => v.synced = true,
                false => {
                    v.synced = false;
                    need_key = true;
                }
            }
        }
        if keyframe {
            share.last_key = Some(Instant::now());
        } else if share.last_key.is_some_and(|t| t.elapsed() > KEY_EVERY) {
            need_key = true;
        }
        if need_key {
            share.request_keyframe();
        }
        if changed {
            Self::tell_viewers(st, id);
        }
    }

    /// Ce que les partages font sortir, en octets par seconde.
    fn screens_rate(st: &Inner, now: Instant) -> f64 {
        let shares = st.clients.values().filter_map(|c| c.share.as_ref());
        shares
            .map(|s| s.flow.rate(now) * s.viewers.len() as f64)
            .sum()
    }

    /// Le même, pour tout le serveur.
    pub fn relaying(&self) -> f64 {
        Self::screens_rate(&self.lock(), Instant::now())
    }

    /// Au-dessus du plafond de l'hébergeur, le dernier arrivé du partage le plus
    /// lourd cesse de regarder. Un seul à la fois : cela suffit souvent.
    fn trim_viewers(st: &mut Inner, out: f64, now: Instant) {
        if now.saturating_duration_since(st.trimmed) < Duration::from_secs(1) {
            return;
        }
        st.trimmed = now;
        if Self::screens_rate(st, now) <= out {
            return;
        }
        let weight = |s: &Share| s.flow.rate(now) * s.viewers.len() as f64;
        let heaviest = st
            .clients
            .values()
            .filter_map(|c| Some((c.info.id, c.share.as_ref()?)))
            .max_by(|(_, a), (_, b)| weight(a).total_cmp(&weight(b)));
        let Some((sharer, last)) = heaviest.and_then(|(id, s)| {
            let last = s.viewers.iter().max_by_key(|(_, v)| v.since)?;
            Some((id, *last.0))
        }) else {
            return;
        };
        if let Some(share) = st.clients.get_mut(&sharer).and_then(|c| c.share.as_mut()) {
            share.viewers.remove(&last);
        }
        Self::tell_viewers(st, sharer);
        if let Some(v) = st.clients.get(&last) {
            Self::send_to(v, &ServerMsg::ScreenEnded { sharer });
            let message = CROWDED.into();
            Self::send_to(v, &ServerMsg::Error { message });
        }
    }

    /// Peut-on regarder le partage de `sharer` ? Selon ce qu'il a choisi, il faut
    /// être dans son canal, ou rien de plus que d'être sur le serveur. Sans choix
    /// de sa part, il faut avoir accès au canal.
    fn may_watch(st: &Inner, viewer: &Client, sharer: &Client) -> bool {
        let channel = sharer.info.channel;
        let near = viewer.info.channel == channel;
        let reach = sharer.share.as_ref().and_then(|s| s.reach);
        if reach == Some(Reach::Server) && !near {
            // Les droits propres au canal ne valent que pour qui s'y trouve.
            return viewer.may(rights::WATCH);
        }
        st.rights_in(viewer, channel) & rights::WATCH != 0
            && (near || reach.is_none() && Self::may_visit(st, viewer, channel))
    }

    /// A-t-on accès à ce qui se passe dans ce canal ? Il faut y être, l'écouter,
    /// ou avoir de quoi y entrer.
    fn may_visit(st: &Inner, viewer: &Client, channel: ChannelId) -> bool {
        if viewer.info.channel == channel || viewer.listening == Some(channel) {
            return true;
        }
        st.opens(viewer, channel)
            && st
                .channels
                .get(&channel)
                .is_some_and(|ch| ch.trusts(viewer))
    }

    /// Retire les spectateurs qui n'ont plus accès au canal d'un partage.
    fn check_viewers_locked(st: &mut Inner) {
        Self::check_watchers_locked(st);
        Self::refresh_stands(st);
        Self::narrow_shares_locked(st);
        let mut stale: Vec<(ClientId, ClientId)> = Vec::new();
        for c in st.clients.values() {
            let Some(share) = &c.share else { continue };
            for id in share.viewers.keys() {
                let ok = st
                    .clients
                    .get(id)
                    .is_some_and(|v| Self::may_watch(st, v, c));
                if !ok {
                    stale.push((c.info.id, *id));
                }
            }
        }
        for (sharer, viewer) in stale {
            if let Some(share) = st.clients.get_mut(&sharer).and_then(|c| c.share.as_mut()) {
                share.viewers.remove(&viewer);
            }
            Self::tell_viewers(st, sharer);
            if let Some(v) = st.clients.get(&viewer) {
                Self::send_to(v, &ServerMsg::ScreenEnded { sharer });
            }
        }
    }

    pub fn screen_watch(&self, viewer: ClientId, sharer: ClientId, watch: bool) -> Res {
        let mut st = self.lock();
        let Some(v) = st.clients.get(&viewer) else {
            return Ok(());
        };
        let v_link = v.link.clone();
        let h264 = v.h264;
        let from = st.clients.get(&sharer);
        let allowed = from.is_some_and(|s| Self::may_watch(&st, v, s));
        let now = Instant::now();
        let others = Self::screens_rate(&st, now);
        let Some(s) = st.clients.get_mut(&sharer) else {
            return Err("utilisateur déconnecté".into());
        };
        if !watch {
            let left = s.share.as_mut().and_then(|s| s.viewers.remove(&viewer));
            if left.is_some() {
                Self::tell_viewers(&st, sharer);
            }
            return Ok(());
        }
        if !allowed {
            return Err("tu n'as pas accès à ce partage".into());
        }
        let Some(share) = s.share.as_mut() else {
            return Err("cet utilisateur ne partage pas son écran".into());
        };
        let after = others + share.flow.rate(now);
        // Redemander le partage ne fait pas perdre son tour.
        let since = share.viewers.get(&viewer).map(|v| v.since);
        if since.is_none() && self.limits.out().is_some_and(|out| after > out) {
            return Err(CROWDED.into());
        }
        let (tx, mut rx) = mpsc::channel::<Bytes>(VIEWER_QUEUE);
        let new = Viewer {
            tx,
            since: since.unwrap_or(now),
            synced: false,
            h264,
        };
        share.viewers.insert(viewer, new);
        share.choose_codec();
        share.request_keyframe();
        Self::tell_viewers(&st, sharer);
        tokio::spawn(async move {
            match v_link {
                Link::Quic(conn) => {
                    let Ok(mut out) = conn.open_uni().await else {
                        return;
                    };
                    if zogmate_proto::write_msg(&mut out, &ScreenStreamHeader { sharer })
                        .await
                        .is_err()
                    {
                        return;
                    }
                    while let Some(frame) = rx.recv().await {
                        if out.write_all(&frame).await.is_err() {
                            return;
                        }
                    }
                    let _ = out.finish();
                }
                Link::Web(web) => {
                    while let Some(frame) = rx.recv().await {
                        let msg = link::web_frame(link::WEB_SCREEN, &sharer.to_le_bytes(), &frame);
                        if web.bin.send(msg).await.is_err() {
                            return;
                        }
                    }
                }
            }
        });
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Envoi
    // -----------------------------------------------------------------------

    fn send_to(c: &Client, msg: &ServerMsg) {
        let older = Self::older_games(msg, c.protocol);
        if c.tx.try_send(older.unwrap_or_else(|| msg.clone())).is_err() {
            tracing::warn!(client = c.info.id, "file d'envoi pleine, déconnexion");
            c.link.close(1, "connexion trop lente");
        }
    }

    fn broadcast_locked(st: &Inner, msg: &ServerMsg) {
        Self::announce(st, 0, msg);
    }

    /// Envoie un message à un seul client.
    pub fn reply(&self, id: ClientId, msg: ServerMsg) {
        let st = self.lock();
        if let Some(c) = st.actor(id) {
            Self::send_to(c, &msg);
        }
    }

    pub fn client_count(&self) -> usize {
        self.lock().clients.len()
    }
}

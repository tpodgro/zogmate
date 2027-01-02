//! Protocole Zogmate.
//!
//! Tout passe par **une seule connexion QUIC** (un seul port UDP) :
//!
//! * **Contrôle** : un flux bidirectionnel fiable ouvert par le client.
//!   Chaque message est une trame `[longueur u32 LE][postcard]`.
//! * **Voix** : des *datagrammes* QUIC non fiables (pas de retransmission,
//!   donc pas de latence ajoutée), chiffrés par TLS 1.3 comme le reste.
//!
//! Format d'un datagramme voix :
//!
//! ```text
//! client -> serveur : [seq u16 LE][flags u8][opus...]
//! serveur -> client : [émetteur u32 LE][seq u16 LE][flags u8][opus...]
//! ```

use anyhow::{Context, Result, bail};
use bytes::{BufMut, Bytes, BytesMut};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Version du protocole. Incrémentée à chaque changement incompatible.
pub const PROTOCOL_VERSION: u32 = 56;
/// Plus ancienne version encore acceptée, celle de Zogmate 0.17. Une version ne
/// fait qu'ajouter des messages à la fin des énumérations : la 16 les droits
/// précis des rôles et l'accès réglé canal par canal ; la 17 les icônes des
/// rôles, la couleur des pseudos et les pastilles ; la 18 les voix du canal
/// jointes à un partage d'écran ; la 19 les chaînes Twitch ; la 20 la recherche,
/// l'historique remonté à la demande et les partages d'écran en H.264 ; la 21 la
/// silhouette de chacun et le lieu de chaque canal ; la 22 le son coupé sans le
/// micro ; la 23 le visage de chacun ; la 24 la durée des messages privés ; la 25
/// la tenue de chaque flamme ; la 26 la déconnexion des personnes inactives ; la 27 les preuves
/// d'objets débloqués ; la 28 la scène verrouillée et la taille de l'écran de chaque canal ; la 29 les
/// personnes endormies ; la 30 les jeux d'un canal ; la 31 les canaux privés ; la 32 l'animation
/// de qui se fait poker, la force d'entrée des rôles et la protection des canaux ; la 33 les
/// réactions pendant les jeux ; la 34 les recaves et le cashgame au poker ; la 35 le jeu « Qui a
/// soufflé ? » ; la 36 les bots, et les chuchotements réglés canal par canal, ou vers quelqu'un
/// qu'on ne voit pas ; la 37 qui déplace quelqu'un ou le rend muet ; la 38 la limite
/// de pokes ; la 39 la pause des jeux ; la 40 les partages d'écran montrés à tout le serveur, ou
/// seulement à son canal ; la 41 les bannissements d'un canal, et leur durée à la seconde près ;
/// la 42 le mode test des jeux, avec des robots, et les cartes de « Qui a soufflé ? » ;
/// la 43 le jeu « Loup-garou » ;
/// la 44 les places des spectateurs d'un jeu ;
/// la 45 les objets qu'on lance sur un joueur ;
/// la 46 les parties regardées sans entrer dans leur canal ;
/// la 47 les places de spectateur prises depuis un autre canal ;
/// la 48 les seconds objets d'une tenue : deux parures, deux outils, un tatouage dans le dos ;
/// la 49 la salle où se joue un poker ;
/// la 50 le nombre de places payées d'un tournoi de poker ;
/// la 51 les chuchotements refusés pendant un partage d'écran ;
/// la 52 les parties avec mise des jeux hors poker ;
/// la 53 l'alias du serveur, choisi dans ses réglages ;
/// la 54 l'alias du serveur dans les invitations de chacun ;
/// la 55 le coup d'œil aux canaux d'un serveur sans y entrer ;
/// la 56 les réglages d'un serveur ouverts sans y entrer.
/// Le serveur n'envoie à un client que ce qu'il comprend, et un client
/// refusé par un serveur plus ancien se reconnecte avec la version d'avant.
pub const MIN_PROTOCOL_VERSION: u32 = 15;
/// Minutes d'inactivité avant que la flamme de quelqu'un s'endorme.
pub const SLEEP_MINUTES: u64 = 5;
/// Silhouettes de flamme au choix de chacun.
pub const SHAPES: u8 = 9;

/// Nombre de visages. Le visage choisi voyage avec la silhouette, dans les
/// quatre bits du haut : un client d'avant n'y reconnaît pas de silhouette et
/// dessine celle que donne l'identité.
pub const FACES: u8 = 11;

/// La silhouette et le visage d'un choix, zéro pour ce qui n'est pas choisi.
pub fn split_shape(choice: u8) -> (u8, u8) {
    (choice & 15, choice >> 4)
}

/// L'inverse de `split_shape`.
pub fn join_shape(shape: u8, face: u8) -> u8 {
    shape & 15 | face << 4
}
/// Lieux où un canal peut se retrouver.
pub const PLACES: u8 = 11;
/// Plus petite taille de l'écran du lobby, en pour cent de la plus grande.
pub const SMALLEST_SCREEN: u8 = 35;
/// Nombre maximal d'émojis différents en réaction à un même message.
pub const MAX_REACTIONS: usize = 20;
/// Taille maximale d'une réaction (un émoji, octets UTF-8).
pub const MAX_REACTION_BYTES: usize = 32;
/// Nombre de voix proposées pour lire le message d'un poke : 1 féminine,
/// 2 masculine, 3 grave, 4 aiguë. 0 = le message n'est pas lu.
pub const POKE_VOICES: u8 = 4;
/// Pokes par minute que chacun peut recevoir d'une même personne, tant que le
/// serveur n'a rien réglé, et la plus grande limite possible.
pub const POKES_PER_MINUTE: u16 = 5;
pub const MOST_POKES: u16 = 60;
/// Début du billet d'une demande d'ami envoyée sans serveur commun :
/// `ami:<clé de rendez-vous de l'expéditeur>`.
pub const FRIEND_TICKET: &str = "ami:";
/// Billet par lequel celui qui appelait raccroche avant la réponse.
pub const HANGUP_TICKET: &str = "fin:";
/// Billet par lequel l'appelé refuse. Une application d'avant l'ignore : celui
/// qui appelle attend alors jusqu'au bout, comme sans réponse.
pub const REFUSAL_TICKET: &str = "non:";
/// Identifiant ALPN négocié pendant la poignée de main TLS. Il ne change
/// plus : la version se négocie dans `Hello`.
pub const ALPN: &[u8] = b"zogmate/8";
/// Port par défaut (UDP).
pub const DEFAULT_PORT: u16 = 9987;

/// Fréquence d'échantillonnage de la voix (Opus natif).
pub const SAMPLE_RATE: u32 = 48_000;
/// Durée d'une trame audio en ms.
pub const FRAME_MS: u32 = 20;
/// Nombre d'échantillons par trame (mono).
pub const FRAME_SAMPLES: usize = (SAMPLE_RATE * FRAME_MS / 1000) as usize;
/// Taille max d'un paquet Opus qu'on accepte.
pub const MAX_OPUS_PACKET: usize = 1275;
/// Taille max d'une trame de contrôle (protection mémoire).
pub const MAX_CONTROL_FRAME: usize = 1024 * 1024;
/// Taille max d'un message envoyé par un client (le serveur est plus strict).
pub const MAX_CLIENT_FRAME: usize = 64 * 1024;
/// Le tout premier message, avant de savoir qui parle.
pub const MAX_HELLO_FRAME: usize = 16 * 1024;
/// Longueur d'un message du tchat, en caractères.
pub const MAX_CHAT: usize = 8000;
/// Longueur d'une recherche dans les messages, en caractères.
pub const MAX_SEARCH: usize = 100;

pub mod alias;
pub mod bots;
pub mod card;
pub mod format;
pub mod games;
pub mod pokes;
pub mod refuge;
pub mod rights;
pub mod skin;
pub mod sparks;
pub mod syntax;
pub mod voices;
pub mod wolves;

use card::{Card, CardBody};

pub type ClientId = u32;
pub type ChannelId = u32;

/// Indicateur : dernier paquet d'une prise de parole.
pub const VOICE_FLAG_END: u8 = 0b0000_0001;
/// Indicateur : son d'un partage d'écran (et non la voix de l'émetteur).
/// Le serveur ne le relaie qu'aux personnes qui regardent ce partage.
pub const VOICE_FLAG_SHARE: u8 = 0b0000_0010;
/// Indicateur : chuchotement, relayé à la seule personne choisie avec
/// `ClientMsg::SetWhisper` (protocole 9).
pub const VOICE_FLAG_WHISPER: u8 = 0b0000_0100;
/// Indicateur : voix d'une personne qui partage son écran, micro coupé dans son
/// canal. Relayée aux seules personnes qui regardent son partage (protocole 22).
pub const VOICE_FLAG_STREAM: u8 = 0b0000_1000;

/// Rôles, du moins au plus privilégié.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Role {
    #[default]
    Member,
    Moderator,
    Admin,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Member => "membre",
            Role::Moderator => "modérateur",
            Role::Admin => "administrateur",
        }
    }
}

/// Droits accordés à un rôle (réglables par un administrateur).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct RolePerms {
    pub upload: bool,
    pub screen_share: bool,
    pub create_channels: bool,
    pub poke: bool,
    pub move_users: bool,
    pub kick: bool,
    pub ban: bool,
    pub delete_messages: bool,
    /// Créer, modifier, déplacer et supprimer les canaux permanents.
    pub manage_channels: bool,
    /// Écrire dans le tchat de tout le serveur (onglet Global).
    pub global_chat: bool,
    /// Force d'expulsion, de bannissement et de déplacement (0 à 100) : une
    /// action sur quelqu'un demande une force supérieure à la protection de
    /// son rôle.
    pub kick_power: u8,
    pub ban_power: u8,
    pub move_power: u8,
    /// Protection du rôle face aux actions des autres (0 à 100).
    pub protection: u8,
    /// Durée maximale d'un bannissement en heures (0 = sans limite, y
    /// compris définitif).
    pub max_ban_hours: u32,
}

/// Taille maximale de l'image d'un serveur.
pub const MAX_ICON_BYTES: u64 = 512 * 1024;

/// Taille maximale d'une bannière.
pub const MAX_BANNER_BYTES: u64 = 4 * 1024 * 1024;
/// Taille maximale d'une image de profil.
pub const MAX_AVATAR_BYTES: u64 = 512 * 1024;
/// Longueurs maximales d'un texte de profil et de la description d'un canal,
/// en caractères.
pub const MAX_ABOUT: usize = 190;
/// Celui d'un bot contient la liste de ses commandes.
pub const MAX_BOT_ABOUT: usize = 1000;
/// Assez pour une longue liste, et toujours sous `MAX_CLIENT_FRAME`, même en
/// émojis de quatre octets. Le même nombre est dans `web/desk.js`.
pub const MAX_CHANNEL_ABOUT: usize = 10_000;
/// Ce que répond le serveur quand un canal attend un mot de passe et n'a pas
/// reçu le bon : l'application le redemande.
pub const WRONG_CHANNEL_PASSWORD: &str = "mot de passe du canal incorrect";
/// Nombre maximal de messages épinglés par canal.
pub const MAX_PINS: usize = 50;
/// Nombre maximal de canaux lus en même temps sans y être.
pub const MAX_READING: usize = 30;

/// Force et protection les plus hautes qu'un rôle réglable puisse avoir.
/// L'administrateur est au-dessus : il agit sur tous et personne n'agit sur lui.
pub const MAX_POWER: u8 = 100;
/// Protection d'un administrateur, hors d'atteinte de toute force.
pub const ADMIN_PROTECTION: u8 = u8::MAX;

impl Default for RolePerms {
    /// Droits d'un membre par défaut.
    fn default() -> Self {
        Self {
            upload: true,
            screen_share: true,
            create_channels: true,
            poke: true,
            move_users: false,
            kick: false,
            ban: false,
            delete_messages: false,
            manage_channels: false,
            global_chat: true,
            kick_power: 50,
            ban_power: 50,
            move_power: 50,
            protection: 0,
            max_ban_hours: 0,
        }
    }
}

impl RolePerms {
    pub const ALL: RolePerms = RolePerms {
        upload: true,
        screen_share: true,
        create_channels: true,
        poke: true,
        move_users: true,
        kick: true,
        ban: true,
        delete_messages: true,
        manage_channels: true,
        global_chat: true,
        kick_power: ADMIN_PROTECTION,
        ban_power: ADMIN_PROTECTION,
        move_power: ADMIN_PROTECTION,
        protection: ADMIN_PROTECTION,
        max_ban_hours: 0,
    };

    /// Droits d'un modérateur par défaut : tout sauf la gestion des canaux
    /// permanents, avec une force qui ne dépasse pas la protection de son
    /// propre rôle (un modérateur n'agit pas sur un autre modérateur).
    pub const MODERATOR: RolePerms = RolePerms {
        manage_channels: false,
        kick_power: 50,
        ban_power: 50,
        move_power: 50,
        protection: 50,
        ..RolePerms::ALL
    };

    fn sanitize(&mut self) {
        self.kick_power = self.kick_power.min(MAX_POWER);
        self.ban_power = self.ban_power.min(MAX_POWER);
        self.move_power = self.move_power.min(MAX_POWER);
        self.protection = self.protection.min(MAX_POWER);
        // Dix ans : au-delà, autant ne pas mettre de limite.
        self.max_ban_hours = self.max_ban_hours.min(87_600);
    }
}

/// Fichiers de réglages d'avant les forces et protections.
fn legacy_perms() -> u32 {
    0
}

/// Nom et couleur d'un rôle, personnalisables par serveur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoleStyle {
    pub name: String,
    /// Couleur 0xRRGGBB.
    pub color: u32,
    /// Protection du rôle (recopiée des droits du rôle par le serveur) : les
    /// clients s'en servent pour ne proposer que les actions possibles.
    #[serde(default)]
    pub protection: u8,
}

/// Noms et couleurs par défaut des trois rôles (membre, modérateur, administrateur).
pub fn default_role_styles() -> Vec<RoleStyle> {
    vec![
        RoleStyle {
            name: "Membre".into(),
            color: 0x8d8f99,
            protection: 0,
        },
        RoleStyle {
            name: "Modérateur".into(),
            color: 0x3d8bfd,
            protection: 50,
        },
        RoleStyle {
            name: "Administrateur".into(),
            color: 0xf2b84b,
            protection: ADMIN_PROTECTION,
        },
    ]
}

/// Réglages d'un serveur, modifiables à chaud par un administrateur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ServerSettings {
    pub name: String,
    pub motd: String,
    pub rules: String,
    pub password: Option<String>,
    /// 0 = illimité.
    pub max_clients: u32,
    /// 0 = illimité.
    pub max_file_mb: u64,
    /// Nom et couleur des rôles, dans l'ordre membre, modérateur, administrateur.
    pub roles: Vec<RoleStyle>,
    pub member: RolePerms,
    pub moderator: RolePerms,
    /// Image du serveur : identifiant d'un fichier image envoyé au serveur.
    pub icon: Option<String>,
    /// Version du modèle de droits (pour reprendre d'anciens réglages).
    #[serde(default = "legacy_perms")]
    pub perms_version: u32,
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            name: "Serveur Zogmate".into(),
            motd: String::new(),
            rules: String::new(),
            password: None,
            max_clients: 0,
            max_file_mb: 0,
            roles: default_role_styles(),
            member: RolePerms::default(),
            moderator: RolePerms::MODERATOR,
            icon: None,
            perms_version: 1,
        }
    }
}

impl ServerSettings {
    /// Remet les valeurs dans des bornes raisonnables (données venant du réseau).
    pub fn sanitize(&mut self) {
        let clip = |s: &mut String, max: usize| {
            if s.chars().count() > max {
                *s = s.chars().take(max).collect();
            }
        };
        self.name = self.name.trim().to_string();
        if self.name.is_empty() {
            self.name = "Serveur Zogmate".into();
        }
        clip(&mut self.name, 48);
        clip(&mut self.motd, 500);
        clip(&mut self.rules, 4000);
        if let Some(p) = &mut self.password {
            clip(p, 128);
        }
        if self.password.as_deref() == Some("") {
            self.password = None;
        }
        let defaults = default_role_styles();
        self.roles.truncate(3);
        for (i, d) in defaults.into_iter().enumerate() {
            match self.roles.get_mut(i) {
                Some(r) => {
                    r.name = r.name.trim().to_string();
                    clip(&mut r.name, 24);
                    if r.name.is_empty() {
                        r.name = d.name;
                    }
                    r.color &= 0xff_ffff;
                }
                None => self.roles.push(d),
            }
        }
        if self.icon.as_deref().is_some_and(|id| !valid_file_id(id)) {
            self.icon = None;
        }
        // Anciens réglages : un modérateur n'agissait que sur les membres.
        if self.perms_version < 1 {
            self.moderator.protection = 50;
            self.perms_version = 1;
        }
        self.member.sanitize();
        self.moderator.sanitize();
        // La protection affichée aux clients suit les droits des rôles.
        let protections = [
            self.member.protection,
            self.moderator.protection,
            ADMIN_PROTECTION,
        ];
        for (style, protection) in self.roles.iter_mut().zip(protections) {
            style.protection = protection;
        }
    }

    /// Droits d'un rôle : ceux réglés par l'administrateur, ou tous pour lui.
    pub fn perms(&self, role: Role) -> RolePerms {
        match role {
            Role::Admin => RolePerms::ALL,
            Role::Moderator => self.moderator,
            Role::Member => self.member,
        }
    }
}

/// Désigne un rôle, d'origine ou ajouté : 0 membre, 1 modérateur,
/// 2 administrateur, puis les rôles ajoutés à partir de [`FIRST_CUSTOM_ROLE`].
pub type RoleKey = u8;
pub const FIRST_CUSTOM_ROLE: RoleKey = 10;
/// Nombre maximal de rôles ajoutés sur un serveur.
pub const MAX_CUSTOM_ROLES: usize = 20;

/// Rôle ajouté par un administrateur, copié d'un autre (protocole 11). Les
/// versions plus anciennes voient son rôle de base.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomRole {
    pub id: RoleKey,
    /// Membre ou modérateur.
    pub base: Role,
    pub style: RoleStyle,
    pub perms: RolePerms,
}

/// Remet une liste de rôles ajoutés dans des bornes raisonnables.
pub fn sanitize_custom_roles(roles: Vec<CustomRole>) -> Vec<CustomRole> {
    let mut seen = std::collections::HashSet::new();
    roles
        .into_iter()
        .filter(|r| r.id >= FIRST_CUSTOM_ROLE && seen.insert(r.id))
        .take(MAX_CUSTOM_ROLES)
        .map(|mut r| {
            r.base = r.base.min(Role::Moderator);
            r.style.name = clean_text(&r.style.name.replace('\n', " "), 24);
            if r.style.name.is_empty() {
                r.style.name = "Rôle".into();
            }
            r.style.color &= 0xff_ffff;
            r.perms.sanitize();
            r.style.protection = r.perms.protection;
            r
        })
        .collect()
}

/// Règles d'un canal (protocole 11).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelRule {
    pub channel: ChannelId,
    /// « Ne pas déranger » : seules les personnes du canal peuvent se poker et
    /// se chuchoter.
    pub quiet: bool,
    /// Verrouillé : seuls ces rôles (et les administrateurs) peuvent entrer.
    pub lock: Option<Vec<RoleKey>>,
}

/// Ce qui est interdit dans un canal (protocole 12).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelSilence {
    pub channel: ChannelId,
    /// Pas de messages, sauf de l'équipe.
    pub text: bool,
    /// Pas de voix, pour personne.
    pub voice: bool,
}

/// Ce que ce client a le droit de faire (calculé par le serveur).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Permissions {
    pub upload: bool,
    pub screen_share: bool,
    pub create_channels: bool,
    /// Envoyer un poke (signal sonore et visuel) à quelqu'un.
    pub poke: bool,
    pub move_users: bool,
    pub kick: bool,
    pub ban: bool,
    /// Supprimer les messages des autres (chacun peut supprimer les siens).
    pub delete_messages: bool,
    /// Taille maximale d'un fichier en octets (0 = illimité).
    pub max_file_bytes: u64,
    /// Gérer les canaux permanents.
    #[serde(default)]
    pub manage_channels: bool,
    /// Écrire dans le tchat de tout le serveur.
    #[serde(default)]
    pub global_chat: bool,
    /// Forces d'action : il faut dépasser la protection du rôle visé.
    #[serde(default)]
    pub kick_power: u8,
    #[serde(default)]
    pub ban_power: u8,
    #[serde(default)]
    pub move_power: u8,
    /// Durée maximale d'un bannissement en heures (0 = sans limite).
    #[serde(default)]
    pub max_ban_hours: u32,
}

impl Permissions {
    /// Vrai si une force permet d'agir sur un rôle de cette protection.
    pub fn overcomes(power: u8, protection: u8) -> bool {
        // Un administrateur a la force maximale et la protection maximale :
        // il agit sur tous les autres rôles et personne n'agit sur lui.
        power > protection
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: ChannelId,
    pub parent: Option<ChannelId>,
    pub name: String,
    pub topic: String,
    /// Canal permanent ou temporaire (supprimé quand il est vide).
    pub permanent: bool,
    pub has_password: bool,
    pub max_clients: Option<u32>,
    /// Rang parmi les canaux de même parent (ordre d'affichage).
    #[serde(default)]
    pub position: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientInfo {
    pub id: ClientId,
    pub nickname: String,
    pub channel: ChannelId,
    pub muted: bool,
    pub deafened: bool,
    pub role: Role,
    /// Partage son écran en ce moment.
    pub sharing: bool,
    /// Empreinte de l'identité (clé publique) : stable d'une connexion à l'autre.
    pub identity: String,
}

/// À qui se montre un partage d'écran.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Reach {
    /// À tout le serveur, même à ceux qui ne peuvent pas entrer dans le canal.
    Server,
    /// Aux seules personnes présentes dans le canal.
    Channel,
}

/// Un partage montré à tout le serveur. Il dit qui partage, jamais dans quel
/// canal : ceux qui ne voient pas ce canal le reçoivent aussi.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OpenShare {
    pub sharer: ClientId,
    pub nickname: String,
    pub identity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChatTarget {
    /// Tout le serveur (archivé dans l'historique).
    Server,
    /// Un canal (archivé dans l'historique).
    Channel(ChannelId),
    /// Message privé (jamais stocké sur le serveur).
    Client(ClientId),
}

/// Fichier déposé sur le serveur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileInfo {
    /// Identifiant aléatoire de 128 bits (hexadécimal) : impossible à deviner.
    pub id: String,
    pub name: String,
    pub size: u64,
    pub mime: String,
}

impl FileInfo {
    pub fn is_image(&self) -> bool {
        matches!(
            self.mime.as_str(),
            "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp"
        )
    }
}

/// Durée de vie la plus longue d'un message éphémère : 30 jours.
pub const MAX_LIFETIME: u32 = 30 * 24 * 3600;

/// Plus longue durée de sauvegarde des messages privés, en jours.
pub const MAX_KEEP_DAYS: u16 = 365;
/// Messages supprimés rappelés en une fois à un interlocuteur.
pub const MAX_FORGET: usize = 200;

/// Jours pendant lesquels deux personnes gardent leurs messages privés : il
/// faut leur accord à toutes les deux, et la durée la plus courte l'emporte
/// (0 = rien n'est gardé).
pub fn agreed_days(mine: u16, theirs: u16) -> u16 {
    mine.min(theirs).min(MAX_KEEP_DAYS)
}

/// Ce qu'un message a de particulier.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Marks {
    /// Secondes qui lui restent avant d'être effacé (0 : il reste).
    pub lifetime: u32,
    /// Son contenu reste caché tant qu'on ne demande pas à le voir.
    pub sensitive: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChatMessage {
    pub id: u64,
    /// Secondes depuis l'époque Unix (UTC).
    pub time: u64,
    /// 0 si l'auteur n'est plus connecté (message d'historique).
    pub from: ClientId,
    pub from_name: String,
    /// Identité de l'auteur : permet de reconnaître ses propres messages après reconnexion.
    #[serde(default)]
    pub from_identity: String,
    pub target: ChatTarget,
    pub text: String,
    pub file: Option<FileInfo>,
}

/// Image de présentation affichée en haut d'un canal ou du serveur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Banner {
    pub image: FileInfo,
    /// Page ouverte d'un clic (vide = aucune).
    pub link: String,
}

/// Bannière demandée par un client : un fichier déjà envoyé et un lien.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct BannerRef {
    pub file: String,
    #[serde(default)]
    pub link: String,
}

/// Personnalisation d'un canal (protocole 10).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelExtra {
    pub id: ChannelId,
    /// Canal textuel : on y écrit, on n'y entre pas en vocal.
    pub text_only: bool,
    pub banner: Option<Banner>,
}

/// Ce qu'on voit d'un serveur sans y être (protocole 55) : la même chose qu'en
/// y entrant, sans les canaux privés où l'on n'est pas invité.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Glance {
    pub name: String,
    pub channels: Vec<ChannelInfo>,
    /// Sans les bots.
    pub clients: Vec<ClientInfo>,
    /// Canaux où l'on écrit sans y entrer.
    pub text_only: Vec<ChannelId>,
    /// Canaux visibles où je ne peux pas entrer.
    pub shut: Vec<ChannelId>,
    /// Silhouettes et apparences de ceux qui sont là, par identité.
    pub shapes: Vec<(String, u8)>,
    pub looks: Vec<Look>,
}

/// Profil d'une personne sur un serveur (protocole 11).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Profile {
    pub identity: String,
    /// Image de profil, à télécharger comme un fichier.
    pub avatar: Option<FileInfo>,
    /// Quelques mots, choisis par la personne.
    pub about: String,
}

/// Apparence choisie par une personne (protocole 17). Ce qui manque suit son
/// pseudo.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Look {
    pub identity: String,
    /// Couleur du pseudo, 0xRRGGBB.
    pub name: Option<u32>,
    /// Couleur de la pastille, quand il n'y a pas d'image de profil.
    pub badge: Option<u32>,
    /// Ce que montre la pastille : deux caractères au plus, ou un émoji.
    pub mark: String,
}

impl Look {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.badge.is_none() && self.mark.is_empty()
    }

    /// Remet l'apparence dans des bornes raisonnables.
    pub fn sanitize(&mut self) {
        self.name = self.name.map(|c| c & 0xff_ffff);
        self.badge = self.badge.map(|c| c & 0xff_ffff);
        self.mark = clean_mark(&self.mark);
    }
}

/// Chaîne Twitch d'une personne (protocole 19).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TwitchLink {
    pub identity: String,
    pub channel: String,
}

/// Nom d'une chaîne Twitch, écrit seul ou dans une adresse. `None` si ce n'en
/// est pas un.
pub fn twitch_channel(text: &str) -> Option<String> {
    let text = text.trim().to_ascii_lowercase();
    let text = text.strip_prefix("https://").unwrap_or(&text);
    let text = text.strip_prefix("http://").unwrap_or(text);
    let text = ["www.", "m."]
        .iter()
        .find_map(|p| text.strip_prefix(p))
        .unwrap_or(text);
    let name = text.strip_prefix("twitch.tv/").unwrap_or(text);
    let name = name.split(['/', '?', '#']).next()?;
    let name = name.strip_prefix('@').unwrap_or(name);
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    ((2..=25).contains(&name.len()) && name.chars().all(plain)).then(|| name.to_string())
}

/// Texte d'une pastille : un émoji entier, même fait de plusieurs caractères,
/// ou deux caractères.
pub fn clean_mark(text: &str) -> String {
    let text = clean_text(&text.replace('\n', " "), 16);
    let short = text.chars().take(2).collect::<String>();
    let picture = |c: char| !c.is_ascii() && !c.is_alphanumeric();
    if text.len() <= MAX_REACTION_BYTES && text.chars().all(picture) {
        text
    } else {
        short.trim().to_string()
    }
}

/// Rôle sans icône, dans [`ServerMsg::RoleIcons`].
pub const NO_ROLE_ICON: &str = "none";

/// Icônes de rôles : le nom d'une icône de l'interface, un émoji, ou
/// [`NO_ROLE_ICON`].
pub fn sanitize_role_icons(list: Vec<(RoleKey, String)>) -> Vec<(RoleKey, String)> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter()
        .filter(|(k, icon)| {
            !icon.is_empty()
                && icon.len() <= MAX_REACTION_BYTES
                && !icon.chars().any(|c| c.is_control() || c.is_whitespace())
                && seen.insert(*k)
        })
        .take(MAX_CUSTOM_ROLES + 3)
        .collect()
}

/// Caractères invisibles qui trompent l'œil : ils inversent le sens de lecture
/// (« photo\u{202e}gnp.exe » s'affiche « photoexe.png ») ou se glissent dans un
/// pseudo pour imiter quelqu'un. Le liant des émojis composés reste permis.
pub fn is_deceptive(c: char) -> bool {
    matches!(
        c,
        '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
    )
}

/// Nettoie un message : mêmes pièges, mais les retours à la ligne et les
/// tabulations restent.
pub fn clean_message(text: &str, max: usize) -> String {
    let keep = |c: &char| matches!(c, '\n' | '\t') || !(c.is_control() || is_deceptive(*c));
    let text: String = text.chars().filter(keep).take(max).collect();
    text.trim().to_string()
}

/// Ce fichier s'ouvre-t-il sans danger ? Seulement des images, sons, vidéos,
/// PDF et textes, d'après l'extension : c'est elle que Windows regarde, pas le
/// type annoncé par l'expéditeur.
pub fn opens_safely(name: &str) -> bool {
    !matches!(
        guess_mime(name),
        "application/octet-stream" | "application/zip"
    )
}

/// Nettoie un texte libre : longueur limitée, pas de caractère de contrôle
/// (les retours à la ligne restent).
pub fn clean_text(text: &str, max: usize) -> String {
    let text: String = text
        .chars()
        .filter(|c| *c == '\n' || !(c.is_control() || is_deceptive(*c)))
        .take(max)
        .collect();
    text.trim().to_string()
}

/// Nettoie le lien d'une bannière : une adresse web, ou rien.
pub fn clean_link(link: &str) -> Option<String> {
    let link = link.trim();
    if link.is_empty() {
        return Some(String::new());
    }
    let web = link.starts_with("https://") || link.starts_with("http://");
    let clean = link.len() <= 500 && !link.chars().any(|c| c.is_whitespace() || c.is_control());
    (web && clean).then(|| link.to_string())
}

/// Lien vers un message : `zogmate://<serveur>/m/<marque du serveur>-<numéro>`.
/// La marque évite de prendre le message d'un autre serveur pour celui-ci.
pub fn message_link(address: &str, tag: &str, id: u64) -> String {
    format!("zogmate://{address}/m/{tag}-{id}")
}

/// Un lien vers un message trouvé dans un texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageLink {
    /// Octets occupés dans le texte.
    pub bytes: std::ops::Range<usize>,
    pub address: String,
    pub tag: String,
    pub id: u64,
}

/// Repère les liens vers des messages dans un texte.
pub fn find_message_links(text: &str) -> Vec<MessageLink> {
    const SCHEME: &str = "zogmate://";
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find(SCHEME) {
        let start = from + at;
        let end = text[start..]
            .find(char::is_whitespace)
            .map_or(text.len(), |n| start + n);
        from = end;
        let Some((address, rest)) = text[start + SCHEME.len()..end].rsplit_once("/m/") else {
            continue;
        };
        let Some((tag, number)) = rest.split_once('-') else {
            continue;
        };
        // Une ponctuation collée au lien ne fait pas partie du numéro.
        let digits = number.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(id) = number[..digits].parse() else {
            continue;
        };
        if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        out.push(MessageLink {
            bytes: start..end - (number.len() - digits),
            address: address.to_string(),
            tag: tag.to_string(),
            id,
        });
    }
    out
}

/// L'adresse du serveur dans un lien de site collé à sa place : bien des
/// messageries ajoutent « http:// » devant un nom de domaine, et Steam fait passer
/// les liens par une page à lui. `None` : ce n'est pas un lien seul.
pub fn address_in_link(pasted: &str) -> Option<String> {
    let link = pasted.trim();
    let scheme = ["https://", "http://"].into_iter().find(|s| {
        link.get(..s.len())
            .is_some_and(|l| l.eq_ignore_ascii_case(s))
    })?;
    let rest = &link[scheme.len()..];
    let (host, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // « exemple.fr@ailleurs.fr » mène ailleurs qu'il n'en a l'air.
    let odd = |c: char| c.is_whitespace() || c == '@';
    // « Nom#CODE » se lit déjà très bien tel quel.
    if host.is_empty() || host.contains(odd) || tail.starts_with('#') {
        return None;
    }
    let param = |name: &str| {
        let (_, query) = tail.split_once('?')?;
        let query = query.split('#').next()?;
        let mut pairs = query.split('&').filter_map(|p| p.split_once('='));
        let value = pairs.find(|(key, _)| *key == name)?.1;
        unescape(value).filter(|v| !v.is_empty())
    };
    let site = host.to_ascii_lowercase();
    let inside = match site.trim_start_matches("www.") {
        "steamcommunity.com" if tail.starts_with("/linkfilter") => {
            param("u").or_else(|| param("url"))
        }
        // Le lien de la version web : le serveur est dedans.
        "app.zogmate.com" => param("s"),
        _ => return Some(host.to_string()),
    }?;
    // Chaque tour raccourcit le texte.
    Some(address_in_link(&inside).unwrap_or(inside))
}

/// Le texte d'un morceau d'adresse web (« %3A » pour « : »).
fn unescape(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

/// Adresses web d'un texte : octets occupés, et adresse à ouvrir. Une
/// ponctuation collée à la fin n'en fait pas partie.
pub fn find_web_links(text: &str) -> Vec<(std::ops::Range<usize>, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(start) = ["https://", "http://", "www."]
        .iter()
        .filter_map(|p| text[from..].find(p))
        .min()
        .map(|at| from + at)
    {
        let rest = &text[start..];
        let mut link = &rest[..rest
            .find(|c: char| c.is_whitespace() || c.is_control() || "<>\"«»".contains(c))
            .unwrap_or(rest.len())];
        from = start + link.len().max(4);
        if text[..start].ends_with(|c: char| c.is_alphanumeric()) {
            continue;
        }
        // Une parenthèse fermée n'est gardée que si l'adresse l'a ouverte.
        while let Some(last) = link.chars().last() {
            let extra = match last {
                ')' => link.matches(')').count() > link.matches('(').count(),
                c => ".,;:!?'*]…".contains(c),
            };
            if !extra {
                break;
            }
            link = &link[..link.len() - last.len_utf8()];
        }
        let url = match link.starts_with("www.") {
            true => format!("https://{link}"),
            false => link.to_string(),
        };
        let host = url.split_once("://").map_or("", |(_, h)| h);
        let named = host.starts_with(|c: char| c.is_alphanumeric() || c == '[');
        if named && (!link.starts_with("www.") || link.len() > 6) && url.len() <= 2000 {
            out.push((start..start + link.len(), url));
        }
    }
    out
}

/// Personnes taguées (« @pseudo ») dans un texte : octets occupés, et rang dans
/// `names`. Un pseudo peut contenir des espaces : le plus long l'emporte.
pub fn find_mentions<S: AsRef<str>>(
    text: &str,
    names: &[S],
) -> Vec<(std::ops::Range<usize>, usize)> {
    let mut out: Vec<(std::ops::Range<usize>, usize)> = Vec::new();
    for (at, _) in text.match_indices('@') {
        // Ni dans une adresse électronique, ni dans un pseudo déjà trouvé.
        if text[..at].ends_with(|c: char| c.is_alphanumeric())
            || out.last().is_some_and(|(r, _)| r.end > at)
        {
            continue;
        }
        let rest = &text[at + 1..];
        let best = names
            .iter()
            .enumerate()
            .filter_map(|(i, name)| Some((starts_with_name(rest, name.as_ref())?, i)))
            .max_by_key(|(len, _)| *len);
        if let Some((len, i)) = best {
            out.push((at..at + 1 + len, i));
        }
    }
    out
}

/// Octets pris par `name` au début de `text`, sans tenir compte des majuscules
/// et à condition que le mot s'arrête là.
fn starts_with_name(text: &str, name: &str) -> Option<usize> {
    let mut rest = text.chars();
    for n in name.chars() {
        let c = rest.next()?;
        if c != n && !c.to_lowercase().eq(n.to_lowercase()) {
            return None;
        }
    }
    let rest = rest.as_str();
    // « @jean_x » n'est pas Jean, mais « _@jean_ » l'est, en italique.
    let word = rest.trim_start_matches('_');
    let done = !name.is_empty() && !word.starts_with(char::is_alphanumeric);
    done.then(|| text.len() - rest.len())
}

/// Un émoji posé sur un message, et qui l'a posé.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: String,
    /// Identités, dans l'ordre d'arrivée.
    pub by: Vec<String>,
    /// Pseudos correspondants, pour l'infobulle.
    pub names: Vec<String>,
}

/// Une réaction acceptable : un émoji court (quelques caractères, dont au
/// moins un hors ASCII), sans espace ni caractère de contrôle.
pub fn valid_reaction(emoji: &str) -> bool {
    emoji.len() <= MAX_REACTION_BYTES
        && emoji.chars().count() <= 10
        && !emoji.is_ascii()
        && !emoji.chars().any(|c| c.is_whitespace() || c.is_control())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BanInfo {
    pub identity: Option<String>,
    pub ip: Option<String>,
    pub nickname: String,
    pub reason: String,
    pub by: String,
    /// Fin du bannissement (secondes Unix), `None` = définitif.
    pub until: Option<u64>,
}

/// Messages envoyés par le client sur le flux de contrôle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ClientMsg {
    Hello {
        protocol: u32,
        nickname: String,
        server_password: Option<String>,
        client_name: String,
    },
    JoinChannel {
        channel: ChannelId,
        password: Option<String>,
    },
    CreateChannel {
        name: String,
        parent: Option<ChannelId>,
        password: Option<String>,
        permanent: bool,
    },
    DeleteChannel {
        channel: ChannelId,
    },
    SetState {
        muted: bool,
        deafened: bool,
    },
    /// `file` : identifiant d'un fichier déjà envoyé via un flux `Upload`.
    Chat {
        target: ChatTarget,
        text: String,
        file: Option<String>,
    },
    Ping {
        nonce: u64,
    },
    /// Clé affichée par le serveur à son premier lancement : donne le rôle administrateur.
    UsePrivilegeKey {
        key: String,
    },
    Kick {
        client: ClientId,
        reason: String,
    },
    Ban {
        client: ClientId,
        reason: String,
        minutes: Option<u32>,
    },
    Unban {
        index: u32,
    },
    ListBans,
    Move {
        client: ClientId,
        channel: ChannelId,
    },
    SetRole {
        client: ClientId,
        role: Role,
    },
    /// S'abonner / se désabonner du partage d'écran d'un membre du canal.
    ScreenWatch {
        client: ClientId,
        watch: bool,
    },
    /// Demande d'ami adressée à un utilisateur connecté.
    FriendRequest {
        client: ClientId,
        #[serde(default)]
        rendezvous: String,
    },
    /// Réponse à une demande d'ami.
    FriendAnswer {
        client: ClientId,
        accept: bool,
        #[serde(default)]
        rendezvous: String,
    },
    /// Poke : fait sonner et clignoter l'application du destinataire.
    Poke {
        client: ClientId,
        #[serde(default)]
        message: String,
        /// Voix qui lit le message chez le destinataire (voir `POKE_VOICES`,
        /// 0 = aucune).
        #[serde(default)]
        voice: u8,
    },
    /// Accepter ou non de recevoir des pokes.
    SetPrefs {
        accept_pokes: bool,
    },
    /// Supprime un message (le sien, ou n'importe lequel avec le droit adéquat).
    DeleteMessage {
        id: u64,
    },
    /// Demande les réglages du serveur (administrateur).
    GetSettings,
    /// Modifie les réglages du serveur (administrateur).
    UpdateSettings(ServerSettings),
    /// Appel direct : envoyé à la place de `Hello` au salon privé d'un ami
    /// pour le faire sonner. `ticket` indique où rejoindre l'appel.
    Ring {
        nickname: String,
        ticket: String,
    },
    /// Appel direct : laisse entrer cette identité dans le salon (invitation).
    Allow {
        identity: String,
    },
    /// Modifie un canal. `password` : `None` avec `keep_password` laisse le
    /// mot de passe tel quel, `None` sans l'enlève.
    EditChannel {
        channel: ChannelId,
        name: String,
        topic: String,
        password: Option<String>,
        keep_password: bool,
        max_clients: Option<u32>,
    },
    /// Déplace un canal sous `parent` (racine si `None`), juste avant le
    /// canal `before` (à la fin si `None`).
    MoveChannel {
        channel: ChannelId,
        parent: Option<ChannelId>,
        before: Option<ChannelId>,
    },
    /// Ajoute ma réaction (un émoji) à un message, ou la retire si elle y
    /// est déjà. Protocole 9.
    React {
        id: u64,
        emoji: String,
    },
    /// Personne à qui vont mes paquets voix marqués « chuchotement »
    /// (`None` = personne). Protocole 9.
    SetWhisper {
        target: Option<ClientId>,
    },
    /// Ouvre ou ferme l'écoute d'un canal aux personnes des autres canaux.
    /// Protocole 9.
    SetOpenListen {
        channel: ChannelId,
        open: bool,
    },
    /// Écoute un canal ouvert en plus du sien (`None` = arrêter). Protocole 9.
    Listen {
        channel: Option<ChannelId>,
    },
    // ---- Protocole 10 ----
    /// Change le texte d'un de mes messages.
    EditMessage {
        id: u64,
        text: String,
    },
    /// Change mon pseudo sans me reconnecter.
    SetNickname {
        nickname: String,
    },
    /// Épingle un message, ou le détache.
    PinMessage {
        id: u64,
        pinned: bool,
    },
    /// Lit (et écrit dans) le tchat d'un canal sans y entrer, ou arrête.
    ReadChannel {
        channel: ChannelId,
        open: bool,
        password: Option<String>,
    },
    /// Crée un canal textuel (toujours permanent).
    CreateTextChannel {
        name: String,
        parent: Option<ChannelId>,
        password: Option<String>,
    },
    /// Personnalise un canal.
    SetChannelExtra {
        channel: ChannelId,
        text_only: bool,
        banner: Option<BannerRef>,
    },
    /// Change la bannière du serveur (administrateur).
    SetServerBanner {
        banner: Option<BannerRef>,
    },
    /// Demande où se trouve un message et ce qu'il dit (lien vers un message).
    FindMessage {
        id: u64,
    },
    // ---- Protocole 11 ----
    /// Mon image de profil (un fichier déjà envoyé) et mon texte.
    SetProfile {
        avatar: Option<String>,
        about: String,
    },
    /// Demande depuis quand quelqu'un est connecté et inactif.
    GetPresence {
        client: ClientId,
    },
    /// Change la description d'un canal.
    SetChannelAbout {
        channel: ChannelId,
        about: String,
    },
    /// Places de messages retirés : l'ordre des suivants ne doit pas changer.
    Retired1,
    Retired2,
    Retired3,
    Retired4,
    /// Remplace la liste des rôles ajoutés (administrateur).
    SetCustomRoles {
        roles: Vec<CustomRole>,
    },
    /// Donne un rôle, d'origine ou ajouté, à quelqu'un (administrateur).
    AssignRole {
        client: ClientId,
        role: RoleKey,
    },
    SetChannelRule(ChannelRule),
    /// Déplace les personnes inactives depuis `minutes` (0 = jamais) vers
    /// `channel`, créé s'il manque (administrateur).
    SetAfk {
        minutes: u16,
        channel: Option<ChannelId>,
    },
    /// La personne se sert de son appareil, même sans parler ni écrire.
    Active,
    /// Interdit les messages ou la voix dans un canal.
    SetChannelSilence(ChannelSilence),
    /// Comme `Chat`, pour un message éphémère ou au contenu sensible.
    ChatMarked {
        target: ChatTarget,
        text: String,
        file: Option<String>,
        marks: Marks,
    },
    // ---- Protocole 14 ----
    /// Envoie un sondage ou un évènement dans un canal ou dans Global.
    ChatCard {
        target: ChatTarget,
        body: CardBody,
        marks: Marks,
    },
    /// Mes réponses à un sondage ou à un évènement (aucune = je me retire).
    Vote {
        id: u64,
        choices: Vec<u8>,
    },
    /// Termine un sondage avant l'heure.
    ClosePoll {
        id: u64,
    },
    // ---- Protocole 16 ----
    /// Règle les droits précis des rôles (administrateur). Ceux de
    /// [`rights::LEGACY`] se règlent avec `UpdateSettings` et `SetCustomRoles`.
    SetRoleRights(Vec<(RoleKey, rights::Rights)>),
    /// Règle qui entre dans un canal et ce que chacun y fait.
    SetChannelAccess(rights::ChannelAccess),
    /// Rend quelqu'un muet sur tout le serveur, ou lui rend la parole.
    Muzzle {
        client: ClientId,
        on: bool,
    },
    /// Demande qui a un rôle, connecté ou non.
    GetStaff,
    /// Donne un rôle à quelqu'un, même absent.
    AssignIdentity {
        identity: String,
        role: RoleKey,
    },
    /// Icônes des rôles qui n'ont pas celle d'origine (liste complète).
    SetRoleIcons(Vec<(RoleKey, String)>),
    /// Couleur de mon pseudo, et ma pastille quand je n'ai pas d'image.
    SetLook {
        name: Option<u32>,
        badge: Option<u32>,
        mark: String,
    },
    // ---- Protocole 18 ----
    /// Ceux qui regardent mon partage d'un autre canal entendent-ils aussi les
    /// voix du mien ? Retenu d'un partage à l'autre.
    ShareVoices(bool),
    // ---- Protocole 19 ----
    /// Ma chaîne Twitch, ou son adresse (vide = aucune).
    SetTwitch(String),
    // ---- Protocole 20 ----
    /// Cherche des mots dans les messages d'un canal, ou de tout ce que je peux
    /// lire (`None`). `before` : la suite d'une recherche, plus ancienne.
    Search {
        text: String,
        channel: Option<ChannelId>,
        before: Option<u64>,
    },
    /// Demande les messages d'avant `before`, d'un canal ou de l'onglet Global.
    LoadOlder {
        channel: Option<ChannelId>,
        before: u64,
    },
    /// Je sais afficher les partages d'écran en H.264.
    CanH264(bool),
    // ---- Protocole 21 ----
    /// Ma silhouette, de 1 à `SHAPES`, et mon visage (voir `split_shape`). Zéro
    /// laisse mon identité choisir.
    SetShape(u8),
    /// Le lieu où l'on se retrouve dans ce canal, de 1 à `PLACES` (0 = choisi
    /// selon le canal).
    SetPlace {
        channel: ChannelId,
        place: u8,
    },
    // ---- Protocole 24 ----
    /// Combien de jours j'accepte que mes messages privés avec cette personne
    /// soient gardés, chacun sur son appareil (0 = pas du tout). `forget` : mes
    /// messages que j'ai supprimés, à retirer aussi chez elle. Le serveur
    /// transmet sans rien retenir.
    KeepPrivate {
        client: ClientId,
        days: u16,
        forget: Vec<u64>,
    },
    // ---- Protocole 25 ----
    /// La tenue de ma flamme : un numéro par famille (voir `skin::SLOTS`).
    SetSkin(Vec<u8>),
    // ---- Protocole 26 ----
    /// Déconnecte les personnes inactives depuis tant de minutes (0 = jamais)
    /// (administrateur).
    SetIdleKick(u16),
    // ---- Protocole 27 ----
    /// Preuve de ce que j'ai débloqué, signée par le registre des Sparks (voir
    /// `sparks`). Un texte vide la retire.
    SetReceipt {
        body: String,
        signature: String,
    },
    // ---- Protocole 28 ----
    /// Verrouille le lieu d'un canal : chacun y voit celui-là, même s'il en a
    /// choisi un autre pour lui.
    LockPlace {
        channel: ChannelId,
        locked: bool,
    },
    /// Taille de l'écran du lobby dans ce canal, de `SMALLEST_SCREEN` à 100.
    /// `moving` : on tire encore le coin, d'autres tailles suivent.
    SetScreenSize {
        channel: ChannelId,
        size: u8,
        moving: bool,
    },
    // ---- Protocole 30 ----
    /// Le jeu de mon canal.
    Game(games::Act),
    // ---- Protocole 31 ----
    /// Crée un canal privé : lui et ceux qui y sont n'apparaissent qu'à
    /// `guests`, à son auteur et aux administrateurs du serveur.
    CreatePrivateChannel {
        name: String,
        parent: Option<ChannelId>,
        password: Option<String>,
        permanent: bool,
        text_only: bool,
        guests: Vec<rights::Person>,
    },
    /// Rend un canal privé : ceux qui ne peuvent pas y entrer ne le voient plus,
    /// ni qui s'y trouve. Ou le montre de nouveau, toujours fermé.
    HideChannel {
        channel: ChannelId,
        hidden: bool,
    },
    // ---- Protocole 32 ----
    /// `Poke`, avec l'animation choisie (voir `pokes::STYLES`).
    PokeWith {
        client: ClientId,
        message: String,
        voice: u8,
        style: u8,
    },
    /// Protection d'un canal (0 à 100) : un rôle qui ignore les verrous, les mots
    /// de passe ou les limites n'y passe que si sa force d'entrée la dépasse.
    SetChannelGuard {
        channel: ChannelId,
        guard: u8,
    },
    /// Règle la force d'entrée des rôles (administrateur).
    SetEntryPowers(Vec<(RoleKey, u8)>),
    // ---- Protocole 33 ----
    /// Je réagis dans la partie de mon canal, avec un émoji de `games::CHEERS`.
    Cheer(String),
    // ---- Protocole 36 ----
    /// Demande la liste des bots du serveur (administrateur, comme les suivants).
    ListBots,
    /// Crée un bot, ou modifie celui qui porte cette identité.
    SaveBot {
        identity: Option<String>,
        name: String,
        reads_all: bool,
    },
    /// Donne un nouveau jeton à un bot : l'ancien ne marche plus.
    RenewBot {
        identity: String,
    },
    RemoveBot {
        identity: String,
    },
    /// Permet ou non de chuchoter, d'un autre canal, aux personnes de celui-ci.
    SetChannelWhispers {
        channel: ChannelId,
        allowed: bool,
    },
    /// `SetWhisper` pour quelqu'un que je ne vois pas : absent, ou dans un canal
    /// privé. La réponse, `WhisperAway`, est la même dans les deux cas.
    SetWhisperAway {
        identity: String,
    },
    // ---- Protocole 38 ----
    /// Limite de pokes du serveur : combien chacun peut en recevoir par minute
    /// d'une même personne (0 = sans limite) (administrateur).
    SetPokeLimit(u16),
    /// La mienne, qui passe avant celle du serveur, plus basse ou plus haute
    /// (0 = sans limite). Rien : celle du serveur.
    LimitPokes(Option<u16>),
    // ---- Protocole 40 ----
    /// À qui se montre maintenant mon partage en cours. `channel` : le canal où
    /// j'étais en choisissant (voir `StreamRequest::ScreenShareTo`).
    SetShareReach {
        reach: Reach,
        channel: ChannelId,
    },
    // ---- Protocole 41 ----
    /// Bannit du serveur pour `seconds`, ou pour toujours.
    BanFor {
        client: ClientId,
        reason: String,
        seconds: Option<u32>,
    },
    /// Lève ce bannissement du serveur, tel que `Bans` l'a donné : un rang
    /// change dès qu'un autre se termine.
    LiftBan(BanInfo),
    /// Bannit quelqu'un d'un canal, présent ou non (qui règle le canal).
    BanFromChannel {
        channel: ChannelId,
        person: rights::Person,
        reason: String,
        seconds: Option<u32>,
    },
    UnbanFromChannel {
        channel: ChannelId,
        identity: String,
    },
    /// La réponse, `ChannelBans`, revient ensuite à chaque changement.
    ListChannelBans {
        channel: ChannelId,
    },
    // ---- Protocole 45 ----
    /// Je lance un objet de `games::THROWS` sur un autre joueur de ma partie.
    Throw {
        seat: u8,
        item: String,
    },
    // ---- Protocole 46 ----
    /// Regarde la partie de ce canal sans y entrer : `Table` et le reste viennent
    /// alors de lui. `None` : revient à la partie de mon canal.
    WatchGame(Option<ChannelId>),
    // ---- Protocole 51 ----
    /// Accepte ou non les chuchotements pendant que je partage mon écran (oui au
    /// départ). Un canal qui les refuse passe avant.
    ShareWhispers(bool),
    // ---- Protocole 53 ----
    /// Choisit l'alias du serveur, ou le rend (droit de régler le serveur).
    SetAlias(Option<String>),
    // ---- Protocole 55 ----
    /// À la place de `Hello` : regarder les canaux et qui s'y trouve, sans
    /// entrer. Se renvoie sur le même flux pour une réponse à jour.
    Glance {
        password: Option<String>,
    },
    // ---- Protocole 56 ----
    /// À la place de `Hello` : régler le serveur sans y entrer, si mon rôle le
    /// permet. Personne ne me voit, et seules les commandes de réglage passent.
    /// La réponse est celle de `Hello`, sans l'historique ni les tenues.
    Manage {
        protocol: u32,
        nickname: String,
        password: Option<String>,
    },
}

/// Messages envoyés par le serveur sur le flux de contrôle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ServerMsg {
    Welcome {
        protocol: u32,
        your_id: ClientId,
        server_name: String,
        motd: String,
        /// Règlement du serveur (vide = aucun).
        rules: String,
        channels: Vec<ChannelInfo>,
        clients: Vec<ClientInfo>,
        permissions: Permissions,
        /// Port TCP du client web (0 = désactivé).
        web_port: u16,
        /// Nom et couleur des rôles (membre, modérateur, administrateur).
        roles: Vec<RoleStyle>,
        /// Image du serveur, à télécharger comme un fichier.
        #[serde(default)]
        icon: Option<FileInfo>,
    },
    /// Le nom, le message d'accueil, l'image ou les rôles du serveur ont changé.
    ServerInfo {
        name: String,
        motd: String,
        roles: Vec<RoleStyle>,
        #[serde(default)]
        icon: Option<FileInfo>,
    },
    /// Réglages complets, envoyés à un administrateur qui les demande.
    Settings(ServerSettings),
    /// Un message a été supprimé.
    MessageDeleted {
        id: u64,
    },
    /// Quelqu'un vous envoie un poke.
    Poke {
        from: ClientId,
        message: String,
        /// Voix demandée par l'expéditeur pour lire le message (0 = aucune).
        #[serde(default)]
        voice: u8,
    },
    Rejected {
        reason: String,
    },
    ChannelCreated(ChannelInfo),
    /// Canal modifié ou déplacé.
    ChannelUpdated(ChannelInfo),
    ChannelDeleted {
        id: ChannelId,
    },
    ClientJoined(ClientInfo),
    ClientLeft {
        id: ClientId,
        reason: String,
    },
    ClientMoved {
        id: ClientId,
        channel: ChannelId,
    },
    ClientState {
        id: ClientId,
        muted: bool,
        deafened: bool,
    },
    /// Changement de rôle ou d'état de partage d'écran.
    ClientUpdated(ClientInfo),
    Permissions(Permissions),
    Chat(ChatMessage),
    /// Derniers messages d'un canal, envoyés quand on y entre.
    History {
        channel: ChannelId,
        messages: Vec<ChatMessage>,
    },
    Bans(Vec<BanInfo>),
    Notice {
        message: String,
    },
    Error {
        message: String,
    },
    Pong {
        nonce: u64,
    },
    /// Demande d'ami reçue (le serveur ne fait que relayer).
    FriendRequest {
        from: ClientId,
        /// Clé de rendez-vous de l'expéditeur, pour se retrouver sans serveur.
        rendezvous: String,
    },
    FriendAnswer {
        from: ClientId,
        accept: bool,
        rendezvous: String,
    },
    /// Réactions d'un message (liste complète ; vide = aucune). Protocole 9.
    Reactions {
        id: u64,
        reactions: Vec<Reaction>,
    },
    /// Canaux en écoute ouverte (liste complète). Protocole 9.
    OpenChannels {
        ids: Vec<ChannelId>,
    },
    /// Quelqu'un écoute un canal ouvert en plus du sien (`None` = plus).
    /// Protocole 9.
    Listening {
        client: ClientId,
        channel: Option<ChannelId>,
    },
    // ---- Protocole 10 ----
    /// Un message a été modifié par son auteur.
    MessageEdited {
        id: u64,
        text: String,
    },
    /// Messages de l'historique qui ont été modifiés.
    Edited {
        ids: Vec<u64>,
    },
    /// Messages épinglés (liste complète, du plus ancien au plus récent) d'un
    /// canal, ou de l'onglet Global (`None`).
    Pins {
        channel: Option<ChannelId>,
        messages: Vec<ChatMessage>,
    },
    /// Personnalisation du serveur (état complet) : marque des liens vers
    /// les messages, bannière, et canaux qui sortent de l'ordinaire.
    Extras {
        tag: String,
        banner: Option<Banner>,
        channels: Vec<ChannelExtra>,
    },
    /// Nouveau message dans un canal que je ne lis pas.
    Activity {
        channel: ChannelId,
    },
    /// Fin de la lecture d'un canal, décidée par le serveur.
    ReadEnded {
        channel: ChannelId,
    },
    /// Réponse à `FindMessage`. `message` est vide si le message n'existe plus
    /// ou n'est pas visible.
    Found {
        id: u64,
        message: Option<ChatMessage>,
    },
    // ---- Protocole 11 ----
    /// Profils connus (à la connexion, en plusieurs fois), ou un profil modifié.
    Profiles(Vec<Profile>),
    /// Réponse à `GetPresence`, en secondes.
    Presence {
        client: ClientId,
        connected: u64,
        idle: u64,
    },
    /// Description d'un canal (vide = aucune).
    ChannelAbout {
        channel: ChannelId,
        about: String,
    },
    /// Fin de ce qui décrit le serveur à la connexion. Les deux zéros sont ce
    /// qu'attendent les versions 15 à 19.
    Described {
        reserved: [u8; 2],
    },
    /// Place d'un message retiré.
    Retired1,
    /// Réponse à `SetWhisper` : mes chuchotements vont maintenant à cette
    /// personne.
    WhisperTo {
        target: Option<ClientId>,
    },
    /// Rôles ajoutés (liste complète).
    CustomRoles(Vec<CustomRole>),
    /// Rôle précis de certaines personnes.
    RoleKeys(Vec<(ClientId, RoleKey)>),
    /// Canaux qui ont une règle (liste complète).
    ChannelRules(Vec<ChannelRule>),
    /// Réglage du déplacement des personnes inactives.
    Afk {
        minutes: u16,
        channel: Option<ChannelId>,
    },
    /// Canaux sans messages ou sans voix (liste complète).
    ChannelSilences(Vec<ChannelSilence>),
    /// Le partage que je regardais ne m'est plus envoyé.
    ScreenEnded {
        sharer: ClientId,
    },
    /// Messages éphémères ou sensibles. Arrive toujours avant eux.
    Marked(Vec<(u64, Marks)>),
    /// Quelqu'un m'a tagué dans un canal dont je ne reçois pas les messages.
    Mentioned {
        id: u64,
        channel: ChannelId,
        from_name: String,
    },
    // ---- Protocole 13 ----
    /// Qui regarde le partage d'écran de `sharer` (liste complète).
    Viewers {
        sharer: ClientId,
        viewers: Vec<ClientId>,
    },
    // ---- Protocole 14 ----
    /// Sondages et évènements portés par des messages, avec leurs réponses.
    /// Arrive toujours avant les messages, puis à chaque réponse. Une liste
    /// vide à la connexion : ce serveur les connaît.
    Cards(Vec<(u64, Card)>),
    // ---- Protocole 16 ----
    /// Droits de chaque rôle (liste complète).
    RoleRights(Vec<(RoleKey, rights::Rights)>),
    /// Canaux dont l'accès est réglé (liste complète).
    ChannelAccesses(Vec<rights::ChannelAccess>),
    /// Personnes rendues muettes (liste complète).
    Muzzled(Vec<ClientId>),
    /// Réponse à `GetStaff`.
    Staff(Vec<rights::Staff>),
    /// Icônes des rôles qui n'ont pas celle d'origine (liste complète).
    RoleIcons(Vec<(RoleKey, String)>),
    /// Apparences choisies. Une apparence vide remplace la précédente.
    Looks(Vec<Look>),
    // ---- Protocole 18 ----
    /// Personnes dont le partage d'écran emporte les voix de leur canal (liste
    /// complète).
    VoicedShares(Vec<ClientId>),
    // ---- Protocole 19 ----
    /// Chaînes Twitch connues. Une chaîne vide retire la précédente.
    Twitch(Vec<TwitchLink>),
    /// Chaînes en direct parmi celles des personnes connectées (liste complète).
    TwitchLive(Vec<String>),
    // ---- Protocole 20 ----
    /// Messages plus anciens d'un canal ou de l'onglet Global (`None`), du plus
    /// ancien au plus récent. `more` : il y en a encore avant.
    Older {
        channel: Option<ChannelId>,
        messages: Vec<ChatMessage>,
        more: bool,
    },
    /// Réponse à `Search`, du plus récent au plus ancien.
    SearchResults {
        text: String,
        messages: Vec<ChatMessage>,
        more: bool,
    },
    // ---- Protocole 21 ----
    /// Silhouettes choisies, par identité. Zéro retire la précédente.
    Shapes(Vec<(String, u8)>),
    /// Lieux choisis pour les canaux (liste complète).
    Places(Vec<(ChannelId, u8)>),
    // ---- Protocole 24 ----
    /// Ce que `KeepPrivate` dit de la part de `from`.
    KeepPrivate {
        from: ClientId,
        days: u16,
        forget: Vec<u64>,
    },
    // ---- Protocole 25 ----
    /// Tenues choisies, par identité. Une tenue vide retire la précédente.
    Skins(Vec<(String, Vec<u8>)>),
    // ---- Protocole 26 ----
    /// Minutes d'inactivité avant d'être déconnecté (0 = jamais).
    IdleKick(u16),
    // ---- Protocole 27 ----
    /// Preuves d'objets débloqués. Le serveur les transmet sans les vérifier :
    /// c'est à chaque client de le faire.
    Receipts(Vec<sparks::Proof>),
    // ---- Protocole 28 ----
    /// Canaux dont le lieu est verrouillé (liste complète).
    LockedPlaces(Vec<ChannelId>),
    /// Tailles choisies pour l'écran du lobby, par canal.
    ScreenSizes(Vec<(ChannelId, u8)>),
    // ---- Protocole 29 ----
    /// Personnes endormies : inactives depuis `SLEEP_MINUTES` (liste complète).
    Asleep(Vec<ClientId>),
    // ---- Protocole 30 ----
    /// Parties en cours sur le serveur (liste complète).
    Games(Vec<games::Brief>),
    /// La partie de mon canal, ou celle que je regarde d'ailleurs, telle que je la
    /// vois (`None` : il n'y en a pas).
    Table(Option<Box<games::Table>>),
    /// Coups de pinceau. `fresh` : la feuille repart de zéro avec ceux-là.
    Inked {
        fresh: bool,
        strokes: Vec<games::Ink>,
    },
    /// Ce qui se dit dans la partie.
    Said(games::Said),
    // ---- Protocole 31 ----
    /// Canaux privés parmi ceux que je vois (liste complète).
    HiddenChannels(Vec<ChannelId>),
    // ---- Protocole 32 ----
    /// Cette personne vient de se faire poker : sa flamme s'anime chez elle, chez
    /// ceux de son canal et chez qui l'a pokée. Chacun vérifie que `from` a bien
    /// débloqué `style` ; un `from` que je ne vois pas vaut 0, sans animation choisie.
    Poked {
        client: ClientId,
        from: ClientId,
        style: u8,
    },
    /// Canaux protégés, avec leur protection (liste complète, sans les zéros).
    ChannelGuards(Vec<(ChannelId, u8)>),
    /// Force d'entrée de chaque rôle.
    EntryPowers(Vec<(RoleKey, u8)>),
    // ---- Protocole 33 ----
    /// Un joueur réagit : l'émoji s'affiche un moment au-dessus de sa flamme.
    Cheered {
        seat: u8,
        emoji: String,
    },
    // ---- Protocole 34 ----
    /// Remplace `Table` pour une table de poker.
    Poker(Box<games::Table>, Box<games::Felt>),
    /// Où sont les flammes que je vois, plusieurs fois par seconde.
    Steps(refuge::Steps),
    // ---- Protocole 36 ----
    /// Identités des bots du serveur, connectés ou non (liste complète).
    BotIdentities(Vec<String>),
    /// Réponse à `ListBots`, et après chaque changement demandé.
    Bots(Vec<bots::BotInfo>),
    /// Le jeton d'un bot, montré une seule fois : le serveur n'en garde qu'une
    /// empreinte.
    BotToken {
        identity: String,
        token: String,
    },
    /// Canaux où l'on ne peut pas chuchoter d'un autre canal (liste complète, sans
    /// ceux qui sont seulement « Ne pas déranger »).
    NoWhispers(Vec<ChannelId>),
    /// Réponse à `SetWhisperAway` : ma voix peut partir. Ne dit pas si cette
    /// personne est là, ni si elle l'entendra.
    WhisperAway {
        identity: String,
    },
    // ---- Protocole 37 ----
    /// Quelqu'un d'autre a déplacé `client`. Ceux de l'ancien et du nouveau canal
    /// l'apprennent juste avant son `ClientMoved`, `client` lui-même après
    /// l'historique du canal où il arrive. `by` est vide pour qui ne voit pas
    /// l'auteur.
    MovedBy {
        client: ClientId,
        from: ChannelId,
        by: String,
    },
    /// `by` a rendu `client` muet, ou lui a rendu la parole. Pour ceux de son canal.
    MuzzledBy {
        client: ClientId,
        by: String,
        on: bool,
    },
    // ---- Protocole 38 ----
    /// Limite de pokes du serveur (voir `ClientMsg::SetPokeLimit`).
    PokeLimit(u16),
    // ---- Protocole 39 ----
    /// La pause de la partie de mon canal. Vient juste avant chaque table.
    Recess(games::Recess),
    // ---- Protocole 40 ----
    /// Partages dont la portée a été choisie (listes complètes) : ceux montrés à
    /// tout le serveur, et ceux réservés à leur canal. Les autres, venus d'une
    /// version d'avant, se montrent à qui peut entrer dans le canal.
    ShareReaches {
        open: Vec<OpenShare>,
        narrow: Vec<ClientId>,
    },
    // ---- Protocole 41 ----
    /// Personnes bannies d'un canal, pour ceux qui le règlent. Les autres savent
    /// seulement qui l'est, par `Access::banned`.
    ChannelBans {
        channel: ChannelId,
        bans: Vec<BanInfo>,
    },
    // ---- Protocole 44 ----
    /// Qui est assis avec les spectateurs de la partie de mon canal, dans l'ordre
    /// d'arrivée (liste complète). Vide dès que la partie se ferme.
    Stands(Vec<ClientId>),
    // ---- Protocole 45 ----
    /// Un joueur lance un objet sur un autre : il vole d'une flamme à l'autre.
    Thrown {
        from: u8,
        to: u8,
        item: String,
    },
    // ---- Protocole 49 ----
    /// La salle du poker que j'ai sous les yeux (voir [`games::ROOMS`]). Elle
    /// arrive juste avant la table.
    Room(u8),
    // ---- Protocole 50 ----
    /// Combien de joueurs se partagent le pot de ce tournoi de poker. Arrive juste
    /// avant la table.
    Winners(u8),
    // ---- Protocole 51 ----
    /// Personnes qui partagent leur écran et refusent qu'on leur chuchote
    /// pendant ce temps (liste complète).
    ShareNoWhispers(Vec<ClientId>),
    // ---- Protocole 52 ----
    /// La mise de cette partie hors poker, et ses gagnants. Arrive juste avant la table.
    Wager(games::Wager),
    // ---- Protocole 53 ----
    /// L'alias du serveur, pour ceux qui règlent le serveur : juste avant
    /// `Settings`, puis à chaque changement.
    Alias(alias::Chosen),
    // ---- Protocole 54 ----
    /// L'alias qui mène au serveur, pour inviter avec. `None` : il n'en a pas,
    /// ou il n'est pas ouvert.
    OpenAlias(Option<String>),
    // ---- Protocole 55 ----
    /// Réponse à `ClientMsg::Glance`.
    Glance(Box<Glance>),
}

// ---------------------------------------------------------------------------
// Flux secondaires (fichiers, partage d'écran)
// ---------------------------------------------------------------------------

/// Premier message d'un flux bidirectionnel ouvert par le client (hors contrôle).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum StreamRequest {
    /// Suivi de `size` octets bruts.
    Upload {
        name: String,
        size: u64,
        mime: String,
    },
    Download {
        file_id: String,
    },
    /// Suivi de trames d'écran (`write_screen_frame`).
    ScreenShare,
    /// Le même, en disant à qui il se montre. `channel` : le canal où j'étais en
    /// choisissant. Arrivé entre-temps dans un canal fermé, le partage n'y est
    /// montré qu'au canal. Protocole 40.
    ScreenShareTo {
        reach: Reach,
        channel: ChannelId,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum StreamResponse {
    UploadReady,
    UploadDone(FileInfo),
    /// Suivi des octets bruts du fichier.
    DownloadReady(FileInfo),
    ScreenReady,
    /// Le serveur demande une image complète (nouveau spectateur).
    KeyframeRequest,
    Error {
        message: String,
    },
    /// Tous ceux qui regardent savent-ils lire le H.264 ? Protocole 20.
    H264(bool),
}

/// En-tête d'un flux unidirectionnel serveur → spectateur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenStreamHeader {
    pub sharer: ClientId,
}

/// Rectangle d'image encodé en JPEG. Avec [`SCREEN_FLAG_H264`], un seul
/// rectangle couvre l'image et porte à la place une image H.264 (Annexe B).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub jpeg: Vec<u8>,
}

/// Une image du partage d'écran : seuls les rectangles modifiés sont envoyés.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScreenFrame {
    pub width: u16,
    pub height: u16,
    pub rects: Vec<ScreenRect>,
}

/// Où est la webcam quand elle voyage à part de l'écran, dans la même image :
/// l'écran en haut à gauche, la webcam dessous. Ajouté après le `ScreenFrame` :
/// une version qui ne le connaît pas l'ignore et montre les deux ensemble.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct CameraPane {
    pub screen: (u16, u16),
    /// x, y, largeur, hauteur.
    pub camera: (u16, u16, u16, u16),
}

impl CameraPane {
    /// Les deux morceaux tiennent bien dans l'image.
    fn fits(&self, f: &ScreenFrame) -> bool {
        let (x, y, w, h) = self.camera;
        let inside =
            |from: u16, len: u16, all: u16| len > 0 && from as u32 + len as u32 <= all as u32;
        inside(0, self.screen.0, f.width)
            && inside(0, self.screen.1, f.height)
            && inside(x, w, f.width)
            && inside(y, h, f.height)
    }
}

pub const SCREEN_FLAG_KEYFRAME: u8 = 1;
/// Un `CameraPane` suit l'image.
pub const SCREEN_FLAG_CAMERA: u8 = 2;
/// L'image est en H.264.
pub const SCREEN_FLAG_H264: u8 = 4;
/// Taille max d'une trame d'écran encodée.
pub const MAX_SCREEN_FRAME: usize = 16 * 1024 * 1024;

/// Trame d'écran sur le fil : `[longueur u32 LE][drapeaux u8][postcard]`.
/// Le serveur relaie le corps tel quel, sans le décoder.
pub fn encode_screen_frame(
    frame: &ScreenFrame,
    keyframe: bool,
    h264: bool,
    camera: Option<CameraPane>,
) -> Result<Bytes> {
    let mut body = postcard::to_stdvec(frame).context("sérialisation")?;
    let mut flags = if keyframe { SCREEN_FLAG_KEYFRAME } else { 0 };
    if h264 {
        flags |= SCREEN_FLAG_H264;
    }
    if let Some(pane) = camera {
        flags |= SCREEN_FLAG_CAMERA;
        body.extend(postcard::to_stdvec(&pane).context("sérialisation")?);
    }
    if body.len() > MAX_SCREEN_FRAME {
        bail!("image trop grande");
    }
    let mut b = BytesMut::with_capacity(5 + body.len());
    b.put_u32_le(body.len() as u32);
    b.put_u8(flags);
    b.put_slice(&body);
    Ok(b.freeze())
}

/// Lit une trame d'écran brute : renvoie (trame complète avec en-tête, image clé ?).
pub async fn read_screen_frame_raw(recv: &mut quinn::RecvStream) -> Result<Option<(Bytes, bool)>> {
    let mut head = [0u8; 5];
    match recv.read_exact(&mut head).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(e).context("lecture de l'en-tête"),
    }
    let len = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if len > MAX_SCREEN_FRAME {
        bail!("image trop grande ({len} octets)");
    }
    let mut buf = BytesMut::with_capacity(5 + len);
    buf.put_slice(&head);
    buf.resize(5 + len, 0);
    recv.read_exact(&mut buf[5..])
        .await
        .context("lecture de l'image")?;
    Ok(Some((buf.freeze(), head[4] & SCREEN_FLAG_KEYFRAME != 0)))
}

/// Cette trame complète est-elle en H.264 ?
pub fn screen_frame_h264(raw: &[u8]) -> bool {
    raw.get(4).is_some_and(|f| f & SCREEN_FLAG_H264 != 0)
}

/// Une trame complète en mémoire est-elle une image clé ? `None` si sa
/// longueur ne correspond pas à son en-tête.
pub fn screen_frame_key(raw: &[u8]) -> Option<bool> {
    let (len, rest) = raw.split_first_chunk::<4>()?;
    let (flags, body) = rest.split_first()?;
    (u32::from_le_bytes(*len) as usize == body.len()).then_some(flags & SCREEN_FLAG_KEYFRAME != 0)
}

pub fn decode_screen_frame(raw: &[u8]) -> Result<(ScreenFrame, Option<CameraPane>)> {
    if raw.len() < 5 {
        bail!("trame tronquée");
    }
    let (frame, rest): (ScreenFrame, _) =
        postcard::take_from_bytes(&raw[5..]).context("désérialisation de l'image")?;
    let pane = (raw[4] & SCREEN_FLAG_CAMERA != 0)
        .then(|| postcard::from_bytes::<CameraPane>(rest).ok())
        .flatten()
        .filter(|p| p.fits(&frame));
    Ok((frame, pane))
}

/// Devine le type MIME d'après l'extension (suffisant pour l'affichage).
pub fn guess_mime(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "wav" => "audio/wav",
        "flac" => "audio/flac",
        "m4a" | "aac" => "audio/aac",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "txt" | "log" | "md" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Nom de fichier sûr : sans chemin, sans caractères de contrôle ni caractères
/// interdits sous Windows.
pub fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !is_deceptive(*c))
        .filter(|c| !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .take(120)
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_string();
    if cleaned.is_empty() {
        "fichier".to_string()
    } else {
        cleaned
    }
}

/// Un identifiant de fichier valide : exactement 32 chiffres hexadécimaux.
pub fn valid_file_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

// ---------------------------------------------------------------------------
// Trames de contrôle
// ---------------------------------------------------------------------------

/// Sérialise un message en trame `[len][postcard]`.
pub fn encode_frame<T: Serialize>(msg: &T) -> Result<Vec<u8>> {
    let body = postcard::to_stdvec(msg).context("sérialisation")?;
    if body.len() > MAX_CONTROL_FRAME {
        bail!("trame trop grande ({} octets)", body.len());
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Écrit un message sur un flux QUIC.
pub async fn write_msg<T: Serialize>(send: &mut quinn::SendStream, msg: &T) -> Result<()> {
    let frame = encode_frame(msg)?;
    send.write_all(&frame).await.context("écriture du flux")?;
    Ok(())
}

/// Lit un message sur un flux QUIC. `Ok(None)` = flux fermé proprement.
pub async fn read_msg<T: for<'de> Deserialize<'de>>(
    recv: &mut quinn::RecvStream,
) -> Result<Option<T>> {
    read_msg_limit(recv, MAX_CONTROL_FRAME).await
}

/// Comme [`read_msg`] avec une taille maximale explicite.
pub async fn read_msg_limit<T: for<'de> Deserialize<'de>>(
    recv: &mut quinn::RecvStream,
    max: usize,
) -> Result<Option<T>> {
    let mut len = [0u8; 4];
    match recv.read_exact(&mut len).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(e).context("lecture de l'en-tête"),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > max {
        bail!("trame trop grande ({len} octets)");
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf)
        .await
        .context("lecture du corps")?;
    Ok(Some(postcard::from_bytes(&buf).context("désérialisation")?))
}

// ---------------------------------------------------------------------------
// Datagrammes voix
// ---------------------------------------------------------------------------

/// Paquet voix tel qu'envoyé par un client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceUp<'a> {
    pub seq: u16,
    pub flags: u8,
    pub opus: &'a [u8],
}

impl<'a> VoiceUp<'a> {
    pub const HEADER: usize = 3;

    pub fn encode(&self) -> Bytes {
        let mut b = BytesMut::with_capacity(Self::HEADER + self.opus.len());
        b.put_u16_le(self.seq);
        b.put_u8(self.flags);
        b.put_slice(self.opus);
        b.freeze()
    }

    pub fn decode(data: &'a [u8]) -> Option<Self> {
        if data.len() < Self::HEADER || data.len() > Self::HEADER + MAX_OPUS_PACKET {
            return None;
        }
        Some(Self {
            seq: u16::from_le_bytes([data[0], data[1]]),
            flags: data[2],
            opus: &data[Self::HEADER..],
        })
    }

    /// Construit le paquet relayé aux autres clients, sans recopier l'Opus
    /// plus d'une fois.
    pub fn relay(sender: ClientId, upstream: &[u8]) -> Bytes {
        let mut b = BytesMut::with_capacity(4 + upstream.len());
        b.put_u32_le(sender);
        b.put_slice(upstream);
        b.freeze()
    }
}

/// Paquet voix tel que reçu par un client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDown<'a> {
    pub sender: ClientId,
    pub seq: u16,
    pub flags: u8,
    pub opus: &'a [u8],
}

impl<'a> VoiceDown<'a> {
    pub fn decode(data: &'a [u8]) -> Option<Self> {
        if data.len() < 4 {
            return None;
        }
        let sender = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let up = VoiceUp::decode(&data[4..])?;
        Some(Self {
            sender,
            seq: up.seq,
            flags: up.flags,
            opus: up.opus,
        })
    }
}

// ---------------------------------------------------------------------------
// Divers
// ---------------------------------------------------------------------------

/// Empreinte SHA-256 d'un certificat, au format `AB:CD:...`.
pub fn fingerprint(cert_der: &[u8]) -> String {
    let digest = Sha256::digest(cert_der);
    digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Identité d'un client : SHA-256 de son certificat, en hexadécimal.
pub fn identity_of(cert_der: &[u8]) -> String {
    Sha256::digest(cert_der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Tag court et stable dérivé de l'identité : `PSEUDO#TAG` désigne un
/// utilisateur sans compte ni serveur central. Cinq caractères sans lettres
/// ambiguës (pas de I, L, O, U).
pub fn tag_of(identity: &str) -> String {
    const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut bits: u64 = 0;
    for c in identity.bytes().take(8) {
        bits = (bits << 4) | (c as char).to_digit(16).unwrap_or(0) as u64;
    }
    (0..5)
        .map(|i| ALPHABET[((bits >> (27 - i * 5)) & 31) as usize] as char)
        .collect()
}

/// Forme normalisée d'un tag saisi à la main (majuscules, lettres ambiguës).
pub fn normalize_tag(input: &str) -> String {
    input
        .trim()
        .trim_start_matches('#')
        .to_ascii_uppercase()
        .chars()
        .map(|c| match c {
            'O' => '0',
            'I' | 'L' => '1',
            'U' => 'V',
            c => c,
        })
        .collect()
}

/// Comparaison en temps constant (mots de passe, clés).
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0xff);
    }
    diff == 0 && a.len() == b.len()
}

/// Nettoie un pseudo / nom de canal : pas de caractères de contrôle, longueur bornée.
pub fn sanitize_name(s: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control() && !is_deceptive(*c))
        .take(max_chars)
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Distance signée entre deux numéros de séquence 16 bits (gère le rebouclage).
pub fn seq_diff(a: u16, b: u16) -> i32 {
    a.wrapping_sub(b) as i16 as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twitch_channels() {
        for ok in [
            "Zogma",
            " @zogma ",
            "https://www.twitch.tv/Zogma?tt=1",
            "twitch.tv/zogma/",
            "http://m.twitch.tv/zogma/videos",
        ] {
            assert_eq!(twitch_channel(ok).as_deref(), Some("zogma"), "{ok}");
        }
        for bad in [
            "",
            "a",
            "deux mots",
            "zog-ma",
            "https://exemple.fr/zogma",
            "zogma&parent=x",
        ] {
            assert_eq!(twitch_channel(bad), None, "{bad}");
        }
    }

    #[test]
    fn deceptive_text_is_cleaned() {
        assert_eq!(sanitize_filename("photo\u{202e}gnp.exe"), "photognp.exe");
        assert_eq!(sanitize_name("Tho\u{200b}mas", 32).unwrap(), "Thomas");
        assert_eq!(sanitize_name("👨\u{200d}👩", 32).unwrap(), "👨\u{200d}👩");
        assert_eq!(clean_message(" a\u{202e}\0b\n\tc ", 99), "ab\n\tc");
        for name in ["a.png", "b.MP4", "c.pdf", "d.txt"] {
            assert!(opens_safely(name), "{name}");
        }
        for name in [
            "a.exe",
            "b.png.exe",
            "c.bat",
            "d.lnk",
            "e.hta",
            "f.js",
            "g.html",
            "h.svg",
            "i.docm",
            "j.zip",
            "k",
            "l.url",
            "m.scr",
        ] {
            assert!(!opens_safely(name), "{name}");
        }
    }

    #[test]
    fn tags_are_stable_and_readable() {
        let id = "a3f09c1b77e2";
        let tag = tag_of(id);
        assert_eq!(tag.len(), 5);
        assert_eq!(tag, tag_of(id));
        assert_ne!(tag, tag_of("b3f09c1b77e2"));
        assert_eq!(normalize_tag(&format!("#{}", tag.to_lowercase())), tag);
        assert_eq!(normalize_tag("oil0u"), "0110V");
    }

    #[test]
    fn frame_roundtrip() {
        let msg = ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: "Zog".into(),
            server_password: None,
            client_name: "test".into(),
        };
        let f = encode_frame(&msg).unwrap();
        let len = u32::from_le_bytes(f[..4].try_into().unwrap()) as usize;
        assert_eq!(len, f.len() - 4);
        let back: ClientMsg = postcard::from_bytes(&f[4..]).unwrap();
        assert_eq!(back, msg);
    }

    #[test]
    fn voice_roundtrip() {
        let opus = [1u8, 2, 3, 4, 5];
        let up = VoiceUp {
            seq: 65535,
            flags: VOICE_FLAG_END,
            opus: &opus,
        }
        .encode();
        let relayed = VoiceUp::relay(42, &up);
        let down = VoiceDown::decode(&relayed).unwrap();
        assert_eq!(down.sender, 42);
        assert_eq!(down.seq, 65535);
        assert_eq!(down.flags, VOICE_FLAG_END);
        assert_eq!(down.opus, &opus);
    }

    #[test]
    fn screen_frame_roundtrip() {
        let f = ScreenFrame {
            width: 640,
            height: 360,
            rects: vec![ScreenRect {
                x: 0,
                y: 64,
                w: 128,
                h: 64,
                jpeg: vec![9; 300],
            }],
        };
        let raw = encode_screen_frame(&f, true, false, None).unwrap();
        assert_eq!(raw[4], SCREEN_FLAG_KEYFRAME);
        assert_eq!(decode_screen_frame(&raw).unwrap(), (f.clone(), None));
        // Avec la webcam à part : l'image reste lisible par qui l'ignore.
        let pane = CameraPane {
            screen: (f.width, 1),
            camera: (0, 1, f.width, f.height - 1),
        };
        let raw = encode_screen_frame(&f, true, false, Some(pane)).unwrap();
        assert_eq!(screen_frame_key(&raw), Some(true));
        assert_eq!(postcard::from_bytes::<ScreenFrame>(&raw[5..]).unwrap(), f);
        assert_eq!(decode_screen_frame(&raw).unwrap(), (f.clone(), Some(pane)));
        // Un morceau qui déborde est ignoré.
        let out = CameraPane {
            screen: (f.width, f.height),
            camera: (1, 0, f.width, 1),
        };
        let raw = encode_screen_frame(&f, false, false, Some(out)).unwrap();
        assert_eq!(decode_screen_frame(&raw).unwrap().1, None);
    }

    /// Une image vidéo est annoncée comme telle, et une image fixe ne l'est pas.
    #[test]
    fn video_frames_are_flagged() {
        let f = ScreenFrame {
            width: 64,
            height: 48,
            rects: vec![],
        };
        for h264 in [false, true] {
            let raw = encode_screen_frame(&f, true, h264, None).unwrap();
            assert_eq!(screen_frame_h264(&raw), h264);
            assert_eq!(screen_frame_key(&raw), Some(true));
        }
    }

    /// Les places des messages retirés ne bougent pas : les versions encore
    /// acceptées liraient sinon un message pour un autre.
    #[test]
    fn retired_messages_keep_their_place() {
        let mark = ServerMsg::Described { reserved: [0, 0] };
        let raw = postcard::to_allocvec(&mark).unwrap();
        assert_eq!(raw[1..], [0, 0]);
    }

    #[test]
    fn filenames() {
        assert_eq!(sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_filename("C:\\Users\\x\\photo?.png"), "photo.png");
        assert_eq!(sanitize_filename(".."), "fichier");
        assert!(valid_file_id("0123456789abcdef0123456789abcdef"));
        assert!(!valid_file_id("../0123456789abcdef0123456789ab"));
        assert_eq!(guess_mime("Vacances.JPG"), "image/jpeg");
    }

    #[test]
    fn seq_wraps() {
        assert_eq!(seq_diff(1, 65535), 2);
        assert_eq!(seq_diff(65535, 1), -2);
        assert_eq!(seq_diff(10, 10), 0);
    }

    #[test]
    fn message_links() {
        let link = message_link("jeux.fr:9987", "a1b2", 42);
        let text = format!("voir {link}, puis zogmate://jeux.fr et {link}");
        let found = find_message_links(&text);
        assert_eq!(found.len(), 2);
        assert_eq!(&text[found[0].bytes.clone()], link);
        assert_eq!(found[0].address, "jeux.fr:9987");
        assert_eq!((found[1].tag.as_str(), found[1].id), ("a1b2", 42));
        assert!(find_message_links("zogmate://a/m/zz-1 zogmate://a/m/ab-x").is_empty());
    }

    #[test]
    fn a_link_instead_of_an_address() {
        let steam = "https://steamcommunity.com/linkfilter/?u=http%3A%2F%2Fvocal.exemple.fr";
        for (pasted, address) in [
            (" http://vocal.exemple.fr\n", "vocal.exemple.fr"),
            (
                "HTTPS://vocal.exemple.fr:9988/?a=b#c",
                "vocal.exemple.fr:9988",
            ),
            (steam, "vocal.exemple.fr"),
            (&steam.replace("?u=", "?url="), "vocal.exemple.fr"),
            (
                "https://app.zogmate.com/?s=Amis%23K7QF2M9XTB",
                "Amis#K7QF2M9XTB",
            ),
        ] {
            assert_eq!(
                address_in_link(pasted).as_deref(),
                Some(address),
                "{pasted}"
            );
        }
        for none in [
            "vocal.exemple.fr",
            "zogmate://vocal.exemple.fr",
            "http://",
            "http://a.fr b.fr",
            "http://a.fr@b.fr",
            "https://Amis#K7QF2M9XTB",
            "https://steamcommunity.com/linkfilter/?u=%zz",
            "https://app.zogmate.com/",
            "é",
        ] {
            assert_eq!(address_in_link(none), None, "{none}");
        }
    }

    #[test]
    fn banner_links() {
        assert_eq!(
            clean_link(" https://a.fr/x ").as_deref(),
            Some("https://a.fr/x")
        );
        assert_eq!(clean_link("").as_deref(), Some(""));
        assert_eq!(clean_link("javascript:alert(1)"), None);
        assert_eq!(clean_link("https://a.fr/ x"), None);
    }

    /// Les nouveautés s'ajoutent à la fin : un client déjà installé doit lire
    /// les anciens messages exactement comme avant.
    #[test]
    fn older_messages_keep_their_encoding() {
        let index = |m: &ServerMsg| postcard::to_stdvec(m).unwrap()[0];
        assert_eq!(index(&ServerMsg::OpenChannels { ids: vec![] }), 24);
        assert_eq!(
            index(&ServerMsg::Listening {
                client: 1,
                channel: None
            }),
            25
        );
        let info = ChannelInfo {
            id: 1,
            parent: None,
            name: "a".into(),
            topic: String::new(),
            permanent: true,
            has_password: false,
            max_clients: None,
            position: 0,
        };
        assert_eq!(
            postcard::to_stdvec(&info).unwrap(),
            [1, 0, 1, b'a', 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn names() {
        assert_eq!(sanitize_name("  Zog\u{7}gy ", 32).as_deref(), Some("Zoggy"));
        assert_eq!(sanitize_name("   ", 32), None);
        assert_eq!(sanitize_name("abcdef", 3).as_deref(), Some("abc"));
    }

    #[test]
    fn mentions_are_found_in_a_text() {
        let names = ["Zoé", "Jean", "Jean Luc", "TOMAZKI"];
        let found = |text: &str| -> Vec<(String, usize)> {
            let list = find_mentions(text, &names);
            list.into_iter()
                .map(|(r, i)| (text[r].to_string(), i))
                .collect()
        };
        assert_eq!(
            found("@Jean Luc et @jean, viens @TOMAZKI!"),
            [
                ("@Jean Luc".to_string(), 2),
                ("@jean".to_string(), 1),
                ("@TOMAZKI".to_string(), 3)
            ]
        );
        assert_eq!(found("(@ZOÉ)"), [("@ZOÉ".to_string(), 0)]);
        assert!(found("moi@jean.fr @Jeanne @ Jean @inconnu @jean_x @").is_empty());
    }

    #[test]
    fn web_links_are_found_in_a_text() {
        let found = |t: &str| -> Vec<String> {
            let links = find_web_links(t);
            for (r, url) in &links {
                assert!(url.ends_with(&t[r.clone()]));
            }
            links.into_iter().map(|l| l.1).collect()
        };
        assert_eq!(
            found("voir https://a.fr/x?y=1, puis (http://b.fr/c_(d)) et www.c.fr."),
            [
                "https://a.fr/x?y=1",
                "http://b.fr/c_(d)",
                "https://www.c.fr"
            ]
        );
        assert_eq!(
            found("«https://é.fr/ça»\nhttps://b.fr"),
            ["https://é.fr/ça", "https://b.fr"]
        );
        for none in [
            "",
            "https://",
            "http://.",
            "www.",
            "awww.fr",
            "ftp://a.fr",
            "a.fr",
        ] {
            assert!(found(none).is_empty(), "{none}");
        }
    }
}

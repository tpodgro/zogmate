//! Client Zogmate : interface graphique.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
#[path = "gui/i18n.rs"]
mod i18n;
#[path = "gui/account_ui.rs"]
mod account_ui;
#[path = "gui/alerts.rs"]
mod alerts;
#[path = "gui/alive.rs"]
mod alive;
#[path = "gui/aside.rs"]
mod aside;
#[path = "gui/audience.rs"]
mod audience;
#[path = "gui/badges.rs"]
mod badges;
#[path = "gui/ban.rs"]
mod ban;
#[path = "gui/bell.rs"]
mod bell;
#[path = "gui/blaze.rs"]
mod blaze;
#[path = "gui/blazing.rs"]
mod blazing;
#[path = "gui/bubbles.rs"]
mod bubbles;
#[path = "gui/calibrate.rs"]
mod calibrate;
#[path = "gui/calls.rs"]
mod calls;
#[path = "gui/cards.rs"]
mod cards;
#[path = "gui/carved.rs"]
mod carved;
#[path = "gui/cash.rs"]
mod cash;
#[path = "gui/chat.rs"]
mod chat;
#[path = "gui/cheers.rs"]
mod cheers;
#[path = "gui/chores.rs"]
mod chores;
#[path = "gui/clips.rs"]
mod clips;
#[path = "gui/closet.rs"]
mod closet;
#[path = "gui/consent.rs"]
mod consent;
#[path = "gui/copy.rs"]
mod copy;
#[path = "gui/cues.rs"]
mod cues;
#[path = "gui/decor.rs"]
mod decor;
#[path = "gui/dial.rs"]
mod dial;
#[path = "gui/drill.rs"]
mod drill;
#[path = "gui/easel.rs"]
mod easel;
#[path = "gui/emoji.rs"]
mod emoji;
#[path = "gui/extras.rs"]
mod extras;
#[path = "gui/fallback.rs"]
mod fallback;
#[path = "gui/feedback.rs"]
mod feedback;
#[path = "gui/finder.rs"]
mod finder;
#[path = "gui/flame.rs"]
mod flame;
#[path = "gui/follow.rs"]
mod follow;
#[path = "gui/form.rs"]
mod form;
#[path = "gui/fuse.rs"]
mod fuse;
#[path = "gui/games.rs"]
mod games;
#[path = "gui/gifs.rs"]
mod gifs;
#[path = "gui/giving.rs"]
mod giving;
#[path = "gui/glance.rs"]
mod glance;
#[path = "gui/gum.rs"]
mod gum;
#[path = "gui/hands.rs"]
mod hands;
#[path = "gui/hide.rs"]
mod hide;
#[path = "gui/history.rs"]
mod history;
#[path = "gui/home.rs"]
mod home;
#[path = "gui/host.rs"]
mod host;
#[path = "gui/host_ui.rs"]
mod host_ui;
#[path = "gui/icons.rs"]
mod icons;
#[path = "gui/jets.rs"]
mod jets;
#[path = "gui/journey.rs"]
mod journey;
#[path = "gui/keep.rs"]
mod keep;
#[path = "gui/keys.rs"]
mod keys;
#[path = "gui/lobby.rs"]
mod lobby;
#[path = "gui/look.rs"]
mod look;
#[path = "gui/managing.rs"]
mod managing;
#[path = "gui/marks.rs"]
mod marks;
#[path = "gui/memory.rs"]
mod memory;
#[path = "gui/mentions.rs"]
mod mentions;
#[path = "gui/motion.rs"]
mod motion;
#[path = "gui/moves.rs"]
mod moves;
#[path = "gui/murmur.rs"]
mod murmur;
#[path = "gui/news.rs"]
mod news;
#[path = "gui/nudge.rs"]
mod nudge;
#[path = "gui/offers.rs"]
mod offers;
#[path = "gui/overlay.rs"]
mod overlay;
#[path = "gui/pace.rs"]
mod pace;
#[path = "gui/parlor.rs"]
mod parlor;
#[path = "gui/perch.rs"]
mod perch;
#[path = "gui/pick.rs"]
mod pick;
#[path = "gui/pictures.rs"]
mod pictures;
#[path = "gui/plain.rs"]
mod plain;
#[path = "gui/player.rs"]
mod player;
#[path = "gui/poke_ui.rs"]
mod poke_ui;
#[path = "gui/poker.rs"]
mod poker;
#[path = "gui/portrait.rs"]
mod portrait;
#[path = "gui/prefs.rs"]
mod prefs;
#[path = "gui/premove.rs"]
mod premove;
#[path = "gui/profile.rs"]
mod profile;
#[path = "gui/ptt.rs"]
mod ptt;
#[path = "gui/raster.rs"]
mod raster;
#[path = "gui/reach.rs"]
mod reach;
#[path = "gui/recess.rs"]
mod recess;
#[path = "gui/refuge.rs"]
mod refuge;
#[path = "gui/remote.rs"]
mod remote;
#[path = "gui/report.rs"]
mod report;
#[path = "gui/rescue.rs"]
mod rescue;
#[path = "gui/resume.rs"]
mod resume;
#[path = "gui/returns.rs"]
mod returns;
#[path = "gui/rules.rs"]
mod rules;
#[path = "gui/sea.rs"]
mod sea;
#[path = "gui/season.rs"]
mod season;
#[path = "gui/seniority.rs"]
mod seniority;
#[path = "gui/server_ui.rs"]
mod server_ui;
#[path = "gui/settings.rs"]
mod settings;
#[path = "gui/sketch.rs"]
mod sketch;
#[path = "gui/skin.rs"]
mod skin;
#[path = "gui/solid.rs"]
mod solid;
#[path = "gui/sparks.rs"]
mod sparks;
#[path = "gui/stage.rs"]
mod stage;
#[path = "gui/stand.rs"]
mod stand;
#[path = "gui/stands.rs"]
mod stands;
#[path = "gui/startle.rs"]
mod startle;
#[path = "gui/style_bar.rs"]
mod style_bar;
#[path = "gui/thanks.rs"]
mod thanks;
#[path = "gui/theme.rs"]
mod theme;
#[path = "gui/tools.rs"]
mod tools;
#[path = "gui/tosses.rs"]
mod tosses;
#[path = "gui/tour.rs"]
mod tour;
#[path = "gui/toys.rs"]
mod toys;
#[path = "gui/tray.rs"]
mod tray;
#[path = "gui/tree.rs"]
mod tree;
#[path = "gui/trial.rs"]
mod trial;
#[path = "gui/twitch.rs"]
mod twitch;
#[path = "gui/update_ui.rs"]
mod update_ui;
#[path = "gui/vault.rs"]
mod vault;
#[path = "gui/viewer.rs"]
mod viewer;
#[path = "gui/village.rs"]
mod village;
#[path = "gui/vivid.rs"]
mod vivid;
#[path = "gui/weak.rs"]
mod weak;
#[path = "gui/webcam.rs"]
mod webcam;
#[path = "gui/welcome.rs"]
mod welcome;
#[path = "gui/whole.rs"]
mod whole;
#[path = "gui/wolves.rs"]
mod wolves;

use alerts::{Alert, Go};
use eframe::egui::{self, Color32, RichText};
use form::Btn;
use i18n::{te, tr};
use look::Face;
use settings::Settings;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use theme::{bold, pal};
use tour::Spot;
use tree::DragChannel;
use zogmate_client::audio::{self, AudioOptions, Blocks, Controls, Through, TransmitMode};
use zogmate_client::net;
use zogmate_client::saver;
use zogmate_client::session::{Command, ConnectParams, Deposit, Event, Session};
use zogmate_client::sounds::Sound;
use zogmate_client::update;
use zogmate_proto::rights;
use zogmate_proto::{
    BanInfo, Banner, ChannelExtra, ChannelId, ChannelInfo, ChatMessage, ChatTarget, ClientId,
    ClientInfo, ClientMsg, FileInfo, Permissions, Role, RoleKey, RoleStyle, ServerMsg,
    ServerSettings,
};

/// Onglet « Mon profil » des réglages.
/// Lignes gardées par conversation.
const MAX_LINES: usize = 300;
/// En dessous de cette largeur, la discussion passe avant le panneau de droite.
const THREE_COLUMNS: f32 = 960.0;
/// Taille maximale des images affichées automatiquement dans le chat.
const AUTO_IMAGE_MAX: u64 = 20 * 1024 * 1024;

/// Icône des fenêtres.
fn app_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png")).ok()
}

/// Titre de la fenêtre, qui sert aussi à la retrouver.
const WINDOW_TITLE: &str = "Zogmate";

fn main() -> eframe::Result {
    // Demandé par le désinstalleur : écrire le compte dans un fichier, sans
    // fenêtre.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == account_ui::EXPORT_ARG) {
        let done = args.next().is_some_and(|p| account_ui::export_to(p.into()));
        std::process::exit(i32::from(!done));
    }

    // Lien d'invitation (zogmate://hôte:port) ou lien vers un message.
    let invite = std::env::args()
        .nth(1)
        .map(|a| {
            a.trim_start_matches("zogmate://")
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|a| !a.is_empty() && !a.starts_with('-'));

    // Déjà ouvert, rangé près de l'horloge : c'est lui qui revient.
    if tray::wake_other(invite.as_deref()) {
        return Ok(());
    }
    report::start_log();
    twitch::forget_player();
    if update::kind() == update::Kind::Store {
        update::store::reopen_after_update();
        #[cfg(windows)]
        zogmate_client::pins::mend_soon();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(WINDOW_TITLE)
        .with_inner_size([1180.0, 720.0])
        .with_min_inner_size([760.0, 460.0])
        .with_drag_and_drop(true);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let end = eframe::run_native(
        WINDOW_TITLE,
        eframe::NativeOptions {
            viewport,
            prefer_egl: fallback::through_directx(),
            ..Default::default()
        },
        Box::new(move |cc| {
            fallback::opened();
            weak::look(cc);
            Ok(Box::new(App::new(cc, invite)))
        }),
    );
    if let Err(e) = &end {
        tracing::error!("l'affichage s'est arrêté : {e}");
        if fallback::failed() {
            return Ok(());
        }
        report::mark_crash();
    }
    update_ui::install_on_exit();
    end
}

// ---------------------------------------------------------------------------
// Modèle
// ---------------------------------------------------------------------------

enum Line {
    Msg(ChatMessage),
    Info(String),
}

#[derive(Default)]
struct Dm {
    name: String,
    /// Identité de l'interlocuteur : la conversation le suit s'il se reconnecte.
    identity: String,
    lines: Vec<Line>,
    unread: u32,
}

/// Ce qui s'est dit dans un canal, depuis que je le lis.
#[derive(Default)]
struct ChannelLog {
    lines: Vec<Line>,
    unread: u32,
}

struct ServerView {
    me: ClientId,
    name: String,
    motd: String,
    fingerprint: String,
    channels: BTreeMap<ChannelId, ChannelInfo>,
    clients: HashMap<ClientId, ClientInfo>,
    perms: Permissions,
    /// Fil des canaux lus : le mien, et ceux des onglets ouverts.
    logs: HashMap<ChannelId, ChannelLog>,
    /// Canaux ouverts dans un onglet sans y être, dans l'ordre d'ouverture.
    opened: Vec<ChannelId>,
    /// Canaux protégés dont j'ai déjà donné le mot de passe.
    unlocked: HashSet<ChannelId>,
    /// Canaux que je ne lis pas et où il y a du nouveau.
    activity: HashSet<ChannelId>,
    /// Messages envoyés à tout le serveur (onglet « Global »).
    server_log: Vec<Line>,
    server_unread: u32,
    dms: BTreeMap<ClientId, Dm>,
    /// Ceux qui m'ont écrit depuis un canal privé que je ne vois pas : ils
    /// semblent absents, mais je peux leur répondre.
    callers: HashSet<ClientId>,
    /// Conversation affichée.
    tab: ChatTab,
    watching: HashSet<ClientId>,
    /// Personnes choisies avec Maj + clic, pour agir sur toutes à la fois.
    picked: HashSet<ClientId>,
    sharing: bool,
    bans: Option<Vec<BanInfo>>,
    /// Personnes bannies des canaux que je règle, une fois demandées.
    channel_bans: HashMap<ChannelId, Vec<BanInfo>>,
    /// Adresse saisie pour se connecter (favoris, liens d'invitation).
    address: String,
    web_port: u16,
    /// Il est sur la machine de la passerelle web du projet.
    beside_gateway: bool,
    /// Demandes d'ami reçues, en attente de réponse.
    friend_requests: Vec<ClientId>,
    sent_requests: HashSet<ClientId>,
    /// Nom et couleur des rôles sur ce serveur.
    roles: Vec<RoleStyle>,
    /// Clés de rendez-vous reçues avec les demandes d'ami.
    friend_keys: HashMap<ClientId, String>,
    /// Demandes envoyées sans rien afficher, pour échanger les clés de
    /// rendez-vous avec un ami ajouté avant qu'elles existent.
    silent_requests: HashSet<ClientId>,
    /// Canaux en écoute ouverte.
    open_channels: HashSet<ChannelId>,
    /// Qui écoute quel canal ouvert (moi compris).
    listening: HashMap<ClientId, ChannelId>,
    /// Parties ouvertes. Rien : ce serveur ne connaît pas les jeux.
    briefs: Option<Vec<zogmate_proto::games::Brief>>,
    /// Réactions par message.
    reactions: HashMap<u64, Vec<zogmate_proto::Reaction>>,
    /// Messages modifiés par leur auteur.
    edited: HashSet<u64>,
    /// Messages épinglés par canal (`None` : l'onglet Global).
    pins: HashMap<Option<ChannelId>, Vec<ChatMessage>>,
    /// Marque du serveur dans les liens vers les messages.
    tag: String,
    banner: Option<Banner>,
    /// Canaux textuels ou à bannière.
    custom: HashMap<ChannelId, ChannelExtra>,
    /// Messages cités par un lien : `None` tant que le serveur n'a pas répondu.
    links: HashMap<u64, Option<Option<ChatMessage>>>,
    /// Profils par identité.
    profiles: HashMap<String, zogmate_proto::Profile>,
    /// Apparences choisies, si le serveur connaît le protocole 17.
    looks: Option<HashMap<String, zogmate_proto::Look>>,
    /// Silhouettes et lieux choisis, si le serveur connaît le protocole 21.
    shapes: HashMap<String, u8>,
    /// Tenues à montrer, par identité, et si le serveur les connaît.
    skins: HashMap<String, Vec<u8>>,
    /// Les mêmes telles qu'elles ont été envoyées, et ce que chacun a débloqué
    /// d'après son reçu (voir `sparks.rs`).
    sent_skins: HashMap<String, Vec<u8>>,
    /// Un poke reçu, dont l'animation arrive juste après (`Poked`).
    poke_due: Option<(ClientId, String, String, u8)>,
    proofs: HashMap<String, (String, zogmate_registre::signed::Unlocked)>,
    has_skins: bool,
    places: Option<HashMap<ChannelId, u8>>,
    /// Canaux dont le lieu s'impose à tous, et taille donnée à l'écran du lobby
    /// de chacun, si le serveur connaît le protocole 28.
    locked_places: Option<HashSet<ChannelId>>,
    screen_sizes: Option<HashMap<ChannelId, u8>>,
    /// Partages qui emportent les voix de leur canal, si le serveur connaît le
    /// protocole 18.
    voiced: Option<HashSet<ClientId>>,
    /// À qui se montrent les partages, si le serveur connaît le protocole 40.
    reaches: Option<reach::Reaches>,
    /// Ceux qui, on me l'a dit, emportent ma voix avec leur partage.
    carriers: HashSet<ClientId>,
    /// Chaînes Twitch par identité, si le serveur connaît le protocole 19.
    twitch: Option<HashMap<String, String>>,
    /// Celles qui sont en direct.
    twitch_live: Vec<String>,
    /// Icônes des rôles qui n'ont pas celle d'origine.
    role_icons: HashMap<RoleKey, String>,
    /// Images de profil par fichier (`None` : en route, ou illisible).
    /// Images de profil vues à l'écran et pas encore demandées.
    presence: HashMap<ClientId, profile::Presence>,
    /// Descriptions des canaux.
    abouts: HashMap<ChannelId, String>,
    rules: String,
    /// Rôles ajoutés sur ce serveur, et qui en a un.
    custom_roles: Vec<zogmate_proto::CustomRole>,
    role_keys: HashMap<ClientId, zogmate_proto::RoleKey>,
    /// Canaux verrouillés ou « Ne pas déranger ».
    channel_rules: HashMap<ChannelId, zogmate_proto::ChannelRule>,
    /// Messages éphémères ou sensibles.
    marks: HashMap<u64, marks::Known>,
    /// Dernier changement de canal de ma part.
    moved_at: Option<Instant>,
    /// Qui est sur le point d'être déplacé, et par qui.
    moved_by: Option<(ClientId, String)>,
    silences: HashMap<ChannelId, zogmate_proto::ChannelSilence>,
    /// Canaux privés, si le serveur connaît le protocole 31 : ceux qui ne peuvent
    /// pas y entrer ne les voient pas.
    hidden: Option<HashSet<ChannelId>>,
    /// Canaux où l'on ne chuchote pas de l'extérieur. `None` : le serveur ne sait
    /// pas régler les chuchotements.
    no_whispers: Option<HashSet<ChannelId>>,
    /// Qui partage son écran et refuse qu'on lui chuchote. `None` : le serveur ne
    /// sait pas le régler (avant le protocole 51).
    share_no_whispers: Option<HashSet<ClientId>>,
    /// Ce que le serveur sait de mon choix : il les accepte au départ.
    whispers_told: bool,
    /// Protection des canaux, si le serveur la connaît (protocole 32).
    guards: Option<HashMap<ChannelId, u8>>,
    /// Force d'entrée des rôles.
    entry_powers: HashMap<zogmate_proto::RoleKey, u8>,
    /// Droits de chaque rôle (vide : serveur d'avant le protocole 16).
    role_rights: HashMap<zogmate_proto::RoleKey, zogmate_proto::rights::Rights>,
    /// Administrateurs, invités et droits propres à chaque canal.
    accesses: HashMap<ChannelId, zogmate_proto::rights::Access>,
    /// Personnes rendues muettes.
    muzzled: HashSet<ClientId>,
    /// Identités des bots, connectés ou non.
    bot_ids: HashSet<String>,
    /// Bots du serveur, pour ses administrateurs (réponse à une demande).
    bots: Option<Vec<zogmate_proto::bots::BotInfo>>,
    /// Jeton qui vient d'être créé, et l'identité de son bot. Il ne se montre
    /// qu'une fois.
    bot_token: Option<(String, String)>,
    /// Le mode Développeur est actif.
    developer: bool,
    /// Qui a un rôle, connecté ou non (réponse à une demande).
    staff: Option<Vec<zogmate_proto::rights::Staff>>,
    /// Qui regarde chaque partage d'écran, si le serveur le dit.
    viewers: HashMap<ClientId, Vec<ClientId>>,
    /// Sondages et évènements, par message.
    cards: HashMap<u64, zogmate_proto::card::Card>,
    /// Minutes d'inactivité (0 = jamais) et canal où l'on est déplacé.
    afk: (u16, Option<ChannelId>),
    /// Minutes d'inactivité avant d'être déconnecté (0 = jamais), si le serveur
    /// connaît ce réglage.
    idle_kick: Option<u16>,
    /// Pokes par minute d'une même personne (0 = sans limite), si le serveur
    /// connaît ce réglage.
    poke_limit: Option<u16>,
    /// Alias du serveur, si je peux le régler et que le serveur le connaît.
    alias: Option<zogmate_proto::alias::Chosen>,
    /// Alias qui mène au serveur, pour inviter avec.
    open_alias: Option<String>,
    /// Nom de domaine qui suffit pour le rejoindre (voir `Event::Shorter`).
    shorter: Option<String>,
    /// Personnes endormies, si le serveur le dit.
    asleep: HashSet<ClientId>,
    /// Le serveur a fini de se décrire.
    described: bool,
    /// Protocole parlé avec ce serveur.
    protocol: u32,
    /// Le serveur connaît le protocole 20 : recherche, et messages plus anciens
    /// à la demande.
    can_search: bool,
    /// Le serveur connaît le protocole 23 : un visage au choix.
    has_faces: bool,
    /// Où en est l'historique de chaque canal (`None` : l'onglet Global).
    older: HashMap<Option<ChannelId>, history::Older>,
}

impl ServerView {
    /// Le serveur tel que le décrit son message de bienvenue.
    fn new(
        welcome: ServerMsg,
        fingerprint: String,
        address: String,
        developer: bool,
    ) -> Option<Self> {
        let ServerMsg::Welcome {
            protocol,
            your_id,
            server_name,
            motd,
            rules,
            channels,
            clients,
            permissions,
            web_port,
            roles,
            ..
        } = welcome
        else {
            return None;
        };
        Some(Self {
            me: your_id,
            name: server_name,
            motd,
            fingerprint,
            channels: channels.into_iter().map(|c| (c.id, c)).collect(),
            clients: clients.into_iter().map(|c| (c.id, c)).collect(),
            perms: permissions,
            logs: HashMap::new(),
            opened: Vec::new(),
            unlocked: HashSet::new(),
            activity: HashSet::new(),
            server_log: Vec::new(),
            server_unread: 0,
            dms: BTreeMap::new(),
            callers: HashSet::new(),
            tab: ChatTab::Server,
            watching: HashSet::new(),
            picked: HashSet::new(),
            sharing: false,
            bans: None,
            channel_bans: HashMap::new(),
            address,
            web_port,
            beside_gateway: false,
            friend_requests: Vec::new(),
            sent_requests: HashSet::new(),
            roles,
            friend_keys: HashMap::new(),
            silent_requests: HashSet::new(),
            reactions: HashMap::new(),
            open_channels: HashSet::new(),
            listening: HashMap::new(),
            briefs: None,
            edited: HashSet::new(),
            pins: HashMap::new(),
            tag: String::new(),
            banner: None,
            custom: HashMap::new(),
            links: HashMap::new(),
            can_search: protocol >= 20,
            protocol,
            has_faces: protocol >= 23,
            older: HashMap::new(),
            cards: HashMap::new(),
            marks: HashMap::new(),
            moved_at: None,
            moved_by: None,
            silences: HashMap::new(),
            role_rights: HashMap::new(),
            accesses: HashMap::new(),
            muzzled: HashSet::new(),
            bot_ids: HashSet::new(),
            bots: None,
            bot_token: None,
            developer,
            staff: None,
            custom_roles: Vec::new(),
            role_keys: HashMap::new(),
            channel_rules: HashMap::new(),
            hidden: None,
            no_whispers: None,
            share_no_whispers: None,
            whispers_told: true,
            guards: None,
            entry_powers: HashMap::new(),
            afk: (0, None),
            idle_kick: None,
            poke_limit: None,
            alias: None,
            open_alias: None,
            shorter: None,
            asleep: HashSet::new(),
            profiles: HashMap::new(),
            looks: None,
            shapes: HashMap::new(),
            skins: HashMap::new(),
            sent_skins: HashMap::new(),
            poke_due: None,
            proofs: HashMap::new(),
            has_skins: protocol >= 25,
            places: None,
            locked_places: None,
            screen_sizes: None,
            voiced: None,
            reaches: None,
            carriers: HashSet::new(),
            twitch: None,
            twitch_live: Vec::new(),
            role_icons: HashMap::new(),
            presence: HashMap::new(),
            abouts: HashMap::new(),
            rules,
            described: false,
            viewers: HashMap::new(),
        })
    }
    /// Qui parle là où a lieu un partage que je regarde, et par quel partage.
    /// Entendue par deux partages, une voix vient de celui que j'écoute (`heard`).
    fn heard_through(&self, heard: Option<ClientId>) -> HashMap<ClientId, Through> {
        let places = [
            Some(self.my_channel()),
            self.listening.get(&self.me).copied(),
        ];
        let near = |s: &ClientInfo| places.contains(&Some(s.channel));
        // D'ailleurs, un partage n'a de voix que si son auteur l'a voulu.
        let voiced = |id| self.voiced.as_ref().is_some_and(|v| v.contains(&id));
        let shares = self.watching.iter().filter_map(|id| self.clients.get(id));
        let mut shares: Vec<&ClientInfo> = shares.filter(|s| near(s) || voiced(s.id)).collect();
        // Le dernier l'emporte.
        shares.sort_by_key(|s| Some(s.id) == heard);
        let through = |sharer, near| Through { sharer, near };
        shares
            .into_iter()
            .flat_map(|s| {
                let around = self.clients.values().filter(|c| c.channel == s.channel);
                around.map(move |c| (c.id, through(s.id, near(s))))
            })
            // De quelqu'un que je ne vois pas, je n'entends que son partage.
            .chain(
                self.unseen_shares()
                    .filter(|s| self.watching.contains(&s.sharer))
                    .map(|s| (s.sharer, through(s.sharer, false))),
            )
            .collect()
    }

    /// Qui, dans mon canal, partage son écran avec les voix du canal.
    fn carriers(&self) -> HashSet<ClientId> {
        let mine = self.my_channel();
        let with = self.voiced.iter().flatten();
        with.filter_map(|id| self.clients.get(id))
            .filter(|c| c.sharing && c.channel == mine && c.id != self.me)
            .filter(|c| self.reach_of(c.id) != Some(zogmate_proto::Reach::Channel))
            .map(|c| c.id)
            .collect()
    }

    /// Pseudos de ceux qui regardent le partage de `sharer`, ou `None` si le
    /// serveur est trop ancien pour le dire.
    fn audience(&self, sharer: ClientId) -> Option<Vec<&str>> {
        let all = self.public(sharer)?;
        Some(all.into_iter().map(|c| c.nickname.as_str()).collect())
    }

    /// Messages pas encore lus, tous fils confondus.
    fn unread(&self) -> u32 {
        let logs = self.logs.values().map(|l| l.unread);
        self.server_unread + logs.sum::<u32>() + self.dms.values().map(|d| d.unread).sum::<u32>()
    }

    fn my(&self) -> Option<&ClientInfo> {
        self.clients.get(&self.me)
    }
    fn text_only(&self, id: ChannelId) -> bool {
        self.custom.get(&id).is_some_and(|c| c.text_only)
    }
    /// Note dans le fil de mon canal.
    fn info(&mut self, text: String) {
        let mine = self.my_channel();
        let log = self.logs.entry(mine).or_default();
        log.lines.push(Line::Info(text));
    }
    /// Ce canal est-il lu : le mien, ou un onglet ouvert ?
    fn reads(&self, id: ChannelId) -> bool {
        self.my_channel() == id || self.opened.contains(&id)
    }
    /// Oublie un canal qu'on ne lit plus.
    fn forget(&mut self, id: ChannelId) {
        self.opened.retain(|c| *c != id);
        if self.my_channel() != id {
            self.logs.remove(&id);
            self.pins.remove(&Some(id));
            if self.tab == ChatTab::Channel(id) {
                self.tab = ChatTab::Channel(self.my_channel());
            }
        }
    }
    fn lines(&self, tab: ChatTab) -> &[Line] {
        match tab {
            ChatTab::Channel(id) => self.logs.get(&id).map_or(&[], |l| &l.lines),
            ChatTab::Server => &self.server_log,
            ChatTab::Dm(id) => self.dms.get(&id).map_or(&[], |d| &d.lines),
        }
    }
    /// Un message encore affiché quelque part, et l'onglet où il est.
    fn find(&self, id: u64) -> Option<(ChatTab, &ChatMessage)> {
        let tabs = self
            .logs
            .keys()
            .map(|c| ChatTab::Channel(*c))
            .chain([ChatTab::Server])
            .chain(self.dms.keys().map(|c| ChatTab::Dm(*c)));
        for tab in tabs {
            let found = self.lines(tab).iter().find_map(|l| match l {
                Line::Msg(m) if m.id == id => Some(m),
                _ => None,
            });
            if let Some(m) = found {
                return Some((tab, m));
            }
        }
        None
    }
    /// Sa flamme dort : canal AFK, ou inactif depuis un moment sans parler.
    fn away(&self, c: &ClientInfo, talking: bool) -> bool {
        self.afk.0 > 0 && self.afk.1 == Some(c.channel) || !talking && self.asleep.contains(&c.id)
    }
    fn my_channel(&self) -> ChannelId {
        self.my().map(|c| c.channel).unwrap_or(0)
    }
    fn is_bot(&self, c: &ClientInfo) -> bool {
        self.bot_ids.contains(&c.identity)
    }
    /// Les personnes connectées. Les bots sont à part : ils n'occupent ni place
    /// ni canal, même si le serveur leur en donne un.
    fn humans(&self) -> impl Iterator<Item = &ClientInfo> {
        self.clients.values().filter(|c| !self.is_bot(c))
    }
    /// Les personnes d'un canal.
    fn humans_in(&self, channel: ChannelId) -> impl Iterator<Item = &ClientInfo> {
        self.humans().filter(move |c| c.channel == channel)
    }
    fn my_role(&self) -> Role {
        self.my().map(|c| c.role).unwrap_or_default()
    }
    fn channel_name(&self, id: ChannelId) -> String {
        self.channels
            .get(&id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }
    /// Son chemin, de canal en sous-canal.
    fn channel_path(&self, id: ChannelId) -> String {
        let mut parts = Vec::new();
        let mut next = self.channels.get(&id);
        while let Some(c) = next.filter(|_| parts.len() < 16) {
            parts.push(c.name.as_str());
            next = c.parent.and_then(|p| self.channels.get(&p));
        }
        parts.reverse();
        parts.join("/")
    }
    fn nick(&self, id: ClientId) -> String {
        self.clients
            .get(&id)
            .map(|c| &c.nickname)
            .or_else(|| self.unseen_share(id).map(|s| &s.nickname))
            .or_else(|| self.dms.get(&id).map(|dm| &dm.name))
            .cloned()
            .unwrap_or_else(|| "?".into())
    }
    /// Cette personne revient ou se remontre : sa conversation privée reprend
    /// sous son nouvel identifiant.
    fn resume_dm(&mut self, id: ClientId, identity: &str) {
        let old = self.dms.iter().find(|(old, dm)| {
            dm.identity == identity && **old != id && !self.clients.contains_key(*old)
        });
        if let Some(old) = old.map(|(old, _)| *old)
            && !self.dms.contains_key(&id)
            && let Some(dm) = self.dms.remove(&old)
        {
            self.dms.insert(id, dm);
            if self.tab == ChatTab::Dm(old) {
                self.tab = ChatTab::Dm(id);
            }
        }
    }
}

/// Ce que dit le canal d'une personne qui quitte le serveur.
fn gone_text(name: &str, reason: &str) -> String {
    let why = i18n::td(reason);
    if reason.starts_with("expulsé par ") || reason.starts_with("banni par ") {
        tf!("{} a été {}", name, why)
    } else {
        tf!("{} est parti ({})", name, why)
    }
}

/// Onglets de discussion, identiques à ceux du client web.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ChatTab {
    Channel(ChannelId),
    Server,
    Dm(ClientId),
}

enum ImgState {
    Loading,
    Ready(Box<pictures::Picture>),
    Failed,
}

enum Purpose {
    Image(String),
    Open,
    /// Image d'un serveur, rangée dans le cache des icônes.
    Icon,
    /// Lire cette vidéo dans le fil de discussion.
    Play,
    Save,
}

struct Transfer {
    name: String,
    done: u64,
    total: u64,
    upload: bool,
}

enum Dialog {
    None,
    /// Nom d'un dossier de serveurs.
    RenameFolder {
        id: u32,
        name: String,
    },
    PrivilegeKey(String),
    CreateChannel {
        parent: Option<ChannelId>,
        name: String,
        password: String,
        permanent: bool,
        text_only: bool,
        /// Invisible pour ceux qui n'y sont pas invités.
        private: bool,
        guests: Vec<rights::Person>,
    },
    ChannelPassword {
        channel: ChannelId,
        password: String,
        /// Pour lire le canal sans y entrer.
        read: bool,
    },
    /// Sondage ou évènement à envoyer dans cette conversation.
    NewCard(ChatTarget, cards::Draft),
    /// Changer de pseudo.
    Nickname(String),
    /// Lien vers un message d'un autre serveur.
    OtherServer(zogmate_proto::MessageLink),
    Kick {
        clients: Vec<ClientId>,
        reason: String,
    },
    Ban {
        who: ban::Target,
        reason: String,
        time: ban::Span,
    },
    DeleteChannel(ChannelId),
    /// Le serveur demande un mot de passe.
    ServerPassword(String),
    Rules {
        text: String,
        hash: String,
    },
    AddFriend(String),
    EditFavorite {
        /// Adresse d'origine quand on modifie un favori existant.
        original: Option<String>,
        name: String,
        address: String,
        password: String,
    },
    ConfirmLeave,
    /// Touche pour chuchoter à une personne.
    WhisperKey {
        identity: String,
        name: String,
    },
    Poke {
        client: ClientId,
        message: String,
        /// Voix qui lira le message chez lui (0 = aucune).
        voice: u8,
        /// Ce que fera sa flamme.
        chosen: poke_ui::Chosen,
    },
}

/// Ce que montre la fenêtre : accueil et amis, serveur rejoint, hébergement,
/// ou historique des notifications.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Server,
    Host,
    Notes,
    /// Les canaux d'un autre serveur, sans quitter le mien.
    Glance,
}

struct Toast {
    text: String,
    /// Où elle mène quand on clique dessus.
    go: Option<alerts::Go>,
    /// L'évènement qu'elle annonce.
    alert: Option<alerts::Key>,
    swipe: bubbles::Swipe,
    /// Depuis quand elle est montrée hors de la fenêtre.
    out: Option<Instant>,
    /// Passée pendant que je n'étais pas devant Zogmate : elle revient avec moi.
    missed: bool,
    /// Annonce du volume : la suivante la remplace.
    volume: bool,
    error: bool,
    /// Sparks gagnés, et pourquoi : une pièce, le total, puis chaque raison.
    gains: Vec<(u32, String)>,
    at: Instant,
}

impl Toast {
    /// Le temps de le lire.
    fn life(&self) -> Duration {
        Duration::from_secs(match self {
            // Quelque chose à lire, ou une quête réussie.
            _ if self.error || self.go.is_some() || !self.gains.is_empty() => 8,
            _ => 5,
        })
    }
}

struct App {
    settings: Settings,
    /// Rapport de problème en cours de relecture.
    report: Option<String>,
    controls: Arc<Controls>,
    keys: keys::Keys,
    session: Option<Session>,
    view: Option<ServerView>,
    // Écran de connexion
    form_server: String,
    form_password: String,
    connecting: bool,
    connect_error: Option<plain::Problem>,
    /// Les étapes du premier lancement, tant qu'elles ne sont pas finies.
    welcome: Option<welcome::Welcome>,
    /// Règlement à accepter (texte, empreinte) avant de parler et d'entendre.
    rules_due: Option<(String, String)>,
    /// La fermeture est voulue : on ne la retient plus.
    closing: bool,
    /// On demande s'il faut vraiment fermer, avec du monde connecté.
    close_ask: bool,
    tray: tray::Tray,
    /// Les remerciements sont à l'écran.
    thanks: bool,
    /// Fenêtre trop étroite pour trois colonnes, et panneau de droite rouvert
    /// malgré tout.
    narrow: bool,
    narrow_side: bool,
    /// Le lobby occupe tout l'écran, sans rien autour.
    whole: bool,
    pending_fingerprint: String,
    // Interface principale
    chat_input: String,
    dialog: Dialog,
    dialog_shown: bool,
    toasts: Vec<Toast>,
    /// Ce que les bulles ont annoncé.
    bell: bell::Bell,
    settings_open: bool,
    devices: Option<(Vec<String>, Vec<String>)>,
    images: HashMap<String, ImgState>,
    downloads: HashMap<PathBuf, Purpose>,
    transfers: BTreeMap<u64, Transfer>,
    textures: HashMap<ClientId, (egui::TextureHandle, u64)>,
    /// Images de serveur déjà chargées (identifiant de fichier → texture ;
    /// `None` : fichier absent ou illisible).
    icons: HashMap<String, Option<egui::TextureHandle>>,
    /// Image envoyée depuis les réglages du serveur, à charger pour l'aperçu.
    pending_icon: Option<String>,
    logo: egui::TextureHandle,
    ptt_button: bool,
    scroll_to_bottom: bool,
    follow: follow::Follow,
    chat: chat::ChatUi,
    /// Messages privés gardés sur ce PC.
    keep: keep::Book,
    /// Lancé depuis un lien d'invitation : connexion directe.
    auto_connect: bool,
    /// Identité de cet ordinateur (d'où vient le tag `pseudo#TAG`).
    my_identity: String,
    confirm_leave: bool,
    /// La fenêtre est au premier plan.
    focused: bool,
    ctx: egui::Context,
    /// Carte graphique qui dessine la fenêtre, pour le rapport.
    card: String,
    page: Page,
    /// Serveurs hébergés dans l'application.
    hostings: Vec<host::Hosting>,
    /// Serveur hébergé affiché dans l'onglet « Héberger ».
    host_sel: usize,
    /// Confirmation de suppression du serveur hébergé affiché.
    host_delete: bool,
    host_polled: Instant,
    /// Connexion à lancer dès que ce serveur hébergé (adresse locale) a démarré.
    pending_host_connect: Option<String>,
    open_settings_after_join: bool,
    settings_tab: usize,
    /// Ce qu'on cherche dans les réglages.
    settings_query: String,
    /// Réglages du serveur ou d'un canal, ouverts.
    desk: Option<Box<server_ui::ServerEdit>>,
    room: Option<Box<server_ui::ChannelEdit>>,
    desk_tab: usize,
    /// Le nom de l'application, pour un fond sombre ou clair : le temps de l'accueil.
    wordmark: Option<(bool, egui::TextureHandle)>,
    /// L'aide pour ouvrir ce port sur la box est à l'écran.
    port_help: Option<u16>,
    /// Ce que Windows permet à Zogmate.
    consent: consent::Consent,
    presence: home::Presence,
    trial: Option<trial::Trial>,
    /// La visite guidée en cours.
    tour: Option<tour::Tour>,
    extras: extras::Extras,
    calls: calls::Calls,
    /// Le serveur que je retrouverai en raccrochant.
    aside: Option<Box<aside::Aside>>,
    /// Le serveur que je regarde sans y être.
    looking: Option<glance::Looking>,
    /// Le serveur que je règle sans y être.
    managing: Option<Box<managing::Managing>>,
    /// Les réglages d'un serveur étaient à l'écran à l'image d'avant.
    desk_was: bool,
    /// Adresse d'un serveur que je rejoins, et le canal où j'irai.
    arrive: Option<(String, ChannelId)>,
    /// Dit à la session en cours qu'elle est de côté.
    beside: Arc<AtomicBool>,
    /// Vidéo en cours de lecture dans le tchat.
    video: Option<player::VideoUi>,
    /// Partages d'écran regardés et choix de ce qu'on partage.
    stage: stage::Stage,
    clips: clips::Clips,
    /// La partie de mon canal.
    play: games::Play,
    lobby: lobby::Lobby,
    twitch: twitch::Twitch,
    memory: memory::Memory,
    /// Appairage et synchronisation des appareils du compte.
    account: account_ui::AccountUi,
    updates: update_ui::UpdateUi,
    /// Calibrage du micro, quand il est ouvert.
    calibrate: Option<calibrate::Calibrate>,
    /// Connexion coupée : on revient dès que le serveur répond.
    resume: Option<resume::Resume>,
    /// Mots de passe de canaux donnés ici, pour y revenir.
    channel_passwords: HashMap<ChannelId, String>,
    /// Canal où je viens de frapper, tant que le serveur n'a pas répondu.
    knock: Option<chat::Knock>,
    profile: profile::ProfileUi,
    overlay: overlay::Overlay,
    overlay_ui: overlay::OverlayUi,
    sparks: sparks::Sparks,
    offers: offers::Offers,
    /// Volumes modifiés, pas encore écrits sur le disque.
    unsaved: Option<Instant>,
}

/// Un dessin de l'application, prêt à peindre.
fn drawing(ctx: &egui::Context, name: &str, bytes: &[u8]) -> egui::TextureHandle {
    let img = image::load_from_memory(bytes)
        .map(|i| i.into_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    let size = [img.width() as usize, img.height() as usize];
    let img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    ctx.load_texture(name, img, egui::TextureOptions::LINEAR)
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, invite: Option<String>) -> Self {
        let ctx = &cc.egui_ctx;
        copy::install(ctx);
        theme::install_fonts(ctx);
        let logo = drawing(ctx, "logo", include_bytes!("../../../assets/icon.png"));

        // Deux clics un peu lents, ou une main qui tremble, restent un double clic.
        ctx.options_mut(|o| {
            o.input_options.max_double_click_delay = 0.5;
            o.input_options.max_click_dist = 10.0;
        });
        let settings = Settings::load();
        saver::choose(settings.saver, settings.saver_game);
        memory::limit();
        let waker = ctx.clone();
        saver::watch(move || waker.request_repaint());
        i18n::set(&settings.language);
        theme::apply(ctx, &settings.theme);
        let mut settings = settings;
        marks::purge();
        keep::purge();
        let hostings = host::Hosting::load_all(&settings.nickname);
        // Favori d'un serveur hébergé qui n'existe plus sur ce PC.
        let before = settings.servers.len();
        settings
            .servers
            .retain(|b| !b.hosted || hostings.iter().any(|h| h.local_address() == b.address));
        if settings.servers.len() != before {
            settings.save();
        }
        let controls = Controls::new(settings.mode, settings.vad_db, settings.volume);
        controls.set_sfx_volume(if settings.sounds {
            settings.sound_volume
        } else {
            0.0
        });
        controls.set_quiet(
            settings.quiet_deaf,
            settings.quiet_live,
            settings.quiet_full,
            settings.presence_kept,
        );
        controls.set_effects(settings.game_loudness());
        controls.set_sfx_device(settings.output_device.clone());
        controls.set_voice_volume(settings.voice_volume);
        calibrate::apply_treatment(&controls, &settings);
        controls
            .even_voices
            .store(settings.even_voices, Ordering::Relaxed);
        controls.set_mic_gain(settings.mic_gain);
        let my_identity = net::load_or_create_identity(&net::config_dir())
            .map(|(cert, _)| zogmate_proto::identity_of(&cert))
            .unwrap_or_default();
        zogmate_client::camera::effects::set_places(lobby::behind::open);
        zogmate_client::camera::set_look(&settings.camera_look);
        let overlay = overlay::Overlay::new(controls.clone(), &settings.overlay, &settings.obs);
        let keys = keys::Keys::start(
            controls.clone(),
            overlay.clone(),
            settings.ptt_key,
            cc.egui_ctx.clone(),
        );
        alive::keep(cc);
        let auto_connect = invite.is_some();
        let form_server = invite
            .or_else(|| settings.servers.first().map(|b| b.address.clone()))
            .unwrap_or_default();
        let form_password = settings
            .servers
            .iter()
            .find(|b| b.address == form_server)
            .and_then(|b| b.password.clone())
            .unwrap_or_default();
        // Rien n'a encore servi ici : c'est une première fois.
        let new_here =
            !settings.mic_checked && settings.servers.is_empty() && settings.friends.is_empty();
        let welcome = new_here.then(|| welcome::Welcome::new(auto_connect));
        let tray = tray::Tray::new(cc, controls.clone());
        let mut app = Self {
            report: None,
            settings,
            controls,
            keys,
            session: None,
            view: None,
            form_server,
            form_password,
            connecting: false,
            connect_error: None,
            welcome,
            rules_due: None,
            closing: false,
            close_ask: false,
            tray,
            thanks: false,
            narrow: false,
            narrow_side: false,
            whole: false,
            pending_fingerprint: String::new(),
            chat_input: String::new(),
            dialog: Dialog::None,
            dialog_shown: false,
            toasts: Vec::new(),
            bell: Default::default(),
            settings_open: false,
            devices: None,
            images: HashMap::new(),
            downloads: HashMap::new(),
            transfers: BTreeMap::new(),
            textures: HashMap::new(),
            icons: HashMap::new(),
            pending_icon: None,
            logo,
            ptt_button: false,
            scroll_to_bottom: false,
            chat: Default::default(),
            keep: Default::default(),
            follow: Default::default(),
            auto_connect,
            my_identity,
            confirm_leave: false,
            focused: true,
            ctx: ctx.clone(),
            card: report::card(cc),
            page: Page::Home,
            hostings,
            host_sel: 0,
            host_delete: false,
            host_polled: Instant::now(),
            pending_host_connect: None,
            open_settings_after_join: false,
            settings_tab: prefs::PROFILE,
            settings_query: String::new(),
            desk: None,
            room: None,
            desk_tab: 0,
            wordmark: None,
            port_help: None,
            consent: Default::default(),
            presence: Default::default(),
            trial: None,
            tour: None,
            extras: extras::Extras::default(),
            calls: calls::Calls::default(),
            aside: None,
            looking: None,
            managing: None,
            desk_was: false,
            arrive: None,
            beside: Default::default(),
            video: None,
            lobby: lobby::Lobby::default(),
            stage: Default::default(),
            clips: Default::default(),
            play: Default::default(),
            twitch: Default::default(),
            memory: Default::default(),
            account: Default::default(),
            updates: Default::default(),
            calibrate: None,
            resume: None,
            channel_passwords: HashMap::new(),
            knock: None,
            profile: Default::default(),
            overlay,
            overlay_ui: Default::default(),
            sparks: Default::default(),
            offers: Default::default(),
            unsaved: None,
        };
        app.take_place();
        if report::crashed() {
            app.toast_to(
                tr("Zogmate s'est arrêté tout seul la dernière fois. Pour aider à comprendre pourquoi : Réglages, « Signaler un problème »."),
                true, Go::Settings(prefs::REPORT));
        }
        app
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.show_toast(text.into(), error, None);
    }

    fn show_toast(&mut self, text: String, error: bool, go: Option<Go>) {
        // Les messages du serveur et du réseau arrivent en français.
        let text = i18n::td(&text);
        self.note_toast(&text, error, go.clone());
        // Le même message deux fois de suite ne s'affiche qu'une fois.
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast {
            text,
            go,
            alert: None,
            swipe: Default::default(),
            out: None,
            missed: false,
            volume: false,
            error,
            gains: Vec::new(),
            at: Instant::now(),
        });
    }

    /// Un message qui mène quelque part quand on clique dessus.
    fn toast_to(&mut self, text: impl Into<String>, error: bool, go: Go) {
        self.show_toast(text.into(), error, Some(go));
    }

    fn send(&self, msg: ClientMsg) {
        if let Some(t) = &self.trial {
            t.ask(msg);
            return;
        }
        if let Some(s) = &self.session {
            s.msg(msg);
        }
    }

    fn cmd(&self, cmd: Command) {
        if let Some(s) = &self.session {
            s.send(cmd);
        }
    }

    // -----------------------------------------------------------------------
    // Connexion
    // -----------------------------------------------------------------------

    fn connect(&mut self, ctx: &egui::Context) {
        self.resume = None;
        self.open_session(ctx);
    }

    fn open_session(&mut self, ctx: &egui::Context) {
        // Un lien vers un message s'ouvre comme une adresse : une fois sur le
        // serveur, on va droit au message.
        if let Some(link) = zogmate_proto::find_message_links(self.form_server.trim())
            .into_iter()
            .next()
        {
            self.form_server = link.address;
            self.chat.after_join = Some((link.tag, link.id));
        }
        let server = plain::find_address(&self.form_server);
        self.form_server = server.clone();
        let nick = self.settings.nickname.trim().to_string();
        if server.is_empty() {
            self.connect_error = Some(tr("Indique l'adresse du serveur.").into());
            return;
        }
        if nick.is_empty() {
            self.connect_error = Some(tr("Choisis un pseudo.").into());
            return;
        }
        if plain::broken_code(&server) && !server.contains(':') {
            self.connect_error = Some(plain::incomplete_code());
            return;
        }
        self.settings.save();
        self.connect_error = None;
        // Un serveur hébergé par cette application ne démarre que si on le
        // demande : arrêté, on ouvre sa page pour le démarrer (ou le supprimer).
        let hosted = self.hosted_at(&server).filter(|_| {
            self.settings
                .servers
                .iter()
                .any(|b| b.address == server && b.hosted)
        });
        if let Some(i) = hosted
            && self.hostings[i].running().is_none()
        {
            if self.hostings[i].active() {
                self.pending_host_connect = Some(server);
                self.connecting = true;
            } else {
                self.show_hosting(i);
            }
            return;
        }
        if self.hosted_running(&server).is_some() {
            // Notre propre serveur : son identité est sûre, même réinstallé.
            net::forget_server(&net::config_dir(), &server);
        }
        // Le serveur mis de côté : on y est toujours. Pour un autre, on le quitte.
        if self.aside.as_ref().is_some_and(|a| a.address() == server) {
            return self.step_back();
        }
        if !server.starts_with("appel:") && self.calls.local_address().as_ref() != Some(&server) {
            self.aside = None;
        }
        self.connecting = true;
        // Rien ne part ni ne s'entend avant de savoir s'il y a un règlement.
        self.controls
            .held
            .store(self.resume.is_none(), Ordering::Relaxed);
        // Pendant une coupure, ce qui était affiché reste à l'écran.
        if self.resume.is_none() {
            self.view = None;
        }
        let ctx = ctx.clone();
        let overlay = self.overlay.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            overlay.wake();
            tray::listen();
            ctx.request_repaint();
        });
        self.overlay.forget();
        let overlay = self.overlay.clone();
        let aside: Arc<AtomicBool> = Arc::default();
        self.beside = aside.clone();
        self.controls.on_change(notify.clone());
        self.session = Some(Session::connect(ConnectParams {
            server,
            nickname: nick,
            password: Some(self.form_password.clone()).filter(|p| !p.is_empty()),
            home: net::config_dir(),
            audio: AudioOptions {
                input_device: self.settings.input_device.clone(),
                output_device: self.settings.output_device.clone(),
                test_tone: std::env::var_os("ZOGMATE_TEST_TONE").is_some(),
                null_output: std::env::var_os("ZOGMATE_NO_PLAYBACK").is_some(),
                bitrate: self.settings.bitrate.clamp(8_000, 256_000),
            },
            controls: self.controls.clone(),
            notify,
            follow: Arc::new(move |event| overlay.follow(event, &aside)),
        }));
        self.keys.attach(self.session.as_ref());
    }

    /// Quitte le serveur, avec le son qui le dit. Pour passer d'un serveur à
    /// un autre, `disconnect` suffit : l'arrivée a déjà le sien.
    fn leave_server(&mut self) {
        self.leave_with(Sound::Disconnected);
    }

    fn leave_with(&mut self, sound: Sound) {
        // Une coupure a déjà fait entendre le sien.
        if self.view.is_some() && self.resume.is_none() {
            let call = self.in_call();
            self.controls
                .play_apart(if call { Sound::CallEnd } else { sound });
        }
        self.disconnect();
    }

    fn disconnect(&mut self) {
        if let Some(v) = &self.view {
            self.bell.leave(v);
        }
        // Ce qu'elles montraient était sur ce serveur.
        self.toasts
            .retain(|t| !t.go.as_ref().is_some_and(Go::is_here));
        self.stage.interrupted = None;
        // La session part avec son dernier évènement : personne d'autre ne le dira.
        self.stage.unshare();
        self.stage.missed.clear();
        self.keys.attach(None);
        self.resume = None;
        self.arrive = None;
        self.open_settings_after_join = false;
        self.session = None;
        self.channel_passwords.clear();
        self.knock = None;
        self.rules_due = None;
        self.overlay.forget();
        self.play.leave();
        parlor::leave(&self.ctx);
        self.view = None;
        self.connecting = false;
        self.pending_host_connect = None;
        self.dialog = Dialog::None;
        if self.page == Page::Server {
            self.page = Page::Home;
        }
        self.extras.preview = None;
        self.chat.viewer = None;
        self.chat.big = None;
        self.video = None;
        self.textures.clear();
        self.transfers.clear();
        self.downloads.clear();
    }

    // -----------------------------------------------------------------------
    // Événements
    // -----------------------------------------------------------------------

    fn poll_events(&mut self) {
        let events: Vec<Event> = match &self.session {
            Some(s) => s.events.try_iter().collect(),
            None => return,
        };
        for ev in events {
            self.handle_event(ev);
        }
    }

    fn handle_event(&mut self, ev: Event) {
        match ev {
            Event::Connected {
                fingerprint,
                first_time,
            } => {
                tracing::info!("connecté à un serveur");
                self.pending_fingerprint = fingerprint;
                // Un ami qu'on appelle n'est pas un serveur.
                if first_time && self.call_place().is_none() {
                    self.toast(
                        tr("Nouveau serveur : son identité a été enregistrée."),
                        false,
                    );
                }
            }
            Event::Shorter(name) => {
                if let Some(v) = &mut self.view {
                    v.shorter = Some(name);
                }
            }
            Event::BesideGateway => {
                if let Some(v) = &mut self.view {
                    v.beside_gateway = true;
                }
            }
            Event::Server(msg) => self.handle_server(msg),
            Event::AudioError(e) => {
                tracing::warn!("audio indisponible : {e}");
                if !self.mic_held_back() {
                    self.toast_to(
                        tf!("Audio indisponible : {}", e),
                        true,
                        Go::Settings(prefs::VOICE),
                    )
                }
            }
            Event::Transfer {
                id,
                name,
                done,
                total,
                upload,
            } => {
                self.transfers.insert(
                    id,
                    Transfer {
                        name,
                        done,
                        total,
                        upload,
                    },
                );
            }
            Event::UploadDone { id } => {
                self.transfers.remove(&id);
            }
            // Plus personne n'envoie d'image de profil depuis l'application.
            Event::Deposited {
                kind: Deposit::Avatar,
                ..
            } => {}
            Event::Deposited {
                kind: Deposit::Banner,
                file,
            } => {
                self.ensure_image(&file);
                if let Some(banner) = self.desk_banner() {
                    banner.set_image(file);
                }
            }
            Event::Deposited {
                kind: Deposit::Icon,
                file,
            } => {
                // Copie dans le cache pour l'aperçu, puis dans le brouillon des
                // réglages : l'administrateur enregistre ensuite.
                let cached = icon_path(&file.id);
                if let Some(dir) = cached.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                let source = zogmate_client::net::config_dir()
                    .join("cache")
                    .join("icone-serveur.png");
                let _ = std::fs::copy(source, cached);
                self.desk_icon(&file.id);
                self.pending_icon = Some(file.id);
            }
            Event::DownloadDone { id, file, path } => {
                self.transfers.remove(&id);
                let purpose = self.downloads.remove(&path);
                if matches!(purpose, Some(Purpose::Open | Purpose::Save) | None) {
                    mark_from_internet(&path);
                }
                match purpose {
                    Some(Purpose::Image(fid)) => {
                        let picture = match self.shelve(&file) {
                            Some(source) => pictures::Picture::open(source),
                            None => pictures::Picture::from_file(&path),
                        };
                        let state = match picture {
                            Some(picture) => ImgState::Ready(Box::new(picture)),
                            None => ImgState::Failed,
                        };
                        self.images.insert(fid, state);
                    }
                    Some(Purpose::Icon) => {
                        // Rechargée à la prochaine image affichée.
                        self.icons.retain(|_, texture| texture.is_some());
                    }
                    Some(Purpose::Open) => {
                        if let Err(e) = open::that(&path) {
                            self.toast(tf!("Impossible d'ouvrir {} : {}", file.name, e), true);
                        }
                    }
                    Some(Purpose::Play) => self.start_video(&file, &path),
                    Some(Purpose::Save) | None => {
                        self.toast_to(tf!("« {} » enregistré.", file.name), false, Go::File(path))
                    }
                }
            }
            Event::TransferFailed { id, name, error } => {
                self.transfers.remove(&id);
                for s in self.images.values_mut() {
                    if matches!(s, ImgState::Loading) {
                        *s = ImgState::Failed;
                    }
                }
                self.toast(
                    tf!("Transfert de « {} » impossible : {}", name, error),
                    true,
                );
            }
            Event::ShareStarted => {
                if let Some(v) = &mut self.view {
                    v.sharing = true;
                    self.controls.live.store(true, Ordering::Relaxed);
                }
            }
            Event::ShareStopped { error, lost } => {
                if lost {
                    self.note_interrupted();
                }
                if let Some(v) = &mut self.view {
                    v.sharing = false;
                    self.controls.live.store(false, Ordering::Relaxed);
                }
                self.stage.unshare();
                if let Some(e) = error {
                    tracing::warn!("partage arrêté : {e}");
                    if e.contains(zogmate_client::camera::REFUSED) {
                        self.consent.card = Some(zogmate_client::access::What::Camera);
                    }
                    let e = te(&e);
                    self.controls.play(Sound::ShareStop);
                    self.toast(tf!("Partage d'écran arrêté : {}", e), true);
                }
            }
            Event::ShareChanged(source) => {
                if self
                    .stage
                    .next_sharing
                    .as_ref()
                    .is_some_and(|s| s.source == source)
                {
                    self.stage.sharing = self.stage.next_sharing.take();
                }
            }
            Event::ShareChangeFailed(e) => {
                tracing::warn!("changement de partage : {e}");
                self.stage.next_sharing = None;
                self.toast(tf!("Le partage n'a pas changé : {}", e), true);
            }
            Event::ShareSoundFailed(e) => {
                tracing::warn!("son du partage : {e}");
                if let Some(s) = &mut self.stage.sharing {
                    s.sound = false;
                    s.failed = Some(e.clone());
                }
                self.toast(tf!("Le partage continue sans le son : {}", e), true);
            }
            Event::ShareCameraFailed(e) => {
                tracing::warn!("webcam du partage : {e}");
                if let Some(s) = &mut self.stage.sharing {
                    s.camera = None;
                }
                if e.contains(zogmate_client::camera::REFUSED) {
                    self.consent.card = Some(zogmate_client::access::What::Camera);
                }
                self.toast(tf!("Le partage continue sans la webcam : {}", te(&e)), true);
            }
            Event::ShareHearing(h) => {
                if let Some(s) = &mut self.stage.sharing {
                    s.hearing = Some(h);
                }
            }
            Event::ScreenEnded { sharer } => {
                if let Some(v) = &mut self.view {
                    v.watching.remove(&sharer);
                }
                self.textures.remove(&sharer);
                self.textures.remove(&(sharer | stage::CAMERA));
            }
            Event::Disconnected { reason, lost } => {
                // Un départ voulu ou une expulsion citent des pseudos.
                if lost {
                    tracing::warn!("connexion perdue : {reason}");
                } else {
                    tracing::info!("déconnecté");
                }
                if lost && self.connection_lost(&reason) {
                    return;
                }
                let was_connected = self.view.is_some();
                if !was_connected && !reason.is_empty() {
                    self.controls.play_apart(Sound::Error);
                }
                self.leave_with(match lost {
                    true => Sound::Lost,
                    false if reason.is_empty() => Sound::Disconnected,
                    false => Sound::Kicked,
                });
                if !was_connected && reason.contains("mot de passe incorrect") {
                    // Le texte tapé reste, il suffit de le corriger.
                    self.dialog = Dialog::ServerPassword(self.form_password.clone());
                    motion::kick(&self.ctx, form::refused());
                } else if !reason.is_empty() {
                    self.connect_error = Some(if was_connected {
                        tf!("Déconnecté : {}", i18n::te(reason)).into()
                    } else {
                        plain::connection(&reason, self.form_server.trim())
                    });
                }
            }
        }
    }

    fn handle_server(&mut self, msg: ServerMsg) {
        let Some(msg) = self.handle_chat(msg) else {
            return;
        };
        if let ServerMsg::Welcome {
            protocol,
            server_name,
            rules,
            icon,
            ..
        } = &msg
        {
            let (protocol, icon) = (*protocol, icon.clone());
            self.connecting = false;
            let fingerprint = std::mem::take(&mut self.pending_fingerprint);
            let pw = Some(self.form_password.clone()).filter(|p| !p.is_empty());
            let address = self.form_server.trim().to_string();
            // Un appel direct n'est pas un serveur à retenir.
            let call = self.trial.is_some()
                || address.starts_with("appel:")
                || Some(&address) == self.calls.local_address().as_ref();
            if !call {
                // Revenu seul après une coupure : on ne l'a pas rejoint.
                let joined = self.resume.is_none();
                self.settings
                    .remember_server(&address, server_name, pw, joined);
                self.settings.save();
            }
            if !rules.is_empty() {
                let hash = zogmate_proto::identity_of(rules.as_bytes());
                if self.settings.accepted_rules.get(&fingerprint) != Some(&hash) {
                    self.rules_due = Some((rules.clone(), hash));
                }
            }
            self.chat.forget_fresh();
            // Les numéros des personnes ont changé.
            self.keep = Default::default();
            let Some(mut view) =
                ServerView::new(msg, fingerprint, address.clone(), self.settings.developer)
            else {
                return;
            };
            view.tab = ChatTab::Channel(view.my_channel());
            if !view.motd.is_empty() {
                view.info(view.motd.clone());
            }
            let present: Vec<ClientInfo> = view.clients.values().cloned().collect();
            let before = self.view.replace(view);
            if let Some(v) = &before {
                self.bell.leave(v);
            }
            // Chacun a un nouvel identifiant : les anciennes bulles ne mènent plus nulle part.
            self.toasts
                .retain(|t| !t.go.as_ref().is_some_and(Go::is_here));
            self.set_server_icon(icon);
            self.page = Page::Server;
            for c in &present {
                self.note_friend(c, false);
                self.exchange_keys(c);
                self.restore_volume(c.id, &c.identity);
            }
            // Revenu d'une coupure, ou arrivé.
            let back = self.resume.is_some() && before.is_some();
            self.controls
                .play(if back { Sound::Back } else { Sound::Connected });
            if !self.settings.accept_pokes {
                self.send(ClientMsg::SetPrefs {
                    accept_pokes: false,
                });
            }
            if self.settings.poke_limit.is_some() {
                self.send_poke_limit();
            }
            if let Some(r) = self.resume.take() {
                self.resumed(r, before);
            }
            self.controls
                .no_on_air
                .store(protocol < 22, Ordering::Relaxed);
            // Applique l'état micro/son déjà choisi.
            self.sync_state();
            return;
        }
        match msg {
            ServerMsg::Profiles(list) => {
                if let Some(v) = &mut self.view {
                    v.learn_profiles(list);
                }
                return;
            }
            ServerMsg::Presence {
                client,
                connected,
                idle,
            } => {
                if let Some(v) = &mut self.view {
                    let presence = profile::Presence::new(connected, idle);
                    v.presence.insert(client, presence);
                }
                return;
            }
            ServerMsg::ChannelAbout { channel, about } => {
                if let Some(v) = &mut self.view {
                    v.abouts.insert(channel, about);
                }
                return;
            }
            // Le serveur a fini de se décrire, profils compris : c'est le moment
            // d'envoyer le mien.
            ServerMsg::Described { .. } => {
                let Some(v) = &mut self.view else { return };
                let protocol = v.protocol;
                if !std::mem::replace(&mut v.described, true) {
                    self.open_kept(protocol);
                    self.send_profile();
                    self.send_look();
                    self.send_proof();
                    self.send_twitch();
                    self.arrived();
                    if std::mem::take(&mut self.open_settings_after_join) {
                        self.open_own_desk();
                    }
                }
                return;
            }
            ServerMsg::ClientJoined(ref c) => {
                self.restore_volume(c.id, &c.identity);
                self.announce_kept(c);
            }
            ServerMsg::KeepPrivate { from, days, forget } => {
                self.heard_kept(from, days, &forget);
                return;
            }
            _ => {}
        }
        let Some(v) = &mut self.view else { return };
        let mut toast: Option<(String, bool, Option<Go>)> = None;
        let mut new_files: Vec<FileInfo> = Vec::new();
        // Ce qui arrive, à annoncer à l'écran ; ce qui n'est plus vrai.
        let mut alerts: Vec<Alert> = Vec::new();
        let mut stale: Option<alerts::Key> = None;
        // On m'a tagué : la fenêtre se signale si on est ailleurs.
        let mut mention = false;
        let mut seen: Option<ClientInfo> = None;
        let mut new_friend: Option<ClientInfo> = None;
        let mut answer: Option<ClientId> = None;
        let mut server_settings: Option<ServerSettings> = None;
        let mut new_icon: Option<Option<FileInfo>> = None;
        let mut poke = None;
        // Canal lu d'un double clic : y être suffit, l'onglet se referme.
        let mut close_reading = false;
        let mut renamed: Option<String> = None;
        let mut join_voices = false;
        let mut reaches = None;
        let controls = &self.controls;
        let focused = self.focused;
        let friends = &self.settings.friends;
        match msg {
            ServerMsg::Games(_)
            | ServerMsg::Table(_)
            | ServerMsg::Poker(..)
            | ServerMsg::Inked { .. }
            | ServerMsg::Said(_)
            | ServerMsg::Cheered { .. }
            | ServerMsg::Thrown { .. }
            | ServerMsg::Steps(_)
            | ServerMsg::Recess(_)
            | ServerMsg::Room(_)
            | ServerMsg::Winners(_)
            | ServerMsg::Wager(_)
            | ServerMsg::Stands(_) => self.hear_game(msg),
            ServerMsg::Welcome { .. } | ServerMsg::Pong { .. } => {}
            // Traités par `handle_chat`.
            ServerMsg::MessageEdited { .. }
            | ServerMsg::Edited { .. }
            | ServerMsg::Pins { .. }
            | ServerMsg::Extras { .. }
            | ServerMsg::Activity { .. }
            | ServerMsg::ReadEnded { .. }
            | ServerMsg::Found { .. } => {}
            // Traités plus haut.
            ServerMsg::KeepPrivate { .. }
            | ServerMsg::Profiles(_)
            | ServerMsg::Presence { .. }
            | ServerMsg::ChannelAbout { .. }
            | ServerMsg::Described { .. }
            | ServerMsg::Glance(_)
            | ServerMsg::Retired1
            | ServerMsg::WhisperTo { .. }
            | ServerMsg::WhisperAway { .. } => {}
            ServerMsg::CustomRoles(roles) => v.custom_roles = roles,
            ServerMsg::RoleKeys(keys) => v.role_keys.extend(keys),
            ServerMsg::Viewers { sharer, viewers } => {
                v.viewers.insert(sharer, viewers);
            }
            ServerMsg::ChannelRules(list) => {
                v.channel_rules = list.into_iter().map(|r| (r.channel, r)).collect();
            }
            ServerMsg::ChannelSilences(list) => {
                v.silences = list.into_iter().map(|s| (s.channel, s)).collect();
            }
            ServerMsg::RoleRights(list) => v.role_rights = list.into_iter().collect(),
            ServerMsg::ChannelAccesses(list) => {
                v.accesses = list.into_iter().map(|a| (a.channel, a.access)).collect();
            }
            ServerMsg::Muzzled(list) => {
                let before = v.muzzled.contains(&v.me);
                v.muzzled = list.into_iter().collect();
                match (before, v.muzzled.contains(&v.me)) {
                    (false, true) => {
                        controls.play(Sound::MicBlocked);
                        let text = tr("Un modérateur a bloqué ton micro.");
                        alerts.push(Alert::new(Sound::MicBlocked, 0u64, text.into()).to(Go::Chat));
                        stale = Some((Sound::MicFreed, 0));
                    }
                    (true, false) => {
                        controls.play(Sound::MicFreed);
                        let text = tr("Un modérateur a débloqué ton micro.");
                        alerts.push(Alert::new(Sound::MicFreed, 0u64, text.into()).to(Go::Chat));
                        stale = Some((Sound::MicBlocked, 0));
                    }
                    _ => {}
                }
            }
            ServerMsg::Staff(list) => v.staff = Some(list),
            ServerMsg::BotIdentities(list) => v.bot_ids = list.into_iter().collect(),
            ServerMsg::Bots(list) => v.bots = Some(list),
            ServerMsg::BotToken { identity, token } => v.bot_token = Some((identity, token)),
            ServerMsg::RoleIcons(list) => {
                v.role_icons = list.into_iter().collect();
                v.looks.get_or_insert_default();
            }
            ServerMsg::VoicedShares(list) => {
                let now: HashSet<ClientId> = list.into_iter().collect();
                let mine = v.my_channel();
                let before = v.voiced.replace(now.clone());
                if before.is_none() && self.settings.share_voices {
                    join_voices = true;
                }
                let new = now
                    .iter()
                    .filter(|id| !before.iter().any(|b| b.contains(id)));
                let names: Vec<String> = new
                    .filter_map(|id| v.clients.get(id))
                    .filter(|c| c.sharing && c.channel == mine && c.id != v.me)
                    .filter(|c| v.reach_of(c.id) != Some(zogmate_proto::Reach::Channel))
                    .map(|c| c.nickname.clone())
                    .collect();
                for name in names {
                    v.info(tf!("Le partage de {} fait aussi entendre les voix de ce canal à ceux qui le regardent d'ailleurs", name));
                }
            }
            ServerMsg::ShareReaches { open, narrow } => {
                reaches = Some(reach::Reaches::new(open, narrow));
            }
            ServerMsg::Twitch(list) => {
                let all = v.twitch.get_or_insert_default();
                for l in list {
                    if l.channel.is_empty() {
                        all.remove(&l.identity);
                    } else {
                        all.insert(l.identity, l.channel);
                    }
                }
            }
            ServerMsg::TwitchLive(list) => {
                let first = v.twitch.is_none();
                v.twitch.get_or_insert_default();
                let before = std::mem::replace(&mut v.twitch_live, list);
                let started: Vec<(ClientId, String)> = v
                    .clients
                    .values()
                    .filter(|c| {
                        c.channel == v.my_channel() && c.id != v.me && v.on_twitch(&c.identity)
                    })
                    .filter(|c| !before.iter().any(|b| v.twitch_of(&c.identity) == Some(b)))
                    .map(|c| (c.id, c.nickname.clone()))
                    .collect();
                if !first && !started.is_empty() {
                    controls.play(Sound::Live);
                    for (id, name) in started {
                        let text = tf!("{} est en direct sur Twitch", name);
                        alerts.push(Alert::new(Sound::Live, id, text).to(Go::Twitch(id)));
                        v.info(tf!("{} est en direct sur Twitch : clique sur « TWITCH » à côté de son nom pour regarder", name));
                    }
                }
            }
            ServerMsg::Looks(list) => {
                let all = v.looks.get_or_insert_default();
                for l in list {
                    if l.is_empty() {
                        all.remove(&l.identity);
                    } else {
                        all.insert(l.identity.clone(), l);
                    }
                }
            }
            ServerMsg::Skins(list) => {
                for (identity, skin) in list {
                    v.wear(identity, skin);
                }
            }
            ServerMsg::Receipts(list) => {
                for proof in list {
                    v.prove(proof);
                }
            }
            ServerMsg::Shapes(list) => {
                for (identity, shape) in list {
                    if shape == 0 {
                        v.shapes.remove(&identity);
                    } else {
                        v.shapes.insert(identity, shape);
                    }
                }
            }
            ServerMsg::Places(list) => v.places = Some(list.into_iter().collect()),
            ServerMsg::LockedPlaces(list) => v.locked_places = Some(list.into_iter().collect()),
            ServerMsg::ScreenSizes(list) => {
                // Une nouvelle taille pour tous remplace celle que j'avais prise.
                let mine = v.my_channel();
                let against = self.settings.screen_against;
                if list.iter().any(|(id, s)| *id == mine && *s != against) {
                    self.settings.screen_against = 0;
                }
                v.screen_sizes.get_or_insert_default().extend(list);
            }
            ServerMsg::ScreenEnded { sharer } => {
                // La fin des images arrive parfois avant : on n'attend pas de le
                // trouver parmi les partages regardés.
                v.watching.remove(&sharer);
                toast = Some((v.ended_text(sharer).into(), false, Some(Go::Chat)));
                self.textures.remove(&sharer);
                self.textures.remove(&(sharer | stage::CAMERA));
            }
            ServerMsg::Afk { minutes, channel } => v.afk = (minutes, channel),
            ServerMsg::IdleKick(minutes) => v.idle_kick = Some(minutes),
            ServerMsg::OpenAlias(name) => v.open_alias = name,
            ServerMsg::Alias(alias) => v.alias = Some(alias),
            ServerMsg::PokeLimit(limit) => v.poke_limit = Some(limit),
            ServerMsg::ChannelGuards(list) => v.guards = Some(list.into_iter().collect()),
            ServerMsg::EntryPowers(list) => v.entry_powers = list.into_iter().collect(),
            ServerMsg::NoWhispers(list) => v.no_whispers = Some(list.into_iter().collect()),
            ServerMsg::ShareNoWhispers(list) => {
                v.share_no_whispers = Some(list.into_iter().collect());
            }
            ServerMsg::HiddenChannels(list) => v.hidden = Some(list.into_iter().collect()),
            ServerMsg::Asleep(list) => v.asleep = list.into_iter().collect(),
            ServerMsg::Rejected { reason } => toast = Some((reason, true, None)),
            ServerMsg::ChannelCreated(c) | ServerMsg::ChannelUpdated(c) => {
                v.channels.insert(c.id, c);
            }
            ServerMsg::ChannelDeleted { id } => {
                v.channels.remove(&id);
                v.activity.remove(&id);
                v.abouts.remove(&id);
                v.forget(id);
            }
            ServerMsg::ClientJoined(c) => {
                let friend = friends.iter().any(|f| f.identity == c.identity);
                let here = c.channel == v.my_channel() && !v.is_bot(&c);
                if here {
                    controls.play(Sound::Join);
                    let text = tf!("{} a rejoint le canal", c.nickname);
                    let go = Go::Person(c.id);
                    alerts.push(Alert::new(Sound::Join, c.id, text).to(go));
                }
                if friend {
                    seen = Some(c.clone());
                }
                v.resume_dm(c.id, &c.identity);
                motion::kick(&self.ctx, tree::arrival(c.id));
                v.clients.insert(c.id, c);
            }
            ServerMsg::ClientLeft { id, reason } => {
                self.keep.left(id);
                v.callers.remove(&id);
                v.role_keys.remove(&id);
                v.listening.remove(&id);
                v.picked.remove(&id);
                if let Some(c) = v.clients.remove(&id) {
                    tree::note_gone(&self.ctx, c.clone());
                    if v.watching.contains(&id) && v.unseen_share(id).is_none() {
                        let who = (c.identity.clone(), Instant::now());
                        self.stage.missed.push(who);
                    }
                    stale = Some((Sound::ShareStart, id.into()));
                    if c.channel == v.my_channel() && !v.is_bot(&c) {
                        controls.play(Sound::Leave);
                        let text = tf!("{} a quitté le canal", c.nickname);
                        alerts.push(Alert::new(Sound::Leave, id, text));
                        v.info(gone_text(&c.nickname, &reason));
                    }
                    if let Some(dm) = v.dms.get_mut(&id) {
                        dm.lines
                            .push(Line::Info(tf!("{} s'est déconnecté", c.nickname)));
                    }
                }
                // Montré à tout le serveur, son partage se regarde sans le voir.
                if v.unseen_share(id).is_none() {
                    v.watching.remove(&id);
                }
                v.viewers.remove(&id);
                v.presence.remove(&id);
                v.friend_requests.retain(|r| *r != id);
                v.sent_requests.remove(&id);
            }
            ServerMsg::ClientMoved { id, channel } => {
                let mine = v.my_channel();
                let name = v.nick(id);
                let by = v.moved_by.take().filter(|(who, _)| *who == id);
                let by = by.map(|(_, by)| by);
                let bot = v.clients.get(&id).is_some_and(|c| v.is_bot(c));
                if let Some(c) = v.clients.get_mut(&id) {
                    let old = c.channel;
                    tree::note_gone(&self.ctx, c.clone());
                    motion::kick(&self.ctx, tree::arrival(id));
                    c.channel = channel;
                    if id == v.me {
                        self.knock.take_if(|k| k.channel == channel);
                        // Nouveau canal : l'historique arrive juste après, sauf
                        // si un onglet le lisait déjà.
                        if !v.opened.contains(&old) {
                            v.logs.remove(&old);
                            v.pins.remove(&Some(old));
                        }
                        v.activity.remove(&channel);
                        v.unlocked.insert(channel);
                        v.logs.entry(channel).or_default().unread = 0;
                        if matches!(v.tab, ChatTab::Channel(_)) {
                            v.tab = ChatTab::Channel(channel);
                        }
                        close_reading = self.chat.opened_by_double_click(channel);
                        if close_reading {
                            v.opened.retain(|c| *c != channel);
                        }
                        v.moved_at = Some(Instant::now());
                        self.scroll_to_bottom = true;
                        controls.play(Sound::Moved);
                    } else if bot {
                        // Il n'est montré dans aucun canal : rien à annoncer.
                    } else if channel == mine {
                        controls.play(Sound::Join);
                        let text = match by.as_deref() {
                            None => tf!("{} a rejoint le canal", name),
                            Some("") => tf!("{} a été déplacé ici", name),
                            Some(by) => tf!("{} a été déplacé ici par {}", name, by),
                        };
                        alerts.push(Alert::new(Sound::Join, id, text.clone()).to(Go::Person(id)));
                        v.info(text);
                    } else if old == mine {
                        controls.play(Sound::Leave);
                        let to = v.channels.get(&channel).map(|c| c.name.clone());
                        let to = to.unwrap_or_default();
                        let text = match by.as_deref() {
                            None => tf!("{} a quitté le canal", name),
                            Some("") => tf!("{} a été déplacé vers « {} »", name, to),
                            Some(by) => {
                                tf!("{} a été déplacé vers « {} » par {}", name, to, by)
                            }
                        };
                        alerts.push(Alert::new(Sound::Leave, id, text.clone()).to(Go::Person(id)));
                        v.info(text);
                    }
                }
            }
            ServerMsg::MovedBy { client, from, by } => {
                if client == v.me {
                    let name = |id| v.channels.get(&id).map(|c| c.name.clone());
                    let to = name(v.my_channel()).unwrap_or_default();
                    let text = match name(from) {
                        Some(from) => tf!("{} t'a déplacé de « {} » vers « {} »", by, from, to),
                        None => tf!("{} t'a déplacé vers « {} »", by, to),
                    };
                    v.info(text.clone());
                    toast = Some((text, false, Some(Go::Chat)));
                } else {
                    v.moved_by = Some((client, by));
                }
            }
            ServerMsg::MuzzledBy { client, by, on } => {
                let name = v.nick(client);
                v.info(match (on, by.as_str()) {
                    (true, "") => tf!("{} a été rendu muet", name),
                    (true, by) => tf!("{} a été rendu muet par {}", name, by),
                    (false, "") => tf!("{} a retrouvé la parole", name),
                    (false, by) => tf!("{} a rendu la parole à {}", by, name),
                });
            }
            ServerMsg::ClientState {
                id,
                muted,
                deafened,
            } => {
                if let Some(c) = v.clients.get_mut(&id) {
                    c.muted = muted;
                    c.deafened = deafened;
                }
            }
            ServerMsg::ClientUpdated(c) => {
                let was_sharing = v.clients.get(&c.id).is_some_and(|o| o.sharing);
                let old_name = v
                    .clients
                    .get(&c.id)
                    .map(|o| o.nickname.clone())
                    .filter(|n| *n != c.nickname);
                if let Some(old) = old_name {
                    if c.id == v.me {
                        renamed = Some(c.nickname.clone());
                    }
                    if c.channel == v.my_channel() {
                        v.info(tf!("{} s'appelle maintenant {}", old, c.nickname));
                    }
                    if let Some(dm) = v.dms.get_mut(&c.id) {
                        dm.name = c.nickname.clone();
                    }
                }
                if !c.sharing {
                    if was_sharing && c.channel == v.my_channel() && c.id != v.me {
                        controls.play(Sound::ShareStop);
                        let text = tf!("{} ne partage plus son écran", c.nickname);
                        let go = Go::Person(c.id);
                        alerts.push(Alert::new(Sound::ShareStop, c.id, text).to(go));
                    }
                    stale = Some((Sound::ShareStart, c.id.into()));
                    v.watching.remove(&c.id);
                    v.viewers.remove(&c.id);
                } else if c.channel == v.my_channel() && c.id != v.me && !was_sharing {
                    controls.play(Sound::ShareStart);
                    let text = tf!("{} partage son écran", c.nickname);
                    alerts.push(Alert::new(Sound::ShareStart, c.id, text).to(Go::Screen(c.id)));
                    v.info(tf!("{} partage son écran : clique sur « ÉCRAN » à côté de son nom pour regarder", c.nickname));
                    let reach = v.reach_of(c.id);
                    if reach == Some(zogmate_proto::Reach::Server) && v.is_closed(c.channel) {
                        v.info(reach::opened_text(&c.nickname));
                    }
                    if reach != Some(zogmate_proto::Reach::Channel)
                        && v.voiced.as_ref().is_some_and(|s| s.contains(&c.id))
                    {
                        v.info(tf!("Le partage de {} fait aussi entendre les voix de ce canal à ceux qui le regardent d'ailleurs", c.nickname));
                    }
                }
                v.clients.insert(c.id, c);
            }
            ServerMsg::Permissions(p) => v.perms = p,
            ServerMsg::History { channel, messages } => {
                let mine = channel == v.my_channel();
                if !mine && !v.opened.contains(&channel) {
                    // Première lecture d'un canal protégé : le mot de passe est bon.
                    v.opened.push(channel);
                    v.tab = ChatTab::Channel(channel);
                }
                v.unlocked.insert(channel);
                self.knock.take_if(|k| k.channel == channel);
                let motd = v.motd.clone();
                let log = v.logs.entry(channel).or_default();
                let keep_motd = mine
                    && log.lines.len() == 1
                    && matches!(&log.lines[0], Line::Info(t) if *t == motd);
                if !keep_motd {
                    log.lines.clear();
                }
                let more = v.can_search && !messages.is_empty();
                v.older.insert(Some(channel), history::Older::new(more));
                for m in messages {
                    if let Some(f) = &m.file {
                        new_files.push(f.clone());
                        if v.marks.get(&m.id).is_some_and(|k| k.is_ephemeral()) {
                            marks::note_file(f);
                        }
                    }
                    log.lines.push(Line::Msg(m));
                }
                if v.tab == ChatTab::Channel(channel) {
                    self.scroll_to_bottom = true;
                }
            }
            ServerMsg::Older {
                channel,
                messages,
                more,
            } => {
                new_files.extend(messages.iter().filter_map(|m| m.file.clone()));
                history::note_ephemeral(v, &messages);
                v.add_older(channel, messages, more);
                let place = channel.map_or(ChatTab::Server, ChatTab::Channel);
                self.chat.grown = v.tab == place;
            }
            ServerMsg::SearchResults {
                text,
                messages,
                more,
            } => {
                self.found(&text, messages, more);
                return;
            }
            ServerMsg::Chat(m) => {
                if let Some(f) = &m.file {
                    new_files.push(f.clone());
                    if v.marks.get(&m.id).is_some_and(|k| k.is_ephemeral()) {
                        marks::note_file(f);
                    }
                }
                motion::kick(&self.ctx, chat::arrival(m.id));
                let mine = m.from == v.me;
                if matches!(m.target, ChatTarget::Channel(c) if c == v.my_channel()) {
                    self.lobby.say(m.from, &m.text, m.id);
                }
                // Tagué : un son à part, même si le message est sous mes yeux.
                let tagged = !mine && v.mentions_me(&m.text);
                if tagged {
                    let (tab, place) = match &m.target {
                        ChatTarget::Channel(c) => {
                            let place = tf!("« {} »", v.channel_name(*c));
                            (ChatTab::Channel(*c), Some(place))
                        }
                        ChatTarget::Server => (ChatTab::Server, Some(tr("Global").to_string())),
                        ChatTarget::Client(_) => (ChatTab::Dm(m.from), None),
                    };
                    // En privé, c'est l'alerte du message privé.
                    if let Some(place) = place.filter(|_| v.tab != tab || !self.chat.on_screen) {
                        let text = tf!("{} t'a tagué dans {}", m.from_name, place);
                        let go = Go::Talk(tab, m.id);
                        alerts.push(Alert::new(Sound::Mention, m.id, text).to(go));
                    }
                    mention = true;
                    // « Ne pas déranger » : pas de son venu d'ailleurs.
                    let mine = v.my_channel();
                    if tab == ChatTab::Channel(mine) || !v.quiet(mine) {
                        controls.play(Sound::Mention);
                    }
                }
                if !mine {
                    alerts.extend(message_alert(v, &m, tagged, self.chat.on_screen));
                }
                match m.target.clone() {
                    ChatTarget::Channel(channel) => {
                        // Dans le canal : un son seulement si on regarde ailleurs.
                        let shown = v.tab == ChatTab::Channel(channel);
                        if !mine && !tagged && (!focused || !shown) {
                            controls.play(Sound::Message);
                        }
                        let log = v.logs.entry(channel).or_default();
                        if !mine && !(shown && self.chat.looking) {
                            log.unread += 1;
                            self.chat.note_fresh(m.id);
                        }
                        log.lines.push(Line::Msg(m))
                    }
                    ChatTarget::Server => {
                        let shown = v.tab == ChatTab::Server;
                        if !mine && !tagged && (!focused || !shown) {
                            controls.play(Sound::Message);
                        }
                        if !mine && !(shown && self.chat.looking) {
                            v.server_unread += 1;
                            self.chat.note_fresh(m.id);
                        }
                        v.server_log.push(Line::Msg(m))
                    }
                    ChatTarget::Client(to) => {
                        let other = if mine { to } else { m.from };
                        let unseen = !mine && !v.clients.contains_key(&other);
                        if unseen {
                            // Il est dans un canal privé : seul son message le nomme.
                            v.resume_dm(other, &m.from_identity);
                            if v.callers.insert(other) {
                                self.keep.recall(other, &m.from_identity);
                            }
                        }
                        let name = if unseen {
                            m.from_name.clone()
                        } else {
                            v.nick(other)
                        };
                        let shown = v.tab == ChatTab::Dm(other);
                        let unread = !mine && !(shown && self.chat.looking);
                        if !mine && !tagged {
                            controls.play(Sound::Private);
                        }
                        let identity = v
                            .clients
                            .get(&other)
                            .map(|c| c.identity.clone())
                            .or_else(|| unseen.then(|| m.from_identity.clone()))
                            .or_else(|| v.dms.get(&other).map(|dm| dm.identity.clone()))
                            .unwrap_or_default();
                        let kept = v.marks.get(&m.id).map(|k| k.marks()).unwrap_or_default();
                        if !v.dms.contains_key(&other) {
                            self.keep.restore(v, other, &identity);
                        }
                        self.keep.set_closed(&identity, false);
                        if other != v.me {
                            self.keep.save(other, &identity, mine, &m, kept);
                        }
                        let dm = v.dms.entry(other).or_default();
                        dm.name = name;
                        dm.identity = identity;
                        if unread {
                            dm.unread += 1;
                            self.chat.note_fresh(m.id);
                        }
                        dm.lines.push(Line::Msg(m));
                    }
                }
            }
            ServerMsg::Bans(b) => v.bans = Some(b),
            ServerMsg::ChannelBans { channel, bans } => {
                v.channel_bans.insert(channel, bans);
            }
            ServerMsg::Notice { message } => toast = Some((message, false, None)),
            ServerMsg::Error { message } if message == zogmate_proto::WRONG_CHANNEL_PASSWORD => {
                self.refused_password();
                return;
            }
            ServerMsg::Error { message } => {
                controls.play(Sound::Error);
                toast = Some((capitalize(&i18n::td(&message)), true, None));
            }
            ServerMsg::ServerInfo {
                name,
                motd,
                roles,
                icon,
            } => {
                v.name = name;
                v.motd = motd;
                v.roles = roles;
                new_icon = Some(icon);
            }
            ServerMsg::Settings(s) => server_settings = Some(s),
            ServerMsg::OpenChannels { ids } => {
                v.open_channels = ids.into_iter().collect();
            }
            ServerMsg::Listening { client, channel } => {
                match channel {
                    Some(ch) => v.listening.insert(client, ch),
                    None => v.listening.remove(&client),
                };
            }
            ServerMsg::Reactions { id, reactions } => {
                if reactions.is_empty() {
                    v.reactions.remove(&id);
                } else {
                    // Celle qui change sous mes yeux rebondit ; celles qui
                    // viennent avec un message ancien n'ont rien de nouveau.
                    let drawn = self.chat.heights.drawn(id);
                    let old = v.reactions.get(&id).map_or(&[][..], |l| l);
                    for r in reactions.iter().filter(|_| drawn) {
                        let before = old.iter().find(|o| o.emoji == r.emoji);
                        if before.map(|o| o.by.len()) != Some(r.by.len()) {
                            motion::kick(&self.ctx, emoji::reacted(id, &r.emoji));
                        }
                    }
                    v.reactions.insert(id, reactions);
                }
            }
            ServerMsg::MessageDeleted { id } => {
                self.drop_message(id);
                return;
            }
            ServerMsg::Marked(list) => v.learn_marks(list),
            ServerMsg::Cards(list) => v.cards.extend(list),
            ServerMsg::Mentioned {
                id,
                channel,
                from_name,
            } => {
                v.activity.insert(channel);
                let place = tf!("« {} »", v.channel_name(channel));
                let text = tf!("{} t'a tagué dans {}", from_name, place);
                if !v.quiet(v.my_channel()) {
                    controls.play(Sound::Mention);
                }
                let go = Go::Talk(ChatTab::Channel(channel), id);
                alerts.push(Alert::new(Sound::Mention, id, text).to(go));
                mention = true;
            }
            ServerMsg::Poke {
                from,
                message,
                voice,
            } => {
                if let Some(c) = v.clients.get(&from)
                    && !controls.blocked(from).pokes
                {
                    let due = (from, c.nickname.clone(), message, voice);
                    // Un serveur plus ancien n'envoie pas `Poked`.
                    if v.protocol < 32 {
                        self.lobby.poke(v.me, 0);
                        poke = Some((due, 0));
                    } else {
                        v.poke_due = Some(due);
                    }
                }
            }
            ServerMsg::Poked {
                client,
                from,
                style,
            } => {
                let shown = v.poke_style(from, style);
                if client != v.me || !controls.blocked(from).pokes {
                    self.lobby.poke(client, shown);
                }
                if client == v.me {
                    poke = v.poke_due.take().map(|due| (due, shown));
                }
            }
            ServerMsg::FriendRequest { from, rendezvous } => {
                v.friend_keys.insert(from, rendezvous);
                if let Some(c) = v.clients.get(&from) {
                    if friends.iter().any(|f| f.identity == c.identity) {
                        // Déjà ami de notre côté : on confirme sans redemander.
                        answer = Some(from);
                        seen = Some(c.clone());
                    } else if !v.friend_requests.contains(&from) {
                        v.friend_requests.push(from);
                        controls.play(Sound::Request);
                        let text = tf!(
                            "{}#{} veut t'ajouter en ami : réponds dans la liste d'amis (accueil).",
                            c.nickname,
                            zogmate_proto::tag_of(&c.identity)
                        );
                        alerts.push(Alert::new(Sound::Request, from, text).to(Go::Friends));
                    }
                }
            }
            ServerMsg::FriendAnswer {
                from,
                accept,
                rendezvous,
            } => {
                v.friend_keys.insert(from, rendezvous);
                // On ignore les réponses à des demandes qu'on n'a pas envoyées.
                if v.silent_requests.remove(&from) {
                    v.sent_requests.remove(&from);
                    if accept && let Some(c) = v.clients.get(&from) {
                        new_friend = Some(c.clone());
                    }
                } else if v.sent_requests.remove(&from)
                    && let Some(c) = v.clients.get(&from)
                {
                    if accept {
                        controls.play(Sound::Accepted);
                        let text = tf!("{} a accepté ta demande d'ami.", c.nickname);
                        alerts.push(Alert::new(Sound::Accepted, from, text).to(Go::Person(from)));
                        new_friend = Some(c.clone());
                    } else {
                        let text = tf!("{} a refusé ta demande d'ami.", c.nickname);
                        toast = Some((text, false, Some(Go::Person(from))));
                    }
                }
            }
        }
        // Remonter la conversation charge d'anciens messages : ils restent
        // tant qu'on n'est pas redescendu.
        let up = !self.follow.on();
        if let Some(v) = &mut self.view {
            let reading = up.then_some(v.tab);
            v.trim(reading);
        }
        if let Some(c) = seen {
            self.note_friend(&c, false);
            self.exchange_keys(&c);
        }
        if let Some(c) = new_friend {
            self.note_friend(&c, true);
        }
        if let Some(client) = answer {
            self.send(ClientMsg::FriendAnswer {
                client,
                accept: true,
                rendezvous: self.settings.rendezvous.clone(),
            });
        }
        if let Some(s) = server_settings {
            self.show_server_desk(s);
        }
        if close_reading && let Some(channel) = self.view.as_ref().map(|v| v.my_channel()) {
            self.send(ClientMsg::ReadChannel {
                channel,
                open: false,
                password: None,
            });
        }
        if let Some(now) = reaches {
            self.reaches_changed(now);
        }
        if join_voices {
            self.send(ClientMsg::ShareVoices(true));
        }
        if let Some(name) = renamed {
            self.settings.nickname = name;
            self.settings.save();
        }
        if let Some(icon) = new_icon {
            self.set_server_icon(icon);
        }
        if let Some(((who, name, message, voice), style)) = poke {
            self.receive_poke(Some(who), name, message, voice, style);
        }
        if let Some((t, e, go)) = toast {
            self.show_toast(t, e, go);
        }
        if mention && !focused {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
        }
        if let Some(key) = stale {
            self.drop_alerts(|k| k == key);
        }
        for a in alerts {
            self.alert(a);
        }
        self.tell_carriers();
        // Gardée aussi longtemps que son message : le serveur, lui, l'effacera.
        for f in &new_files {
            if self.keep.holds(&f.id) {
                self.ensure_image(f);
            }
        }
        if self.settings.shows_images() {
            for f in new_files {
                if f.is_image() && f.size <= AUTO_IMAGE_MAX {
                    self.ensure_image(&f);
                }
            }
        }
    }

    /// Retient l'image du serveur courant (pour la barre des favoris) et la
    /// télécharge si elle n'est pas encore dans le cache.
    fn set_server_icon(&mut self, icon: Option<FileInfo>) {
        let Some(address) = self.view.as_ref().map(|v| v.address.clone()) else {
            return;
        };
        let id = icon.as_ref().map(|f| f.id.clone());
        if self.settings.set_icon(&address, id) {
            self.settings.save();
        }
        let Some(file) = icon else { return };
        let dest = icon_path(&file.id);
        if dest.exists() || self.downloads.contains_key(&dest) {
            return;
        }
        if let Some(dir) = dest.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        self.downloads.insert(dest.clone(), Purpose::Icon);
        self.cmd(Command::Download { file, dest });
    }

    /// Charge les images des serveurs favoris qui ne le sont pas encore.
    fn load_icons(&mut self, ctx: &egui::Context) {
        let wanted: Vec<String> = self
            .settings
            .servers
            .iter()
            .filter_map(|b| b.icon.clone())
            .chain(self.pending_icon.take())
            .filter(|id| !self.icons.contains_key(id))
            .collect();
        for id in wanted {
            let texture = std::fs::read(icon_path(&id))
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|img| {
                    let img = img
                        .resize_to_fill(96, 96, image::imageops::FilterType::Triangle)
                        .to_rgba8();
                    let pixels = egui::ColorImage::from_rgba_unmultiplied([96, 96], img.as_raw());
                    ctx.load_texture(format!("icone-{id}"), pixels, egui::TextureOptions::LINEAR)
                });
            self.icons.insert(id, texture);
        }
    }

    /// Ami connu sans clé de rendez-vous (ajouté avec une ancienne version) :
    /// une demande silencieuse fait échanger les clés, ce qui permet ensuite
    /// de s'appeler directement.
    fn exchange_keys(&mut self, c: &ClientInfo) {
        let missing = self
            .settings
            .friends
            .iter()
            .any(|f| f.identity == c.identity && f.rendezvous.is_empty());
        let Some(v) = &mut self.view else { return };
        if !missing || c.id == v.me || !v.silent_requests.insert(c.id) {
            return;
        }
        v.sent_requests.insert(c.id);
        self.send(ClientMsg::FriendRequest {
            client: c.id,
            rendezvous: self.settings.rendezvous.clone(),
        });
    }

    /// Met à jour (ou ajoute) un ami vu sur le serveur courant.
    fn note_friend(&mut self, c: &ClientInfo, add: bool) {
        let Some(v) = &self.view else { return };
        if c.id == v.me {
            return;
        }
        let (address, server) = (v.address.clone(), v.name.clone());
        let call = self.in_call();
        let key = v.friend_keys.get(&c.id).cloned().unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        match self
            .settings
            .friends
            .iter_mut()
            .find(|f| f.identity == c.identity)
        {
            Some(f) => {
                f.name = c.nickname.clone();
                if !call {
                    f.last_server = address;
                    f.last_server_name = server;
                }
                f.last_seen = now;
                if !key.is_empty() {
                    f.accept(key);
                }
            }
            None if add => self.settings.friends.push(settings::Friend {
                identity: c.identity.clone(),
                name: c.nickname.clone(),
                last_server: if call { String::new() } else { address },
                last_server_name: if call { String::new() } else { server },
                last_seen: now,
                rendezvous: key,
                pending: false,
                waiting: false,
            }),
            None => return,
        }
        self.settings.asks.retain(|a| a.identity != c.identity);
        self.settings.save();
    }

    fn sync_state(&self) {
        self.send(keys::state_of(&self.controls));
    }

    // -----------------------------------------------------------------------
    // Fichiers
    // -----------------------------------------------------------------------

    fn cache_path(file: &FileInfo) -> PathBuf {
        let ext = file
            .name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        let ext: String = ext
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        let ext = if ext.is_empty() {
            "bin".to_string()
        } else {
            ext
        };
        net::config_dir()
            .join("cache")
            .join(format!("{}.{ext}", file.id))
    }

    fn ensure_image(&mut self, file: &FileInfo) {
        if self.images.contains_key(&file.id) || !zogmate_proto::valid_file_id(&file.id) {
            return;
        }
        self.shelve(file);
        if let Some(picture) = self.copy_of(file).and_then(pictures::Picture::open) {
            self.images
                .insert(file.id.clone(), ImgState::Ready(Box::new(picture)));
            return;
        }
        let path = Self::cache_path(file);
        self.images.insert(file.id.clone(), ImgState::Loading);
        self.downloads
            .insert(path.clone(), Purpose::Image(file.id.clone()));
        self.cmd(Command::Download {
            file: file.clone(),
            dest: path,
        });
    }

    fn open_file(&mut self, file: &FileInfo) {
        if !zogmate_proto::valid_file_id(&file.id) {
            return;
        }
        // Un programme déguisé (type annoncé faux) ne se lance jamais d'ici.
        if !safe_to_open(file) {
            self.save_file(file);
            return;
        }
        let path = Self::cache_path(file);
        if let Some(path) = self.readable_copy(file) {
            if let Err(e) = open::that(&path) {
                self.toast(tf!("Impossible d'ouvrir le fichier : {}", e), true);
            }
            return;
        }
        self.downloads.insert(path.clone(), Purpose::Open);
        self.cmd(Command::Download {
            file: file.clone(),
            dest: path,
        });
    }

    /// Lit une vidéo dans le fil (ou met en pause celle qui joue déjà).
    fn play_video(&mut self, file: &FileInfo) {
        if !zogmate_proto::valid_file_id(&file.id) {
            return;
        }
        self.chat.big = None;
        if let Some(v) = &self.video
            && v.file_id == file.id
        {
            v.toggle();
            return;
        }
        let path = Self::cache_path(file);
        if path.exists() {
            self.start_video(file, &path);
            return;
        }
        self.downloads.insert(path.clone(), Purpose::Play);
        self.cmd(Command::Download {
            file: file.clone(),
            dest: path,
        });
    }

    /// Montre une vidéo en grand, et la lance si elle ne joue pas déjà.
    fn play_big(&mut self, file: &FileInfo) {
        if self.video.as_ref().is_none_or(|v| v.file_id != file.id) {
            self.play_video(file);
        }
        self.chat.big = Some(file.clone());
    }

    fn start_video(&mut self, file: &FileInfo, path: &std::path::Path) {
        self.video = None;
        match player::VideoUi::open(
            file,
            path,
            self.settings.output_device.clone(),
            self.settings.media_volume,
            &self.ctx,
        ) {
            Ok(v) => self.video = Some(v),
            Err(e) => {
                // Format que le lecteur intégré ne connaît pas : lecteur du système.
                tracing::info!("lecteur intégré : {e:#}");
                if !safe_to_open(file) {
                    self.save_file(file);
                } else if let Err(e) = open::that(path) {
                    self.toast(tf!("Impossible d'ouvrir {} : {}", file.name, e), true);
                }
            }
        }
    }

    fn save_file(&mut self, file: &FileInfo) {
        let copy = self.copy_of(file);
        let mut name = zogmate_proto::sanitize_filename(&file.name);
        if let Some(ext) = copy.as_ref().and_then(keep::reduced_ext) {
            name = PathBuf::from(name)
                .with_extension(ext)
                .display()
                .to_string();
        }
        let Some(dest) = rfd::FileDialog::new().set_file_name(name).save_file() else {
            return;
        };
        // Déjà là : inutile de la redemander au serveur.
        if copy.is_some_and(|s| s.copy_to(&dest).is_ok()) {
            mark_from_internet(&dest);
            self.toast_to(tf!("« {} » enregistré.", file.name), false, Go::File(dest));
            return;
        }
        self.downloads.insert(dest.clone(), Purpose::Save);
        self.cmd(Command::Download {
            file: file.clone(),
            dest,
        });
    }

    fn chat_target(&self) -> Option<ChatTarget> {
        let v = self.view.as_ref()?;
        Some(match v.tab {
            ChatTab::Dm(id) => ChatTarget::Client(id),
            ChatTab::Server => ChatTarget::Server,
            ChatTab::Channel(id) => ChatTarget::Channel(id),
        })
    }

    fn send_files(&mut self, paths: Vec<PathBuf>) {
        let Some(target) = self.chat_target() else {
            return;
        };
        let Some(v) = &self.view else { return };
        if let Some(why) = v.text_closed(v.tab) {
            self.toast(why, true);
            return;
        }
        if !v.may_at(v.tab, rights::UPLOAD) {
            self.toast(tr("Ton rôle ne permet pas d'envoyer de fichier ici"), true);
            return;
        }
        let max = v.perms.max_file_bytes;
        for path in paths {
            if !path.is_file() {
                continue;
            }
            let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            if max > 0 && size > max {
                self.toast(
                    tf!(
                        "« {} » dépasse la limite du serveur ({}).",
                        file_name(&path),
                        fmt_size(max)
                    ),
                    true,
                );
                continue;
            }
            self.cmd(Command::SendFile {
                target: target.clone(),
                path,
                text: String::new(),
                marks: self.chat.next.marks,
            });
        }
        self.scroll_to_bottom = true;
    }

    fn send_chat(&mut self) {
        let text = chat::written(&self.chat_input, zogmate_proto::MAX_CHAT);
        if text.is_empty() {
            return;
        }
        if let Some(target) = self.chat_target() {
            let marks = self.chat.next.marks;
            self.send(if marks == Default::default() {
                ClientMsg::Chat {
                    target,
                    text,
                    file: None,
                }
            } else {
                ClientMsg::ChatMarked {
                    target,
                    text,
                    file: None,
                    marks,
                }
            });
            self.chat_input.clear();
            self.scroll_to_bottom = true;
        }
    }
}

// ---------------------------------------------------------------------------
// Affichage
// ---------------------------------------------------------------------------

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let _drawing = alive::Drawing::start();
        pace::begin(ctx);
        weak::tick(ctx, frame.info());
        self.tray_tick(ctx);
        // Un autre compte vient d'être installé : il reste une image avant la
        // fermeture, et ce que sait l'ancien compte abîmerait ses réglages.
        if self.account.adopted {
            return;
        }
        if self.update_at_start(ctx) {
            return;
        }
        motion::set_calm(ctx, self.settings.still());
        tools::tidy(ctx);
        self.offer_calibration();
        // Le calibrage passe avant un lien d'invitation : on arrive bien réglé.
        if self.calibrate.is_none() && std::mem::take(&mut self.auto_connect) {
            self.connect(ctx);
        }
        self.poll_events();
        self.aside_tick();
        self.managing_tick();
        let held = self.controls.held.load(Ordering::Relaxed);
        self.hold_voice();
        if held != self.controls.held.load(Ordering::Relaxed) {
            self.sync_state();
        }
        let heard = self.chosen();
        let through = self.view.as_ref().map(|v| v.heard_through(heard));
        if let Ok(mut t) = self.controls.through_share.lock() {
            *t = through.unwrap_or_default();
        }
        // Redevient vrai si la fin de la discussion s'affiche à cette image.
        self.chat.looking = false;
        self.chat.on_screen = false;
        self.resume_tick(ctx);
        self.share_again_tick();
        self.remote_tick();
        self.drop_expired();
        self.keep_tick();
        for e in emoji::sync(ctx, &self.settings.recent_emojis) {
            self.settings.use_emoji(e);
        }
        self.chat_tick();
        self.account_tick(ctx);
        self.rescue_tick(ctx);
        self.backup_tick(ctx);
        self.update_tick(ctx);
        self.ui_resume_banner(ctx);
        self.load_icons(ctx);
        self.volumes_tick(ctx);
        self.unpick_on_escape(ctx);
        self.look_tick(ctx);
        self.sparks_tick(ctx);
        self.offers_tick(ctx);
        self.voice_tick();
        self.murmur(ctx.input(|i| i.time));
        theme::follow_system(ctx, &self.settings.theme);

        self.keys_tick(ctx);
        self.overlay_tick(ctx);
        if self.ptt_button {
            self.controls.ptt_down.store(true, Ordering::Relaxed);
        }

        // Fichiers déposés sur la fenêtre.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if self.takes_picture() {
            if let Some(path) = dropped.into_iter().next() {
                self.drop_picture(path);
            }
        } else if !dropped.is_empty() && self.view.is_some() && self.page == Page::Server {
            self.send_files(dropped);
        }

        self.focused = ctx.input(|i| i.focused);
        let silent =
            self.view.as_ref().is_some_and(|v| v.unheard().is_some()) || self.calibrate.is_some();
        self.controls.silenced.store(silent, Ordering::Relaxed);
        let on_air = self.settings.stream_voice
            && !self.controls.no_on_air.load(Ordering::Relaxed)
            && self.view.as_ref().is_some_and(|v| v.sharing);
        self.controls.on_air.store(on_air, Ordering::Relaxed);
        self.share_whispers_tick();
        if std::mem::take(&mut self.confirm_leave) && self.view.is_some() {
            self.dialog = Dialog::ConfirmLeave;
        }
        self.trial_tick(ctx);
        self.host_tick(ctx);
        self.consent_tick(ctx);
        self.calls_tick(ctx);
        self.extras_tick(ctx);
        self.timer_tick(ctx);
        self.nudge_tick(ctx);
        if self.page == Page::Server && self.view.is_none() {
            self.page = Page::Home;
        }
        self.glance_tick();
        self.narrow = ctx.screen_rect().width() < THREE_COLUMNS;
        let desk = self.desk_shown();
        if self.welcome.is_some() && !desk {
            self.ui_welcome(ctx);
        // Un partage en plein écran occupe toute la fenêtre.
        } else if !self.ui_stage_fullscreen(ctx) && !self.ui_whole(ctx, desk) {
            self.ui_rail(ctx);
            match self.page {
                // Les réglages prennent la place des canaux et du centre.
                _ if desk => {
                    self.ui_settings(ctx);
                    self.ui_managing(ctx);
                    // Le serveur que je règle prend la place du mien.
                    self.flip();
                    self.ui_server_desk(ctx);
                    self.ui_channel_desk(ctx);
                    self.flip();
                }
                Page::Server => self.ui_main(ctx),
                Page::Home => {
                    self.ui_friends(ctx);
                    self.ui_home(ctx);
                }
                Page::Host => {
                    // Même colonne que l'accueil : on y garde son micro en vocal.
                    self.ui_friends(ctx);
                    self.ui_host(ctx);
                }
                Page::Notes => {
                    self.ui_friends(ctx);
                    self.ui_notes(ctx);
                }
                Page::Glance => self.ui_glance(ctx),
            }
            // Les partages regardés restent là, quelle que soit la page.
            self.ui_stage(ctx);
        }
        if self.view.is_some() {
            // Les voyants de parole réveillent l'interface quand ils changent :
            // il ne reste qu'à faire vieillir ce qui s'efface de soi-même.
            let quiet = self
                .controls
                .whispers_in
                .lock()
                .is_ok_and(|w| w.values().all(|t| t.elapsed() > Duration::from_secs(1)));
            ctx.request_repaint_after(Duration::from_millis(if quiet { 1000 } else { 200 }));
        }
        extras::friend_shield(ctx);
        self.ui_card(ctx);
        self.ui_portrait(ctx);
        self.ui_viewer(ctx);
        self.ui_video_big(ctx);
        self.ui_finder(ctx);
        // Bannir d'un canal du serveur que je règle se passe chez lui.
        let there = matches!(
            self.dialog,
            Dialog::Ban {
                who: ban::Target::Channel(..),
                ..
            }
        );
        if there {
            self.flip();
        }
        self.ui_dialog(ctx);
        if there {
            self.flip();
        }
        self.ui_giving(ctx);
        self.ui_outfit_editor(ctx);
        self.ui_history(ctx);
        self.ui_returns(ctx);
        self.ui_game_choice(ctx);
        self.ui_share_picker(ctx);
        self.ui_studio(ctx);
        self.ui_clips(ctx);
        self.ui_poke_banner(ctx);
        self.ui_call_banner(ctx);
        self.ui_calibration(ctx);
        self.ui_port_help(ctx);
        self.ui_consent(ctx);
        self.ui_tour(ctx);
        self.ui_thanks(ctx);
        self.close_tick(ctx);
        self.ui_update_countdown(ctx);
        self.ui_toasts(ctx);
        self.ui_drop_overlay(ctx);
        blaze::focus(ctx);
        theme::hand(ctx);
        motion::openings(ctx);
        self.lobby.sweep();
        self.memory_tick(ctx);
    }
}

impl App {
    /// Bande de gauche : accueil, serveurs favoris, hébergement, réglages.
    fn ui_rail(&mut self, ctx: &egui::Context) {
        let p = pal();
        let current = self.view.as_ref().map(|v| v.address.clone());
        let aside = self.aside.as_ref().map(|a| a.address().to_string());
        let looking = self.looking.as_ref().map(|l| l.address.clone());
        let page = self.page;
        let requests = self
            .view
            .as_ref()
            .map(|v| v.friend_requests.len())
            .unwrap_or(0)
            + self.settings.asks.len();
        let hosting = self.hostings.iter().any(|h| h.active());
        let online: Vec<String> = self
            .hostings
            .iter()
            .filter(|h| h.running().is_some())
            .map(|h| h.local_address())
            .collect();
        let mut out = RailOut::default();
        let mut go_page: Option<Page> = None;
        let mut add = false;
        let mut add_friend = false;
        let mut bell = None;
        egui::SidePanel::left("rail")
            .exact_width(66.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.rail)
                    .inner_margin(egui::Margin::symmetric(0, 10)),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
                    let center = rect.center();
                    let height = match (page == Page::Home, r.hovered()) {
                        (true, _) => 28.0,
                        (_, true) => 14.0,
                        _ => 0.0,
                    };
                    rail_marker(ui, &r, rect, height);
                    egui::Image::new((self.logo.id(), egui::vec2(44.0, 44.0))).paint_at(
                        ui,
                        egui::Rect::from_center_size(center, egui::vec2(44.0, 44.0)),
                    );
                    if requests > 0 {
                        rail_badge(
                            ui,
                            center + egui::vec2(16.0, 16.0),
                            &requests.to_string(),
                            p.red,
                        );
                    }
                    if r.on_hover_text(tr("Accueil : amis et serveurs")).clicked() {
                        go_page = Some(Page::Home);
                    }
                    let (line, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 2.0), egui::Sense::hover());
                    ui.painter().rect_filled(line, 1.0, p.line);

                    egui::ScrollArea::vertical()
                        .max_height((ui.available_height() - 158.0).max(40.0))
                        .show(ui, |ui| {
                            // Favoris dans l'ordre, les dossiers à la place de leur premier serveur.
                            let mut items: Vec<(u32, Vec<usize>)> = Vec::new();
                            for (i, b) in self.settings.servers.iter().enumerate() {
                                if !b.favorite {
                                    continue;
                                }
                                match items
                                    .iter_mut()
                                    .find(|(f, _)| b.folder != 0 && *f == b.folder)
                                {
                                    Some((_, members)) => members.push(i),
                                    None => items.push((b.folder, vec![i])),
                                }
                            }
                            let rail = RailView {
                                servers: &self.settings.servers,
                                icons: &self.icons,
                                current: current.as_deref(),
                                aside: aside.as_deref(),
                                looking: looking.as_deref(),
                                admin: &self.settings.admin_of,
                                page,
                                online: &online,
                            };
                            // Le serveur où je suis, même s'il n'est pas en favori.
                            let here = self.settings.servers.iter().position(|b| {
                                let on = Some(b.address.as_str());
                                !b.favorite && (current.as_deref() == on || aside.as_deref() == on)
                            });
                            items.extend(here.map(|i| (0, vec![i])));
                            for (folder, members) in &items {
                                if *folder == 0 {
                                    rail.server(ui, members[0], &mut out);
                                    continue;
                                }
                                let info = self.settings.folder(*folder);
                                let open = info.is_some_and(|f| f.open);
                                let name = info.map(|f| f.name.as_str()).unwrap_or("");
                                // Fond commun au dossier déplié, peint derrière ses serveurs.
                                let backdrop = ui.painter().add(egui::Shape::Noop);
                                let top = ui.cursor().top();
                                rail.folder(ui, *folder, name, members, open, &mut out);
                                if open {
                                    for &i in members {
                                        rail.server(ui, i, &mut out);
                                    }
                                    let rect = egui::Rect::from_x_y_ranges(
                                        ui.max_rect().center().x - 27.0
                                            ..=ui.max_rect().center().x + 27.0,
                                        top - 3.0..=ui.cursor().top() - 5.0,
                                    );
                                    ui.painter().set(
                                        backdrop,
                                        egui::Shape::rect_filled(
                                            rect,
                                            18.0,
                                            theme::mix(p.rail, p.raised, 0.75),
                                        ),
                                    );
                                }
                            }
                            let (rect, r) = ui
                                .allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
                            let fill = if r.hovered() { theme::ORANGE } else { p.raised };
                            ui.painter().circle_filled(rect.center(), 22.0, fill);
                            // Croix dessinée (et non le caractère « + ») : centrée au pixel.
                            let ink = if r.hovered() { theme::INK } else { p.text };
                            let c = rect.center();
                            for size in [egui::vec2(16.0, 2.0), egui::vec2(2.0, 16.0)] {
                                ui.painter().rect_filled(
                                    egui::Rect::from_center_size(c, size),
                                    1.0,
                                    ink,
                                );
                            }
                            let r = r.on_hover_text(tr("Ajouter un serveur ou un ami"));
                            egui::Popup::menu(&r).show(|ui| {
                                if icons::item(ui, icons::SERVER, tr("Ajouter un serveur"))
                                    .clicked()
                                {
                                    add = true;
                                    ui.close();
                                }
                                if icons::item(ui, icons::PERSON_ADD, tr("Ajouter un ami"))
                                    .clicked()
                                {
                                    add_friend = true;
                                    ui.close();
                                }
                            });
                        });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    // Sur un serveur, les réglages sont dans la barre personnelle.
                    if self.view.is_none()
                        && round_button(ui, icons::SETTINGS, tr("Réglages"), None, 36.0).clicked()
                    {
                        self.settings_open = true;
                    }
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
                    let height = match (page == Page::Host, r.hovered()) {
                        (true, _) => 28.0,
                        (false, true) => 14.0,
                        (false, false) => 0.0,
                    };
                    rail_marker(ui, &r, rect, height);
                    let lit = page == Page::Host || r.hovered();
                    let fill = if lit {
                        theme::solid(p.accent)
                    } else {
                        p.raised
                    };
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(rect.center(), egui::vec2(44.0, 44.0)),
                        if lit { 14 } else { 22 },
                        fill,
                    );
                    icons::paint(
                        ui.painter(),
                        icons::SERVER,
                        rect.center(),
                        23.0,
                        if lit { theme::INK } else { p.text },
                    );
                    if hosting {
                        rail_badge(ui, rect.center() + egui::vec2(16.0, 16.0), "", p.green);
                    }
                    let tip = if hosting {
                        tr("Mon serveur : en ligne")
                    } else {
                        tr("Héberger un serveur sur ce PC")
                    };
                    if r.on_hover_text(tip).clicked() {
                        go_page = Some(Page::Host);
                    }
                    bell = self.ui_bell(ui);
                });
            });
        if let Some(go) = bell {
            self.follow_alert(go);
        }
        if let Some(page) = go_page {
            self.page = page;
        }
        if go_page.is_some() || out.go.is_some() {
            self.close_desks();
        }
        // Un favori lâché dans la barre, hors de tout serveur : il sort de son dossier.
        if out.dropped.is_none()
            && !out.kept
            && let Some(d) = egui::DragAndDrop::payload::<DragServer>(ctx)
            && ctx.input(|i| i.pointer.any_released())
            && ctx.pointer_interact_pos().is_some_and(|pos| pos.x < 66.0)
        {
            out.dropped = Some(RailDrop::Out(d.0.clone()));
        }
        server_ghost(ctx, &self.settings.servers);
        if let Some(i) = out.go {
            let b = self.settings.servers[i].clone();
            let shown = page == Page::Server && current.as_deref() == Some(b.address.as_str());
            let stopped_here = b.hosted
                && !shown
                && self
                    .hosted_at(&b.address)
                    .is_some_and(|h| !self.hostings[h].active());
            if stopped_here {
                // Mon serveur arrêté : sa page, pour le démarrer si je veux.
                if let Some(h) = self.hosted_at(&b.address) {
                    self.show_hosting(h);
                }
            } else if current.as_deref() == Some(b.address.as_str()) {
                self.page = Page::Server;
            } else if self.stays() && aside.as_deref() != Some(b.address.as_str()) {
                // Ma voix reste où elle est tant que je n'entre pas là-bas.
                let name = RailView::label(&b).to_string();
                self.look_at(ctx, b.address, b.password.unwrap_or_default(), name);
            } else {
                self.disconnect();
                self.page = Page::Home;
                self.form_server = b.address;
                self.form_password = b.password.unwrap_or_default();
                self.connect(ctx);
            }
        }
        if add_friend {
            self.apply(Action::AskAddFriend);
        }
        if let Some(i) = out.settings {
            let b = self.settings.servers[i].clone();
            let name = RailView::label(&b).to_string();
            self.settings_of(b.address, b.password.unwrap_or_default(), name);
        }
        if let Some(i) = out.edit {
            let b = &self.settings.servers[i];
            self.dialog = Dialog::EditFavorite {
                original: Some(b.address.clone()),
                name: b.name.clone(),
                address: b.address.clone(),
                password: b.password.clone().unwrap_or_default(),
            };
        }
        if let Some(i) = out.star {
            let b = self.settings.servers[i].clone();
            self.settings.set_favorite(&b.address, &b.name, !b.favorite);
            self.settings.tidy_folders();
            self.settings.save();
        }
        if let Some(drop) = out.dropped.take() {
            match drop {
                RailDrop::OnServer(dragged, target) => {
                    self.settings.group_servers(&dragged, &target)
                }
                RailDrop::OnFolder(dragged, folder) => {
                    self.settings.move_to_folder(&dragged, folder)
                }
                RailDrop::Out(dragged) => self.settings.leave_folder(&dragged),
            }
            self.settings.save();
        }
        if let Some(id) = out.toggle
            && let Some(f) = self.settings.folders.iter_mut().find(|f| f.id == id)
        {
            f.open = !f.open;
            self.settings.save();
        }
        if let Some(id) = out.dissolve {
            self.settings.dissolve_folder(id);
            self.settings.save();
        }
        if let Some(id) = out.rename {
            let name = self
                .settings
                .folder(id)
                .map(|f| f.name.clone())
                .unwrap_or_default();
            self.dialog = Dialog::RenameFolder { id, name };
        }
        if add {
            self.dialog = Dialog::EditFavorite {
                original: None,
                name: String::new(),
                address: String::new(),
                password: String::new(),
            };
        }
    }

    fn ui_main(&mut self, ctx: &egui::Context) {
        self.ui_tree(ctx);
        let p = pal();
        // Le tchat ne reste au centre que pour les canaux textuels.
        self.chat.centered &= (self.view.as_ref())
            .is_some_and(|v| matches!(v.tab, ChatTab::Channel(c) if v.text_only(c)));
        // Un canal textuel mis au centre : inutile de montrer deux fois son tchat.
        let lobby = self.lobby_open();
        let side = self.side_open() && (lobby || self.side_tab() != 0);
        // Fenêtre étroite : le panneau de droite prend toute la place du centre.
        let alone = side && self.narrow;
        if side && !alone {
            let spare = ctx.screen_rect().width() - 66.0 - 270.0 - 380.0;
            egui::SidePanel::right("panneau")
                .resizable(true)
                .default_width(300.0)
                .width_range(280.0..=spare.clamp(280.0, 560.0))
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(p.panel))
                .show(ctx, |ui| {
                    tour::mark(ctx, Spot::Side, ui.max_rect());
                    self.ui_side(ui);
                });
        }
        let mut actions: Vec<Action> = Vec::new();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat))
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.ui_head(ui);
                if alone {
                    self.ui_side(ui);
                    return;
                }
                let pad = egui::Margin::symmetric(14, 0);
                egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    self.ui_trial_banner(ui);
                    self.ui_consent_banner(ui);
                    self.ui_game_banner(ui);
                    self.ui_share_offers(ui);
                    self.ui_share_preview(ui);
                });
                if !lobby {
                    let pad = egui::Margin::symmetric(14, 4);
                    egui::Frame::new().inner_margin(pad).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 6.0;
                        self.ui_chat(ui);
                    });
                } else if self.game_shown() {
                    self.ui_play(ui);
                } else if self.stage_open() {
                    self.ui_stage_center(ui, &mut actions);
                } else {
                    self.ui_lobby(ui, &mut actions);
                }
            });
        for a in actions {
            self.apply_ctx(ctx, a);
        }
    }

    /// Bandeau du centre : le canal, qui y est, et les panneaux.
    fn ui_head(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let lobby = self.lobby_open();
        let Some(v) = &self.view else { return };
        let id = match v.tab {
            ChatTab::Channel(c) if v.text_only(c) => c,
            _ => v.my_channel(),
        };
        // Son tchat est dans le panneau : le centre reste au lobby.
        let id = if lobby { v.my_channel() } else { id };
        let text_only = v.text_only(id);
        let name = v.channel_name(id);
        let topic = v.channels.get(&id).map_or("", |c| c.topic.as_str());
        let count = v.humans_in(id).count();
        let mut sub = if text_only {
            tr("Canal textuel").to_string()
        } else if count > 1 {
            tf!("{} personnes", count)
        } else {
            tr("Toi seulement").to_string()
        };
        if !topic.is_empty() {
            sub = if text_only {
                topic.to_string()
            } else {
                format!("{sub}, {topic}")
            };
        }
        let unread = v.unread();
        let open = self.side_open();
        let game = lobby && self.game_shown();
        let scene = lobby && !self.stage_open() && !game;
        let fills = self.chat_fills();
        let hidden = self.settings.scene_hidden;
        let games = (lobby || fills) && !game && self.may_play();
        let mut toggle = false;
        let mut aside = false;
        let size = egui::vec2(ui.available_width(), 60.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let y = rect.center().y;
        let icon = if text_only { icons::TAG } else { icons::VOLUME };
        let at = egui::pos2(rect.left() + 28.0, y);
        icons::paint(ui.painter(), icon, at, 24.0, theme::ORANGE);
        let more = f32::from(u8::from(games)) + f32::from(u8::from(hidden));
        let room = rect.width() - if scene { 64.0 } else { 164.0 } - more * 46.0;
        // Plusieurs streams : la télécommande est au bout du bandeau.
        let remote = (lobby || fills) && self.has_remote() && room > 420.0;
        let room = if remote {
            (room * 0.24).clamp(90.0, 210.0)
        } else {
            room
        };
        let left = rect.left() + 50.0;
        let font = theme::title_font(17.0);
        emoji::paint_line(ui, egui::pos2(left, y - 9.0), &name, font, p.strong, room);
        let font = egui::FontId::proportional(13.0);
        emoji::paint_line(ui, egui::pos2(left, y + 11.0), &sub, font, p.dim, room);
        if remote {
            let end = rect.right() - if open || scene { 10.0 } else { 62.0 } - more * 48.0;
            let bar = rect.with_min_x(left + room + 10.0).with_max_x(end);
            self.ui_remote(ui, bar.shrink2(egui::vec2(0.0, 12.0)), false);
        }
        let tools = rect
            .with_min_x(rect.right() - 152.0)
            .shrink2(egui::vec2(12.0, 8.0));
        let place = egui::Layout::right_to_left(egui::Align::Center);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(tools).layout(place));
        let ui = &mut row;
        // Sur la scène, le tchat s'ouvre dans son coin ; ouvert, il a sa croix.
        if !open && !scene {
            let (icon, tip) = if fills {
                (icons::PEOPLE, tr("Membres"))
            } else {
                (icons::FORUM, tr("Ouvrir le tchat"))
            };
            let r = icons::button_with(ui, icon, tip, 40.0, None, false);
            if unread > 0 && !fills {
                let at = r.rect.right_top() + egui::vec2(-7.0, 8.0);
                rail_badge(ui, at, &unread.min(99).to_string(), p.accent);
            }
            tour::mark(ui.ctx(), Spot::Side, r.rect);
            toggle = r.clicked();
        }
        let (mut play, mut back) = (false, false);
        if games {
            let tip = tr("Jouer à un jeu");
            play = icons::button_with(ui, icons::GAMEPAD, tip, 40.0, None, false).clicked();
        }
        if hidden {
            let tip = tr("Réafficher la scène");
            back = icons::button_with(ui, icons::FIRE, tip, 40.0, None, false).clicked();
        } else if !lobby {
            let tip = tr("Remettre ce tchat dans le panneau et revoir le lobby");
            aside = icons::button_with(ui, icons::NEXT, tip, 40.0, None, false).clicked();
        }
        if play {
            self.open_games();
        }
        if back {
            self.show_scene();
        }
        if aside {
            self.chat.centered = false;
            self.show_chat();
        } else if toggle {
            self.set_side_open(true);
            self.settings.save();
        }
    }

    /// Panneau de droite : le tchat, les membres, les infos ou la scène.
    fn ui_side(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let before = self.side_tab();
        let mut tab = before;
        let fills = self.chat_fills();
        let mut close = false;
        let mut find = false;
        let mut center = false;
        let reading = !self.narrow
            && !self.settings.scene_hidden
            && (self.view.as_ref())
                .is_some_and(|v| matches!(v.tab, ChatTab::Channel(c) if v.text_only(c)));
        let can_search = self.view.as_ref().is_some_and(|v| v.can_search);
        let unread = self.view.as_ref().map_or(0, ServerView::unread);
        let row = egui::vec2(ui.available_width(), 48.0);
        let line = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(row, line, |ui| {
            ui.set_height(48.0);
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            let back = ui.painter().add(egui::Shape::Noop);
            for (n, icon, tip) in [
                (0, icons::FORUM, tr("Tchat")),
                (1, icons::PEOPLE, tr("Membres")),
                (2, icons::INFO, tr("Infos du canal")),
            ] {
                // Le tchat est déjà au centre.
                if n == 0 && fills {
                    continue;
                }
                let ink = (tab == n).then_some(p.strong);
                let r = icons::button_with(ui, icon, tip, 38.0, ink, false);
                if tab == n {
                    let id = ui.id().with("choix-panneau");
                    blaze::chosen(ui, back, (id, n), (r.rect, 7.0), p.raised);
                }
                if n == 0 && unread > 0 && tab != 0 {
                    let at = r.rect.right_top() + egui::vec2(-6.0, 7.0);
                    rail_badge(ui, at, &unread.min(99).to_string(), p.accent);
                }
                if r.clicked() {
                    tab = n;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(8.0);
                close =
                    icons::button_with(ui, icons::CLOSE, tr("Fermer"), 38.0, None, false).clicked();
                if can_search {
                    let tip = tr("Chercher un message (Ctrl+F)");
                    find = icons::button_with(ui, icons::SEARCH, tip, 38.0, None, false).clicked();
                }
                if reading && tab == 0 {
                    let tip = tr("Lire ce canal au centre, à la place du lobby");
                    center = icons::button_with(ui, icons::BACK, tip, 38.0, None, false).clicked();
                }
            });
        });
        if tab != before {
            self.settings.side_tab = tab;
            self.settings.save();
        }
        if center {
            self.chat.centered = true;
        }
        if close {
            self.set_side_open(false);
            self.settings.save();
        }
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::F);
        if find || ui.input_mut(|i| i.consume_shortcut(&shortcut)) {
            self.open_finder();
        }
        let pad = egui::Margin::symmetric(10, 0);
        egui::Frame::new().inner_margin(pad).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if self.side_tab() == lobby::SCENE_TAB {
                self.ui_scene(ui);
            } else if self.side_tab() == 0 {
                self.ui_chat(ui);
            } else {
                self.ui_members(ui);
            }
        });
    }

    /// Adresse à donner pour rejoindre le serveur courant, la plus courte : son
    /// alias, sinon son nom de domaine, sinon celle que j'ai tapée. Sur celui que
    /// j'héberge : son nom public (ou l'adresse Internet), pas 127.0.0.1.
    fn invite_address(&self) -> Option<String> {
        let view = self.view.as_ref()?;
        if let Some(alias) = &view.open_alias {
            return Some(alias.clone());
        }
        let Some(run) = self.hosted_running(&view.address) else {
            if let Some(name) = &view.shorter {
                return Some(name.clone());
            }
            return Some(host::renamed(&view.address, &view.name, &view.fingerprint));
        };
        welcome::run_address(&run)
    }

    /// Le panneau de droite est-il ouvert ? Dans une fenêtre étroite, il
    /// laisse d'abord la place à la discussion.
    fn side_open(&self) -> bool {
        if self.narrow {
            self.narrow_side
        } else {
            self.settings.show_people
        }
    }

    /// Montre la discussion choisie : au centre si elle y est, sinon dans le
    /// panneau de droite, qui s'ouvre au besoin.
    fn show_chat(&mut self) {
        if !self.lobby_open() {
            // Le panneau couvrirait le tchat d'une fenêtre étroite.
            if self.chat_fills() && self.narrow {
                self.set_side_open(false);
            }
            return;
        }
        if !self.side_open() || self.settings.side_tab != 0 {
            self.settings.side_tab = 0;
            self.set_side_open(true);
            self.settings.save();
        }
    }

    fn set_side_open(&mut self, open: bool) {
        if self.narrow {
            self.narrow_side = open;
        } else {
            self.settings.show_people = open;
        }
    }

    /// Image d'un serveur connu, ou ses initiales.
    fn server_avatar(&self, ui: &mut egui::Ui, address: &str, name: &str, size: f32) {
        let picture = self
            .settings
            .servers
            .iter()
            .find(|b| b.address == address)
            .and_then(|b| b.icon.as_ref())
            .and_then(|id| self.icons.get(id))
            .and_then(|t| t.as_ref());
        match picture {
            Some(texture) => {
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
                egui::Image::new(texture)
                    .corner_radius((size * 0.28) as u8)
                    .paint_at(ui, rect);
            }
            None => {
                avatar(ui, name, Face::default(), size, true);
            }
        }
    }

    fn server_menu(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let staff = v.may(rights::BAN);
        let admin = v.may(rights::SERVER | rights::ROLES);
        let v_admin = v.may(rights::CHANNELS);
        let can_create = v_admin || v.may(rights::CREATE);
        let address = v.address.clone();
        let name = v.name.clone();
        let (web_port, beside_gateway) = (v.web_port, v.beside_gateway);
        let fav = self.settings.is_favorite(&address);
        let call = self.in_call();
        let mine = self.hosted_running(&address).is_some();
        let invite = self.invite_address();
        let named = address.contains('#');
        if call {
            ui.label(
                RichText::new(tr("Appel direct, chiffré de bout en bout"))
                    .color(pal().dim)
                    .small(),
            );
            ui.label(
                RichText::new(tr("Pour inviter : accueil, double-clic sur un ami"))
                    .color(pal().dim)
                    .small(),
            );
        }
        if !call
            && !mine
            && (if fav {
                icons::item(ui, icons::STAR, tr("Retirer des favoris"))
            } else {
                icons::item(ui, icons::STAR_EMPTY, tr("Ajouter aux favoris"))
            })
            .clicked()
        {
            self.settings.set_favorite(&address, &name, !fav);
            self.settings.save();
            ui.close();
        }
        if !call
            && let Some(invite) = &invite
            && icons::item(
                ui,
                icons::LINK,
                if invite.contains('#') {
                    tr("Copier le nom du serveur")
                } else {
                    tr("Copier l'adresse d'invitation")
                },
            )
            .on_hover_text(tf!("{}\nÀ coller dans « Rejoindre un serveur »", invite))
            .clicked()
        {
            ui.ctx().copy_text(invite.clone());
            self.toast(tr("Invitation copiée."), false);
            ui.close();
        }
        if web_port != 0
            && !call
            && !named
            && !mine
            && icons::item(ui, icons::GLOBAL, tr("Copier le lien navigateur"))
                .on_hover_text(tr(
                    "Permet de rejoindre depuis un navigateur, sans rien installer",
                ))
                .clicked()
        {
            ui.ctx()
                .copy_text(browser_link(&host_only(&address), web_port, beside_gateway));
            self.toast(tr("Lien navigateur copié."), false);
            ui.close();
        }
        ui.separator();
        if icons::item(ui, icons::KEY, tr("J'ai une clé d'administrateur")).clicked() {
            self.dialog = Dialog::PrivilegeKey(String::new());
            ui.close();
        }
        if can_create && icons::item(ui, icons::ADD, tr("Créer un canal")).clicked() {
            self.dialog = Dialog::CreateChannel {
                parent: None,
                name: String::new(),
                password: String::new(),
                permanent: v_admin,
                text_only: false,
                private: false,
                guests: Vec::new(),
            };
            ui.close();
        }
        if staff && icons::item(ui, icons::BLOCK, tr("Bannissements")).clicked() {
            self.open_server_desk(server_ui::BANS);
            ui.close();
        }
        if admin
            && icons::item(ui, icons::SETTINGS, tr("Réglages du serveur"))
                .on_hover_text(tr("Nom, accueil, règlement, rôles et permissions"))
                .clicked()
        {
            self.open_server_desk(server_ui::IDENTITY);
            ui.close();
        }
        ui.separator();
        let (icon, leave) = match call {
            true => (icons::CALL_END, tr("Raccrocher")),
            false => (icons::LEAVE, tr("Quitter le serveur")),
        };
        if icons::danger(ui, icon, leave).clicked() {
            self.leave_server();
            ui.close();
        }
    }

    /// Replie ou déplie des canaux, et s'en souvient pour ce serveur.
    fn fold(&mut self, channels: &[ChannelId], fold: bool) {
        let Some(v) = &self.view else { return };
        let here = self.settings.folded.entry(v.fingerprint.clone());
        let folded = here.or_default();
        let before = folded.clone();
        for ch in channels {
            let path = v.channel_path(*ch);
            if fold {
                folded.insert(path);
            } else {
                folded.remove(&path);
            }
        }
        let changed = *folded != before;
        if folded.is_empty() {
            self.settings.folded.remove(&v.fingerprint);
        }
        if changed {
            self.settings.save();
        }
    }

    fn ui_tree(&mut self, ctx: &egui::Context) {
        let p = pal();
        let speaking = self
            .controls
            .speaking
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let me_talking = self.controls.transmitting.load(Ordering::Relaxed);
        let mut actions: Vec<Action> = Vec::new();
        let friends: HashSet<String> = self
            .settings
            .friends
            .iter()
            .map(|f| f.identity.clone())
            .collect();

        // Les panneaux se redimensionnent entre des bornes qui laissent
        // toujours sa place au tchat.
        let spare = (ctx.screen_rect().width() - 66.0 - 360.0).max(420.0);
        egui::SidePanel::left("tree")
            .resizable(true)
            .default_width(270.0)
            .width_range(220.0..=(spare - 200.0).clamp(220.0, 420.0))
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel))
            .show(ctx, |ui| {
                // En-tête : nom du serveur et menu.
                egui::TopBottomPanel::top("server_head")
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(p.panel)
                            .inner_margin(egui::Margin::symmetric(12, 10)),
                    )
                    .show_inside(ui, |ui| {
                        let (name, role, fingerprint, count) = match &self.view {
                            Some(v) => (
                                v.name.clone(),
                                v.my_key(),
                                v.fingerprint.clone(),
                                v.humans().count(),
                            ),
                            None => return,
                        };
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                emoji::title(ui, &name, 16.0)
                                    .on_hover_text(tf!("Empreinte du serveur :\n{}", fingerprint));
                                let mut sub =
                                    tf!("{} connecté{}", count, if count > 1 { "s" } else { "" });
                                if self.trial.is_some() {
                                    sub = tr("Démonstration").to_string();
                                }
                                if role > 0
                                    && let Some(v) = &self.view
                                {
                                    sub.push_str(&format!(
                                        " · {}",
                                        v.role_name(role).to_lowercase()
                                    ));
                                }
                                ui.label(RichText::new(sub).color(p.dim).small());
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if self.trial.is_some() {
                                        return;
                                    }
                                    let r = icons::button_with(
                                        ui,
                                        icons::MENU,
                                        tr("Menu du serveur"),
                                        32.0,
                                        None,
                                        false,
                                    );
                                    tour::mark(ui.ctx(), Spot::Server, r.rect);
                                    egui::Popup::menu(&r).show(|ui| self.server_menu(ui));
                                },
                            );
                        });
                        if self.trial.is_some() {
                            ui.add_space(4.0);
                            self.ui_trial_exit(ui);
                        } else if !self.in_call() {
                            ui.add_space(4.0);
                            let ready = self.invite_address().is_some();
                            let b = Btn::plain(tr("Inviter des amis")).icon(icons::PERSON_ADD);
                            let r = b.small().wide().enabled(ready).ui(ui);
                            tour::mark(ui.ctx(), Spot::Invite, r.rect);
                            let r = r
                                .on_hover_text(tr("Copie un message prêt à envoyer à tes amis"))
                                .on_disabled_hover_text(tr(
                                    "Encore un instant : Zogmate cherche l'adresse à donner à tes amis.",
                                ));
                            if r.clicked() {
                                self.copy_invitation(ui.ctx());
                            }
                        } else {
                            ui.add_space(4.0);
                            let b = Btn::plain(tr("Raccrocher")).icon(icons::CALL_END);
                            if b.small().wide().show(ui) {
                                self.leave_server();
                            }
                            if let Some(a) = &self.aside {
                                let back = tf!("Tu reviendras sur {}.", a.name());
                                ui.label(RichText::new(back).color(p.dim).small());
                            }
                        }
                    });
                // Bannière du serveur, si la fenêtre est assez haute.
                if let Some(b) = self.view.as_ref().and_then(|v| v.banner.as_ref())
                    && ui.available_height() > 420.0
                {
                    egui::TopBottomPanel::top("server_banner")
                        .show_separator_line(false)
                        .frame(egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 0)))
                        .show_inside(ui, |ui| {
                            self.banner_image(ui, b, 72.0);
                            ui.add_space(6.0);
                        });
                }
                // Barre de contrôle en bas du panneau.
                egui::TopBottomPanel::bottom("self_bar")
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::new()
                            .fill(p.panel)
                            .inner_margin(egui::Margin::symmetric(12, 10)),
                    )
                    .show_inside(ui, |ui| {
                        self.ui_self_bar(ui, me_talking, &mut actions);
                    });
                // Personnes choisies avec Maj + clic, et ce qu'on peut en faire.
                if let Some(v) = self.view.as_ref().filter(|v| !v.picked.is_empty()) {
                    egui::TopBottomPanel::bottom("picked_bar")
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(theme::mix(p.rail, p.accent, 0.12))
                                .inner_margin(egui::Margin::symmetric(10, 6)),
                        )
                        .show_inside(ui, |ui| pick::bar(ui, v, &self.controls, &mut actions));
                }
                // Chuchotement en cours, canal écouté : rappel et bouton pour arrêter.
                let status = self.view.as_ref().map(|v| {
                    let held = self.controls.whisper.target();
                    let person = held.and_then(|id| v.clients.get(&id));
                    let active = self.controls.whispering.load(Ordering::Relaxed);
                    let away = held.and_then(|id| self.controls.whisper.away_identity(id));
                    // Ce que dit la ligne, et si ma voix part.
                    let whisper = if held == Some(audio::NOBODY) {
                        let text = tr("Personne au bout de cette touche : rien ne part");
                        Some((text.to_string(), false))
                    } else if let Some(identity) = away {
                        let mut keys = self.settings.whisper_keys.iter();
                        let key = keys.find(|k| k.identity == identity);
                        let name = key.map_or("?", |k| k.name.as_str());
                        let text = tf!("{} n'apparaît pas ici, mais t'entend peut-être", name);
                        Some((text, active))
                    } else {
                        person.map(|c| match v.no_whisper(c) {
                            Some(why) => (why, false),
                            None if active => (tf!("Tu chuchotes à {}", c.nickname), true),
                            None => (tf!("Chuchoter à {}", c.nickname), false),
                        })
                    };
                    (
                        whisper,
                        v.listening.get(&v.me).map(|ch| v.channel_name(*ch)),
                    )
                });
                if let Some((whisper, listen)) = status
                    && (whisper.is_some() || listen.is_some())
                {
                    egui::TopBottomPanel::bottom("voice_status")
                        .show_separator_line(false)
                        .frame(
                            egui::Frame::new()
                                .fill(theme::mix(p.rail, p.accent, 0.12))
                                .inner_margin(egui::Margin::symmetric(10, 6)),
                        )
                        .show_inside(ui, |ui| {
                            if let Some((text, active)) = whisper {
                                ui.horizontal(|ui| {
                                    ui.label(icons::text_sized(
                                        icons::WHISPER,
                                        "",
                                        13.5,
                                        Some(p.accent),
                                    ));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text).size(14.0).color(if active {
                                                p.accent
                                            } else {
                                                p.text
                                            }),
                                        )
                                        .truncate(),
                                    );
                                });
                            }
                            if let Some(ch) = listen {
                                ui.horizontal(|ui| {
                                    ui.label(icons::text_sized(
                                        icons::HEARING,
                                        "",
                                        13.5,
                                        Some(p.accent),
                                    ));
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(tf!("Tu écoutes « {} »", ch))
                                                .small()
                                                .color(p.text),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if icons::button_with(
                                                ui,
                                                icons::CLOSE,
                                                tr("Arrêter d'écouter"),
                                                20.0,
                                                None,
                                                false,
                                            )
                                            .clicked()
                                            {
                                                actions.push(Action::Listen(None));
                                            }
                                        },
                                    );
                                });
                            }
                        });
                    // Le voyant de chuchotement doit s'éteindre de lui-même.
                    ui.ctx().request_repaint_after(Duration::from_millis(250));
                }
                let Some(v) = &self.view else { return };
                tour::mark(ctx, Spot::Channels, ui.available_rect_before_wrap());
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                tree::Tree::new(ui, v, &speaking, me_talking, &self.controls, &self.lobby, &friends)
                                    .folding(self.settings.folded.get(&v.fingerprint))
                                    .show_all(ui, &mut actions);
                                // Le vide sous les canaux : clic droit pour créer un
                                // canal, et dépôt d'un canal pour le mettre à la fin.
                                let rest = egui::vec2(
                                    ui.available_width(),
                                    ui.available_height().max(48.0),
                                );
                                let (rect, r) = ui.allocate_exact_size(rest, egui::Sense::click());
                                theme::ground(&r);
                                if r.clicked() && !v.picked.is_empty() {
                                    actions.push(Action::Unpick);
                                }
                                if r.dnd_hover_payload::<DragChannel>().is_some() {
                                    ui.painter().hline(
                                        rect.x_range(),
                                        rect.top() + 2.0,
                                        egui::Stroke::new(2.0_f32, p.accent),
                                    );
                                }
                                if let Some(d) = r.dnd_release_payload::<DragChannel>() {
                                    actions.push(Action::MoveChannel {
                                        channel: d.0,
                                        parent: None,
                                        before: None,
                                    });
                                }
                                if v.may(rights::CREATE | rights::CHANNELS) {
                                    r.context_menu(|ui| {
                                        if icons::item(ui, icons::ADD, tr("Créer un canal"))
                                            .clicked()
                                        {
                                            actions.push(Action::CreateRoot);
                                            ui.close();
                                        }
                                    });
                                }
                            });
                    });
            });

        if let Some(v) = &self.view {
            tree::user_ghost(ctx, v);
            tree::channel_ghost(ctx, v);
        }
        for a in actions {
            self.apply(a);
        }
    }

    /// Micro, son et partage d'écran.
    fn ui_voice_buttons(&self, ui: &mut egui::Ui, size: f32, actions: &mut Vec<Action>) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let muted = self.controls.muted.load(Ordering::Relaxed);
        let deaf = self.controls.deafened.load(Ordering::Relaxed);
        let (icon, tip) = if muted {
            (icons::MIC_OFF, tr("Réactiver le micro"))
        } else {
            (icons::MIC, tr("Couper le micro"))
        };
        let mut tip = self.with_shortcut(tip, keys::Act::Mute);
        let talking = self.controls.transmitting.load(Ordering::Relaxed);
        if !muted {
            tip += "\n";
            tip += if talking {
                tr("On t'entend")
            } else {
                tr("Ta voix ne part pas en ce moment")
            };
        }
        // L'alerte est passée : le micro le rappelle à qui le survole.
        for name in v.carriers.iter().filter_map(|id| v.clients.get(id)) {
            tip += "\n";
            tip += &tf!("Les spectateurs de {} t'entendent aussi.", name.nickname);
        }
        // Je parle, micro coupé : le bouton appelle une fois, puis se tait.
        let call = egui::Id::new("micro-appelle");
        if self.controls.unheard.swap(false, Ordering::Relaxed) && muted {
            motion::kick(ui.ctx(), call);
        }
        let painted = motion::painted(ui);
        let mic = round_button(ui, icon, &tip, muted.then_some(p.red), size);
        // Mes braises, autour du micro : la preuve que ma voix part.
        if talking && !muted {
            let level = lobby::level(&self.controls, v.me, true);
            flame::ember_ring(ui.painter(), mic.rect.center(), size / 2.0, level, p.hover);
        }
        let nudge = motion::shake(motion::since(ui.ctx(), call, motion::AMPLE), 4.0);
        painted.shift(ui, egui::vec2(nudge, 0.0));
        if mic.clicked() {
            actions.push(Action::ToggleMute);
        }
        let (icon, tip) = if deaf {
            (icons::HEADSET_OFF, tr("Réactiver le son"))
        } else {
            (icons::HEADSET, tr("Couper le son (et le micro)"))
        };
        let tip = self.with_shortcut(tip, keys::Act::Deafen);
        let sound = round_button(ui, icon, &tip, deaf.then_some(p.red), size);
        tour::mark(ui.ctx(), Spot::Voice, mic.rect.union(sound.rect));
        if sound.clicked() {
            actions.push(Action::ToggleDeaf);
        }
        if v.sharing || v.may_in(v.my_channel(), rights::SHARE) {
            let (icon, tip) = if v.sharing {
                (icons::SCREEN_STOP, tr("Arrêter le partage d'écran"))
            } else {
                (icons::SCREEN, tr("Partager ton écran avec le canal"))
            };
            let tip = self.with_shortcut(tip, keys::Act::Share);
            let r = round_button(ui, icon, &tip, v.sharing.then_some(p.accent), size);
            tour::mark(ui.ctx(), Spot::Share, r.rect);
            if r.clicked() {
                actions.push(Action::ToggleShare);
            }
        }
    }

    fn ui_self_bar(&mut self, ui: &mut egui::Ui, me_talking: bool, actions: &mut Vec<Action>) {
        let p = pal();
        let purse = self.purse();
        let Some(v) = &self.view else { return };
        let muted = self.controls.muted.load(Ordering::Relaxed);
        let deaf = self.controls.deafened.load(Ordering::Relaxed);
        let nick = v.nick(v.me);
        let level = if me_talking {
            lobby::level(&self.controls, v.me, true)
        } else {
            0.0
        };
        let mood = match (deaf, muted) {
            _ if v.my().is_some_and(|c| v.away(c, me_talking)) => flame::Mood::Away,
            (true, _) => flame::Mood::Deaf,
            (_, true) => flame::Mood::Mute,
            _ if me_talking => flame::Mood::Talking,
            _ => flame::Mood::Calm,
        };
        ui.horizontal(|ui| {
            // Ma flamme se glisse sur un canal, comme les autres personnes.
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(40.0), egui::Sense::hover());
            look::paint_flame(ui, rect.center(), 20.0, &nick, self.my_face(), mood, level);
            let grab = ui
                .interact(rect, ui.id().with("moi"), egui::Sense::click_and_drag())
                .on_hover_text(tr("Ton profil. Glisse-toi sur un canal pour y entrer"));
            if grab.clicked() {
                actions.push(Action::Card(profile::Card {
                    identity: self.my_identity.clone(),
                    name: nick.clone(),
                    anchor: rect,
                }));
            }
            grab.dnd_set_drag_payload(DragUser(v.me));
            // Mon solde, seul à droite, à mi-hauteur de ma flamme.
            let gap = ui.spacing().item_spacing.x;
            let side = purse.as_ref().map_or(0.0, |s| s.width(ui) + gap);
            let width = (ui.available_width() - side).max(40.0);
            ui.allocate_ui(egui::vec2(width, 40.0), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let font = theme::bold_font(15.0);
                    let r = emoji::line(ui, &nick, font, p.strong, egui::Sense::click())
                        .on_hover_text(tr("Changer de pseudo"));
                    if r.clicked() {
                        actions.push(Action::Rename);
                    }
                    let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                    let state = if deaf && muted {
                        Some(tr("Son et micro coupés"))
                    } else if deaf {
                        Some(tr("Son coupé"))
                    } else if muted {
                        Some(tr("Micro coupé"))
                    } else {
                        None
                    };
                    let line = match state {
                        Some(s) => RichText::new(s).color(p.red).small(),
                        None => RichText::new(&tag).color(p.dim).small(),
                    };
                    let label = egui::Label::new(line)
                        .truncate()
                        .sense(egui::Sense::click());
                    let r = ui.add(label).on_hover_text(tf!(
                        "{}{}\nClique pour copier ton code ami et le donner à qui veut t'ajouter",
                        nick,
                        tag
                    ));
                    if r.clicked() {
                        actions.push(Action::CopyFriendCode);
                    }
                });
            });
            if purse.is_some_and(|s| s.ui(ui)) {
                actions.push(Action::OpenSparks);
            }
        });
        ui.add_space(6.0);
        // Micro coupé, mais le stream l'entend : cela doit se voir sans chercher.
        if muted && self.controls.on_air.load(Ordering::Relaxed) {
            let live = self.controls.to_viewers.load(Ordering::Relaxed);
            let ink = if live { theme::INK } else { p.strong };
            egui::Frame::new()
                .fill(if live { theme::ORANGE } else { p.rail })
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text = tr("Micro coupé ici, mais tes spectateurs t'entendent.");
                    ui.add(egui::Label::new(RichText::new(text).size(13.0).color(ink)).wrap());
                    ui.add_space(4.0);
                    if Btn::plain(tr("Couper aussi pour eux")).small().show(ui) {
                        actions.push(Action::MuteStream);
                    }
                });
            ui.add_space(6.0);
        }
        ui.horizontal(|ui| {
            // Cinq boutons au plus : ils rétrécissent avec le panneau.
            let gap = 6.0;
            ui.spacing_mut().item_spacing.x = gap;
            let size = ((ui.available_width() - 4.0 * gap) / 5.0).min(44.0);
            self.ui_voice_buttons(ui, size, actions);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let tip = tr("Quitter le serveur");
                if round_button(ui, icons::LEAVE, tip, None, size).clicked() {
                    actions.push(Action::Leave);
                }
                if round_button(ui, icons::SETTINGS, tr("Réglages"), None, size).clicked() {
                    actions.push(Action::OpenSettings);
                }
            });
        });
        if self.controls.mode() == TransmitMode::PushToTalk {
            let hint = if ptt::GLOBAL {
                tf!(
                    "Maintenir « {} » pour parler",
                    ptt::combo_name(self.settings.ptt_key)
                )
            } else {
                tr("Maintenir F9 ou ce bouton pour parler").to_string()
            };
            let r =
                ui.add(egui::Button::new(RichText::new(hint).small()).sense(egui::Sense::drag()));
            self.ptt_button = r.is_pointer_button_down_on();
        } else {
            self.ptt_button = false;
        }
    }

    /// Bas de la colonne des réglages : ma voix reste sous la main.
    fn ui_desk_bar(&mut self, ui: &mut egui::Ui) {
        if self.view.is_none() {
            return;
        }
        let mut actions = Vec::new();
        let talking = self.controls.transmitting.load(Ordering::Relaxed);
        let pad = egui::Margin::symmetric(12, 10);
        egui::Frame::new()
            .inner_margin(pad)
            .show(ui, |ui| self.ui_self_bar(ui, talking, &mut actions));
        for a in actions {
            self.apply_ctx(ui.ctx(), a);
        }
    }

    /// Panneau de droite : description de ce qu'on lit, ou membres par rôle.
    fn ui_members(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let ctx = ui.ctx().clone();
        let mut actions: Vec<Action> = Vec::new();
        let mut edit = false;
        let friends: HashSet<String> = self
            .settings
            .friends
            .iter()
            .map(|f| f.identity.clone())
            .collect();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.side_tab() == 2 {
                    self.ui_info(ui, &mut actions, &mut edit);
                    return;
                }
                ui.spacing_mut().item_spacing.y = 2.0;
                let Some(v) = &self.view else { return };
                for role in v.role_order() {
                    let mut list: Vec<&ClientInfo> =
                        v.clients.values().filter(|c| v.key_of(c) == role).collect();
                    if list.is_empty() {
                        continue;
                    }
                    list.sort_by_key(|c| c.nickname.to_lowercase());
                    ui.add_space(6.0);
                    let head = format!("{} · {}", v.role_name(role).to_uppercase(), list.len());
                    let plain = role == 0;
                    let ink = if plain { p.text } else { v.role_color(role) };
                    let tone = if plain { p.dim } else { ink };
                    let font = egui::FontId::proportional(13.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let icon = v.role_icon(role);
                        if icon != look::RoleIcon::None {
                            let size = egui::Vec2::splat(15.0);
                            let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            icon.paint(ui, r.center(), 15.0, tone);
                        }
                        emoji::line(ui, &head, font, tone, egui::Sense::hover());
                    });
                    for c in list {
                        let bot = v.is_bot(c);
                        let sub = if bot {
                            tr("BOT").to_string()
                        } else {
                            v.channel_name(c.channel)
                        };
                        let r = person_row(
                            ui,
                            &c.nickname,
                            v.face(&c.identity),
                            ink,
                            &sub,
                            friends.contains(&c.identity),
                            Some(true),
                        );
                        if v.picked.contains(&c.id) {
                            let line = egui::Stroke::new(1.5_f32, p.accent);
                            let inside = egui::StrokeKind::Inside;
                            ui.painter().rect_stroke(r.rect, 14.0, line, inside);
                            let at = r.rect.left_center() + egui::vec2(33.0, -11.0);
                            pick::badge(ui.painter(), at, 7.0);
                        }
                        if c.id == v.me || !bot && can_move(v, c) {
                            r.dnd_set_drag_payload(DragUser(c.id));
                        }
                        if pick::clicked(&r, v, c, &mut actions) {
                            // Choisie, ou retirée du groupe.
                        } else if r.double_clicked() && c.id != v.me {
                            actions.push(Action::OpenDm(c.id));
                        } else if r.clicked() {
                            actions.push(Action::Card(profile::Card {
                                identity: c.identity.clone(),
                                name: c.nickname.clone(),
                                anchor: r.rect,
                            }));
                        }
                        if c.id != v.me || v.grouped(c.id) {
                            user_menu(&r, v, c, &self.controls, &friends, &mut actions);
                        }
                    }
                }
            });
        if edit {
            self.settings_open = true;
            self.settings_tab = prefs::PROFILE;
        }
        for a in actions {
            self.apply_ctx(&ctx, a);
        }
    }

    /// Actions qui ont besoin du contexte egui (connexion à un autre serveur).
    fn apply_ctx(&mut self, ctx: &egui::Context, a: Action) {
        if let Action::ConnectTo(address) = a {
            let password = self
                .settings
                .servers
                .iter()
                .find(|b| b.address == address)
                .and_then(|b| b.password.clone())
                .unwrap_or_default();
            self.disconnect();
            self.page = Page::Home;
            self.form_server = address;
            self.form_password = password;
            self.connect(ctx);
        } else if let Action::Call(identity) = a {
            self.call_friend(ctx, &identity);
        } else if let Action::CopyFriendCode = a {
            match self.my_friend_code() {
                Some(code) => {
                    ctx.copy_text(code);
                    self.await_friends();
                    self.toast(tr("Code ami copié."), false);
                }
                None => self.toast(tr("Choisis d'abord un pseudo dans les réglages."), true),
            }
        } else {
            self.apply(a);
        }
    }

    fn apply(&mut self, a: Action) {
        match a {
            Action::Join(ch) => {
                let Some(v) = &self.view else { return };
                if v.my_channel() == ch {
                    return;
                }
                if v.text_only(ch) {
                    self.read_channel(ch);
                    return;
                }
                self.chat.cancel_click();
                if v.locked_out(ch) {
                    let why = v.why_locked_out(ch);
                    self.toast(why, true);
                    return;
                }
                self.enter_channel(ch, None);
            }
            Action::Card(card) => self.show_card(card),
            Action::Block(id, what) => {
                let known = self.view.as_ref().and_then(|v| v.clients.get(&id)).cloned();
                if let Some(c) = known {
                    self.block(&c.identity, &c.nickname, what);
                }
            }
            Action::Read(ch) => self.read_channel(ch),
            Action::Unread(ch) => {
                if let Some(v) = &mut self.view {
                    v.forget(ch);
                }
                self.send(ClientMsg::ReadChannel {
                    channel: ch,
                    open: false,
                    password: None,
                });
            }
            Action::Rename => {
                let name = match &self.view {
                    Some(v) => v.nick(v.me),
                    None => self.settings.nickname.clone(),
                };
                self.dialog = Dialog::Nickname(name);
            }
            Action::Pin(id, pinned) => self.send(ClientMsg::PinMessage { id, pinned }),
            Action::GoTo(id) => self.go_to(id),
            Action::OpenLink(link) => self.open_link(link),
            Action::CopyLink(id) => self.copy_link(id),
            Action::Games => self.open_games(),
            Action::WatchGame(ch) => self.watch_game(ch),
            Action::Fold(ch, fold) => self.fold(&[ch], fold),
            Action::FoldAll(fold) => {
                let all: Vec<ChannelId> = self
                    .view
                    .iter()
                    .flat_map(|v| v.channels.keys().copied())
                    .collect();
                self.fold(&all, fold);
            }
            Action::CreateSub(parent) => {
                // Le nouveau canal doit se voir.
                self.fold(&[parent], false);
                let admin = self.view.as_ref().is_some_and(|v| v.may(rights::CHANNELS));
                self.dialog = Dialog::CreateChannel {
                    parent: Some(parent),
                    name: String::new(),
                    password: String::new(),
                    permanent: admin,
                    text_only: false,
                    private: false,
                    guests: Vec::new(),
                }
            }
            Action::DeleteChannel(ch) => self.dialog = Dialog::DeleteChannel(ch),
            Action::CreateRoot => {
                let admin = self.view.as_ref().is_some_and(|v| v.may(rights::CHANNELS));
                self.dialog = Dialog::CreateChannel {
                    parent: None,
                    name: String::new(),
                    password: String::new(),
                    permanent: admin,
                    text_only: false,
                    private: false,
                    guests: Vec::new(),
                }
            }
            Action::EditChannel(ch) => self.open_channel_desk(ch, false),
            Action::EditAccess(ch) => self.open_channel_desk(ch, true),
            Action::MoveChannel {
                channel,
                parent,
                before,
            } => self.send(ClientMsg::MoveChannel {
                channel,
                parent,
                before,
            }),
            Action::OpenDm(id) => {
                let who = self.view.as_ref().map(|v| {
                    let c = v.clients.get(&id);
                    let dm = v.dms.get(&id).map(|dm| &dm.identity);
                    let identity = c.map(|c| &c.identity).or(dm);
                    (identity.cloned().unwrap_or_default(), v.nick(id))
                });
                let (identity, name) = who.unwrap_or_default();
                self.open_dm(id, identity, name);
            }
            Action::WriteTo(identity) => self.write_to(&identity),
            Action::Type(text) => {
                // Un message commencé n'est pas perdu, sauf une autre commande.
                if self.chat_input.trim().is_empty() || self.chat_input.starts_with(['!', '/']) {
                    self.chat_input = text;
                }
                self.show_chat();
                self.chat.write_focus = true;
            }
            Action::Send(msg) => self.send(msg),
            Action::Watch(id) => self.tune(id, false),
            Action::WatchTwitch(id) => self.open_twitch(id),
            Action::WatchBeside(tile) => self.tune(tile, true),
            Action::Kick(clients) => {
                self.dialog = Dialog::Kick {
                    clients,
                    reason: String::new(),
                }
            }
            Action::Ban(who) => {
                self.dialog = Dialog::Ban {
                    who,
                    reason: String::new(),
                    time: ban::Span::default(),
                }
            }
            Action::Move(ids, ch) => self.move_all(&ids, ch),
            Action::Hush(ids, off) => self.hush(&ids, off),
            Action::Pick(id) => {
                if let Some(v) = &mut self.view
                    && !v.picked.remove(&id)
                {
                    v.picked.insert(id);
                }
            }
            Action::Unpick => {
                if let Some(v) = &mut self.view {
                    v.picked.clear();
                }
            }
            Action::SetRole(id, key) => {
                self.send(ClientMsg::AssignRole {
                    client: id,
                    role: key,
                });
            }
            Action::SetSilence(s) => self.send(ClientMsg::SetChannelSilence(s)),
            Action::SetRule(rule) => self.send(ClientMsg::SetChannelRule(rule)),
            Action::AddFriend(id) => {
                let name = self
                    .view
                    .as_mut()
                    .and_then(|v| v.sent_requests.insert(id).then(|| v.nick(id)));
                if let Some(name) = name {
                    self.send(ClientMsg::FriendRequest {
                        client: id,
                        rendezvous: self.settings.rendezvous.clone(),
                    });
                    self.toast_to(
                        tf!("Demande d'ami envoyée à {}.", name),
                        false,
                        Go::Person(id),
                    );
                }
            }
            Action::AnswerFriend(id, accept) => {
                let client = self.view.as_mut().and_then(|v| {
                    v.friend_requests.retain(|r| *r != id);
                    v.clients.get(&id).cloned()
                });
                self.send(ClientMsg::FriendAnswer {
                    client: id,
                    accept,
                    rendezvous: if accept {
                        self.settings.rendezvous.clone()
                    } else {
                        String::new()
                    },
                });
                if let (true, Some(c)) = (accept, client) {
                    self.note_friend(&c, true);
                    self.toast_to(
                        tf!("{} fait maintenant partie de tes amis.", c.nickname),
                        false,
                        Go::Person(id),
                    );
                }
            }
            Action::RemoveFriend(identity) => {
                self.settings.friends.retain(|f| f.identity != identity);
                self.settings.save();
            }
            Action::AskAddFriend => self.dialog = Dialog::AddFriend(String::new()),
            Action::DropInvite(code) => {
                self.settings.invites.retain(|i| i.code != code);
                self.settings.save();
            }
            Action::AnswerAsk(identity, accept) => self.answer_ask(&identity, accept),
            Action::ConnectTo(_) | Action::CopyFriendCode => {}
            Action::OpenSettings => self.settings_open = true,
            Action::OpenSparks => {
                self.settings_open = true;
                self.settings_tab = prefs::SPARKS;
            }
            Action::MuteStream => {
                self.settings.stream_voice = false;
                self.settings.save();
            }
            Action::Leave if self.trial.is_some() => self.end_trial(),
            Action::Leave => self.dialog = Dialog::ConfirmLeave,
            Action::Call(_) => {}
            Action::ShowFlame(identity, name) => self.show_flame(identity, name),
            Action::GiveWish(identity, item) => self.give_wish(identity, item),
            Action::AskPoke(client) => {
                self.dialog = Dialog::Poke {
                    client,
                    message: String::new(),
                    voice: self.settings.poke_voice,
                    chosen: poke_ui::Chosen::new(self.settings.poke_style),
                }
            }
            Action::Reveal(id) => {
                if let Some(v) = &mut self.view {
                    v.toggle_veil(id);
                }
            }
            Action::DeleteMessage(id) => self.delete_message(id),
            Action::WhisperKey(id) => {
                if let Some(c) = self.view.as_ref().and_then(|v| v.clients.get(&id)) {
                    let (identity, name) = (c.identity.clone(), c.nickname.clone());
                    self.keys.choose(keys::Purpose::Person {
                        identity: identity.clone(),
                        name: name.clone(),
                    });
                    self.dialog = Dialog::WhisperKey { identity, name };
                }
            }
            Action::SetOpenListen(channel, open) => {
                self.send(ClientMsg::SetOpenListen { channel, open })
            }
            Action::Listen(channel) => self.send(ClientMsg::Listen { channel }),
            Action::React(id, emoji) => {
                self.settings.use_emoji(&emoji);
                self.send(ClientMsg::React { id, emoji });
                self.sparks_did(sparks::Deed::Quest(zogmate_registre::rules::Quest::React));
            }
            Action::OpenServer => {
                if self.view.is_some() {
                    self.page = Page::Server;
                }
            }
            Action::ToggleMute => {
                self.controls.toggle_muted();
                self.sync_state();
                self.mic_wanted();
            }
            Action::ToggleDeaf => {
                self.controls.toggle_deafened();
                self.sync_state();
            }
            Action::ToggleShare => {
                let Some(v) = &self.view else { return };
                if v.sharing {
                    self.cmd(Command::StopShare);
                    // Sans attendre que la capture ait fini de se fermer.
                    self.stage.unshare();
                } else {
                    self.open_share_picker();
                }
            }
        }
    }

    /// Affiche la conversation privée avec cette personne, présente ou non.
    fn open_dm(&mut self, id: ClientId, identity: String, name: String) {
        self.close_card();
        self.page = Page::Server;
        if let Some(v) = &mut self.view {
            if !v.dms.contains_key(&id) {
                self.keep.restore(v, id, &identity);
            }
            self.keep.set_closed(&identity, false);
            let dm = v.dms.entry(id).or_default();
            dm.name = name;
            dm.identity = identity;
            dm.unread = 0;
            v.tab = ChatTab::Dm(id);
            self.scroll_to_bottom = true;
            self.chat.write_focus = true;
        }
        self.show_chat();
    }

    fn nick_of(&self, id: ClientId) -> String {
        let nick = self.view.as_ref().map(|v| v.nick(id));
        nick.unwrap_or_default()
    }

    fn crowd_of(&self, ids: &[ClientId]) -> String {
        let view = self.view.as_ref();
        view.map(|v| v.crowd(ids)).unwrap_or_default()
    }

    fn names_of(&self, ids: &[ClientId]) -> String {
        let view = self.view.as_ref();
        view.map(|v| v.names(ids)).unwrap_or_default()
    }

    /// Ceux qui ne sont pas partis depuis.
    fn still_here(&self, ids: &[ClientId]) -> Vec<ClientId> {
        let here = |id: &ClientId| {
            self.view
                .as_ref()
                .is_some_and(|v| v.clients.contains_key(id))
        };
        ids.iter().copied().filter(here).collect()
    }

    /// Titre d'une boîte de dialogue, et la phrase qui dit ce qui va se passer.
    fn dialog_title(&self, dialog: &Dialog) -> (String, String) {
        let (title, hint): (&str, &str) = match dialog {
            Dialog::PrivilegeKey(_) => (
                tr("Devenir administrateur"),
                tr("Colle la clé que le serveur a affichée à son premier démarrage."),
            ),
            Dialog::CreateChannel { parent: None, .. } => (tr("Créer un canal"), ""),
            Dialog::CreateChannel {
                parent: Some(c), ..
            } => {
                let inside = self.view.as_ref().map(|v| v.channel_name(*c));
                let hint = tf!("Dans « {} ».", inside.unwrap_or_default());
                return (tr("Créer un canal").into(), hint);
            }
            Dialog::ChannelPassword { .. } => (tr("Ce canal a un mot de passe"), ""),
            Dialog::Nickname(_) => (tr("Changer de pseudo"), ""),
            Dialog::OtherServer(_) => (tr("Message d'un autre serveur"), ""),
            Dialog::Kick { clients, .. } => {
                let nick = self.crowd_of(clients);
                let hint = if clients.len() > 1 {
                    let names = self.names_of(clients);
                    tf!("{} quittent le serveur, mais peuvent revenir.", names)
                } else {
                    tf!("{} quitte le serveur, mais peut revenir.", nick)
                };
                return (tf!("Expulser {} ?", nick), hint);
            }
            Dialog::Ban { who, time, .. } => return self.ban_title(who, *time),
            Dialog::DeleteChannel(c) => {
                let name = self.view.as_ref().map(|v| v.channel_name(*c));
                return (
                    tf!("Supprimer « {} » ?", name.unwrap_or_default()),
                    tr("Son tchat disparaît aussi. On ne peut pas revenir en arrière.").into(),
                );
            }
            Dialog::ServerPassword(_) => (tr("Ce serveur a un mot de passe"), ""),
            Dialog::Rules { .. } => (
                tr("Le règlement du serveur"),
                tr("Ton micro et le son restent coupés jusqu'à ta réponse."),
            ),
            Dialog::RenameFolder { .. } => (tr("Nom du dossier"), ""),
            Dialog::AddFriend(_) => (
                tr("Ajouter un ami"),
                tr("Son code suffit, même si vous n'avez jamais partagé de serveur."),
            ),
            Dialog::EditFavorite {
                original: Some(_), ..
            } => (tr("Modifier le serveur"), ""),
            Dialog::EditFavorite { .. } => (tr("Ajouter un serveur"), ""),
            Dialog::Poke { client, .. } => {
                let hint = tr("Un son, et sa fenêtre tremble. Sauf si les pokes sont coupés.");
                return (tf!("Poker {}", self.nick_of(*client)), hint.into());
            }
            Dialog::ConfirmLeave => (
                tr("Quitter le serveur ?"),
                tr("Tu seras déconnecté du salon vocal."),
            ),
            Dialog::NewCard(_, draft) => (draft.title(), ""),
            Dialog::WhisperKey { name, .. } => {
                return (tf!("Chuchoter à {}", name), String::new());
            }
            Dialog::None => ("", ""),
        };
        (title.into(), hint.into())
    }

    fn ui_dialog(&mut self, ctx: &egui::Context) {
        if matches!(self.dialog, Dialog::None) {
            self.dialog_shown = false;
            return;
        }
        let mut dialog = std::mem::replace(&mut self.dialog, Dialog::None);
        let mut keep = true;
        let mut leave = false;
        let mut pending_action: Option<Action> = None;
        let mut friend_code: Option<zogmate_client::friendcode::FriendCode> = None;
        let mut invite: Option<(String, String)> = None;
        let mut copied_code = false;
        let mut unlock: Option<(ChannelId, Option<String>)> = None;
        let mut retry = false;
        let first_try = self.form_password.is_empty();
        let mut follow: Option<zogmate_proto::MessageLink> = None;
        // Première image de cette boîte : son champ principal prend le focus.
        let first = !std::mem::replace(&mut self.dialog_shown, true);
        let admin = self.view.as_ref().is_some_and(|v| v.may(rights::CHANNELS));
        let (title, hint) = self.dialog_title(&dialog);
        let width = match &dialog {
            Dialog::Rules { .. } => 520.0,
            Dialog::Ban { .. } => 500.0,
            _ => 440.0,
        };
        let open = form::dialog(ctx, "dialog", width, &title, &hint, |ui| {
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
            match &mut dialog {
                Dialog::None => keep = false,
                Dialog::PrivilegeKey(key) => {
                    let edit = egui::TextEdit::singleline(key).hint_text(tr("Colle la clé ici"));
                    let r = form::field(ui, tr("Clé"), "", edit);
                    if first {
                        r.request_focus();
                    }
                    let valid = !key.trim().is_empty();
                    if buttons(ui, tr("Devenir administrateur"), valid, &mut keep)
                        || (enter && valid)
                    {
                        self.send(ClientMsg::UsePrivilegeKey {
                            key: key.trim().to_string(),
                        });
                        keep = false;
                    }
                }
                Dialog::CreateChannel {
                    parent,
                    name,
                    password,
                    permanent,
                    text_only,
                    private,
                    guests,
                } => {
                    if admin {
                        let kinds = [(false, tr("Vocal")), (true, tr("Textuel"))];
                        form::segments(ui, text_only, &kinds);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(bold(tr("Nom"), 14.0));
                        let hint = tr("Par exemple Jeux");
                        let r = emoji::field(ui, "canal", name, 40, hint);
                        if first {
                            r.request_focus();
                        }
                    });
                    let edit = egui::TextEdit::singleline(password)
                        .password(true)
                        .hint_text(tr("Facultatif"));
                    form::field(ui, tr("Mot de passe"), "", edit);
                    if !*text_only && admin {
                        form::toggle(ui, permanent, tr("Le garder quand il est vide"), "");
                    } else if !*text_only {
                        form::note(ui, tr("Il disparaît quand il est vide."));
                    }
                    if let Some(v) = self.view.as_ref().filter(|v| v.hidden.is_some()) {
                        form::toggle(ui, private, tr("Canal privé"), tr(rules::PRIVATE_TIP));
                        if *private {
                            server_ui::guest_list(self, ui, v, guests);
                        }
                    }
                    let valid = !name.trim().is_empty();
                    if buttons(ui, tr("Créer le canal"), valid, &mut keep) || (enter && valid) {
                        let name = name.trim().to_string();
                        let password = Some(password.clone()).filter(|p| !p.is_empty());
                        self.send(if *private {
                            ClientMsg::CreatePrivateChannel {
                                name,
                                parent: *parent,
                                password,
                                permanent: *permanent,
                                text_only: *text_only,
                                guests: guests.clone(),
                            }
                        } else if *text_only {
                            ClientMsg::CreateTextChannel {
                                name,
                                parent: *parent,
                                password,
                            }
                        } else {
                            ClientMsg::CreateChannel {
                                name,
                                parent: *parent,
                                password,
                                permanent: *permanent,
                            }
                        });
                        keep = false;
                    }
                }
                Dialog::ChannelPassword {
                    channel,
                    password,
                    read,
                } => {
                    let edit = egui::TextEdit::singleline(password).password(true);
                    let r = form::field(ui, tr("Mot de passe"), "", edit);
                    if first {
                        r.request_focus();
                    }
                    let label = if *read {
                        tr("Lire la discussion")
                    } else {
                        tr("Entrer")
                    };
                    if buttons(ui, label, true, &mut keep) || enter {
                        let password = Some(password.clone());
                        if *read {
                            unlock = Some((*channel, password));
                        } else {
                            self.enter_channel(*channel, password);
                        }
                        keep = false;
                    }
                }
                Dialog::NewCard(target, draft) => {
                    if let Some(body) = draft.form(ui, first, &mut keep) {
                        self.send(ClientMsg::ChatCard {
                            target: target.clone(),
                            body,
                            marks: self.chat.next.marks,
                        });
                        self.scroll_to_bottom = true;
                        keep = false;
                    }
                }
                Dialog::Nickname(name) => {
                    let r = emoji::field(ui, "pseudo", name, 32, tr("Ton pseudo"));
                    if first {
                        r.request_focus();
                    }
                    ui.label(
                            RichText::new(tf!(
                                "Visible tout de suite par tout le monde. Ton tag #{} ne change pas : tes amis te retrouvent toujours.",
                                zogmate_proto::tag_of(&self.my_identity)
                            ))
                            .color(pal().dim)
                            .small(),
                        );
                    let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                    copied_code |= profile::my_tag(ui, &tag, self.my_friend_code().is_some());
                    let wanted = name.trim().to_string();
                    let valid = !wanted.is_empty();
                    if buttons(ui, tr("Enregistrer"), valid, &mut keep) || (enter && valid) {
                        match &self.view {
                            Some(v) if v.nick(v.me) == wanted => {}
                            Some(_) => {
                                self.send(ClientMsg::SetNickname { nickname: wanted });
                            }
                            None => {
                                self.settings.nickname = wanted;
                                self.settings.save();
                            }
                        }
                        keep = false;
                    }
                }
                Dialog::OtherServer(link) => {
                    ui.label(tf!(
                        "Ce message se trouve sur {}. S'y connecter maintenant ?",
                        link.address
                    ));
                    if self.view.is_some() {
                        ui.label(
                            RichText::new(tr("Tu quitteras le serveur actuel."))
                                .color(pal().dim)
                                .small(),
                        );
                    }
                    if buttons(ui, tr("Rejoindre le serveur"), true, &mut keep) || enter {
                        follow = Some(link.clone());
                        keep = false;
                    }
                }
                Dialog::Kick { clients, reason } => {
                    let nick = self.crowd_of(clients);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(bold(tf!("Motif, visible par {}", nick), 14.0));
                        emoji::field(ui, "motif", reason, 200, tr("Facultatif"));
                    });
                    let label = tf!("Expulser {}", nick);
                    let ok = form::Btn::danger(&label).icon(icons::LEAVE);
                    if finish(ui, ok, &mut keep) {
                        for client in self.still_here(clients) {
                            self.send(ClientMsg::Kick {
                                client,
                                reason: reason.clone(),
                            });
                        }
                        keep = false;
                    }
                }
                Dialog::Ban { who, reason, time } => {
                    let nick = self.ban_nick(who);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(bold(tr("Pour combien de temps"), 14.0));
                        time.pick(ui);
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 7.0;
                        ui.label(bold(tf!("Motif, visible par {}", nick), 14.0));
                        emoji::field(ui, "motif", reason, 200, tr("Facultatif"));
                    });
                    let label = tf!("Bannir {}", nick);
                    let ok = form::Btn::danger(&label).icon(icons::BLOCK);
                    if finish(ui, ok, &mut keep) {
                        self.send_ban(who, reason, *time);
                        keep = false;
                    }
                }
                Dialog::DeleteChannel(channel) => {
                    let ok = form::Btn::danger(tr("Supprimer le canal")).icon(icons::DELETE);
                    if finish(ui, ok, &mut keep) {
                        self.send(ClientMsg::DeleteChannel { channel: *channel });
                        keep = false;
                    }
                }
                Dialog::ServerPassword(word) => {
                    let error = if first_try {
                        ""
                    } else {
                        tr("Ce n'est pas le bon. Demande-le à la personne qui t'a invité.")
                    };
                    let edit = egui::TextEdit::singleline(word).password(true);
                    let r = form::field(ui, tr("Mot de passe"), error, edit);
                    if first {
                        r.request_focus();
                    }
                    let valid = !word.is_empty();
                    if buttons(ui, tr("Entrer"), valid, &mut keep) || (enter && valid) {
                        self.form_password = word.clone();
                        retry = true;
                        keep = false;
                    }
                }
                Dialog::Rules { text, hash } => {
                    egui::Frame::new()
                        .fill(pal().panel)
                        .corner_radius(18)
                        .inner_margin(egui::Margin::symmetric(20, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::vertical()
                                .max_height(300.0)
                                .show(ui, |ui| {
                                    emoji::paragraph(ui, text, 15.0, pal().text);
                                });
                        });
                    form::ending(ui, |ui| {
                        if form::Btn::main(tr("J'accepte")).show(ui) {
                            if let Some(v) = &self.view {
                                self.settings
                                    .accepted_rules
                                    .insert(v.fingerprint.clone(), hash.clone());
                                self.settings.save();
                            }
                            self.rules_due = None;
                            keep = false;
                        }
                        if form::Btn::quiet(tr("Quitter")).show(ui) {
                            keep = false;
                            leave = true;
                        }
                    });
                }
                Dialog::RenameFolder { id, name } => {
                    let r = emoji::field(ui, "dossier", name, 32, tr("Par exemple : Jeux"));
                    if first {
                        r.request_focus();
                    }
                    if buttons(ui, tr("Enregistrer"), true, &mut keep) || enter {
                        if let Some(f) = self.settings.folders.iter_mut().find(|f| f.id == *id) {
                            f.name = name.trim().to_string();
                            self.settings.save();
                        }
                        keep = false;
                    }
                }
                Dialog::AddFriend(input) => {
                    let edit =
                        egui::TextEdit::singleline(input).hint_text(tr("TOMAZKI#K7QF2M9XTB"));
                    let r = form::field(ui, tr("Son code ami"), "", edit);
                    if first {
                        r.request_focus();
                    }
                    let code = zogmate_client::friendcode::parse(input);
                    let short = zogmate_server::mailbox::parse_friend_code(input);
                    let tag = input.contains('#') || input.trim().len() == 5;
                    let valid = code.is_some() || short.is_some() || tag;
                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(pal().raised)
                        .corner_radius(16)
                        .inner_margin(16)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(bold(tr("Mon code ami"), 14.0));
                            ui.label(
                                RichText::new(tr(
                                    "Envoie-le à qui tu veux : il sert à t'envoyer une \
                                         demande, que tu acceptes ou non. Il ne donne pas \
                                         ton adresse.",
                                ))
                                .color(pal().dim)
                                .small(),
                            );
                            match self.my_friend_code() {
                                Some(mine) => {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&mine).monospace().size(13.0),
                                        )
                                        .wrap_mode(egui::TextWrapMode::Wrap)
                                        .selectable(true),
                                    );
                                    if icons::item(ui, icons::COPY, tr("Copier mon code ami"))
                                        .clicked()
                                    {
                                        copied_code = true;
                                    }
                                }
                                None => {
                                    ui.label(tr("Choisis d'abord un pseudo dans les réglages."));
                                }
                            }
                        });
                    if buttons(ui, tr("Envoyer la demande"), valid, &mut keep) || (enter && valid) {
                        if let Some(code) = code {
                            friend_code = Some(code);
                            keep = false;
                        } else if let Some(short) = short {
                            // Sous mes yeux sur ce serveur : la demande est directe.
                            let here = self.view.as_ref().and_then(|v| {
                                let mut all = v.clients.values();
                                all.find(|c| {
                                    c.id != v.me
                                        && !self
                                            .settings
                                            .friends
                                            .iter()
                                            .any(|f| f.identity == c.identity)
                                        && zogmate_server::names::code_of(&c.identity) == short.1
                                })
                                .map(|c| c.id)
                            });
                            match here {
                                Some(id) => pending_action = Some(Action::AddFriend(id)),
                                None => invite = Some(short),
                            }
                            keep = false;
                        } else {
                            let people = self
                                .view
                                .iter()
                                .flat_map(|v| v.clients.values().filter(|c| c.id != v.me));
                            let refusal = match extras::by_tag(input, people) {
                                Ok(id) => {
                                    pending_action = Some(Action::AddFriend(id));
                                    keep = false;
                                    None
                                }
                                Err(extras::NotFound::NameMissing) => {
                                    Some(tr("Il manque son pseudo : écris Pseudo#TAG."))
                                }
                                Err(extras::NotFound::Several) => Some(tr(
                                    "Deux personnes ont ce pseudo et ce tag. Demande-lui son code ami, plus long.",
                                )),
                                Err(extras::NotFound::Nobody) => Some(tr(
                                    "Personne n'a ce pseudo et ce tag sur ce serveur. Vérifie son pseudo du moment, ou demande-lui son code ami, plus long : il fonctionne partout.",
                                )),
                            };
                            if let Some(text) = refusal {
                                self.toast(text, true);
                            }
                        }
                    }
                }
                Dialog::EditFavorite {
                    original,
                    name,
                    address,
                    password,
                } => {
                    let edit = egui::TextEdit::singleline(name)
                        .char_limit(40)
                        .hint_text(tr("Le serveur des copains"));
                    form::field(ui, tr("Nom affiché"), "", edit);
                    let edit = egui::TextEdit::singleline(address)
                        .char_limit(400)
                        .hint_text(tr("Les-Copains#K7QF2M9XTB, ou une adresse"));
                    form::field(ui, tr("Invitation ou adresse"), "", edit);
                    let edit = egui::TextEdit::singleline(password)
                        .password(true)
                        .hint_text(tr("Facultatif"));
                    form::field(ui, tr("Mot de passe"), "", edit);
                    let valid = !address.trim().is_empty();
                    if buttons(ui, tr("Enregistrer"), valid, &mut keep) || (enter && valid) {
                        let addr = plain::find_address(address);
                        if let Some(old) = original.as_ref().filter(|o| **o != addr) {
                            self.settings.servers.retain(|b| b.address != *old);
                        }
                        self.settings.set_favorite(&addr, name.trim(), true);
                        if let Some(b) = self
                            .settings
                            .servers
                            .iter_mut()
                            .find(|b| settings::same_server(&b.address, &addr))
                        {
                            b.name = name.trim().to_string();
                            b.password = Some(password.clone()).filter(|p| !p.is_empty());
                        }
                        self.settings.save();
                        keep = false;
                    }
                }
                Dialog::WhisperKey { identity, .. } => {
                    keep = self.ui_person_key(ui, identity);
                }
                Dialog::Poke {
                    client,
                    message,
                    voice,
                    chosen,
                } => {
                    let hint = tr("Petit mot (facultatif) : « Tu viens ? »");
                    let r = emoji::field(ui, "poke", message, 100, hint);
                    if first {
                        r.request_focus();
                    }
                    // Voix qui lit le petit mot chez le destinataire.
                    let has_text = !message.trim().is_empty();
                    ui.add_space(4.0);
                    ui.add_enabled_ui(has_text, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr("Lu à voix haute :"));
                            let current = zogmate_client::tts::Voice::from_wire(*voice);
                            egui::ComboBox::from_id_salt("poke_voice")
                                .selected_text(match current {
                                    Some(v) => tr(v.label()),
                                    None => tr("Non, sans voix"),
                                })
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(voice, 0, tr("Non, sans voix"));
                                    for v in zogmate_client::tts::Voice::ALL {
                                        ui.selectable_value(voice, v.wire(), tr(v.label()));
                                    }
                                });
                            if let Some(v) = current
                                && icons::item(ui, icons::PLAY, tr("Écouter"))
                                    .on_hover_text(tr(
                                        "Écouter ce que cela donne avec les voix de ce PC",
                                    ))
                                    .clicked()
                            {
                                zogmate_client::tts::speak(
                                    message.trim(),
                                    v,
                                    i18n::lang() == i18n::Lang::En,
                                    self.settings.sound_volume,
                                    Duration::ZERO,
                                );
                            }
                        });
                    });
                    ui.label(
                            RichText::new(tr(
                                "La voix est celle installée sur son PC : elle peut différer de l'écoute ici.",
                            ))
                            .color(pal().dim)
                            .small(),
                        );
                    let styled = self.poke_styles();
                    let mine = !styled || self.ui_poke_styles(ui, *client, chosen);
                    if buttons(ui, tr("Poker"), mine, &mut keep) || (enter && mine) {
                        let (client, style) = (*client, chosen.style);
                        let message = message.trim().to_string();
                        let read = *voice;
                        let voice = if has_text { read } else { 0 };
                        self.send(if styled {
                            ClientMsg::PokeWith {
                                client,
                                message,
                                voice,
                                style,
                            }
                        } else {
                            ClientMsg::Poke {
                                client,
                                message,
                                voice,
                            }
                        });
                        self.sparks_did(sparks::Deed::Quest(zogmate_registre::rules::Quest::Poke));
                        let s = &mut self.settings;
                        if (s.poke_voice, s.poke_style) != (read, style) {
                            (s.poke_voice, s.poke_style) = (read, style);
                            s.save();
                        }
                        keep = false;
                    }
                }
                Dialog::ConfirmLeave => {
                    if buttons(ui, tr("Quitter le serveur"), true, &mut keep) || enter {
                        leave = true;
                    }
                }
            }
        });
        // Le règlement doit être accepté ou refusé explicitement.
        if !open && !matches!(dialog, Dialog::Rules { .. }) {
            keep = false;
        }
        if leave {
            self.leave_server();
        } else if keep {
            self.dialog = dialog;
        }
        if let Some(a) = pending_action {
            self.apply(a);
        }
        if let Some((channel, password)) = unlock {
            self.peek_channel(channel, password);
        }
        if let Some(link) = follow {
            self.apply_ctx(ctx, Action::ConnectTo(link.address));
            self.chat.after_join = Some((link.tag, link.id));
        }

        if (friend_code.is_some() || invite.is_some()) && !self.settings.direct_calls {
            // Ce sont eux qui portent la demande et la réponse.
            self.toast_to(
                tr("Active d'abord les appels directs dans les réglages : la demande passe par là."),
                true, Go::Settings(prefs::CONTACTS));
        } else if let Some(code) = friend_code {
            self.add_friend_by_code(code);
        } else if let Some((name, code)) = invite {
            self.invite_by_code(name, code);
        }
        if retry {
            self.connect(ctx);
        }
        if copied_code {
            self.apply_ctx(ctx, Action::CopyFriendCode);
        }
    }

    /// Voile affiché pendant qu'on survole la fenêtre avec des fichiers.
    fn ui_drop_overlay(&self, ctx: &egui::Context) {
        let count = ctx.input(|i| i.raw.hovered_files.len());
        if count == 0 && std::env::var_os("ZOGMATE_TEST_DROP").is_none() {
            return;
        }
        let p = pal();
        let (title, sub) = match &self.view {
            _ if self.takes_picture() => (
                tr("Dépose pour joindre la capture").to_string(),
                tr("Une image, pour accompagner ton feedback").to_string(),
            ),
            Some(v) if !v.may_at(v.tab, rights::UPLOAD) => (
                tr("Envoi de fichiers désactivé").to_string(),
                tr("Ton rôle ne permet pas d'envoyer de fichier ici").to_string(),
            ),
            Some(v) => {
                let dest = match v.tab {
                    ChatTab::Channel(id) => format!("# {}", v.channel_name(id)),
                    ChatTab::Server => tr("Global").to_string(),
                    ChatTab::Dm(id) => format!("@ {}", v.nick(id)),
                };
                (
                    tf!("Dépose pour envoyer dans {}", dest),
                    tr("Images, vidéos, sons ou tout autre fichier").to_string(),
                )
            }
            None => (
                tr("Rejoins d'abord un serveur").to_string(),
                tr("Les fichiers s'envoient dans une discussion.").to_string(),
            ),
        };
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop_overlay"),
        ));
        let screen = ctx.screen_rect();
        painter.rect_filled(
            screen,
            0.0,
            theme::mix(p.rail, p.accent, 0.25).gamma_multiply(0.92),
        );
        let frame = screen.shrink(18.0);
        painter.rect_stroke(
            frame,
            18.0,
            egui::Stroke::new(3.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
        let c = screen.center();
        icons::paint(
            &painter,
            icons::DOWNLOAD,
            c - egui::vec2(0.0, 44.0),
            48.0,
            p.strong,
        );
        painter.text(
            c + egui::vec2(0.0, 8.0),
            egui::Align2::CENTER_CENTER,
            title,
            egui::FontId::new(22.0, egui::FontFamily::Name("bold".into())),
            p.strong,
        );
        painter.text(
            c + egui::vec2(0.0, 38.0),
            egui::Align2::CENTER_CENTER,
            sub,
            egui::FontId::proportional(14.0),
            p.text,
        );
    }
}

// ---------------------------------------------------------------------------
// Arborescence des canaux
// ---------------------------------------------------------------------------

enum Action {
    /// Envoie ce message au serveur, tel quel.
    Send(ClientMsg),
    /// Bloque les pokes et les chuchotements de quelqu'un, ou non.
    Block(ClientId, Blocks),
    /// Montre ou recache un contenu sensible.
    Reveal(u64),
    /// Ouvre la carte de profil de quelqu'un.
    Card(profile::Card),
    Join(ChannelId),
    /// Affiche le tchat d'un canal sans y entrer.
    Read(ChannelId),
    /// Referme l'onglet d'un canal.
    Unread(ChannelId),
    Rename,
    Pin(u64, bool),
    /// Affiche un message : son onglet, à sa place dans le fil.
    GoTo(u64),
    /// Ouvre un lien vers un message, d'ici ou d'un autre serveur.
    OpenLink(zogmate_proto::MessageLink),
    CopyLink(u64),
    /// Propose un jeu dans mon canal, ou montre celui qui s'y joue.
    Games,
    /// Regarde la partie d'un autre canal, sans y entrer.
    WatchGame(ChannelId),
    CreateSub(ChannelId),
    /// Replie un canal, ou le déplie.
    Fold(ChannelId, bool),
    FoldAll(bool),
    CreateRoot,
    EditChannel(ChannelId),
    /// Ses réglages, à la page de qui peut entrer.
    EditAccess(ChannelId),
    MoveChannel {
        channel: ChannelId,
        parent: Option<ChannelId>,
        before: Option<ChannelId>,
    },
    DeleteChannel(ChannelId),
    OpenDm(ClientId),
    /// Écrit ce texte dans la zone de saisie, sans l'envoyer.
    Type(String),
    /// Écrire à un ami, qu'il soit là ou non (son identité).
    WriteTo(String),
    Watch(ClientId),
    /// Regarder ce partage ou ce stream à côté de ceux qu'on regarde déjà.
    WatchBeside(ClientId),
    WatchTwitch(ClientId),
    Kick(Vec<ClientId>),
    Ban(ban::Target),
    Move(Vec<ClientId>, ChannelId),
    /// Choisit cette personne avec les autres, ou l'en retire.
    Pick(ClientId),
    /// Oublie les personnes choisies.
    Unpick,
    /// Coupe ces voix pour moi seulement, ou me les rend.
    Hush(Vec<ClientId>, bool),
    SetRole(ClientId, zogmate_proto::RoleKey),
    /// Verrou et « Ne pas déranger » d'un canal.
    SetRule(zogmate_proto::ChannelRule),
    SetSilence(zogmate_proto::ChannelSilence),
    ToggleMute,
    ToggleDeaf,
    ToggleShare,
    AddFriend(ClientId),
    AnswerFriend(ClientId, bool),
    /// Réponse à une demande d'ami reçue sans serveur commun (identité).
    AnswerAsk(String, bool),
    RemoveFriend(String),
    AskAddFriend,
    /// Copie mon code ami, à donner à qui veut m'ajouter.
    CopyFriendCode,
    /// Ne cherche plus la personne de ce code ami.
    DropInvite(String),
    ConnectTo(String),
    OpenSettings,
    /// La page Sparks des réglages.
    OpenSparks,
    /// Micro coupé : mes spectateurs ne m'entendent plus non plus.
    MuteStream,
    Leave,
    AskPoke(ClientId),
    /// Montre la flamme de quelqu'un en grand : son identité, son pseudo.
    ShowFlame(String, String),
    /// Offrir à quelqu'un un objet de sa liste d'envies : sa famille et son numéro.
    GiveWish(String, (usize, u8)),
    /// Appelle un ami directement, ou l'invite dans l'appel en cours.
    Call(String),
    DeleteMessage(u64),
    React(u64, String),
    /// Choisit (ou oublie) la personne à qui chuchoter.
    WhisperKey(ClientId),
    SetOpenListen(ChannelId, bool),
    Listen(Option<ChannelId>),
    OpenServer,
}

// ---------------------------------------------------------------------------
// Petits composants
// ---------------------------------------------------------------------------

/// Types que l'on accepte d'ouvrir directement avec l'application par
/// défaut. Tout le reste (exécutables, scripts, archives…) doit être
/// enregistré explicitement : on n'exécute jamais un fichier reçu.
fn safe_to_open(f: &FileInfo) -> bool {
    zogmate_proto::opens_safely(&f.name)
}

/// Marque un fichier reçu comme venant d'Internet : Windows prévient alors
/// avant de lancer un programme, et Office l'ouvre en lecture protégée.
fn mark_from_internet(path: &std::path::Path) {
    if cfg!(windows) {
        let mut stream = path.as_os_str().to_owned();
        stream.push(":Zone.Identifier");
        let _ = std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}

enum FileAct {
    /// Agrandir une image, ou ouvrir un fichier.
    Open,
    /// Ouvrir avec le programme de l'ordinateur.
    System,
    /// Mettre l'image dans le presse-papiers.
    Copy,
    /// Lire la vidéo sur place.
    Play,
    /// La lire en grand, par-dessus l'application.
    Big,
    Save,
    /// Garder ce volume pour les prochaines lectures.
    Volume(f32),
    /// Garder ce GIF dans ma collection.
    KeepGif,
}

fn draw_attachment(
    ui: &mut egui::Ui,
    f: &FileInfo,
    max_height: f32,
    images: &HashMap<String, ImgState>,
    playing: &mut Option<player::VideoUi>,
    actions: &mut Vec<(FileAct, FileInfo)>,
) {
    let download = tr("Télécharger");
    if f.is_image() {
        match images.get(&f.id) {
            Some(ImgState::Ready(picture)) => {
                let max = egui::vec2(ui.available_width().min(420.0), max_height);
                let (rect, r) = ui.allocate_exact_size(picture.fit(max), egui::Sense::click());
                if !picture.paint(ui, rect, 6) {
                    ui.painter().rect_filled(rect, 6.0, pal().raised);
                }
                let r = r
                    .on_hover_text(tf!("{} (cliquer pour agrandir)", f.name))
                    .on_hover_cursor(egui::CursorIcon::ZoomIn);
                if r.clicked() {
                    actions.push((FileAct::Open, f.clone()));
                }
                // Au survol, de quoi la télécharger d'un clic.
                let corner = egui::Rect::from_min_size(
                    rect.right_top() + egui::vec2(-36.0, 6.0),
                    egui::Vec2::splat(30.0),
                );
                if rect.width() > 90.0 && ui.rect_contains_pointer(rect) {
                    let b = ui.interact(corner, r.id.with("save"), egui::Sense::click());
                    let shade = if b.hovered() { 230 } else { 170 };
                    ui.painter()
                        .rect_filled(corner, 7.0, Color32::from_black_alpha(shade));
                    let c = corner.center();
                    icons::paint(ui.painter(), icons::DOWNLOAD, c, 19.0, Color32::WHITE);
                    if b.on_hover_text(download).clicked() {
                        actions.push((FileAct::Save, f.clone()));
                    }
                }
                r.context_menu(|ui| {
                    if let Some(act) = viewer::menu(ui, f) {
                        actions.push((act, f.clone()));
                    }
                });
                return;
            }
            Some(ImgState::Loading) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tf!("Chargement de {}…", f.name)).color(pal().dim));
                });
                return;
            }
            _ => {}
        }
    }
    let p = pal();
    let video = f.mime.starts_with("video/");
    let audio = f.mime.starts_with("audio/");
    let icon = if f.is_image() {
        icons::IMAGE
    } else if video {
        icons::MOVIE
    } else if audio {
        icons::MUSIC
    } else {
        icons::FILE
    };
    if (video || audio)
        && let Some(v) = playing
        && v.file_id == f.id
    {
        let asked = v.ui(ui, player::Place::Chat);
        if asked.big {
            actions.push((FileAct::Big, f.clone()));
        }
        if asked.save {
            actions.push((FileAct::Save, f.clone()));
        }
        if let Some(volume) = asked.volume {
            actions.push((FileAct::Volume(volume), f.clone()));
        }
        if asked.close {
            *playing = None;
        }
        return;
    }
    if video {
        // Vignette cliquable : la lecture se fait sur place.
        let size = egui::vec2(ui.available_width().min(360.0), 150.0);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        let hovered = r.hovered();
        ui.painter()
            .rect_filled(rect, 10.0, Color32::from_rgb(8, 9, 12));
        let c = rect.center();
        ui.painter().circle_filled(
            c,
            26.0,
            if hovered {
                p.accent
            } else {
                Color32::from_white_alpha(40)
            },
        );
        icons::paint(ui.painter(), icons::PLAY, c, 34.0, Color32::WHITE);
        ui.painter().with_clip_rect(rect.shrink(8.0)).text(
            rect.left_bottom() + egui::vec2(12.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{}  ·  {}", f.name, fmt_size(f.size)),
            egui::FontId::proportional(13.0),
            Color32::from_gray(210),
        );
        let r = r.on_hover_text(tr("Lire la vidéo"));
        let corner = egui::Rect::from_min_size(
            rect.right_top() + egui::vec2(-36.0, 6.0),
            egui::Vec2::splat(30.0),
        );
        let save = ui.interact(corner, r.id.with("save"), egui::Sense::click());
        let tint = if save.hovered() { 255 } else { 170 };
        let c = corner.center();
        icons::paint(
            ui.painter(),
            icons::DOWNLOAD,
            c,
            20.0,
            Color32::from_gray(tint),
        );
        if save.on_hover_text(download).clicked() {
            actions.push((FileAct::Save, f.clone()));
        }
        let corner = corner.translate(egui::vec2(-34.0, 0.0));
        let big = ui.interact(corner, r.id.with("big"), egui::Sense::click());
        let tint = if big.hovered() { 255 } else { 170 };
        icons::paint(
            ui.painter(),
            icons::FULLSCREEN,
            corner.center(),
            20.0,
            Color32::from_gray(tint),
        );
        if big.on_hover_text(tr("Regarder en grand")).clicked() {
            actions.push((FileAct::Big, f.clone()));
        }
        if r.clicked() {
            actions.push((FileAct::Play, f.clone()));
        }
        r.context_menu(|ui| {
            if icons::item(ui, icons::FULLSCREEN, tr("Regarder en grand")).clicked() {
                actions.push((FileAct::Big, f.clone()));
                ui.close();
            }
            if icons::line(ui, tr("Ouvrir avec le lecteur du système")).clicked() {
                actions.push((FileAct::System, f.clone()));
                ui.close();
            }
            if icons::item(ui, icons::DOWNLOAD, download).clicked() {
                actions.push((FileAct::Save, f.clone()));
                ui.close();
            }
        });
        return;
    }
    egui::Frame::new()
        .fill(p.raised)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(icons::text_sized(icon, "", 24.0, Some(p.accent)));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(bold(f.name.as_str(), 14.0));
                    ui.label(RichText::new(fmt_size(f.size)).color(p.dim).small());
                });
                ui.add_space(6.0);
                if safe_to_open(f) {
                    let label = if f.is_image() {
                        tr("Afficher")
                    } else if audio {
                        tr("Écouter")
                    } else {
                        tr("Ouvrir")
                    };
                    if tinted(ui, true, p.hover, egui::Button::new(label)).clicked() {
                        let act = if audio { FileAct::Play } else { FileAct::Open };
                        actions.push((act, f.clone()));
                    }
                }
                if tinted(
                    ui,
                    true,
                    p.hover,
                    egui::Button::new(icons::text(icons::DOWNLOAD, download)),
                )
                .clicked()
                {
                    actions.push((FileAct::Save, f.clone()));
                }
            });
        });
}

fn device_combo(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<String>,
    names: &[String],
) -> bool {
    let mut changed = false;
    ui.scope(|ui| {
        egui::ComboBox::from_id_salt(label)
            .width(280.0)
            .truncate()
            .selected_text(
                value
                    .clone()
                    .unwrap_or_else(|| tr("Par défaut du système").into()),
            )
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(value, None, tr("Par défaut du système"))
                    .changed();
                for n in names {
                    changed |= ui.selectable_value(value, Some(n.clone()), n).changed();
                }
            });
    });
    changed
}

/// Boutons « annuler / valider » d'une boîte de dialogue. Renvoie vrai si validé.
fn buttons(ui: &mut egui::Ui, ok: &str, enabled: bool, keep: &mut bool) -> bool {
    finish(ui, form::Btn::main(ok).enabled(enabled), keep)
}

/// Les mêmes, avec un autre bouton que l'orange.
fn finish(ui: &mut egui::Ui, ok: form::Btn, keep: &mut bool) -> bool {
    form::ending(ui, |ui| {
        let confirmed = ok.show(ui);
        if form::Btn::quiet(tr("Annuler")).show(ui) {
            *keep = false;
        }
        confirmed
    })
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// L'alerte d'un message reçu, s'il n'est pas déjà sous mes yeux. Pendant que je
/// partage mon écran, elle ne montre pas ce qu'on m'écrit en privé.
fn message_alert(v: &ServerView, m: &ChatMessage, tagged: bool, shown: bool) -> Option<Alert> {
    let (tab, sound, who) = match m.target {
        ChatTarget::Channel(c) => (ChatTab::Channel(c), Sound::Message, u64::from(c)),
        ChatTarget::Server => (ChatTab::Server, Sound::Message, u64::MAX),
        ChatTarget::Client(_) => (ChatTab::Dm(m.from), Sound::Private, m.from.into()),
    };
    let private = sound == Sound::Private;
    // Taguer a son alerte à part.
    if shown && v.tab == tab || tagged && !private {
        return None;
    }
    let place = match m.target {
        ChatTarget::Channel(c) => tf!("« {} »", v.channel_name(c)),
        _ => tr("Global").to_string(),
    };
    let said: String = chat::excerpt(v, m).chars().take(120).collect();
    let text = match (private, v.sharing) {
        (true, true) => tf!("{} t'a écrit en privé", m.from_name),
        (true, false) => tf!("{} t'a écrit en privé : {}", m.from_name, said),
        (false, _) => tf!("{} dans {} : {}", m.from_name, place, said),
    };
    Some(Alert::new(sound, who, text).to(Go::Talk(tab, m.id)))
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

fn fmt_size(bytes: u64) -> String {
    let units = [tr("o"), tr("Ko"), tr("Mo"), tr("Go")];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < units.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        tf!("{} o", bytes)
    } else {
        format!("{v:.1} {}", units[u])
    }
}

fn fmt_time(secs: u64) -> String {
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(secs as i64, 0).single() {
        Some(t) if t.date_naive() == Local::now().date_naive() => t.format("%H:%M").to_string(),
        Some(t) => t.format("%d/%m %H:%M").to_string(),
        None => String::new(),
    }
}

/// Couleur stable par pseudo.
fn name_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(110, 170, 255),
        Color32::from_rgb(120, 210, 150),
        Color32::from_rgb(240, 180, 90),
        Color32::from_rgb(230, 130, 150),
        Color32::from_rgb(180, 150, 240),
        Color32::from_rgb(100, 210, 210),
        Color32::from_rgb(220, 200, 110),
        Color32::from_rgb(240, 150, 110),
    ];
    let h = name
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let c = PALETTE[h as usize % PALETTE.len()];
    // Sur fond clair, les teintes pastel sont assombries pour rester lisibles.
    if pal().dark {
        c
    } else {
        theme::mix(c, Color32::BLACK, 0.45)
    }
}

// ---------------------------------------------------------------------------
// Composants de l'interface
// ---------------------------------------------------------------------------

/// Fichier du cache où est rangée l'image d'un serveur.
fn icon_path(id: &str) -> PathBuf {
    zogmate_client::net::config_dir().join("icones").join(id)
}

/// Une ou deux initiales pour les icônes de serveur et les avatars.
fn initials(name: &str) -> String {
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let first = words.next().and_then(|w| w.chars().next());
    let second = words.next().and_then(|w| w.chars().next());
    match (first, second) {
        (Some(a), Some(b)) => format!("{a}{b}").to_uppercase(),
        (Some(a), None) => a.to_uppercase().to_string(),
        _ => "?".into(),
    }
}

/// Lien pour entrer depuis un navigateur. Par la passerelle du projet, sans
/// avertissement de certificat, pour un serveur installé sur sa machine ; les autres
/// gardent leurs visiteurs.
fn browser_link(host: &str, port: u16, beside_gateway: bool) -> String {
    zogmate_server::detour::link(&format!("{host}:{port}"), port)
        .filter(|_| beside_gateway)
        .unwrap_or_else(|| format!("https://{host}:{port}"))
}

/// Adresse sans le port (pour construire le lien navigateur).
fn host_only(address: &str) -> String {
    if let Some(rest) = address.strip_prefix('[') {
        return format!("[{}]", rest.split(']').next().unwrap_or(""));
    }
    match address.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') && port.parse::<u16>().is_ok() => {
            host.to_string()
        }
        _ => address.to_string(),
    }
}

/// La flamme de quelqu'un, dans un cercle de ce rayon.
fn paint_avatar(ui: &egui::Ui, center: egui::Pos2, radius: f32, name: &str, face: Face) {
    look::paint_badge(ui, center, radius, name, face);
}

/// Pastille colorée avec les initiales. `square` : coins arrondis (serveur).
fn avatar(ui: &mut egui::Ui, name: &str, face: Face, size: f32, square: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    if !square {
        paint_avatar(ui, rect.center(), size / 2.0, name, face);
        return r;
    }
    let radius = size * 0.28;
    ui.painter().rect_filled(rect, radius, avatar_color(name));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        initials(name),
        egui::FontId::new(size * 0.42, egui::FontFamily::Name("bold".into())),
        theme::INK,
    );
    r
}

fn round_button(
    ui: &mut egui::Ui,
    icon: &str,
    tip: &str,
    active: Option<Color32>,
    size: f32,
) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::click());
    let off = active == Some(p.red);
    let (rest, over) = match active {
        Some(_) if off => {
            let soft = theme::danger_soft();
            (soft, theme::mix(soft, p.strong, 0.10))
        }
        Some(c) => {
            let solid = theme::solid(c);
            (solid, theme::mix(solid, Color32::WHITE, 0.16))
        }
        None => (p.raised, theme::mix(p.hover, p.strong, 0.10)),
    };
    let fill = rest;
    let painted = motion::painted(ui);
    // L'état a changé : son fond s'étend depuis le centre, l'icône rebondit.
    let turned = motion::changed(ui.ctx(), r.id.with("etat"), icon, motion::NORMAL * 1.4);
    let (center, radius) = (rect.center(), size / 2.0);
    if let Some(k) = turned {
        ui.painter().circle_filled(center, radius, p.raised);
        let k = motion::glide(k * 1.5);
        ui.painter().circle_filled(center, radius * k, fill);
    } else {
        blaze::body(ui, &r, (rect, radius), (fill, over));
    }
    let ink = if off {
        p.red
    } else if active.is_some() {
        theme::INK
    } else {
        p.text
    };
    let grown = turned.map_or(1.0, |k| 0.6 + 0.4 * motion::bounce(k));
    icons::paint_scaled(ui.painter(), icon, center, size * 0.5, ink, grown);
    motion::press(ui, &r, painted, 0.08);
    r.on_hover_text(tip)
}

/// Le bouton ordinaire, gris.
fn plain(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    tinted(ui, true, pal().raised, egui::Button::new(text.into()))
}

/// Bouton à fond coloré qui réagit quand même au survol et au clic (egui
/// fige le fond dès qu'on appelle `Button::fill`). `base` transparent donne
/// un bouton discret qui ne se révèle qu'au survol.
fn tinted(
    ui: &mut egui::Ui,
    enabled: bool,
    base: Color32,
    button: egui::Button<'_>,
) -> egui::Response {
    let p = pal();
    let neutral = [Color32::TRANSPARENT, p.raised, p.hover].contains(&base);
    let base = if neutral { base } else { theme::solid(base) };
    let (hover, down) = if base == Color32::TRANSPARENT || base == p.raised {
        (p.hover, theme::mix(p.hover, p.strong, 0.12))
    } else if neutral {
        (
            theme::mix(base, p.strong, 0.10),
            theme::mix(base, p.strong, 0.2),
        )
    } else {
        (
            theme::mix(base, Color32::WHITE, 0.16),
            theme::mix(base, Color32::WHITE, 0.08),
        )
    };
    ui.scope(|ui| {
        let painted = motion::painted(ui);
        let back = ui.painter().add(egui::Shape::Noop);
        let w = &mut ui.visuals_mut().widgets;
        for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            w.weak_bg_fill = Color32::TRANSPARENT;
            w.bg_fill = Color32::TRANSPARENT;
            w.corner_radius = egui::CornerRadius::same(22);
        }
        let r = ui.add_enabled(enabled, button);
        let rest = if r.is_pointer_button_down_on() {
            down
        } else if enabled {
            base
        } else {
            base.gamma_multiply(0.5)
        };
        blaze::under(ui, back, &r, (r.rect, 22.0), (rest, hover));
        motion::press(ui, &r, painted, 0.04);
        r
    })
    .inner
}

/// Favori en cours de glisser-déposer dans la barre des serveurs (son adresse).
#[derive(Clone)]
struct DragServer(String);

/// Où un favori a été lâché.
enum RailDrop {
    /// Sur un autre favori : (déplacé, cible).
    OnServer(String, String),
    /// Sur un dossier.
    OnFolder(String, u32),
    /// Dans la barre, hors de tout dossier.
    Out(String),
}

/// Ce que l'utilisateur a demandé dans la barre des serveurs.
#[derive(Default)]
struct RailOut {
    go: Option<usize>,
    edit: Option<usize>,
    /// Serveur dont on veut les réglages.
    settings: Option<usize>,
    /// Serveur à ajouter aux favoris, ou à en retirer.
    star: Option<usize>,
    dropped: Option<RailDrop>,
    /// Dossier à plier ou déplier, à défaire, à renommer.
    toggle: Option<u32>,
    dissolve: Option<u32>,
    rename: Option<u32>,
    /// Un favori a été relâché là où il était.
    kept: bool,
}

struct RailView<'a> {
    servers: &'a [settings::Bookmark],
    icons: &'a HashMap<String, Option<egui::TextureHandle>>,
    current: Option<&'a str>,
    /// Le serveur mis de côté pendant un appel.
    aside: Option<&'a str>,
    /// Le serveur que je regarde sans y être.
    looking: Option<&'a str>,
    /// Adresses des serveurs que j'administre.
    admin: &'a BTreeSet<String>,
    page: Page,
    /// Adresses locales des serveurs hébergés en ligne.
    online: &'a [String],
}

impl RailView<'_> {
    fn label(b: &settings::Bookmark) -> &str {
        if b.name.is_empty() {
            &b.address
        } else {
            &b.name
        }
    }

    /// Image du serveur, ou ses initiales sur sa couleur.
    fn face(
        &self,
        ui: &egui::Ui,
        b: &settings::Bookmark,
        square: egui::Rect,
        radius: u8,
        lit: bool,
    ) {
        let p = pal();
        let label = Self::label(b);
        let picture = b
            .icon
            .as_ref()
            .and_then(|id| self.icons.get(id))
            .and_then(|texture| texture.as_ref());
        if let Some(texture) = picture {
            let tint = if lit {
                Color32::WHITE
            } else {
                Color32::from_gray(170)
            };
            egui::Image::new(texture)
                .corner_radius(radius)
                .tint(tint)
                .paint_at(ui, square);
        } else {
            let fill = if lit {
                name_color(label)
            } else {
                theme::mix(p.raised, name_color(label), 0.35)
            };
            ui.painter().rect_filled(square, radius, fill);
            let size = square.width() * 0.34;
            let text = if square.width() < 30.0 {
                initials(label).chars().take(1).collect()
            } else {
                initials(label)
            };
            ui.painter().text(
                square.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::new(size.max(9.0), egui::FontFamily::Name("bold".into())),
                theme::INK,
            );
        }
    }

    /// Un favori. On peut le glisser sur un autre pour former un dossier.
    fn server(&self, ui: &mut egui::Ui, i: usize, out: &mut RailOut) {
        let p = pal();
        let b = &self.servers[i];
        let connected = self.current == Some(b.address.as_str());
        let active = match self.page {
            Page::Server => connected,
            Page::Glance => self.looking == Some(b.address.as_str()),
            _ => false,
        };
        let label = Self::label(b);
        let (rect, r) =
            ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click_and_drag());
        if r.drag_started() {
            r.dnd_set_drag_payload(DragServer(b.address.clone()));
        }
        let target = r
            .dnd_hover_payload::<DragServer>()
            .is_some_and(|d| d.0 != b.address);
        let height = match (active, r.hovered(), connected) {
            (true, ..) => 28.0,
            (_, true, _) => 14.0,
            (.., true) => 8.0,
            _ => 0.0,
        };
        rail_marker(ui, &r, rect, height);
        let lit = active || connected || r.hovered() || target;
        // Carré arrondi quand actif, rond sinon (comme une icône de serveur).
        let shape = motion::toward(ui.ctx(), r.id.with("forme"), lit, motion::QUICK);
        let radius = egui::lerp(22.0..=14.0, motion::glide(shape)).round() as u8;
        let square = egui::Rect::from_center_size(rect.center(), egui::vec2(44.0, 44.0));
        let painted = motion::painted(ui);
        self.face(ui, b, square, radius, lit);
        motion::press(ui, &r, painted, 0.08);
        if target {
            ui.painter().rect_stroke(
                square.expand(3.0),
                17.0,
                egui::Stroke::new(2.0_f32, p.accent),
                egui::StrokeKind::Outside,
            );
        }
        if connected {
            rail_badge(ui, rect.center() + egui::vec2(16.0, 16.0), "", p.green);
        } else if self.aside == Some(b.address.as_str()) {
            let at = rect.center() + egui::vec2(16.0, 16.0);
            rail_badge(ui, at, icons::CALL, p.green);
        } else if b.hosted {
            let color = if self.online.contains(&b.address) {
                p.green
            } else {
                p.dim
            };
            rail_badge(
                ui,
                rect.center() + egui::vec2(16.0, 16.0),
                icons::HOME,
                color,
            );
        }
        if let Some(d) = r.dnd_release_payload::<DragServer>() {
            if d.0 == b.address {
                // Relâché sur lui-même : rien ne bouge.
                out.kept = true;
            } else {
                out.dropped = Some(RailDrop::OnServer(d.0.clone(), b.address.clone()));
            }
        }
        let tip = if b.hosted {
            tf!(
                "{}\nHébergé sur ce PC : {}",
                label,
                if self.online.contains(&b.address) {
                    tr("en ligne")
                } else {
                    tr("arrêté, clique pour l'ouvrir")
                }
            )
        } else if connected && !b.favorite {
            tf!(
                "{}\nConnecté. Pas dans tes favoris : il quittera la barre avec toi.",
                label
            )
        } else if connected {
            tf!("{}\nConnecté", label)
        } else {
            tf!("{}\n{}", label, b.address)
        };
        let r = if r.dragged() { r } else { r.on_hover_text(tip) };
        // Même sur le serveur déjà affiché : le clic y ferme les réglages.
        if r.clicked() {
            out.go = Some(i);
        }
        r.context_menu(|ui| {
            // Chaque entrée tient sur une ligne.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            if b.hosted || self.admin.contains(&b.address) {
                let label = tr("Réglages du serveur");
                if icons::line(ui, label).clicked() {
                    out.settings = Some(i);
                    ui.close();
                }
            }
            if icons::line(ui, tr("Modifier")).clicked() {
                out.edit = Some(i);
                ui.close();
            }
            if b.folder != 0 && icons::line(ui, tr("Sortir du dossier")).clicked() {
                out.dropped = Some(RailDrop::Out(b.address.clone()));
                ui.close();
            }
            // Le serveur où je suis est dans la barre même hors des favoris.
            let star = if b.favorite {
                tr("Retirer des favoris")
            } else {
                tr("Ajouter aux favoris")
            };
            if !b.hosted && icons::line(ui, star).clicked() {
                out.star = Some(i);
                ui.close();
            }
        });
    }

    /// L'icône d'un dossier : ses premiers serveurs en miniature quand il est
    /// plié, un petit dossier quand il est déplié.
    fn folder(
        &self,
        ui: &mut egui::Ui,
        id: u32,
        name: &str,
        members: &[usize],
        open: bool,
        out: &mut RailOut,
    ) {
        let p = pal();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
        let target = r.dnd_hover_payload::<DragServer>().is_some();
        let inside = members
            .iter()
            .any(|&i| self.current == Some(self.servers[i].address.as_str()));
        let height = match (inside, r.hovered()) {
            _ if open => 0.0,
            (true, _) if self.page == Page::Server => 28.0,
            (_, true) => 14.0,
            (true, _) => 8.0,
            _ => 0.0,
        };
        rail_marker(ui, &r, rect, height);
        let square = egui::Rect::from_center_size(rect.center(), egui::vec2(44.0, 44.0));
        let fill = if r.hovered() || target {
            theme::mix(p.raised, p.accent, 0.35)
        } else {
            theme::mix(p.raised, p.accent, 0.15)
        };
        if open {
            let side = if r.hovered() { 28.0 } else { 24.0 };
            icons::paint(
                ui.painter(),
                icons::FOLDER_OPEN,
                square.center(),
                side,
                p.accent,
            );
        } else {
            ui.painter().rect_filled(square, 14.0, fill);
            for (n, &i) in members.iter().take(4).enumerate() {
                let center = square.center()
                    + egui::vec2(
                        if n % 2 == 0 { -9.5 } else { 9.5 },
                        if n < 2 { -9.5 } else { 9.5 },
                    );
                let small = egui::Rect::from_center_size(center, egui::vec2(16.0, 16.0));
                self.face(ui, &self.servers[i], small, 8, true);
            }
            if inside {
                rail_badge(ui, rect.center() + egui::vec2(16.0, 16.0), "", p.green);
            }
        }
        if target {
            ui.painter().rect_stroke(
                square.expand(3.0),
                17.0,
                egui::Stroke::new(2.0_f32, p.accent),
                egui::StrokeKind::Outside,
            );
        }
        if let Some(d) = r.dnd_release_payload::<DragServer>() {
            out.dropped = Some(RailDrop::OnFolder(d.0.clone(), id));
        }
        let names: Vec<&str> = members
            .iter()
            .map(|&i| Self::label(&self.servers[i]))
            .collect();
        let title = if name.is_empty() {
            tr("Dossier").to_string()
        } else {
            name.to_string()
        };
        let r = r.on_hover_text(format!("{title}\n{}", names.join(", ")));
        if r.clicked() {
            out.toggle = Some(id);
        }
        r.context_menu(|ui| {
            if icons::line(ui, tr("Renommer")).clicked() {
                out.rename = Some(id);
                ui.close();
            }
            if icons::line(ui, tr("Défaire le dossier"))
                .on_hover_text(tr("Les serveurs restent dans tes favoris"))
                .clicked()
            {
                out.dissolve = Some(id);
                ui.close();
            }
        });
    }
}

/// Pastille qui suit le pointeur pendant qu'on déplace un favori.
fn server_ghost(ctx: &egui::Context, servers: &[settings::Bookmark]) {
    let Some(d) = egui::DragAndDrop::payload::<DragServer>(ctx) else {
        return;
    };
    let (Some(pos), Some(b)) = (
        ctx.pointer_interact_pos(),
        servers.iter().find(|b| b.address == d.0),
    ) else {
        return;
    };
    let label = RailView::label(b);
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("drag_server"),
    ));
    let center = pos + egui::vec2(18.0, 14.0);
    painter.circle_filled(center, 17.0, name_color(label));
    painter.circle_stroke(center, 17.0, egui::Stroke::new(2.0_f32, pal().accent));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initials(label),
        egui::FontId::new(12.0, egui::FontFamily::Name("bold".into())),
        theme::INK,
    );
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
}

/// Repère blanc sur le bord de la bande des serveurs (serveur actif ou survolé).
fn rail_marker(ui: &egui::Ui, r: &egui::Response, rect: egui::Rect, height: f32) {
    let time = if motion::calm() { 0.0 } else { motion::QUICK };
    let height = (ui.ctx()).animate_value_with_time(r.id.with("repere"), height, time);
    if height < 0.5 {
        return;
    }
    let mark = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 1.5, rect.center().y),
        egui::vec2(5.0, height),
    );
    ui.painter().rect_filled(mark, 3.0, pal().strong);
}

/// Pastille en bas à droite d'une icône de la bande (compteur, état).
fn rail_badge(ui: &egui::Ui, center: egui::Pos2, text: &str, color: Color32) {
    let p = pal();
    let painted = motion::painted(ui);
    ui.painter().circle_filled(center, 9.0, p.rail);
    let fill = if text.is_empty() {
        color
    } else {
        theme::solid(color)
    };
    ui.painter().circle_filled(center, 6.5, fill);
    if !text.is_empty() {
        if text == icons::HOME || text == icons::CALL {
            icons::paint(ui.painter(), text, center, 10.0, theme::INK);
            return;
        }
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::new(9.5, egui::FontFamily::Name("bold".into())),
            theme::INK,
        );
        let id = ui.id().with(("pastille", center.x as i32, center.y as i32));
        painted.scale(ui, center, motion::badge(ui.ctx(), id, text));
    }
}

/// Ligne « personne » : avatar, nom, sous-titre, pastille de présence.
fn person_row(
    ui: &mut egui::Ui,
    name: &str,
    face: Face,
    ink: Color32,
    sub: &str,
    friend: bool,
    online: Option<bool>,
) -> egui::Response {
    let p = pal();
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 48.0), egui::Sense::click_and_drag());
    let hot = motion::hover(ui, &r);
    if hot > 0.0 {
        ui.painter()
            .rect_filled(rect, 14.0, p.raised.gamma_multiply(hot));
    }
    let center = egui::pos2(rect.left() + 22.0, rect.center().y);
    let dim = online == Some(false);
    let stir = look::Stir::watching(ui, center, hot);
    look::paint_stirred(ui, (center, 17.0), name, face, flame::Mood::Calm, stir);
    if dim {
        let veil = p.panel.gamma_multiply(0.55);
        ui.painter().circle_filled(center, 17.0, veil);
    }
    if let Some(on) = online {
        let dot = center + egui::vec2(11.0, 11.0);
        ui.painter()
            .circle_filled(dot, 6.0, if r.hovered() { p.raised } else { p.panel });
        ui.painter()
            .circle_filled(dot, 4.0, if on { theme::ONLINE } else { p.dim });
    }
    let mut right = rect.right() - 8.0;
    if friend {
        icons::paint(
            ui.painter(),
            icons::HEART,
            egui::pos2(right - 8.0, rect.center().y),
            14.0,
            p.red,
        );
        right -= 22.0;
    }
    let left = rect.left() + 46.0;
    emoji::paint_line(
        ui,
        egui::pos2(left, rect.center().y - 8.0),
        name,
        egui::FontId::proportional(15.0),
        if dim { p.dim } else { ink },
        right - left,
    );
    emoji::paint_line(
        ui,
        egui::pos2(left, rect.center().y + 9.0),
        sub,
        egui::FontId::proportional(13.0),
        p.dim,
        right - left,
    );
    r
}

/// Utilisateur en cours de glisser-déposer vers un canal.
#[derive(Clone, Copy)]
struct DragUser(ClientId);

/// Ai-je le droit de déplacer cette personne (modérateur ou plus, et rang supérieur) ?
fn can_move(v: &ServerView, c: &ClientInfo) -> bool {
    !v.is_bot(c) && v.may(rights::MOVE) && v.overcomes(v.perms.move_power, c)
}

fn can_kick(v: &ServerView, c: &ClientInfo) -> bool {
    !v.is_bot(c) && v.may(rights::KICK) && v.overcomes(v.perms.kick_power, c)
}

fn can_ban(v: &ServerView, c: &ClientInfo) -> bool {
    !v.is_bot(c) && v.may(rights::BAN) && v.overcomes(v.perms.ban_power, c)
}

/// Puis-je le rendre muet sur tout le serveur, ou lui rendre la parole ?
fn can_muzzle(v: &ServerView, c: &ClientInfo) -> bool {
    v.fine() && c.id != v.me && v.may(rights::MUZZLE) && v.overcomes(v.perms.kick_power, c)
}

/// Menu contextuel d'un utilisateur (arbre des canaux et liste des membres).
/// Un clic dedans ne le ferme pas : on y règle un volume. Chaque ligne s'en charge.
fn user_menu(
    row: &egui::Response,
    v: &ServerView,
    c: &ClientInfo,
    controls: &Controls,
    friends: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    egui::Popup::context_menu(row)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            // Un clic droit sur l'une des personnes choisies vaut pour toutes.
            if v.grouped(c.id) {
                pick::menu(ui, v, controls, actions);
            } else {
                user_items(ui, v, c, controls, friends, actions);
            }
        });
}

fn user_items(
    ui: &mut egui::Ui,
    v: &ServerView,
    c: &ClientInfo,
    controls: &Controls,
    friends: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    let p = pal();
    let bot = v.is_bot(c);
    ui.set_max_width(260.0);
    emoji::title(ui, &c.nickname, 14.5);
    ui.label(
        RichText::new(format!("#{}", zogmate_proto::tag_of(&c.identity)))
            .small()
            .color(p.dim),
    );
    ui.separator();
    if v.address == trial::ADDRESS {
        // Personne à qui écrire : seul le volume a un effet.
        profile::volume_row(ui, controls, c.id, None, 138.0);
        return;
    }
    if (bot || v.may(rights::PRIVATE))
        && icons::item(ui, icons::MAIL, tr("Message privé")).clicked()
    {
        actions.push(Action::OpenDm(c.id));
        ui.close();
    }
    if c.sharing
        && v.may_watch(c)
        && icons::item(ui, icons::EYE, tr("Regarder son écran")).clicked()
    {
        actions.push(Action::Watch(c.id));
        ui.close();
    }
    if c.sharing
        && v.may_watch(c)
        && !v.watching.is_empty()
        && !v.watching.contains(&c.id)
        && icons::item(ui, icons::ADD, tr("Regarder à côté")).clicked()
    {
        actions.push(Action::WatchBeside(c.id));
        ui.close();
    }
    if v.on_twitch(&c.identity)
        && icons::item(ui, icons::LIVE, tr("Regarder son stream Twitch")).clicked()
    {
        actions.push(Action::WatchTwitch(c.id));
        ui.close();
    }
    if !bot
        && v.may(rights::WHISPER)
        && icons::item(ui, icons::KEY, tr("Touche pour chuchoter"))
            .on_hover_text(tr(
                "Une touche rien que pour cette personne, gardée d'une fois sur l'autre",
            ))
            .clicked()
    {
        actions.push(Action::WhisperKey(c.id));
        ui.close();
    }
    if v.may(rights::POKE) {
        let r = ui
            .add_enabled_ui(v.no_poke(c).is_none(), |ui| {
                icons::item(ui, icons::POKE, tr("Poke"))
            })
            .inner
            .on_hover_text(tr("Attire son attention : un son, et sa fenêtre tremble"))
            .on_disabled_hover_text(v.no_poke(c).unwrap_or_default());
        if r.clicked() {
            actions.push(Action::AskPoke(c.id));
            ui.close();
        }
    }
    if !bot {
        person_items(ui, v, c, controls, friends, actions);
    }
    if v.developer {
        copy_id(ui, c.id);
    }
    if !bot {
        channel_menu(ui, v, c, actions);
    }
    let muzzle = can_muzzle(v, c);
    if can_move(v, c) || can_kick(v, c) || can_ban(v, c) || muzzle {
        ui.separator();
    }
    if can_move(v, c) {
        ui.menu_button(icons::text(icons::MOVE, tr("Déplacer vers")), |ui| {
            for target in v
                .channels
                .values()
                .filter(|t| t.id != c.channel && !v.text_only(t.id) && !v.locked_out(t.id))
            {
                if emoji::item(ui, icons::VOLUME, &target.name).clicked() {
                    actions.push(Action::Move(vec![c.id], target.id));
                    ui.close();
                }
            }
        });
    }
    if muzzle {
        let on = v.muzzled.contains(&c.id);
        if icons::check(ui, icons::MIC_OFF, tr("Muet pour tous"), on)
            .on_hover_text(tr("Plus personne ne l'entend, sur tout le serveur"))
            .clicked()
        {
            actions.push(Action::Send(ClientMsg::Muzzle {
                client: c.id,
                on: !on,
            }));
            ui.close();
        }
    }
    if v.may_assign(v.key_of(c)) && c.id != v.me {
        ui.menu_button(icons::text(icons::SHIELD, tr("Rôle")), |ui| {
            let roles = v.role_order().into_iter().rev();
            for role in roles.filter(|r| v.may_assign(*r)) {
                let icon = if v.key_of(c) == role {
                    icons::CHECK
                } else {
                    ""
                };
                if emoji::item(ui, icon, &v.role_name(role)).clicked() {
                    actions.push(Action::SetRole(c.id, role));
                    ui.close();
                }
            }
        });
    }
    if can_kick(v, c) && icons::danger(ui, icons::LEAVE, tr("Expulser")).clicked() {
        actions.push(Action::Kick(vec![c.id]));
        ui.close();
    }
    if can_ban(v, c) && icons::danger(ui, icons::BLOCK, tr("Bannir du serveur…")).clicked() {
        actions.push(Action::Ban(ban::Target::Server(vec![c.id])));
        ui.close();
    }
}

/// Ce qui n'a de sens qu'avec une personne : un bot n'a ni voix, ni liste d'amis.
fn person_items(
    ui: &mut egui::Ui,
    v: &ServerView,
    c: &ClientInfo,
    controls: &Controls,
    friends: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    let now = controls.blocked(c.id);
    let mut wanted = now;
    if icons::check(ui, icons::POKE, tr("Bloquer ses pokes"), now.pokes)
        .on_hover_text(tr("Tu ne verras ni n'entendras plus ses pokes"))
        .clicked()
    {
        wanted.pokes = !now.pokes;
    }
    if icons::check(
        ui,
        icons::WHISPER,
        tr("Bloquer ses chuchotements"),
        now.whispers,
    )
    .on_hover_text(tr("Tu n'entendras plus ce que cette personne te chuchote"))
    .clicked()
    {
        wanted.whispers = !now.whispers;
    }
    if tosses::ignore_item(ui, now.tosses) {
        wanted.tosses = !now.tosses;
    }
    if wanted != now {
        actions.push(Action::Block(c.id, wanted));
        ui.close();
    }
    if friends.contains(&c.identity) {
        if icons::item(ui, icons::HEART, tr("Retirer des amis")).clicked() {
            actions.push(Action::RemoveFriend(c.identity.clone()));
            ui.close();
        }
    } else if v.sent_requests.contains(&c.id) {
        ui.add_enabled(
            false,
            egui::Button::new(icons::text(icons::CHECK, tr("Demande d'ami envoyée"))),
        );
    } else if icons::item(ui, icons::PERSON_ADD, tr("Ajouter en ami")).clicked() {
        actions.push(Action::AddFriend(c.id));
        ui.close();
    }
    profile::volume_row(ui, controls, c.id, Some(&c.identity), 138.0);
}

/// Copie le numéro qu'un bot attend pour ce canal ou cette personne.
fn copy_id(ui: &mut egui::Ui, id: u32) {
    if icons::item(ui, icons::CODE, tr("Copier l'identifiant"))
        .on_hover_text(tr("Le numéro à donner à un bot"))
        .clicked()
    {
        ui.ctx().copy_text(id.to_string());
        ui.close();
    }
}

/// Ce que l'administrateur d'un canal peut faire de quelqu'un.
fn channel_menu(ui: &mut egui::Ui, v: &ServerView, c: &ClientInfo, actions: &mut Vec<Action>) {
    // Mon canal, ou le sien si je l'administre.
    let channel = if v.fine() && v.manages(c.channel) {
        c.channel
    } else {
        return;
    };
    let boss = v.is_boss(channel, &c.identity);
    let home = v.home().filter(|h| *h != channel);
    if c.id == v.me || c.role == Role::Admin {
        return;
    }
    ui.separator();
    let set =
        |change: &dyn Fn(&mut zogmate_proto::rights::Access, zogmate_proto::rights::Person)| {
            let mut access = v.access(channel).cloned().unwrap_or_default();
            access.banned.clear();
            for list in [&mut access.admins, &mut access.guests] {
                list.retain(|p| p.identity != c.identity);
            }
            let person = zogmate_proto::rights::Person {
                identity: c.identity.clone(),
                name: c.nickname.clone(),
            };
            change(&mut access, person);
            Action::Send(ClientMsg::SetChannelAccess(
                zogmate_proto::rights::ChannelAccess { channel, access },
            ))
        };
    if icons::check(ui, icons::CROWN, tr("Administrateur de ce canal"), boss)
        .on_hover_text(tr(
            "Règle ce canal et choisit qui y entre, sans aucun droit sur le reste du serveur",
        ))
        .clicked()
    {
        actions.push(set(&|a, p| {
            if !boss {
                a.admins.push(p);
            }
        }));
        ui.close();
    }
    if let Some(home) = home
        && !boss
        && icons::danger(
            ui,
            icons::LEAVE,
            &tf!("Exclure de « {} »", v.channel_name(channel)),
        )
        .on_hover_text(tr(
            "La personne sort du canal, une fois : elle peut y revenir",
        ))
        .clicked()
    {
        actions.push(Action::Move(vec![c.id], home));
        ui.close();
    }
    if home.is_some()
        && !boss
        && v.bans_from_channels()
        && icons::danger(
            ui,
            icons::BLOCK,
            &tf!("Bannir de « {} »…", v.channel_name(channel)),
        )
        .on_hover_text(tr(
            "La personne sort du canal et n'y revient pas, pour un temps ou pour toujours",
        ))
        .clicked()
    {
        let person = zogmate_proto::rights::Person {
            identity: c.identity.clone(),
            name: c.nickname.clone(),
        };
        actions.push(Action::Ban(ban::Target::Channel(channel, person)));
        ui.close();
    }
}

/// Couleur stable par nom : l'une des cinq couleurs de flamme.
fn avatar_color(name: &str) -> Color32 {
    let h = name
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    look::FLAMES[h as usize % look::FLAMES.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_link_goes_through_the_gateway_of_its_own_machine() {
        assert_eq!(
            browser_link("zm.zogma.club", 9988, true),
            "https://app.zogmate.com/?s=zm.zogma.club%3A9988"
        );
        assert_eq!(
            browser_link("vocal.exemple.fr", 9988, false),
            "https://vocal.exemple.fr:9988"
        );
    }

    /// Plusieurs images à la suite gardent toutes la même taille, même quand le
    /// chat est déjà rempli.
    #[test]
    fn images_keep_their_size_when_the_chat_is_full() {
        let ctx = egui::Context::default();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(400, 200)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let bytes: Arc<[u8]> = png.into_inner().into();
        let files: Vec<FileInfo> = (0..4)
            .map(|i| FileInfo {
                id: format!("{i:032}"),
                name: "image.png".into(),
                size: bytes.len() as u64,
                mime: "image/png".into(),
            })
            .collect();
        let images = files
            .iter()
            .map(|f| {
                let picture = pictures::Picture::from_bytes(bytes.clone()).unwrap();
                (f.id.clone(), ImgState::Ready(Box::new(picture)))
            })
            .collect();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(600.0, 400.0),
            )),
            ..Default::default()
        };
        let mut heights = Vec::new();
        // Quelques images de rendu : le décodage se fait en arrière-plan.
        for _ in 0..20 {
            heights.clear();
            let _ = ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for f in &files {
                            let row = ui.horizontal_top(|ui| {
                                ui.vertical(|ui| {
                                    draw_attachment(
                                        ui,
                                        f,
                                        280.0,
                                        &images,
                                        &mut None,
                                        &mut Vec::new(),
                                    );
                                });
                            });
                            heights.push(row.response.rect.height());
                        }
                    });
                });
            });
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(
            heights.iter().all(|h| (h - 210.0).abs() < 2.0),
            "{heights:?}"
        );
    }
    /// Le logo du serveur déjà affiché répond aussi au clic : il ferme les réglages.
    #[test]
    fn the_logo_of_the_current_server_answers_a_click() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let servers = [settings::Bookmark {
            address: "exemple.fr".into(),
            name: "Exemple".into(),
            password: None,
            favorite: true,
            hosted: false,
            icon: None,
            folder: 0,
        }];
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = RailOut::default();
            let mut at = egui::Pos2::ZERO;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    at = ui.cursor().min + egui::vec2(33.0, 23.0);
                    let rail = RailView {
                        servers: &servers,
                        icons: &HashMap::new(),
                        current: Some("exemple.fr"),
                        aside: None,
                        looking: None,
                        admin: &Default::default(),
                        page: Page::Server,
                        online: &[],
                    };
                    rail.server(ui, 0, &mut out);
                });
            });
            (at, out.go)
        };
        let (pos, go) = frame(Vec::new());
        assert_eq!(go, None);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        assert_eq!(frame(vec![button(false)]).1, Some(0));
    }

    /// Le serveur où je suis est dans la barre sans être un favori : son menu
    /// propose de l'ajouter, et non de le retirer.
    #[test]
    fn the_menu_of_a_server_tells_if_it_is_a_favorite() {
        fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(label) => {
                    Some(t.visual_bounding_rect().center())
                }
                egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, label)),
                _ => None,
            }
        }
        for favorite in [false, true] {
            let ctx = egui::Context::default();
            theme::install_fonts(&ctx);
            let servers = [settings::Bookmark {
                address: "exemple.fr".into(),
                name: "Exemple".into(),
                password: None,
                favorite,
                hosted: false,
                icon: None,
                folder: 0,
            }];
            let frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                };
                let mut out = RailOut::default();
                let mut at = egui::Pos2::ZERO;
                let shown = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        at = ui.cursor().min + egui::vec2(33.0, 23.0);
                        let rail = RailView {
                            servers: &servers,
                            icons: &HashMap::new(),
                            current: Some("exemple.fr"),
                            aside: None,
                            looking: None,
                            admin: &Default::default(),
                            page: Page::Server,
                            online: &[],
                        };
                        rail.server(ui, 0, &mut out);
                    });
                });
                (at, out.star, shown.shapes)
            };
            let click = |pos, button| {
                let press = |pressed| egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                frame(vec![egui::Event::PointerMoved(pos), press(true)]);
                frame(vec![press(false)]).1
            };
            let logo = frame(Vec::new()).0;
            click(logo, egui::PointerButton::Secondary);
            frame(Vec::new());
            let shapes = frame(Vec::new()).2;
            let see = |label| shapes.iter().find_map(|s| find(&s.shape, label));
            let (add, remove) = (see("Ajouter aux favoris"), see("Retirer des favoris"));
            assert_eq!((add.is_some(), remove.is_some()), (!favorite, favorite));
            let line = add.or(remove).unwrap();
            assert_eq!(click(line, egui::PointerButton::Primary), Some(0));
        }
    }
}

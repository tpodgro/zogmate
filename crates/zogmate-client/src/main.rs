//! Client Zogmate : interface graphique.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
#[path = "gui/i18n.rs"]
mod i18n;
#[path = "gui/account_ui.rs"]
mod account_ui;
#[path = "gui/calls.rs"]
mod calls;
#[path = "gui/cards.rs"]
mod cards;
#[path = "gui/chat.rs"]
mod chat;
#[path = "gui/emoji.rs"]
mod emoji;
#[path = "gui/extras.rs"]
mod extras;
#[path = "gui/follow.rs"]
mod follow;
#[path = "gui/gifs.rs"]
mod gifs;
#[path = "gui/host.rs"]
mod host;
#[path = "gui/host_ui.rs"]
mod host_ui;
#[path = "gui/icons.rs"]
mod icons;
#[path = "gui/keys.rs"]
mod keys;
#[path = "gui/marks.rs"]
mod marks;
#[path = "gui/mentions.rs"]
mod mentions;
#[path = "gui/overlay.rs"]
mod overlay;
#[path = "gui/pictures.rs"]
mod pictures;
#[path = "gui/player.rs"]
mod player;
#[path = "gui/profile.rs"]
mod profile;
#[path = "gui/ptt.rs"]
mod ptt;
#[path = "gui/raster.rs"]
mod raster;
#[path = "gui/rules.rs"]
mod rules;
#[path = "gui/settings.rs"]
mod settings;
#[path = "gui/stage.rs"]
mod stage;
#[path = "gui/style_bar.rs"]
mod style_bar;
#[path = "gui/theme.rs"]
mod theme;
#[path = "gui/tree.rs"]
mod tree;
#[path = "gui/update_ui.rs"]
mod update_ui;
#[path = "gui/viewer.rs"]
mod viewer;

use eframe::egui::{self, Color32, RichText};
use i18n::tr;
use settings::Settings;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use theme::{bold, pal};
use tree::DragChannel;
use zogmate_client::audio::{self, AudioOptions, Controls, TransmitMode};
use zogmate_client::net;
use zogmate_client::session::{Command, ConnectParams, Deposit, Event, Session};
use zogmate_client::sounds::Sound;
use zogmate_proto::{
    BanInfo, Banner, ChannelExtra, ChannelId, ChannelInfo, ChatMessage, ChatTarget, ClientId,
    ClientInfo, ClientMsg, FileInfo, Permissions, Role, RoleStyle, ServerMsg, ServerSettings,
};

/// Onglet « Mon profil » des réglages.
const TAB_PROFILE: usize = 6;
const TAB_KEYS: usize = 7;
const TAB_OVERLAY: usize = 8;
/// Lignes gardées par conversation.
const MAX_LINES: usize = 300;
/// Taille maximale des images affichées automatiquement dans le chat.
const AUTO_IMAGE_MAX: u64 = 20 * 1024 * 1024;

/// Icône des fenêtres.
fn app_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png")).ok()
}

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,mainline=off")),
        )
        .init();

    // Lien d'invitation (zogmate://hôte:port) ou lien vers un message.
    let invite = std::env::args()
        .nth(1)
        .map(|a| {
            a.trim_start_matches("zogmate://")
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|a| !a.is_empty() && !a.starts_with('-'));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(tr("Zogmate"))
        .with_inner_size([1180.0, 720.0])
        .with_min_inner_size([760.0, 460.0])
        .with_drag_and_drop(true);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        tr("Zogmate"),
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(App::new(cc, invite)))),
    )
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
    /// Conversation affichée.
    tab: ChatTab,
    watching: HashSet<ClientId>,
    sharing: bool,
    bans: Option<Vec<BanInfo>>,
    /// Adresse saisie pour se connecter (favoris, liens d'invitation).
    address: String,
    web_port: u16,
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
    /// Le serveur gère les réactions, le chuchotement et l'écoute ouverte
    /// (protocole 9).
    can_react: bool,
    /// Canaux en écoute ouverte.
    open_channels: HashSet<ChannelId>,
    /// Qui écoute quel canal ouvert (moi compris).
    listening: HashMap<ClientId, ChannelId>,
    /// Réactions par message.
    reactions: HashMap<u64, Vec<zogmate_proto::Reaction>>,
    /// Le serveur connaît le protocole 10 : modification, épingles, lecture
    /// d'un canal sans y entrer, canaux textuels et bannières.
    modern: bool,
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
    /// Le serveur connaît le protocole 11 : profils et descriptions de
    /// canaux.
    social: bool,
    /// Profils par identité.
    profiles: HashMap<String, zogmate_proto::Profile>,
    /// Images de profil par fichier (`None` : en route, ou illisible).
    faces: HashMap<String, Option<pictures::Picture>>,
    /// Images de profil vues à l'écran et pas encore demandées.
    wanted_faces: std::cell::RefCell<Vec<FileInfo>>,
    presence: HashMap<ClientId, profile::Presence>,
    /// Descriptions des canaux.
    abouts: HashMap<ChannelId, String>,
    rules: String,
    /// Rôles ajoutés sur ce serveur, et qui en a un.
    custom_roles: Vec<zogmate_proto::CustomRole>,
    role_keys: HashMap<ClientId, zogmate_proto::RoleKey>,
    /// Canaux verrouillés ou « Ne pas déranger ».
    channel_rules: HashMap<ChannelId, zogmate_proto::ChannelRule>,
    /// Le serveur connaît le protocole 12 : canaux sans messages ou sans voix,
    /// et partages regardés depuis un autre canal.
    far_watch: bool,
    /// Longueur d'un message sur ce serveur, en caractères.
    max_text: usize,
    /// Messages éphémères ou sensibles.
    marks: HashMap<u64, marks::Known>,
    /// Dernier changement de canal de ma part.
    moved_at: Option<Instant>,
    silences: HashMap<ChannelId, zogmate_proto::ChannelSilence>,
    /// Qui regarde chaque partage d'écran, si le serveur le dit.
    viewers: HashMap<ClientId, Vec<ClientId>>,
    /// Le serveur connaît le protocole 14 : sondages, évènements, et partage
    /// d'écran gardé quand on change de canal.
    can_card: bool,
    /// Sondages et évènements, par message.
    cards: HashMap<u64, zogmate_proto::card::Card>,
    /// Minutes d'inactivité (0 = jamais) et canal où l'on est déplacé.
    afk: (u16, Option<ChannelId>),
    /// Le serveur a fini de se décrire.
    described: bool,
}

impl ServerView {
    /// Pseudos de ceux qui regardent le partage de `sharer`, ou `None` si le
    /// serveur est trop ancien pour le dire.
    fn audience(&self, sharer: ClientId) -> Option<Vec<&str>> {
        let known = self.viewers.get(&sharer)?;
        let mut names: Vec<&str> = known
            .iter()
            .filter_map(|id| self.clients.get(id))
            .map(|c| c.nickname.as_str())
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        Some(names)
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
    /// Les fils très longs perdent leurs plus vieux messages : tout est
    /// redessiné à chaque image, et gardé en mémoire.
    fn trim(&mut self) {
        let logs = self.logs.values_mut().map(|l| &mut l.lines);
        let dms = self.dms.values_mut().map(|d| &mut d.lines);
        for lines in logs.chain(dms).chain([&mut self.server_log]) {
            if lines.len() > MAX_LINES + 50 {
                lines.drain(..lines.len() - MAX_LINES);
            }
        }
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
    fn my_channel(&self) -> ChannelId {
        self.my().map(|c| c.channel).unwrap_or(0)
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
    fn nick(&self, id: ClientId) -> String {
        self.clients
            .get(&id)
            .map(|c| c.nickname.clone())
            .unwrap_or_else(|| "?".into())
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
    /// Image de profil.
    Face(String),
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
    },
    EditChannel {
        channel: ChannelId,
        name: String,
        topic: String,
        /// Le canal a déjà un mot de passe.
        protected: bool,
        /// Changer (ou retirer) le mot de passe.
        change_password: bool,
        password: String,
        /// Nombre de places, vide pour illimité.
        limit: String,
        text_only: bool,
        banner: chat::BannerEdit,
        about: String,
        rule: rules::RuleEdit,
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
        client: ClientId,
        reason: String,
    },
    Ban {
        client: ClientId,
        reason: String,
        minutes: Option<u32>,
    },
    Rules {
        text: String,
        hash: String,
    },
    Bans,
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
    /// Réglages du serveur (administrateur) et onglet affiché.
    ServerSettings(
        Box<ServerSettings>,
        usize,
        chat::BannerEdit,
        Option<Box<rules::Extra>>,
    ),
    Poke {
        client: ClientId,
        message: String,
        /// Voix qui lira le message chez lui (0 = aucune).
        voice: u8,
    },
}

/// Ce que montre la fenêtre : accueil et amis, serveur rejoint, ou hébergement.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Server,
    Host,
}

struct Toast {
    text: String,
    /// Message à montrer quand on clique dessus.
    go: Option<u64>,
    /// Annonce du volume : la suivante la remplace.
    volume: bool,
    error: bool,
    at: Instant,
}

struct App {
    settings: Settings,
    controls: Arc<Controls>,
    keys: keys::Keys,
    session: Option<Session>,
    view: Option<ServerView>,
    // Écran de connexion
    form_server: String,
    form_password: String,
    connecting: bool,
    connect_error: Option<String>,
    pending_fingerprint: String,
    // Interface principale
    chat_input: String,
    dialog: Dialog,
    dialog_shown: bool,
    toasts: Vec<Toast>,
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
    /// Lancé depuis un lien d'invitation : connexion directe.
    auto_connect: bool,
    /// Identité de cet ordinateur (d'où vient le tag `pseudo#TAG`).
    my_identity: String,
    confirm_leave: bool,
    /// La fenêtre est au premier plan.
    focused: bool,
    ctx: egui::Context,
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
    wordmark: [egui::TextureHandle; 2],
    extras: extras::Extras,
    calls: calls::Calls,
    /// Vidéo en cours de lecture dans le tchat.
    video: Option<player::VideoUi>,
    /// Partages d'écran regardés et choix de ce qu'on partage.
    stage: stage::Stage,
    /// Appairage et synchronisation des appareils du compte.
    account: account_ui::AccountUi,
    updates: update_ui::UpdateUi,
    profile: profile::ProfileUi,
    overlay: overlay::Overlay,
    overlay_ui: overlay::OverlayUi,
    /// Volumes modifiés, pas encore écrits sur le disque.
    unsaved: Option<Instant>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, invite: Option<String>) -> Self {
        let ctx = &cc.egui_ctx;
        theme::install_fonts(ctx);
        let logo = {
            let img = image::load_from_memory(include_bytes!("../../../assets/icon.png"))
                .map(|i| i.to_rgba8())
                .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture(
                "logo",
                egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        };

        let wordmark = [
            (
                "wordmark",
                &include_bytes!("../../../assets/zogmate-logo.png")[..],
            ),
            (
                "wordmark-dark",
                &include_bytes!("../../../assets/zogmate-logo-sombre.png")[..],
            ),
        ]
        .map(|(name, bytes)| {
            let img = image::load_from_memory(bytes)
                .map(|i| i.to_rgba8())
                .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });

        // Deux clics un peu lents, ou une main qui tremble, restent un double clic.
        ctx.options_mut(|o| {
            o.input_options.max_double_click_delay = 0.5;
            o.input_options.max_click_dist = 10.0;
        });
        let settings = Settings::load();
        i18n::set(&settings.language);
        theme::apply(ctx, &settings.theme);
        let mut settings = settings;
        marks::purge();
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
        controls.set_sfx_voice(settings.sound_voice, i18n::lang() == i18n::Lang::En);
        controls.set_voice_volume(settings.voice_volume);
        let my_identity = net::load_or_create_identity(&net::config_dir())
            .map(|(cert, _)| zogmate_proto::identity_of(&cert))
            .unwrap_or_default();
        let overlay = overlay::Overlay::new(controls.clone(), &settings.overlay);
        let keys = keys::Keys::start(
            controls.clone(),
            overlay.clone(),
            settings.ptt_key,
            cc.egui_ctx.clone(),
        );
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
        Self {
            settings,
            controls,
            keys,
            session: None,
            view: None,
            form_server,
            form_password,
            connecting: false,
            connect_error: None,
            pending_fingerprint: String::new(),
            chat_input: String::new(),
            dialog: Dialog::None,
            dialog_shown: false,
            toasts: Vec::new(),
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
            follow: Default::default(),
            auto_connect,
            my_identity,
            confirm_leave: false,
            focused: true,
            ctx: ctx.clone(),
            page: Page::Home,
            hostings,
            host_sel: 0,
            host_delete: false,
            host_polled: Instant::now(),
            pending_host_connect: None,
            open_settings_after_join: false,
            settings_tab: 0,
            wordmark,
            extras: extras::Extras::default(),
            calls: calls::Calls::default(),
            video: None,
            stage: Default::default(),
            account: Default::default(),
            updates: Default::default(),
            profile: Default::default(),
            overlay,
            overlay_ui: Default::default(),
            unsaved: None,
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        // Les messages du serveur et du réseau arrivent en français.
        let text = i18n::td(&text.into());
        // Le même message deux fois de suite ne s'affiche qu'une fois.
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast {
            text,
            go: None,
            volume: false,
            error,
            at: Instant::now(),
        });
    }

    fn send(&self, msg: ClientMsg) {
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
        // Un lien vers un message s'ouvre comme une adresse : une fois sur le
        // serveur, on va droit au message.
        if let Some(link) = zogmate_proto::find_message_links(self.form_server.trim())
            .into_iter()
            .next()
        {
            self.form_server = link.address;
            self.chat.after_join = Some((link.tag, link.id));
        }
        let server = self.form_server.trim().to_string();
        let nick = self.settings.nickname.trim().to_string();
        if server.is_empty() {
            self.connect_error = Some(tr("Indiquez l'adresse du serveur.").into());
            return;
        }
        if nick.is_empty() {
            self.connect_error = Some(tr("Choisissez un pseudo.").into());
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
                self.host_sel = i;
                self.host_delete = false;
                self.page = Page::Host;
            }
            return;
        }
        if self.hosted_running(&server).is_some() {
            // Notre propre serveur : son identité est sûre, même réinstallé.
            net::forget_server(&net::config_dir(), &server);
        }
        self.connecting = true;
        self.view = None;
        let ctx = ctx.clone();
        let overlay = self.overlay.clone();
        let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            overlay.wake();
            ctx.request_repaint();
        });
        self.overlay.forget();
        let overlay = self.overlay.clone();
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
                denoise: self.settings.denoise,
                bitrate: self.settings.bitrate.clamp(8_000, 256_000),
            },
            controls: self.controls.clone(),
            notify,
            follow: Arc::new(move |event| overlay.follow(event)),
        }));
        self.keys.attach(self.session.as_ref());
    }

    /// Quitte le serveur, avec le son qui le dit. Pour passer d'un serveur à
    /// un autre, `disconnect` suffit : l'arrivée a déjà le sien.
    fn leave_server(&mut self) {
        if self.view.is_some() {
            let device = self.settings.output_device.clone();
            self.controls.play_apart(device, Sound::Disconnected);
        }
        self.disconnect();
    }

    fn disconnect(&mut self) {
        self.keys.attach(None);
        self.session = None;
        self.overlay.forget();
        self.view = None;
        self.connecting = false;
        self.pending_host_connect = None;
        self.dialog = Dialog::None;
        if self.page == Page::Server {
            self.page = Page::Home;
        }
        self.extras.preview = None;
        self.chat.viewer = None;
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
                self.pending_fingerprint = fingerprint;
                if first_time {
                    self.toast(
                        tr("Nouveau serveur : son identité a été enregistrée."),
                        false,
                    );
                }
            }
            Event::Server(msg) => self.handle_server(msg),
            Event::AudioError(e) => self.toast(tf!("Audio indisponible : {}", e), true),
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
            Event::Deposited {
                kind: Deposit::Avatar,
                file,
            } => self.avatar_deposited(file),
            Event::Deposited {
                kind: Deposit::Banner,
                file,
            } => {
                self.ensure_image(&file);
                if let Dialog::ServerSettings(_, _, banner, _)
                | Dialog::EditChannel { banner, .. } = &mut self.dialog
                {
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
                if let Dialog::ServerSettings(settings, ..) = &mut self.dialog {
                    settings.icon = Some(file.id.clone());
                }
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
                        let state = match pictures::Picture::from_file(&path) {
                            Some(picture) => ImgState::Ready(Box::new(picture)),
                            None => ImgState::Failed,
                        };
                        self.images.insert(fid, state);
                    }
                    Some(Purpose::Face(fid)) => self.face_arrived(fid, &file.name, &path),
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
                        self.toast(tf!("« {} » enregistré.", file.name), false)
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
                }
            }
            Event::ShareStopped { error } => {
                if let Some(v) = &mut self.view {
                    v.sharing = false;
                }
                self.stage.sharing = None;
                self.stage.next_sharing = None;
                if let Some(e) = error {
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
                self.stage.next_sharing = None;
                self.toast(tf!("Le partage n'a pas changé : {}", e), true);
            }
            Event::ShareSoundFailed(e) => {
                if let Some(s) = &mut self.stage.sharing {
                    s.sound = false;
                }
                self.toast(tf!("Le partage continue sans le son : {}", e), true);
            }
            Event::ScreenEnded { sharer } => {
                if let Some(v) = &mut self.view {
                    v.watching.remove(&sharer);
                }
                self.textures.remove(&sharer);
            }
            Event::Disconnected { reason } => {
                let was_connected = self.view.is_some();
                self.leave_server();
                if !reason.is_empty() {
                    self.connect_error = Some(if was_connected {
                        tf!("Déconnecté : {}", i18n::te(reason))
                    } else {
                        capitalize(&reason)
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
            your_id,
            server_name,
            motd,
            rules,
            channels,
            clients,
            permissions,
            web_port,
            roles,
            icon,
            ..
        } = msg
        {
            self.connecting = false;
            let fingerprint = std::mem::take(&mut self.pending_fingerprint);
            let pw = Some(self.form_password.clone()).filter(|p| !p.is_empty());
            let address = self.form_server.trim().to_string();
            // Un appel direct n'est pas un serveur à retenir.
            let call = address.starts_with("appel:")
                || Some(&address) == self.calls.local_address().as_ref();
            if !call {
                self.settings.remember_server(&address, &server_name, pw);
                self.settings.save();
            }
            if !rules.is_empty() {
                let hash = zogmate_proto::identity_of(rules.as_bytes());
                if self.settings.accepted_rules.get(&fingerprint) != Some(&hash) {
                    self.dialog = Dialog::Rules {
                        text: rules.clone(),
                        hash,
                    };
                }
            }
            let mut view = ServerView {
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
                tab: ChatTab::Server,
                watching: HashSet::new(),
                sharing: false,
                bans: None,
                address: address.clone(),
                web_port,
                friend_requests: Vec::new(),
                sent_requests: HashSet::new(),
                roles,
                friend_keys: HashMap::new(),
                silent_requests: HashSet::new(),
                can_react: protocol >= 9,
                reactions: HashMap::new(),
                open_channels: HashSet::new(),
                listening: HashMap::new(),
                modern: protocol >= 10,
                edited: HashSet::new(),
                pins: HashMap::new(),
                tag: String::new(),
                banner: None,
                custom: HashMap::new(),
                links: HashMap::new(),
                social: protocol >= 11,
                far_watch: protocol >= 12,
                max_text: if protocol >= 15 {
                    zogmate_proto::MAX_CHAT
                } else {
                    zogmate_proto::MAX_CHAT_OLD
                },
                can_card: protocol >= 14,
                cards: HashMap::new(),
                marks: HashMap::new(),
                moved_at: None,
                silences: HashMap::new(),
                custom_roles: Vec::new(),
                role_keys: HashMap::new(),
                channel_rules: HashMap::new(),
                afk: (0, None),
                profiles: HashMap::new(),
                faces: HashMap::new(),
                wanted_faces: Default::default(),
                presence: HashMap::new(),
                abouts: HashMap::new(),
                rules: rules.clone(),
                described: false,
                viewers: HashMap::new(),
            };
            view.tab = ChatTab::Channel(view.my_channel());
            if !view.motd.is_empty() {
                view.info(view.motd.clone());
            }
            let present: Vec<ClientInfo> = view.clients.values().cloned().collect();
            self.view = Some(view);
            self.set_server_icon(icon);
            self.page = Page::Server;
            for c in &present {
                self.note_friend(c, false);
                self.exchange_keys(c);
                self.restore_volume(c.id, &c.identity);
            }
            self.controls.play(Sound::Connected);
            if !self.settings.accept_pokes {
                self.send(ClientMsg::SetPrefs {
                    accept_pokes: false,
                });
            }
            if std::mem::take(&mut self.open_settings_after_join) {
                self.send(ClientMsg::GetSettings);
            }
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
            // Le soundboard n'existe plus. Ce message arrive juste après les
            // profils déjà connus : c'est le moment d'envoyer le mien.
            ServerMsg::Soundboard { .. } => {
                let Some(v) = &mut self.view else { return };
                if !std::mem::replace(&mut v.described, true) {
                    self.send_profile();
                }
                return;
            }
            ServerMsg::ClientJoined(ref c) => self.restore_volume(c.id, &c.identity),
            _ => {}
        }
        let Some(v) = &mut self.view else { return };
        let mut toast: Option<(String, bool)> = None;
        let mut new_files: Vec<FileInfo> = Vec::new();
        // On m'a tagué : ce qu'il faut afficher si le message est ailleurs.
        let mut mention: Option<Option<(String, u64)>> = None;
        let mut seen: Option<ClientInfo> = None;
        let mut new_friend: Option<ClientInfo> = None;
        let mut answer: Option<ClientId> = None;
        let mut server_settings: Option<ServerSettings> = None;
        let mut new_icon: Option<Option<FileInfo>> = None;
        let mut poke: Option<(String, String, u8)> = None;
        // Canal lu d'un double clic : y être suffit, l'onglet se referme.
        let mut close_reading = false;
        let mut renamed: Option<String> = None;
        let controls = &self.controls;
        let presence = self.settings.sound_presence;
        let messages = self.settings.sound_messages;
        let focused = self.focused;
        let friends = &self.settings.friends;
        match msg {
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
            ServerMsg::Profiles(_)
            | ServerMsg::Presence { .. }
            | ServerMsg::ChannelAbout { .. }
            | ServerMsg::Soundboard { .. }
            | ServerMsg::SoundPlayed { .. }
            | ServerMsg::WhisperTo { .. } => {}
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
            ServerMsg::ScreenEnded { sharer } => {
                v.watching.remove(&sharer);
                self.textures.remove(&sharer);
            }
            ServerMsg::Afk { minutes, channel } => v.afk = (minutes, channel),
            ServerMsg::Rejected { reason } => toast = Some((reason, true)),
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
                if friends.iter().any(|f| f.identity == c.identity) {
                    controls.play(Sound::Friend);
                    toast = Some((tf!("{} vient de se connecter.", c.nickname), false));
                    seen = Some(c.clone());
                } else if c.channel == v.my_channel() && presence {
                    controls.play(Sound::Join);
                }
                // Il revient : sa conversation privée reprend sous son nouvel identifiant.
                let old = v
                    .dms
                    .iter()
                    .find(|(id, dm)| {
                        dm.identity == c.identity && **id != c.id && !v.clients.contains_key(*id)
                    })
                    .map(|(id, _)| *id);
                if let Some(old) = old
                    && !v.dms.contains_key(&c.id)
                    && let Some(dm) = v.dms.remove(&old)
                {
                    v.dms.insert(c.id, dm);
                    if v.tab == ChatTab::Dm(old) {
                        v.tab = ChatTab::Dm(c.id);
                    }
                }
                v.clients.insert(c.id, c);
            }
            ServerMsg::ClientLeft { id, reason } => {
                v.role_keys.remove(&id);
                v.listening.remove(&id);
                if let Some(c) = v.clients.remove(&id) {
                    if c.channel == v.my_channel() {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.info(tf!("{} est parti ({})", c.nickname, reason));
                    }
                    if let Some(dm) = v.dms.get_mut(&id) {
                        dm.lines
                            .push(Line::Info(tf!("{} s'est déconnecté", c.nickname)));
                    }
                }
                v.watching.remove(&id);
                v.viewers.remove(&id);
                v.presence.remove(&id);
                v.friend_requests.retain(|r| *r != id);
                v.sent_requests.remove(&id);
            }
            ServerMsg::ClientMoved { id, channel } => {
                let mine = v.my_channel();
                let name = v.nick(id);
                if let Some(c) = v.clients.get_mut(&id) {
                    let old = c.channel;
                    c.channel = channel;
                    if id == v.me {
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
                        // Un serveur plus ancien arrête les partages regardés.
                        if !v.far_watch {
                            v.watching.clear();
                            self.textures.clear();
                        }
                        v.sharing &= v.can_card;
                        v.moved_at = Some(Instant::now());
                        self.scroll_to_bottom = true;
                        controls.play(Sound::Moved);
                    } else if channel == mine {
                        if presence {
                            controls.play(Sound::Join);
                        }
                        v.info(tf!("{} a rejoint le canal", name));
                    } else if old == mine {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.info(tf!("{} a quitté le canal", name));
                    }
                }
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
                    v.watching.remove(&c.id);
                    v.viewers.remove(&c.id);
                } else if c.channel == v.my_channel() && c.id != v.me && !was_sharing {
                    controls.play(Sound::ShareStart);
                    v.info(tf!("{} partage son écran : cliquez sur « ÉCRAN » à côté de son nom pour regarder", c.nickname));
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
                let motd = v.motd.clone();
                let log = v.logs.entry(channel).or_default();
                let keep_motd = mine
                    && log.lines.len() == 1
                    && matches!(&log.lines[0], Line::Info(t) if *t == motd);
                if !keep_motd {
                    log.lines.clear();
                }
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
            ServerMsg::Chat(m) => {
                if let Some(f) = &m.file {
                    new_files.push(f.clone());
                    if v.marks.get(&m.id).is_some_and(|k| k.is_ephemeral()) {
                        marks::note_file(f);
                    }
                }
                let mine = m.from == v.me;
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
                    // En privé, l'onglet et son compteur suffisent.
                    let text = place.filter(|_| v.tab != tab).map(|place| {
                        let text = tf!("{} vous a tagué dans {}", m.from_name, place);
                        (text, m.id)
                    });
                    mention = Some(text);
                    // « Ne pas déranger » : pas de son venu d'ailleurs.
                    let mine = v.my_channel();
                    if messages && (tab == ChatTab::Channel(mine) || !v.quiet(mine)) {
                        controls.play(Sound::Mention);
                    }
                }
                let messages = messages && !tagged;
                match m.target.clone() {
                    ChatTarget::Channel(channel) => {
                        // Dans le canal : un son seulement si on regarde ailleurs.
                        let shown = v.tab == ChatTab::Channel(channel);
                        if !mine && messages && (!focused || !shown) {
                            controls.play(Sound::Message);
                        }
                        let log = v.logs.entry(channel).or_default();
                        if !mine && !shown {
                            log.unread += 1;
                        }
                        log.lines.push(Line::Msg(m))
                    }
                    ChatTarget::Server => {
                        let shown = v.tab == ChatTab::Server;
                        if !mine && messages && (!focused || !shown) {
                            controls.play(Sound::Message);
                        }
                        if !mine && !shown {
                            v.server_unread += 1;
                        }
                        v.server_log.push(Line::Msg(m))
                    }
                    ChatTarget::Client(to) => {
                        let other = if mine { to } else { m.from };
                        let name = v.nick(other);
                        let unread = v.tab != ChatTab::Dm(other) && !mine;
                        if !mine && messages {
                            controls.play(Sound::Message);
                        }
                        let identity = v
                            .clients
                            .get(&other)
                            .map(|c| c.identity.clone())
                            .unwrap_or_default();
                        let dm = v.dms.entry(other).or_default();
                        dm.name = name;
                        dm.identity = identity;
                        if unread {
                            dm.unread += 1;
                        }
                        dm.lines.push(Line::Msg(m));
                    }
                }
            }
            ServerMsg::Bans(b) => v.bans = Some(b),
            ServerMsg::Notice { message } => toast = Some((message, false)),
            ServerMsg::Error { message } => toast = Some((capitalize(&i18n::td(&message)), true)),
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
                let text = tf!("{} vous a tagué dans {}", from_name, place);
                if messages && !v.quiet(v.my_channel()) {
                    controls.play(Sound::Mention);
                }
                mention = Some(Some((text, id)));
            }
            ServerMsg::Poke {
                from,
                message,
                voice,
            } => {
                if let Some(c) = v.clients.get(&from) {
                    poke = Some((c.nickname.clone(), message, voice));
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
                        controls.play(Sound::Friend);
                        toast = Some((
                            tf!(
                                "{}#{} veut vous ajouter en ami : répondez dans la liste d'amis (accueil).",
                                c.nickname,
                                zogmate_proto::tag_of(&c.identity)
                            ),
                            false,
                        ));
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
                        controls.play(Sound::Friend);
                        toast = Some((tf!("{} a accepté votre demande d'ami.", c.nickname), false));
                        new_friend = Some(c.clone());
                    } else {
                        toast = Some((tf!("{} a refusé votre demande d'ami.", c.nickname), false));
                    }
                }
            }
        }
        if let Some(v) = &mut self.view {
            v.trim();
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
            let banner = self
                .view
                .as_ref()
                .map(|v| chat::BannerEdit::new(v.banner.as_ref()))
                .unwrap_or_default();
            let extra = self.view.as_ref().filter(|v| v.social);
            let extra = extra.map(|v| Box::new(rules::Extra::new(v)));
            self.dialog = Dialog::ServerSettings(Box::new(s), 0, banner, extra);
        }
        if close_reading && let Some(channel) = self.view.as_ref().map(|v| v.my_channel()) {
            self.send(ClientMsg::ReadChannel {
                channel,
                open: false,
                password: None,
            });
        }
        if let Some(name) = renamed {
            self.settings.nickname = name;
            self.settings.save();
        }
        if let Some(icon) = new_icon {
            self.set_server_icon(icon);
        }
        if let Some((name, message, voice)) = poke {
            self.receive_poke(name, message, voice);
        }
        if let Some((t, e)) = toast {
            self.toast(t, e);
        }
        if let Some(elsewhere) = mention {
            if !focused {
                self.ctx
                    .send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                        egui::UserAttentionType::Informational,
                    ));
            }
            if let Some((text, id)) = elsewhere {
                self.toast(text, false);
                if let Some(t) = self.toasts.last_mut() {
                    t.go = Some(id);
                }
            }
        }
        if self.settings.auto_download_images {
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
                    f.rendezvous = key;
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
            }),
            None => return,
        }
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
        let path = Self::cache_path(file);
        if let Some(picture) = pictures::Picture::from_file(&path) {
            self.images
                .insert(file.id.clone(), ImgState::Ready(Box::new(picture)));
            return;
        }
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
        if path.exists() {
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
        let Some(dest) = rfd::FileDialog::new()
            .set_file_name(zogmate_proto::sanitize_filename(&file.name))
            .save_file()
        else {
            return;
        };
        // Déjà là : inutile de la redemander au serveur.
        if std::fs::copy(Self::cache_path(file), &dest).is_ok() {
            mark_from_internet(&dest);
            self.toast(tf!("« {} » enregistré.", file.name), false);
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
        if matches!(target, ChatTarget::Channel(c) if v.text_off(c)) {
            self.toast(tr("Les messages sont désactivés dans ce canal"), true);
            return;
        }
        if !v.perms.upload {
            self.toast(
                tr("L'envoi de fichiers est désactivé sur ce serveur."),
                true,
            );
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
        let text = chat::written(
            &self.chat_input,
            self.view.as_ref().map_or(0, |v| v.max_text),
        );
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.update_at_start(ctx) {
            return;
        }
        if std::mem::take(&mut self.auto_connect) {
            self.connect(ctx);
        }
        self.poll_events();
        self.drop_expired();
        for e in emoji::sync(ctx, &self.settings.recent_emojis) {
            self.settings.use_emoji(e);
        }
        self.chat_tick();
        self.account_tick(ctx);
        self.update_tick(ctx);
        self.load_icons(ctx);
        self.load_my_face();
        self.profile_tick();
        self.volumes_tick(ctx);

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
        if !dropped.is_empty() && self.view.is_some() && self.page == Page::Server {
            self.send_files(dropped);
        }

        self.focused = ctx.input(|i| i.focused);
        let silent = self
            .view
            .as_ref()
            .is_some_and(|v| v.silence(v.my_channel()).voice);
        self.controls.silenced.store(silent, Ordering::Relaxed);
        if std::mem::take(&mut self.confirm_leave) && self.view.is_some() {
            self.dialog = Dialog::ConfirmLeave;
        }
        self.host_tick(ctx);
        self.calls_tick(ctx);
        self.extras_tick(ctx);
        if self.page == Page::Server && self.view.is_none() {
            self.page = Page::Home;
        }
        // Un partage en plein écran occupe toute la fenêtre.
        if !self.ui_stage_fullscreen(ctx) {
            self.ui_rail(ctx);
            match self.page {
                Page::Server => self.ui_main(ctx),
                Page::Home => {
                    self.ui_friends(ctx);
                    self.ui_home(ctx);
                }
                Page::Host => self.ui_host(ctx),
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
        self.ui_card(ctx);
        self.ui_viewer(ctx);
        self.ui_settings(ctx);
        self.ui_dialog(ctx);
        self.ui_share_picker(ctx);
        self.ui_poke_banner(ctx);
        self.ui_call_banner(ctx);
        self.ui_toasts(ctx);
        self.ui_drop_overlay(ctx);
    }
}

impl App {
    /// Bande de gauche : accueil, serveurs favoris, hébergement, réglages.
    fn ui_rail(&mut self, ctx: &egui::Context) {
        let p = pal();
        let current = self.view.as_ref().map(|v| v.address.clone());
        let page = self.page;
        let requests = self
            .view
            .as_ref()
            .map(|v| v.friend_requests.len())
            .unwrap_or(0)
            + self.calls.asks.len();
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
                    if page == Page::Home {
                        rail_marker(ui, rect, 28.0);
                    } else if r.hovered() {
                        rail_marker(ui, rect, 14.0);
                    }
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
                        .max_height((ui.available_height() - 104.0).max(40.0))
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
                                page,
                                online: &online,
                            };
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
                            let fill = if r.hovered() { p.green } else { p.raised };
                            ui.painter().circle_filled(rect.center(), 22.0, fill);
                            // Croix dessinée (et non le caractère « + ») : centrée au pixel.
                            let ink = if r.hovered() { Color32::WHITE } else { p.green };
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
                    if (self.view.is_none() || page == Page::Host)
                        && round_button(ui, icons::SETTINGS, tr("Réglages"), None, 36.0).clicked()
                    {
                        self.settings_open = true;
                    }
                    let (rect, r) =
                        ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
                    if page == Page::Host {
                        rail_marker(ui, rect, 28.0);
                    } else if r.hovered() {
                        rail_marker(ui, rect, 14.0);
                    }
                    let lit = page == Page::Host || r.hovered();
                    let fill = if lit { p.accent } else { p.raised };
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
                        if lit { Color32::WHITE } else { p.accent },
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
                });
            });
        if let Some(page) = go_page {
            self.page = page;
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
            let stopped_here = b.hosted
                && self
                    .hosted_at(&b.address)
                    .is_some_and(|h| !self.hostings[h].active());
            if stopped_here {
                // Mon serveur arrêté : sa page, pour le démarrer si je veux.
                if let Some(h) = self.hosted_at(&b.address) {
                    self.host_sel = h;
                    self.host_delete = false;
                }
                self.page = Page::Host;
            } else if current.as_deref() == Some(b.address.as_str()) {
                self.page = Page::Server;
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
        if let Some(i) = out.edit {
            let b = &self.settings.servers[i];
            self.dialog = Dialog::EditFavorite {
                original: Some(b.address.clone()),
                name: b.name.clone(),
                address: b.address.clone(),
                password: b.password.clone().unwrap_or_default(),
            };
        }
        if let Some(i) = out.unfav {
            let b = self.settings.servers[i].clone();
            self.settings.set_favorite(&b.address, &b.name, false);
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

    /// Écran d'accueil : connexion, favoris, serveurs récents.
    fn ui_home(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut do_connect = false;
        let mut join: Option<usize> = None;
        let mut forget: Option<usize> = None;
        let mut toggle_fav: Option<usize> = None;
        let mut edit: Option<usize> = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat).inner_margin(egui::Margin::symmetric(24, 18)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let width = ui.available_width().min(680.0);
                    let pad = ((ui.available_width() - width) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.add_space(6.0);
                            let mark = &self.wordmark[if p.dark { 1 } else { 0 }];
                            let size = mark.size_vec2();
                            ui.image((mark.id(), size * (52.0 / size.y.max(1.0))));
                            ui.label(
                                RichText::new(tr("Chat vocal léger, libre et sans compte"))
                                    .color(p.dim),
                            );
                            ui.add_space(12.0);

                            card(ui, |ui| {
                                ui.label(bold(tr("Rejoindre un serveur"), 16.0));
                                ui.add_space(2.0);
                                let enabled = !self.connecting;
                                ui.add_enabled_ui(enabled, |ui| {
                                    let col = (ui.available_width() - 16.0) / 3.0;
                                    let mut lost = false;
                                    ui.horizontal(|ui| {
                                        for (label, value, hint, pw) in [
                                            (tr("Adresse du serveur"), &mut self.form_server, tr("Nom#CODE ou adresse IP"), false),
                                            (tr("Pseudo"), &mut self.settings.nickname, "", false),
                                            (tr("Mot de passe (si demandé)"), &mut self.form_password, "", true),
                                        ] {
                                            ui.vertical(|ui| {
                                                ui.set_width(col);
                                                ui.label(RichText::new(label).color(p.dim).small());
                                                let r = ui.add(
                                                    egui::TextEdit::singleline(value)
                                                        .hint_text(hint)
                                                        .password(pw)
                                                        .char_limit(if pw { 128 } else { 80 })
                                                        .margin(egui::vec2(10.0, 8.0))
                                                        .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                                                );
                                                lost |= r.lost_focus();
                                            });
                                        }
                                    });
                                    if lost && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                        do_connect = true;
                                    }
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        let label = if self.connecting { tr("Connexion…") } else { tr("Se connecter") };
                                        let button = egui::Button::new(
                                            RichText::new(label).color(Color32::WHITE).size(15.0),
                                        )
                                        .min_size(egui::vec2(170.0, 36.0));
                                        if tinted(ui, true, p.accent, button).clicked() {
                                            do_connect = true;
                                        }
                                        if ui
                                            .add(
                                                egui::Button::new(icons::text(icons::SERVER, tr("Héberger mon serveur")))
                                                    .min_size(egui::vec2(0.0, 36.0)),
                                            )
                                            .on_hover_text(
                                                tr("Transforme ce PC en serveur, directement depuis \
                                                 l'application : vos amis vous rejoignent chez vous."),
                                            )
                                            .clicked()
                                        {
                                            self.page = Page::Host;
                                        }
                                    });
                                });
                                if self.connecting {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        if ui.button(tr("Annuler")).clicked() {
                                            self.disconnect();
                                        }
                                    });
                                }
                                if let Some(err) = self.connect_error.as_deref().map(i18n::td) {
                                    ui.add(egui::Label::new(RichText::new(&err).color(p.red)).wrap());
                                    if err.contains(net::IDENTITY_CHANGED)
                                        && ui
                                            .button(tr("Faire confiance à la nouvelle identité"))
                                            .on_hover_text(
                                                tr("Uniquement si vous savez que le serveur a été réinstallé"),
                                            )
                                            .clicked()
                                    {
                                        net::forget_server(&net::config_dir(), &self.form_server);
                                        do_connect = true;
                                    }
                                }
                            });

                            ui.add_space(16.0);
                            ui.label(bold(tr("Favoris"), 16.0));
                            let favs: Vec<usize> = (0..self.settings.servers.len())
                                .filter(|i| self.settings.servers[*i].favorite)
                                .collect();
                            if favs.is_empty() {
                                ui.label(
                                    RichText::new(
                                        tr("Aucun favori pour l'instant. Cliquez sur l'étoile d'un serveur \
                                         récent, ou sur le « + » de la barre de gauche."),
                                    )
                                    .color(p.dim),
                                );
                            }
                            let card_w = (width - 12.0) / 2.0;
                            for row in favs.chunks(2) {
                                ui.horizontal(|ui| {
                                    for &i in row {
                                        let b = &self.settings.servers[i];
                                        let label = if b.name.is_empty() { &b.address } else { &b.name };
                                        egui::Frame::new()
                                            .fill(p.panel)
                                            .corner_radius(12)
                                            .stroke(egui::Stroke::new(1.0_f32, p.line))
                                            .inner_margin(12)
                                            .show(ui, |ui| {
                                              ui.vertical(|ui| {
                                                ui.set_width(card_w - 26.0);
                                                ui.horizontal(|ui| {
                                                    self.server_avatar(ui, &b.address, label, 40.0);
                                                    ui.vertical(|ui| {
                                                        ui.add(egui::Label::new(bold(label.as_str(), 15.0)).truncate());
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(&b.address).color(p.dim).small(),
                                                            )
                                                            .truncate(),
                                                        );
                                                    });
                                                });
                                                ui.horizontal(|ui| {
                                                    let b1 = egui::Button::new(
                                                        RichText::new(tr("Rejoindre")).color(Color32::WHITE),
                                                    );
                                                    if tinted(ui, !self.connecting, p.accent, b1).clicked() {
                                                        join = Some(i);
                                                    }
                                                    if ui.button(tr("Modifier")).clicked() {
                                                        edit = Some(i);
                                                    }
                                                    if icons::button_with(ui, icons::STAR, tr("Retirer des favoris"), 30.0, Some(p.gold), false)
                                                        .clicked()
                                                    {
                                                        toggle_fav = Some(i);
                                                    }
                                                });
                                              });
                                            });
                                    }
                                });
                            }

                            let recents: Vec<usize> = (0..self.settings.servers.len())
                                .filter(|i| !self.settings.servers[*i].favorite)
                                .collect();
                            if !recents.is_empty() {
                                ui.add_space(16.0);
                                ui.label(bold(tr("Récents"), 16.0));
                                for i in recents {
                                    let b = &self.settings.servers[i];
                                    let label = if b.name.is_empty() { &b.address } else { &b.name };
                                    egui::Frame::new()
                                        .fill(p.panel)
                                        .corner_radius(10)
                                        .inner_margin(egui::Margin::symmetric(12, 8))
                                        .show(ui, |ui| {
                                            ui.set_width(width - 24.0);
                                            ui.horizontal(|ui| {
                                                self.server_avatar(ui, &b.address, label, 28.0);
                                                ui.label(RichText::new(label).color(p.strong));
                                                ui.label(RichText::new(&b.address).color(p.dim).small());
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if icons::button(ui, icons::CLOSE, tr("Oublier ce serveur")).clicked() {
                                                            forget = Some(i);
                                                        }
                                                        if icons::button(ui, icons::STAR_EMPTY, tr("Ajouter aux favoris")).clicked() {
                                                            toggle_fav = Some(i);
                                                        }
                                                        if ui
                                                            .add_enabled(!self.connecting, egui::Button::new(tr("Rejoindre")))
                                                            .clicked()
                                                        {
                                                            join = Some(i);
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                }
                            }
                            ui.add_space(20.0);
                        });
                    });
                });
            });
        if let Some(i) = join {
            let b = self.settings.servers[i].clone();
            self.form_server = b.address;
            self.form_password = b.password.unwrap_or_default();
            do_connect = true;
        }
        if let Some(i) = toggle_fav {
            let b = self.settings.servers[i].clone();
            self.settings.set_favorite(&b.address, &b.name, !b.favorite);
            self.settings.save();
        }
        if let Some(i) = forget {
            self.settings.servers.remove(i);
            self.settings.save();
        }
        if let Some(i) = edit {
            let b = &self.settings.servers[i];
            self.dialog = Dialog::EditFavorite {
                original: Some(b.address.clone()),
                name: b.name.clone(),
                address: b.address.clone(),
                password: b.password.clone().unwrap_or_default(),
            };
        }
        if do_connect && !self.connecting {
            self.connect(ctx);
        }
    }

    fn ui_main(&mut self, ctx: &egui::Context) {
        self.ui_tree(ctx);
        if self.settings.show_people {
            self.ui_members(ctx);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal().chat)
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                self.ui_share_preview(ui);
                self.ui_chat(ui);
            });
    }

    /// Adresse à donner pour rejoindre le serveur courant. Sur celui que
    /// j'héberge : son nom public (ou l'adresse Internet), pas 127.0.0.1.
    fn invite_address(&self) -> Option<String> {
        let address = self.view.as_ref()?.address.clone();
        let Some(run) = self.hosted_running(&address) else {
            return Some(address);
        };
        run.name.as_ref().map(|(n, _)| n.clone()).or_else(|| {
            let reach = run.reach.lock().ok()?.clone()?;
            reach.share_ip.map(|ip| {
                if run.port == zogmate_proto::DEFAULT_PORT {
                    ip.to_string()
                } else {
                    format!("{ip}:{}", run.port)
                }
            })
        })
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
                avatar(ui, name, None, size, true);
            }
        }
    }

    fn server_menu(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let staff = v.perms.ban;
        let admin = v.my_role() == Role::Admin;
        let can_create = v.perms.create_channels;
        let v_admin = v.perms.manage_channels;
        let address = v.address.clone();
        let name = v.name.clone();
        let web_port = v.web_port;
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
                .copy_text(format!("https://{}:{web_port}", host_only(&address)));
            self.toast(tr("Lien navigateur copié."), false);
            ui.close();
        }
        ui.separator();
        if icons::item(ui, icons::KEY, tr("Utiliser une clé de privilège…")).clicked() {
            self.dialog = Dialog::PrivilegeKey(String::new());
            ui.close();
        }
        if can_create && icons::item(ui, icons::ADD, tr("Créer un canal…")).clicked() {
            self.dialog = Dialog::CreateChannel {
                parent: None,
                name: String::new(),
                password: String::new(),
                permanent: v_admin,
                text_only: false,
            };
            ui.close();
        }
        if staff && icons::item(ui, icons::BLOCK, tr("Bannissements…")).clicked() {
            self.send(ClientMsg::ListBans);
            self.dialog = Dialog::Bans;
            ui.close();
        }
        if admin
            && icons::item(ui, icons::SETTINGS, tr("Paramètres du serveur…"))
                .on_hover_text(tr("Nom, accueil, règlement, rôles et permissions"))
                .clicked()
        {
            self.send(ClientMsg::GetSettings);
            ui.close();
        }
        ui.separator();
        if icons::danger(ui, icons::LEAVE, tr("Quitter le serveur")).clicked() {
            self.leave_server();
            ui.close();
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
                                v.clients.len(),
                            ),
                            None => return,
                        };
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                emoji::title(ui, &name, 16.0)
                                    .on_hover_text(tf!("Empreinte du serveur :\n{}", fingerprint));
                                let mut sub =
                                    tf!("{} connecté{}", count, if count > 1 { "s" } else { "" });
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
                                    let r = icons::button_with(
                                        ui,
                                        icons::MENU,
                                        tr("Menu du serveur"),
                                        32.0,
                                        None,
                                        false,
                                    );
                                    egui::Popup::menu(&r).show(|ui| self.server_menu(ui));
                                },
                            );
                        });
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
                            .fill(p.rail)
                            .inner_margin(egui::Margin::symmetric(10, 8)),
                    )
                    .show_inside(ui, |ui| {
                        self.ui_self_bar(ui, me_talking, &mut actions);
                    });
                // Chuchotement en cours, canal écouté : rappel et bouton pour arrêter.
                let status = self.view.as_ref().map(|v| {
                    let held = self.controls.whisper.target();
                    let person = held.and_then(|id| v.clients.get(&id));
                    (
                        match held {
                            Some(audio::NOBODY) => Some(None),
                            _ => person.map(|c| Some(c.nickname.clone())),
                        },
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
                            if let Some(name) = whisper {
                                ui.horizontal(|ui| {
                                    ui.label(icons::text_sized(
                                        icons::WHISPER,
                                        "",
                                        13.5,
                                        Some(p.accent),
                                    ));
                                    let active = self.controls.whispering.load(Ordering::Relaxed);
                                    let text = match name {
                                        None => {
                                            tr("Personne au bout de cette touche : rien ne part")
                                                .to_string()
                                        }
                                        Some(n) if active => tf!("Vous chuchotez à {}", n),
                                        Some(n) => tf!("Chuchoter à {}", n),
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(text).small().color(if active {
                                                p.strong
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
                                            RichText::new(tf!("Vous écoutez « {} »", ch))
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
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                tree::Tree::new(v, &speaking, me_talking, &self.controls, &friends)
                                    .show(ui, None, 0, &mut actions);
                                // Le vide sous les canaux : clic droit pour créer un
                                // canal, et dépôt d'un canal pour le mettre à la fin.
                                let rest = egui::vec2(
                                    ui.available_width(),
                                    ui.available_height().max(48.0),
                                );
                                let (rect, r) = ui.allocate_exact_size(rest, egui::Sense::click());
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
                                if v.perms.create_channels {
                                    r.context_menu(|ui| {
                                        if icons::item(ui, icons::ADD, tr("Créer un canal…"))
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

    fn ui_self_bar(&mut self, ui: &mut egui::Ui, me_talking: bool, actions: &mut Vec<Action>) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let muted = self.controls.muted.load(Ordering::Relaxed);
        let deaf = self.controls.deafened.load(Ordering::Relaxed);
        let nick = v.nick(v.me);
        ui.horizontal(|ui| {
            // Mon avatar se glisse sur un canal, comme les autres personnes.
            let r = avatar(ui, &nick, self.my_face(), 36.0, false);
            let grab = ui
                .interact(r.rect, ui.id().with("moi"), egui::Sense::click_and_drag())
                .on_hover_text(tr("Votre profil. Glissez-vous sur un canal pour y entrer"));
            if grab.clicked() {
                actions.push(Action::Card(profile::Card {
                    identity: self.my_identity.clone(),
                    name: nick.clone(),
                    anchor: r.rect,
                }));
            }
            grab.dnd_set_drag_payload(DragUser(v.me));
            if me_talking {
                ui.painter().circle_stroke(
                    r.rect.center(),
                    19.5,
                    egui::Stroke::new(2.0_f32, p.green),
                );
            }
            let width = (ui.available_width() - 34.0).max(40.0);
            ui.allocate_ui(egui::vec2(width, 36.0), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let font = egui::FontId::new(14.0, egui::FontFamily::Name("bold".into()));
                    let r = emoji::line(ui, &nick, font, p.strong, egui::Sense::click())
                        .on_hover_text(tr("Changer de pseudo"));
                    if r.clicked() {
                        actions.push(Action::Rename);
                    }
                    let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                    let state = if deaf {
                        Some(tr("Son et micro coupés"))
                    } else if muted {
                        Some(tr("Micro coupé"))
                    } else {
                        None
                    };
                    let line = match state {
                        Some(s) => RichText::new(s).color(p.red).small(),
                        None => RichText::new(&tag).color(p.dim).small(),
                    };
                    let r = ui
                        .add(
                            egui::Label::new(line)
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(tf!(
                            "{}{}\nCliquez pour copier votre tag et le donner à vos amis",
                            nick,
                            tag
                        ));
                    if r.clicked() {
                        ui.ctx().copy_text(format!("{nick}{tag}"));
                        actions.push(Action::Toast(tr("Tag copié.").into()));
                    }
                });
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if icons::button(ui, icons::EDIT, tr("Changer de pseudo")).clicked() {
                    actions.push(Action::Rename);
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            // Six boutons au plus : ils rétrécissent avec le panneau.
            let gap = 5.0;
            ui.spacing_mut().item_spacing.x = gap;
            let size = ((ui.available_width() - 5.0 * gap) / 6.0).min(36.0);
            let (icon, tip) = if muted {
                (icons::MIC_OFF, tr("Réactiver le micro"))
            } else {
                (icons::MIC, tr("Couper le micro"))
            };
            let tip = self.with_shortcut(tip, keys::Act::Mute);
            if round_button(ui, icon, &tip, muted.then_some(p.red), size).clicked() {
                actions.push(Action::ToggleMute);
            }
            let (icon, tip) = if deaf {
                (icons::HEADSET_OFF, tr("Réactiver le son"))
            } else {
                (icons::HEADSET, tr("Couper le son (et le micro)"))
            };
            let tip = self.with_shortcut(tip, keys::Act::Deafen);
            if round_button(ui, icon, &tip, deaf.then_some(p.red), size).clicked() {
                actions.push(Action::ToggleDeaf);
            }
            if v.perms.screen_share {
                let (icon, tip) = if v.sharing {
                    (icons::SCREEN_STOP, tr("Arrêter le partage d'écran"))
                } else {
                    (icons::SCREEN, tr("Partager votre écran avec le canal"))
                };
                let tip = self.with_shortcut(tip, keys::Act::Share);
                if round_button(ui, icon, &tip, v.sharing.then_some(p.green), size).clicked() {
                    actions.push(Action::ToggleShare);
                }
            }
            if round_button(ui, icons::SETTINGS, tr("Réglages"), None, size).clicked() {
                actions.push(Action::OpenSettings);
            }
            if round_button(ui, icons::LEAVE, tr("Quitter le serveur"), None, size).clicked() {
                actions.push(Action::Leave);
            }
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

    /// Panneau de droite : description de ce qu'on lit, ou membres par rôle.
    fn ui_members(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut actions: Vec<Action> = Vec::new();
        let mut edit = false;
        let friends: HashSet<String> = self
            .settings
            .friends
            .iter()
            .map(|f| f.identity.clone())
            .collect();
        let spare = (ctx.screen_rect().width() - 66.0 - 360.0).max(420.0);
        egui::SidePanel::right("people")
            .resizable(true)
            .default_width(236.0)
            .width_range(200.0..=(spare - 220.0).clamp(200.0, 380.0))
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .inner_margin(egui::Margin::symmetric(10, 10)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.settings.side_info {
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
                            let head =
                                format!("{} · {}", v.role_name(role).to_uppercase(), list.len());
                            let ink = if role == 0 { p.dim } else { v.role_color(role) };
                            let font = egui::FontId::proportional(11.5);
                            emoji::line(ui, &head, font, ink, egui::Sense::hover());
                            for c in list {
                                let sub = v.channel_name(c.channel);
                                let r = person_row(
                                    ui,
                                    &c.nickname,
                                    v.face(&c.identity),
                                    &sub,
                                    friends.contains(&c.identity),
                                    Some(true),
                                );
                                if c.id == v.me || can_move(v, c) {
                                    r.dnd_set_drag_payload(DragUser(c.id));
                                }
                                if r.double_clicked() && c.id != v.me {
                                    actions.push(Action::OpenDm(c.id));
                                } else if r.clicked() {
                                    actions.push(Action::Card(profile::Card {
                                        identity: c.identity.clone(),
                                        name: c.nickname.clone(),
                                        anchor: r.rect,
                                    }));
                                }
                                if c.id != v.me {
                                    r.context_menu(|ui| {
                                        user_menu(ui, v, c, &self.controls, &friends, &mut actions)
                                    });
                                }
                            }
                        }
                    });
            });
        if edit {
            self.settings_open = true;
            self.settings_tab = TAB_PROFILE;
        }
        for a in actions {
            self.apply_ctx(ctx, a);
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
                    self.toast(tr(rules::LOCKED), true);
                    return;
                }
                if self.needs_password(ch) {
                    self.dialog = Dialog::ChannelPassword {
                        channel: ch,
                        password: String::new(),
                        read: false,
                    };
                } else {
                    self.send(ClientMsg::JoinChannel {
                        channel: ch,
                        password: None,
                    });
                }
            }
            Action::Card(card) => self.show_card(card),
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
            Action::CreateSub(parent) => {
                let admin = self.view.as_ref().is_some_and(|v| v.perms.manage_channels);
                self.dialog = Dialog::CreateChannel {
                    parent: Some(parent),
                    name: String::new(),
                    password: String::new(),
                    permanent: admin,
                    text_only: false,
                }
            }
            Action::DeleteChannel(ch) => self.send(ClientMsg::DeleteChannel { channel: ch }),
            Action::CreateRoot => {
                let admin = self.view.as_ref().is_some_and(|v| v.perms.manage_channels);
                self.dialog = Dialog::CreateChannel {
                    parent: None,
                    name: String::new(),
                    password: String::new(),
                    permanent: admin,
                    text_only: false,
                }
            }
            Action::EditChannel(ch) => {
                if let Some(v) = &self.view
                    && let Some(c) = v.channels.get(&ch)
                {
                    let custom = v.custom.get(&ch);
                    self.dialog = Dialog::EditChannel {
                        channel: ch,
                        name: c.name.clone(),
                        topic: c.topic.clone(),
                        protected: c.has_password,
                        change_password: false,
                        password: String::new(),
                        limit: c.max_clients.map(|n| n.to_string()).unwrap_or_default(),
                        text_only: custom.is_some_and(|c| c.text_only),
                        banner: chat::BannerEdit::new(custom.and_then(|c| c.banner.as_ref())),
                        about: v.abouts.get(&ch).cloned().unwrap_or_default(),
                        rule: rules::RuleEdit::new(v, ch),
                    };
                }
            }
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
                self.close_card();
                self.page = Page::Server;
                if let Some(v) = &mut self.view {
                    let name = v.nick(id);
                    let identity = v
                        .clients
                        .get(&id)
                        .map(|c| c.identity.clone())
                        .unwrap_or_default();
                    let dm = v.dms.entry(id).or_default();
                    dm.name = name;
                    dm.identity = identity;
                    dm.unread = 0;
                    v.tab = ChatTab::Dm(id);
                    self.scroll_to_bottom = true;
                }
            }
            Action::Send(msg) => self.send(msg),
            Action::Watch(id) => {
                self.stage.restore();
                self.raise_stage();
                let newly = self.view.as_mut().is_some_and(|v| v.watching.insert(id));
                if newly {
                    self.cmd(Command::Watch(id));
                }
            }
            Action::Kick(id) => {
                self.dialog = Dialog::Kick {
                    client: id,
                    reason: String::new(),
                }
            }
            Action::Ban(id) => {
                self.dialog = Dialog::Ban {
                    client: id,
                    reason: String::new(),
                    minutes: Some(60),
                }
            }
            Action::Move(id, ch) => self.send(ClientMsg::Move {
                client: id,
                channel: ch,
            }),
            Action::SetRole(id, key) => {
                // Un serveur plus ancien ne connaît que les rôles d'origine.
                let social = self.view.as_ref().is_some_and(|v| v.social);
                self.send(if social {
                    ClientMsg::AssignRole {
                        client: id,
                        role: key,
                    }
                } else {
                    ClientMsg::SetRole {
                        client: id,
                        role: match key {
                            0 => Role::Member,
                            1 => Role::Moderator,
                            _ => Role::Admin,
                        },
                    }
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
                    self.toast(tf!("Demande d'ami envoyée à {}.", name), false);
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
                    self.toast(
                        tf!("{} fait maintenant partie de vos amis.", c.nickname),
                        false,
                    );
                }
            }
            Action::RemoveFriend(identity) => {
                self.settings.friends.retain(|f| f.identity != identity);
                self.settings.save();
            }
            Action::AskAddFriend => self.dialog = Dialog::AddFriend(String::new()),
            Action::AnswerAsk(identity, accept) => self.answer_ask(&identity, accept),
            Action::ConnectTo(_) => {}
            Action::Toast(text) => self.toast(text, false),
            Action::OpenSettings => self.settings_open = true,
            Action::Leave => self.dialog = Dialog::ConfirmLeave,
            Action::Call(_) => {}
            Action::AskPoke(client) => {
                self.dialog = Dialog::Poke {
                    client,
                    message: String::new(),
                    voice: self.settings.poke_voice,
                }
            }
            Action::Reveal(id) => {
                if let Some(v) = &mut self.view {
                    v.toggle_veil(id);
                }
            }
            Action::DeleteMessage(id) => self.send(ClientMsg::DeleteMessage { id }),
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
            }
            Action::OpenServer => {
                if self.view.is_some() {
                    self.page = Page::Server;
                }
            }
            Action::ToggleMute => {
                self.controls.toggle_muted();
                self.sync_state();
            }
            Action::ToggleDeaf => {
                self.controls.toggle_deafened();
                self.sync_state();
            }
            Action::ToggleShare => {
                let Some(v) = &self.view else { return };
                if v.sharing {
                    self.cmd(Command::StopShare);
                } else {
                    self.open_share_picker();
                }
            }
        }
    }

    fn ui_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        if self.devices.is_none() {
            self.devices = Some(audio::device_names());
        }
        let mut open = true;
        let mut changed = false;
        let mut theme_changed = false;
        let mut preview: Option<Sound> = None;
        let connected = self.view.is_some();
        let mut tab = self.settings_tab;
        let size = egui::vec2(
            (ctx.screen_rect().width() - 80.0).clamp(520.0, 860.0),
            (ctx.screen_rect().height() - 110.0).clamp(300.0, 620.0),
        );
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) && !self.keys.capturing() {
            open = false;
        }
        egui::Window::new(tr("Réglages"))
            .title_bar(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .show(ctx, |ui| {
              ui.horizontal(|ui| {
                  ui.label(bold(tr("Réglages"), 18.0));
                  ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                      if icons::button(ui, icons::CLOSE, tr("Fermer")).clicked() {
                          open = false;
                      }
                  });
              });
              ui.separator();
              ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, label) in [(TAB_PROFILE, tr("Mon profil")), (0, tr("Apparence")), (1, tr("Sons")), (2, tr("Voix et micro")), (TAB_KEYS, tr("Raccourcis")), (TAB_OVERLAY, tr("Overlay")), (3, tr("Partage d'écran")), (4, tr("Tchat et pokes")), (5, tr("Mes appareils"))] {
                        let text = if tab == i { bold(label, 14.5) } else { RichText::new(label).color(pal().dim).size(14.5) };
                        let b = egui::Button::new(text).min_size(egui::vec2(170.0, 34.0));
                        if tinted(ui, true, ghost(tab == i), b).clicked() {
                            tab = i;
                        }
                    }
                });
                ui.add_space(6.0);
              egui::ScrollArea::vertical().auto_shrink([false, false]).max_height(size.y).show(ui, |ui| {
              // La zone hérite de la disposition horizontale : on repart en colonne.
              ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                ui.set_width(ui.available_width() - 8.0);
                let s = &mut self.settings;
                if tab == 0 {
                ui.heading(tr("Langue"));
                ui.horizontal(|ui| {
                    for (id, label) in [("auto", tr("Langue du système")), ("fr", "Français"), ("en", "English")] {
                        if ui.selectable_label(s.language == id, label).clicked() && s.language != id {
                            s.language = id.to_string();
                            i18n::set(&s.language);
                            changed = true;
                        }
                    }
                });
                ui.add_space(10.0);
                ui.heading(tr("Apparence"));
                ui.horizontal_wrapped(|ui| {
                    for t in &theme::THEMES {
                        let selected = s.theme == t.id;
                        let (rect, r) = ui.allocate_exact_size(egui::vec2(96.0, 54.0), egui::Sense::click());
                        ui.painter().rect_filled(rect, 8.0, t.chat);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rect.min, egui::vec2(12.0, 54.0)),
                            egui::CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 },
                            t.rail,
                        );
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(rect.min + egui::vec2(12.0, 0.0), egui::vec2(26.0, 54.0)),
                            0.0,
                            t.panel,
                        );
                        ui.painter().circle_filled(rect.min + egui::vec2(50.0, 16.0), 6.0, t.accent);
                        ui.painter().text(
                            rect.min + egui::vec2(44.0, 38.0),
                            egui::Align2::LEFT_CENTER,
                            tr(t.name),
                            egui::FontId::proportional(11.0),
                            t.text,
                        );
                        ui.painter().rect_stroke(
                            rect,
                            8.0,
                            egui::Stroke::new(2.0_f32, if selected { pal().accent } else { pal().line }),
                            egui::StrokeKind::Inside,
                        );
                        if r.on_hover_text(tr(t.name)).clicked() && !selected {
                            s.theme = t.id.to_string();
                            theme_changed = true;
                            changed = true;
                        }
                    }
                });
                changed |= update_ui::settings_section(ui, &mut s.check_updates, &mut s.auto_update, &mut self.updates);

                }
                if tab == 1 {
                ui.heading(tr("Sons de notification"));
                changed |= ui.checkbox(&mut s.sounds, tr("Activer les sons")).changed();
                ui.add_enabled_ui(s.sounds, |ui| {
                    changed |= ui
                        .add(egui::Slider::new(&mut s.sound_volume, 0.1..=1.5).text(tr("Volume des sons")))
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.sound_presence, tr("Arrivées et départs dans mon canal"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.sound_messages, tr("Nouveaux messages"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.sound_voice, tr("Une voix annonce les évènements, comme sur TeamSpeak"))
                        .on_hover_text(tr("Arrivées, départs, micro, son et partages d'écran. Les messages et les pokes gardent leur son."))
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Écouter :")).color(pal().dim).small());
                        for (sound, label) in [
                            (Sound::Join, tr("arrivée")),
                            (Sound::Leave, tr("départ")),
                            (Sound::Message, "message"),
                            (Sound::Mention, tr("tag")),
                            (Sound::Moved, tr("changement de canal")),
                            (Sound::Mute, tr("micro coupé")),
                            (Sound::Unmute, tr("micro activé")),
                            (Sound::Deafen, tr("son coupé")),
                            (Sound::Undeafen, tr("son activé")),
                            (Sound::ShareStart, tr("partage d'écran")),
                            (Sound::Friend, tr("ami")),
                            (Sound::Poke, "poke"),
                            (Sound::Ring, tr("appel")),
                            (Sound::Connected, tr("connexion")),
                            (Sound::Disconnected, tr("déconnexion")),
                        ] {
                            if ui.small_button(label).clicked() {
                                preview = Some(sound);
                            }
                        }
                    });
                    if !connected {
                        ui.label(
                            RichText::new(tr("L'écoute fonctionne une fois connecté à un serveur."))
                                .color(pal().dim)
                                .small(),
                        );
                    }
                });

                }
                if tab == 2 {
                ui.heading(tr("Voix"));
                ui.horizontal(|ui| {
                    for (mode, label) in [
                        (TransmitMode::Vad, tr("Détection de la voix")),
                        (TransmitMode::PushToTalk, tr("Appuyer pour parler")),
                        (TransmitMode::Continuous, tr("Continu")),
                    ] {
                        changed |= ui.selectable_value(&mut s.mode, mode, label).changed();
                    }
                });
                if s.mode == TransmitMode::Vad {
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut s.vad_db, -70..=-10)
                                .suffix(tr(" dB"))
                                .text(tr("Seuil de déclenchement")),
                        )
                        .changed();
                    let level = self.controls.input_level_db.load(Ordering::Relaxed);
                    let frac = ((level + 70) as f32 / 60.0).clamp(0.0, 1.0);
                    let color = if level > s.vad_db { pal().green } else { Color32::from_gray(110) };
                    ui.add(egui::ProgressBar::new(frac).fill(color).desired_height(8.0))
                        .on_hover_text(
                            tr("Niveau du micro (visible une fois connecté). Vert : vous êtes entendu."),
                        );
                }
                ui.scope(|ui| self.ui_talk_key(ui));
                let s = &mut self.settings;
                changed |= ui
                    .add(profile::percent(&mut s.volume, 2.0).text(tr("Volume général")))
                    .changed();
                changed |= ui
                    .add(profile::percent(&mut s.voice_volume, 2.0).text(tr("Volume de toutes les voix")))
                    .on_hover_text(tr("Baisse ou monte toutes les personnes d'un coup, sans toucher au son des partages d'écran ni au volume choisi pour chacun."))
                    .changed();

                ui.add_space(10.0);
                ui.heading(tr("Périphériques"));
                ui.label(
                    RichText::new(tr("Pris en compte à la prochaine connexion.")).color(pal().dim).small(),
                );
                if let Some((inputs, outputs)) = &self.devices {
                    changed |= device_combo(ui, tr("Micro"), &mut s.input_device, inputs);
                    changed |= device_combo(ui, tr("Sortie"), &mut s.output_device, outputs);
                }
                changed |=
                    ui.checkbox(&mut s.denoise, tr("Suppression du bruit de fond (RNNoise)")).changed();
                ui.horizontal(|ui| {
                    ui.label(tr("Qualité de la voix"));
                    egui::ComboBox::from_id_salt("bitrate")
                        .selected_text(tf!("{} kbit/s", s.bitrate / 1000))
                        .show_ui(ui, |ui| {
                            for (b, label) in [
                                (24_000, tr("24 kbit/s (économe)")),
                                (48_000, tr("48 kbit/s (recommandé)")),
                                (64_000, tr("64 kbit/s (haute qualité)")),
                                (96_000, tr("96 kbit/s (musique)")),
                            ] {
                                changed |= ui.selectable_value(&mut s.bitrate, b, label).changed();
                            }
                        });
                });

                }
                if tab == 3 {
                let s = &mut self.settings;
                ui.heading(tr("Partage d'écran"));
                ui.horizontal(|ui| {
                    ui.label(tr("Résolution"));
                    for (h, label) in [(720, "720p"), (1080, "1080p"), (0, tr("Native"))] {
                        changed |= ui.selectable_value(&mut s.share_height, h, label).changed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Images par seconde"));
                    for fps in [5, 10, 15, 30, 45, 60] {
                        changed |=
                            ui.selectable_value(&mut s.share_fps, fps, fps.to_string()).changed();
                    }
                });

                }
                if tab == 4 {
                let s = &mut self.settings;
                ui.heading(tr("Chat"));
                changed |= ui
                    .checkbox(&mut s.auto_download_images, tr("Afficher automatiquement les images"))
                    .changed();
                changed |= ui.checkbox(&mut s.accept_pokes, tr("Accepter les pokes")).on_hover_text(tr("Décochez pour ne plus être dérangé : personne ne pourra vous poker")).changed();
                changed |= ui.add_enabled(s.accept_pokes, egui::Checkbox::new(&mut s.poke_shake, tr("Un poke fait trembler la fenêtre"))).changed();
                changed |= ui.add_enabled(s.accept_pokes, egui::Checkbox::new(&mut s.poke_speech, tr("Lire à voix haute le message d'un poke"))).on_hover_text(tr("Quand celui qui vous poke l'a demandé, son petit mot est lu par la synthèse vocale de ce PC")).changed();
                ui.add_space(10.0);
                ui.heading(tr("GIF"));
                ui.label(RichText::new(tr("La recherche de GIF passe par GIPHY. Laissez vide pour utiliser la clé fournie avec Zogmate, ou collez la vôtre (gratuite sur developers.giphy.com).")).color(pal().dim).small());
                ui.horizontal(|ui| {
                    ui.label(tr("Clé GIPHY :"));
                    changed |= ui.add(egui::TextEdit::singleline(&mut s.giphy_key).char_limit(64).password(true).desired_width(260.0)).changed();
                    let state = match (zogmate_client::giphy::key(&s.giphy_key), s.giphy_key.trim().is_empty()) {
                        (Some(_), true) => tr("clé de Zogmate"),
                        (Some(_), false) => tr("votre clé"),
                        (None, true) => tr("aucune clé"),
                        (None, false) => tr("clé invalide"),
                    };
                    ui.label(RichText::new(state).color(pal().dim).small());
                });
                ui.add_space(10.0);
                ui.heading(tr("Appels directs"));
                changed |= ui.checkbox(&mut s.direct_calls, tr("Appels directs entre amis (sans serveur)")).on_hover_text(tr("Ouvre un port sur votre box pour que vos amis puissent vous joindre directement. Seuls vos amis peuvent appeler.")).changed();
                let (ok, status) = self.calls.status();
                ui.label(RichText::new(status).color(if ok { pal().green } else { pal().dim }).small());
                ui.label(RichText::new(tr("Pour appeler : accueil, double-clic sur un ami. La conversation va directement d'un PC à l'autre, chiffrée de bout en bout.")).color(pal().dim).small());
                }
                if tab == 5 {
                    self.ui_account(ui);
                }
                if tab == TAB_OVERLAY {
                    self.ui_overlay_settings(ui);
                }
                if tab == TAB_KEYS {
                    self.ui_keys(ui);
                }
                if tab == TAB_PROFILE {
                    self.ui_profile_settings(ui);
                }
              });
              });
              });
            });
        if theme_changed {
            theme::apply(ctx, &self.settings.theme);
        }
        self.controls
            .set_sfx_voice(self.settings.sound_voice, i18n::lang() == i18n::Lang::En);
        if let Some(sound) = preview {
            self.controls.play(sound);
        }
        if changed {
            self.controls.set_sfx_volume(if self.settings.sounds {
                self.settings.sound_volume
            } else {
                0.0
            });
            self.controls.set_mode(self.settings.mode);
            self.controls
                .vad_db
                .store(self.settings.vad_db, Ordering::Relaxed);
            self.controls.set_volume(self.settings.volume);
            self.controls.set_voice_volume(self.settings.voice_volume);
            self.keys.set_ptt(self.settings.ptt_key);
            self.settings.save();
        }
        self.settings_tab = tab;
        if changed && self.view.is_some() {
            self.send(ClientMsg::SetPrefs {
                accept_pokes: self.settings.accept_pokes,
            });
        }
        if !open {
            self.settings_open = false;
            self.devices = None;
        }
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
        let mut copied_code = false;
        let mut icon_error: Option<String> = None;
        let mut pick_banner = false;
        let mut note: Option<&str> = None;
        let mut unlock: Option<(ChannelId, Option<String>)> = None;
        let mut follow: Option<zogmate_proto::MessageLink> = None;
        // Première image de cette boîte : son champ principal prend le focus.
        let first = !std::mem::replace(&mut self.dialog_shown, true);
        let modern = self.view.as_ref().is_some_and(|v| v.modern);
        let admin = self.view.as_ref().is_some_and(|v| v.perms.manage_channels);
        let modal_frame = egui::Frame::popup(&ctx.style())
            .inner_margin(20)
            .corner_radius(14);
        let modal = egui::Modal::new(egui::Id::new("dialog"))
            .frame(modal_frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.set_width(match &dialog {
                    Dialog::ServerSettings(..) => 720.0,
                    Dialog::Rules { .. } | Dialog::Bans => 520.0,
                    _ => 460.0,
                });
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                match &mut dialog {
                    Dialog::None => keep = false,
                    Dialog::PrivilegeKey(key) => {
                        ui.heading(tr("Clé de privilège"));
                        ui.label(
                            tr("Collez la clé affichée par le serveur à son premier démarrage pour \
                         devenir administrateur."),
                        );
                        ui.add(egui::TextEdit::singleline(key).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)));
                        let valid = !key.trim().is_empty();
                        if buttons(ui, tr("Valider"), valid, &mut keep) || (enter && valid) {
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
                    } => {
                        ui.heading(if parent.is_some() {
                            tr("Créer un sous-canal")
                        } else {
                            tr("Créer un canal")
                        });
                        if admin && modern {
                            ui.columns(2, |cols| {
                                for (col, text, icon, title, sub) in [
                                    (0, false, icons::VOLUME, tr("Vocal"), tr("Parler et partager")),
                                    (1, true, icons::TAG, tr("Textuel"), tr("Écrire seulement")),
                                ] {
                                    if choice(&mut cols[col], icon, title, sub, *text_only == text) {
                                        *text_only = text;
                                    }
                                }
                            });
                        }
                        ui.label(tr("Nom"));
                        let r = emoji::field(ui, "canal", name, 40, tr("Par exemple : Jeux"));
                        if first {
                            r.request_focus();
                        }
                        ui.label(tr("Mot de passe (facultatif)"));
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        if !*text_only {
                            if admin {
                                ui.checkbox(permanent, tr("Canal permanent"));
                            }
                            if !*permanent {
                                ui.label(
                                    RichText::new(tr("Un canal temporaire disparaît quand il est vide."))
                                        .color(pal().dim)
                                        .small(),
                                );
                            }
                        }
                        let valid = !name.trim().is_empty();
                        if buttons(ui, tr("Créer"), valid, &mut keep) || (enter && valid) {
                            let name = name.trim().to_string();
                            let password = Some(password.clone()).filter(|p| !p.is_empty());
                            self.send(if *text_only {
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
                    Dialog::EditChannel {
                        channel,
                        name,
                        topic,
                        protected,
                        change_password,
                        password,
                        limit,
                        text_only,
                        banner,
                        about,
                        rule,
                    } => {
                        ui.heading(tr("Modifier le canal"));
                        let social = self.view.as_ref().is_some_and(|v| v.social);
                        let custom = admin && modern;
                        let height = ctx.screen_rect().height() - 160.0;
                        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
                        ui.set_max_width(ui.available_width() - 12.0);
                        ui.label(tr("Nom"));
                        emoji::field(ui, "canal", name, 40, "");
                        ui.label(tr("Sujet (affiché au survol)"));
                        emoji::field(ui, "sujet", topic, 200, tr("De quoi parle-t-on ici ?"));
                        if social {
                            ui.label(tr("Description (panneau « i » à droite)"));
                            emoji::area(ui, "description", about, zogmate_proto::MAX_CHANNEL_ABOUT, 3);
                        }
                        ui.label(tr("Mot de passe"));
                        if *protected && !*change_password {
                            ui.horizontal(|ui| {
                                ui.label(icons::text_sized(
                                    icons::LOCK,
                                    tr("Ce canal est protégé."),
                                    14.0,
                                    Some(pal().dim),
                                ));
                                if ui.button(tr("Changer ou retirer")).clicked() {
                                    *change_password = true;
                                }
                            });
                        } else {
                            let hint = if *protected {
                                tr("Nouveau mot de passe (vide : le retirer)")
                            } else {
                                tr("Aucun (laisser vide pour un canal ouvert)")
                            };
                            let r = ui.add(
                                egui::TextEdit::singleline(password)
                                    .password(true)
                                    .hint_text(hint)
                                    .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                            );
                            if r.changed() {
                                *change_password = true;
                            }
                        }
                        // Les réglages propres aux administrateurs.
                        if custom {
                            ui.checkbox(text_only, tr("Canal textuel"))
                                .on_hover_text(tr("On y écrit sans y entrer. Les personnes présentes sont ramenées dans le canal d'accueil."));
                        }
                        if !*text_only {
                            ui.horizontal(|ui| {
                                ui.label(tr("Nombre de places (vide : illimité)"));
                                ui.add(
                                    egui::TextEdit::singleline(limit)
                                        .char_limit(4)
                                        .hint_text(tr("Illimité"))
                                        .desired_width(70.0).margin(egui::vec2(8.0, 6.0)),
                                );
                            });
                            limit.retain(|c| c.is_ascii_digit());
                        }
                        if let Some(v) = self.view.as_ref().filter(|v| v.social) {
                            rule.ui(ui, v, *text_only);
                        }
                        if custom {
                            ui.separator();
                            ui.label(bold(tr("Bannière du canal"), 14.0));
                            ui.label(
                                RichText::new(tr("Une image de présentation, affichée en haut de la discussion et dans le panneau « i »."))
                                    .color(pal().dim)
                                    .small(),
                            );
                            pick_banner |= banner.ui(ui, &self.images);
                        }
                        });
                        let valid = !name.trim().is_empty() && banner.valid();
                        if buttons(ui, tr("Enregistrer"), valid, &mut keep) {
                            self.send(ClientMsg::EditChannel {
                                channel: *channel,
                                name: name.trim().to_string(),
                                topic: topic.trim().to_string(),
                                password: Some(password.clone()).filter(|p| !p.is_empty()),
                                keep_password: !*change_password,
                                max_clients: limit.parse().ok().filter(|&n: &u32| n > 0),
                            });
                            let known = self.view.as_ref().and_then(|v| v.abouts.get(channel));
                            let wanted = zogmate_proto::clean_text(about, zogmate_proto::MAX_CHANNEL_ABOUT);
                            if social && known.map_or("", String::as_str) != wanted {
                                self.send(ClientMsg::SetChannelAbout {
                                    channel: *channel,
                                    about: wanted,
                                });
                            }
                            let known = self.view.as_ref().map(|v| rules::RuleEdit::new(v, *channel));
                            if social && known.as_ref().map(|k| &k.0) != Some(&rule.0) {
                                self.send(ClientMsg::SetChannelRule(rule.0.clone()));
                            }
                            let far = self.view.as_ref().is_some_and(|v| v.far_watch);
                            if far && known.is_some_and(|k| k.1 != rule.1) {
                                self.send(ClientMsg::SetChannelSilence(rule.1));
                            }
                            let before = self.view.as_ref().and_then(|v| v.custom.get(channel));
                            let same = before.is_some_and(|c| c.text_only) == *text_only
                                && chat::BannerEdit::new(before.and_then(|c| c.banner.as_ref()))
                                    == *banner;
                            if custom && !same {
                                self.send(ClientMsg::SetChannelExtra {
                                    channel: *channel,
                                    text_only: *text_only,
                                    banner: banner.wanted(),
                                });
                            }
                            keep = false;
                        }
                    }
                    Dialog::ChannelPassword {
                        channel,
                        password,
                        read,
                    } => {
                        ui.heading(tr("Canal protégé"));
                        ui.label(tr("Mot de passe du canal"));
                        let r = ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        if first {
                            r.request_focus();
                        }
                        let label = if *read { tr("Lire la discussion") } else { tr("Entrer") };
                        if buttons(ui, label, true, &mut keep) || enter {
                            let password = Some(password.clone());
                            if *read {
                                unlock = Some((*channel, password));
                            } else {
                                self.send(ClientMsg::JoinChannel {
                                    channel: *channel,
                                    password,
                                });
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
                        ui.heading(tr("Changer de pseudo"));
                        let r = emoji::field(ui, "pseudo", name, 32, tr("Votre pseudo"));
                        if first {
                            r.request_focus();
                        }
                        ui.label(
                            RichText::new(tf!(
                                "Visible tout de suite par tout le monde. Votre tag #{} ne change pas : vos amis vous retrouvent toujours.",
                                zogmate_proto::tag_of(&self.my_identity)
                            ))
                            .color(pal().dim)
                            .small(),
                        );
                        let wanted = name.trim().to_string();
                        let valid = !wanted.is_empty();
                        if buttons(ui, tr("Enregistrer"), valid, &mut keep) || (enter && valid) {
                            match &self.view {
                                Some(v) if v.nick(v.me) == wanted => {}
                                Some(v) if v.modern => {
                                    self.send(ClientMsg::SetNickname { nickname: wanted });
                                }
                                online => {
                                    let later = online.is_some();
                                    self.settings.nickname = wanted;
                                    self.settings.save();
                                    if later {
                                        note = Some(tr("Ce serveur est trop ancien pour changer de pseudo en direct : le nouveau servira à la prochaine connexion."));
                                    }
                                }
                            }
                            keep = false;
                        }
                    }
                    Dialog::OtherServer(link) => {
                        ui.heading(tr("Message d'un autre serveur"));
                        ui.label(tf!("Ce message se trouve sur {}. S'y connecter maintenant ?", link.address));
                        if self.view.is_some() {
                            ui.label(
                                RichText::new(tr("Vous quitterez le serveur actuel.")).color(pal().dim).small(),
                            );
                        }
                        if buttons(ui, tr("Rejoindre le serveur"), true, &mut keep) || enter {
                            follow = Some(link.clone());
                            keep = false;
                        }
                    }
                    Dialog::Kick { client, reason } => {
                        let nick = self
                            .view
                            .as_ref()
                            .map(|v| v.nick(*client))
                            .unwrap_or_default();
                        ui.heading(tf!("Expulser {}", nick));
                        ui.label(tr("Motif (facultatif)"));
                        emoji::field(ui, "motif", reason, 200, "");
                        if buttons(ui, tr("Expulser"), true, &mut keep) {
                            self.send(ClientMsg::Kick {
                                client: *client,
                                reason: reason.clone(),
                            });
                            keep = false;
                        }
                    }
                    Dialog::Ban {
                        client,
                        reason,
                        minutes,
                    } => {
                        let nick = self
                            .view
                            .as_ref()
                            .map(|v| v.nick(*client))
                            .unwrap_or_default();
                        ui.heading(tf!("Bannir {}", nick));
                        ui.label(tr("Motif"));
                        emoji::field(ui, "motif", reason, 200, "");
                        ui.horizontal(|ui| {
                            ui.label(tr("Durée"));
                            for (m, label) in [
                                (Some(60), tr("1 heure")),
                                (Some(1440), tr("1 jour")),
                                (Some(10080), tr("1 semaine")),
                                (None, tr("Définitif")),
                            ] {
                                ui.selectable_value(minutes, m, label);
                            }
                        });
                        if buttons(ui, tr("Bannir"), true, &mut keep) {
                            self.send(ClientMsg::Ban {
                                client: *client,
                                reason: reason.clone(),
                                minutes: *minutes,
                            });
                            keep = false;
                        }
                    }
                    Dialog::Rules { text, hash } => {
                        ui.heading(tr("Règlement du serveur"));
                        egui::ScrollArea::vertical()
                            .max_height(300.0)
                            .show(ui, |ui| {
                                emoji::paragraph(ui, text, 14.0, pal().text);
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            let accept =
                                egui::Button::new(RichText::new(tr("J'accepte")).color(Color32::WHITE));
                            if tinted(ui, true, pal().accent, accept).clicked() {
                                if let Some(v) = &self.view {
                                    self.settings
                                        .accepted_rules
                                        .insert(v.fingerprint.clone(), hash.clone());
                                    self.settings.save();
                                }
                                keep = false;
                            }
                            if ui.button(tr("Refuser et quitter le serveur")).clicked() {
                                keep = false;
                                leave = true;
                            }
                        });
                    }
                    Dialog::RenameFolder { id, name } => {
                        ui.heading(tr("Nom du dossier"));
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
                        ui.heading(tr("Ajouter un ami"));
                        ui.label(tr(
                            "Collez son code ami : cela fonctionne même s'il est hors ligne, la demande \
                             lui arrive dès qu'il ouvre Zogmate. S'il est connecté au même serveur que \
                             vous, son tag suffit, par exemple TOMAZKI#EUW99.",
                        ));
                        ui.add(
                            egui::TextEdit::singleline(input)
                                .hint_text(tr("Code ami ou PSEUDO#TAG"))
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        let code = zogmate_client::friendcode::parse(input);
                        let tag = input.contains('#') || input.trim().len() == 5;
                        let valid = code.is_some() || tag;
                        ui.add_space(8.0);
                        egui::Frame::new()
                            .fill(pal().raised)
                            .corner_radius(10)
                            .inner_margin(10)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(bold(tr("Mon code ami"), 14.0));
                                ui.label(
                                    RichText::new(tr(
                                        "Donnez-le à la personne qui veut vous ajouter. Ne le publiez pas : \
                                         qui le possède peut vous envoyer une demande d'ami.",
                                    ))
                                    .color(pal().dim)
                                    .small(),
                                );
                                match self.my_friend_code() {
                                    Some(mine) => {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&mine).monospace().size(12.0),
                                            )
                                            .wrap_mode(egui::TextWrapMode::Wrap)
                                            .selectable(true),
                                        );
                                        if icons::item(ui, icons::COPY, tr("Copier mon code ami")).clicked() {
                                            ui.ctx().copy_text(mine);
                                            copied_code = true;
                                        }
                                    }
                                    None => {
                                        ui.label(tr("Choisissez d'abord un pseudo dans les réglages."));
                                    }
                                }
                            });
                        if buttons(ui, tr("Envoyer la demande"), valid, &mut keep) || (enter && valid) {
                            if let Some(code) = code {
                                friend_code = Some(code);
                                keep = false;
                            } else {
                                let wanted = input.trim().to_string();
                                let (name, tag) = match wanted.rsplit_once('#') {
                                    Some((n, t)) => {
                                        (n.trim().to_lowercase(), zogmate_proto::normalize_tag(t))
                                    }
                                    None => (String::new(), zogmate_proto::normalize_tag(&wanted)),
                                };
                                let found = self.view.as_ref().and_then(|v| {
                                    v.clients
                                        .values()
                                        .find(|c| {
                                            c.id != v.me
                                                && zogmate_proto::tag_of(&c.identity) == tag
                                                && (name.is_empty()
                                                    || c.nickname.to_lowercase() == name)
                                        })
                                        .or_else(|| {
                                            v.clients.values().find(|c| {
                                                c.id != v.me
                                                    && zogmate_proto::tag_of(&c.identity) == tag
                                            })
                                        })
                                        .map(|c| c.id)
                                });
                                match found {
                                    Some(id) => {
                                        pending_action = Some(Action::AddFriend(id));
                                        keep = false;
                                    }
                                    None => self.toast(
                                        tr("Personne avec ce tag n'est connecté au même serveur que vous. \
                                         Demandez-lui son code ami : il fonctionne partout."),
                                        true,
                                    ),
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
                        ui.heading(if original.is_some() {
                            tr("Modifier le serveur")
                        } else {
                            tr("Ajouter un serveur aux favoris")
                        });
                        ui.label(tr("Nom affiché"));
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(40)
                                .hint_text(tr("Le serveur des copains"))
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        ui.label(tr("Adresse"));
                        ui.add(
                            egui::TextEdit::singleline(address)
                                .char_limit(80)
                                .hint_text(tr("82.64.10.20 ou mon-serveur.fr"))
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        ui.label(tr("Mot de passe (facultatif)"));
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0)),
                        );
                        let valid = !address.trim().is_empty();
                        if buttons(ui, tr("Enregistrer"), valid, &mut keep) || (enter && valid) {
                            let addr = address
                                .trim()
                                .trim_start_matches("zogmate://")
                                .trim_end_matches('/')
                                .to_string();
                            if let Some(old) = original.as_ref().filter(|o| **o != addr) {
                                self.settings.servers.retain(|b| b.address != *old);
                            }
                            self.settings.set_favorite(&addr, name.trim(), true);
                            if let Some(b) =
                                self.settings.servers.iter_mut().find(|b| b.address == addr)
                            {
                                b.name = name.trim().to_string();
                                b.password = Some(password.clone()).filter(|p| !p.is_empty());
                            }
                            self.settings.save();
                            keep = false;
                        }
                    }
                    Dialog::ServerSettings(settings, tab, banner, extra) => {
                        let texture = settings
                            .icon
                            .as_ref()
                            .and_then(|id| self.icons.get(id))
                            .and_then(|texture| texture.as_ref());
                        let mut action = extras::IconAction::None;
                        let save = extras::server_settings_ui(
                            ui,
                            settings,
                            tab,
                            &mut keep,
                            texture,
                            &mut action,
                            modern.then_some((&mut *banner, &self.images)),
                            &mut pick_banner,
                            extra.as_deref_mut(),
                        );
                        match action {
                            extras::IconAction::None => {}
                            extras::IconAction::Remove => settings.icon = None,
                            extras::IconAction::Pick => {
                                // Essais sans fenêtre de choix de fichier.
                                #[cfg(debug_assertions)]
                                let preset = std::env::var_os("ZOGMATE_TEST_ICON").map(PathBuf::from);
                                #[cfg(not(debug_assertions))]
                                let preset: Option<PathBuf> = None;
                                let picked = preset.or_else(|| {
                                    rfd::FileDialog::new()
                                        .add_filter(
                                            tr("Images"),
                                            &["png", "jpg", "jpeg", "webp", "gif", "bmp"],
                                        )
                                        .pick_file()
                                });
                                if let Some(source) = picked {
                                    match extras::prepare_icon(&source) {
                                        Ok(path) => self.cmd(Command::Upload { kind: Deposit::Icon, path }),
                                        Err(e) => icon_error = Some(e),
                                    }
                                }
                            }
                        }
                        if save {
                            let mut wanted = (**settings).clone();
                            wanted.sanitize();
                            self.send(ClientMsg::UpdateSettings(wanted));
                            let before = self.view.as_ref().and_then(|v| v.banner.as_ref());
                            if modern && chat::BannerEdit::new(before) != *banner {
                                self.send(ClientMsg::SetServerBanner {
                                    banner: banner.wanted(),
                                });
                            }
                            let before = self.view.as_ref().map(rules::Extra::new);
                            if let (Some(new), Some(old)) = (extra, before) {
                                if new.roles != old.roles {
                                    self.send(ClientMsg::SetCustomRoles { roles: new.roles.clone() });
                                }
                                let afk = |e: &rules::Extra| (e.afk, e.afk_minutes, e.afk_channel);
                                if afk(new) != afk(&old) {
                                    self.send(ClientMsg::SetAfk {
                                        minutes: if new.afk { new.afk_minutes } else { 0 },
                                        channel: new.afk_channel,
                                    });
                                }
                            }
                            keep = false;
                        }
                    }
                    Dialog::WhisperKey { identity, name } => {
                        keep = self.ui_person_key(ui, identity, name);
                    }
                    Dialog::Poke {
                        client,
                        message,
                        voice,
                    } => {
                        let nick = self
                            .view
                            .as_ref()
                            .map(|v| v.nick(*client))
                            .unwrap_or_default();
                        ui.heading(tf!("Poker {}", nick));
                        ui.label(
                            RichText::new(
                                tr("Un son retentit chez lui et sa fenêtre tremble, sauf s'il a \
                                 désactivé les pokes."),
                            )
                            .color(pal().dim),
                        );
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
                                        .on_hover_text(tr("Écouter ce que cela donne avec les voix de ce PC"))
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
                        if buttons(ui, tr("Poker"), true, &mut keep) || enter {
                            self.send(ClientMsg::Poke {
                                client: *client,
                                message: message.trim().to_string(),
                                voice: if has_text { *voice } else { 0 },
                            });
                            if self.settings.poke_voice != *voice {
                                self.settings.poke_voice = *voice;
                                self.settings.save();
                            }
                            keep = false;
                        }
                    }
                    Dialog::ConfirmLeave => {
                        ui.heading(tr("Quitter le serveur ?"));
                        ui.label(tr("Vous serez déconnecté du salon vocal."));
                        if buttons(ui, tr("Quitter le serveur"), true, &mut keep) || enter {
                            leave = true;
                        }
                    }
                    Dialog::Bans => {
                        ui.heading(tr("Bannissements"));
                        let bans = self.view.as_ref().and_then(|v| v.bans.clone());
                        match bans {
                            None => {
                                ui.spinner();
                            }
                            Some(b) if b.is_empty() => {
                                ui.label(tr("Personne n'est banni."));
                            }
                            Some(bans) => {
                                egui::ScrollArea::vertical()
                                    .max_height(300.0)
                                    .show(ui, |ui| {
                                        for (i, b) in bans.iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                if ui.small_button(tr("Lever")).clicked() {
                                                    self.send(ClientMsg::Unban { index: i as u32 });
                                                }
                                                let until = match b.until {
                                                    Some(u) => tf!("jusqu'au {}", fmt_time(u)),
                                                    None => tr("définitif").into(),
                                                };
                                                let reason = if b.reason.is_empty() {
                                                    tr("sans motif")
                                                } else {
                                                    &b.reason
                                                };
                                                ui.label(tf!("{} : {}, par {} ({})", b.nickname, reason, b.by, until));
                                            });
                                        }
                                    });
                            }
                        }
                        ui.add_space(6.0);
                        if ui.button(tr("Fermer")).clicked() {
                            keep = false;
                        }
                    }
                }
            });
        // Le règlement doit être accepté ou refusé explicitement.
        if modal.should_close() && !matches!(dialog, Dialog::Rules { .. }) {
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
            if let Some(v) = &mut self.view {
                v.unlocked.insert(channel);
            }
            self.open_channel(channel, password);
        }
        if let Some(link) = follow {
            self.apply_ctx(ctx, Action::ConnectTo(link.address));
            self.chat.after_join = Some((link.tag, link.id));
        }
        if pick_banner {
            self.pick_banner();
        }

        if let Some(text) = note {
            self.toast(text, false);
        }
        if let Some(code) = friend_code {
            self.add_friend_by_code(code);
        }
        if copied_code {
            self.toast(tr("Code ami copié."), false);
        }
        if let Some(e) = icon_error {
            self.toast(tf!("Image refusée : {}", e), true);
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
            Some(v) if !v.perms.upload => (
                tr("Envoi de fichiers désactivé").to_string(),
                tr("Ce serveur n'accepte pas les fichiers.").to_string(),
            ),
            Some(v) => {
                let dest = match v.tab {
                    ChatTab::Channel(id) => format!("# {}", v.channel_name(id)),
                    ChatTab::Server => tr("Global").to_string(),
                    ChatTab::Dm(id) => format!("@ {}", v.nick(id)),
                };
                (
                    tf!("Déposez pour envoyer dans {}", dest),
                    tr("Images, vidéos, sons ou tout autre fichier").to_string(),
                )
            }
            None => (
                tr("Rejoignez d'abord un serveur").to_string(),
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

    fn ui_toasts(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| {
            let long = t.error || t.go.is_some();
            t.at.elapsed() < Duration::from_secs(if long { 8 } else { 5 })
        });
        if self.toasts.is_empty() {
            return;
        }
        let mut go = None;
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -60.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for t in &self.toasts {
                    let p = pal();
                    let (icon, tint, fill) = if t.go.is_some() {
                        (icons::FORUM, p.accent, p.raised)
                    } else if t.error {
                        (icons::INFO, p.red, theme::mix(p.panel, p.red, 0.22))
                    } else {
                        (icons::CHECK, p.green, p.raised)
                    };
                    let shown = egui::Frame::popup(ui.style())
                        .fill(fill)
                        .stroke(egui::Stroke::new(1.0_f32, theme::mix(p.panel, tint, 0.45)))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(12, 9))
                        .show(ui, |ui| {
                            ui.horizontal_top(|ui| {
                                ui.label(icons::text_sized(icon, "", 14.0, Some(tint)));
                                emoji::paragraph(ui, &t.text, 14.0, p.strong);
                            });
                        });
                    if t.go.is_some() {
                        let id = ui.id().with(("aller", t.go));
                        let r = ui
                            .interact(shown.response.rect, id, egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            go = t.go;
                        }
                    }
                }
            });
        if let Some(id) = go {
            self.toasts.retain(|t| t.go != Some(id));
            self.go_to(id);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

// ---------------------------------------------------------------------------
// Arborescence des canaux
// ---------------------------------------------------------------------------

enum Action {
    /// Envoie ce message au serveur, tel quel.
    Send(ClientMsg),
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
    CreateSub(ChannelId),
    CreateRoot,
    EditChannel(ChannelId),
    MoveChannel {
        channel: ChannelId,
        parent: Option<ChannelId>,
        before: Option<ChannelId>,
    },
    DeleteChannel(ChannelId),
    OpenDm(ClientId),
    Watch(ClientId),
    Kick(ClientId),
    Ban(ClientId),
    Move(ClientId, ChannelId),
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
    ConnectTo(String),
    Toast(String),
    OpenSettings,
    Leave,
    AskPoke(ClientId),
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
                let r = r.on_hover_text(tf!("{} (cliquer pour agrandir)", f.name));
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
        let asked = v.ui(ui);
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
            egui::FontId::proportional(12.0),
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
        if r.clicked() {
            actions.push((FileAct::Play, f.clone()));
        }
        r.context_menu(|ui| {
            if ui.button(tr("Ouvrir avec le lecteur du système")).clicked() {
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
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(label)
            .width(300.0)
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

/// Boutons « valider / annuler » d'une boîte de dialogue. Renvoie vrai si validé.
fn buttons(ui: &mut egui::Ui, ok: &str, enabled: bool, keep: &mut bool) -> bool {
    let mut confirmed = false;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let button = egui::Button::new(RichText::new(ok).color(Color32::WHITE));
        if tinted(ui, enabled, pal().accent, button).clicked() {
            confirmed = true;
        }
        if ui.button(tr("Annuler")).clicked() {
            *keep = false;
        }
    });
    confirmed
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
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

/// Image de profil ronde, ou pastille colorée avec l'initiale.
fn paint_avatar(
    ui: &egui::Ui,
    center: egui::Pos2,
    radius: f32,
    name: &str,
    face: Option<&pictures::Picture>,
) {
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(radius * 2.0));
    if face.is_some_and(|f| f.cover(ui, rect, radius.round() as u8)) {
        return;
    }
    ui.painter()
        .circle_filled(center, radius, avatar_color(name));
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        initials(name).chars().take(1).collect::<String>(),
        egui::FontId::new(radius * 0.86, egui::FontFamily::Name("bold".into())),
        Color32::WHITE,
    );
}

/// Pastille colorée avec les initiales. `square` : coins arrondis (serveur).
fn avatar(
    ui: &mut egui::Ui,
    name: &str,
    face: Option<&pictures::Picture>,
    size: f32,
    square: bool,
) -> egui::Response {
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
        Color32::WHITE,
    );
    r
}

/// Bouton rond à icône. `active` : couleur de fond quand l'état est enclenché.
/// Choix entre plusieurs possibilités, sous forme de carte. Vrai si cliqué.
fn choice(ui: &mut egui::Ui, icon: &str, title: &str, sub: &str, selected: bool) -> bool {
    let p = pal();
    let size = egui::vec2(ui.available_width(), 58.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let (fill, line) = if selected {
        (theme::mix(p.raised, p.accent, 0.16), p.accent)
    } else if r.hovered() {
        (p.hover, p.line)
    } else {
        (p.raised, p.line)
    };
    let stroke = egui::Stroke::new(if selected { 1.5_f32 } else { 1.0 }, line);
    ui.painter()
        .rect(rect, 10.0, fill, stroke, egui::StrokeKind::Inside);
    let ink = if selected { p.accent } else { p.dim };
    icons::paint(
        ui.painter(),
        icon,
        egui::pos2(rect.left() + 24.0, rect.center().y),
        24.0,
        ink,
    );
    let (x, room) = (rect.left() + 46.0, rect.width() - 54.0);
    let at = |dy: f32| egui::pos2(x, rect.center().y + dy);
    let strong = egui::FontId::new(14.0, egui::FontFamily::Name("bold".into()));
    emoji::paint_line(ui, at(-9.0), title, strong, p.strong, room);
    emoji::paint_line(
        ui,
        at(10.0),
        sub,
        egui::FontId::proportional(11.5),
        p.dim,
        room,
    );
    r.on_hover_text(sub).clicked()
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
    let down = r.is_pointer_button_down_on();
    let fill = match active {
        Some(c) if r.hovered() => c,
        Some(c) => theme::mix(p.raised, c, 0.75),
        None if down => theme::mix(p.hover, p.accent, 0.35),
        None if r.hovered() => theme::mix(p.hover, p.strong, 0.10),
        None => p.raised,
    };
    ui.painter().circle_filled(rect.center(), size / 2.0, fill);
    if r.hovered() {
        ui.painter().circle_stroke(
            rect.center(),
            size / 2.0 - 0.5,
            egui::Stroke::new(1.0_f32, theme::mix(fill, p.strong, 0.30)),
        );
    }
    let ink = if active.is_some() {
        Color32::WHITE
    } else {
        p.text
    };
    icons::paint(ui.painter(), icon, rect.center(), size * 0.55, ink);
    r.on_hover_text(tip)
}

/// Fond d'un bouton « fantôme » : transparent, ou relevé s'il est sélectionné.
fn ghost(selected: bool) -> Color32 {
    if selected {
        pal().raised
    } else {
        Color32::TRANSPARENT
    }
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
    let (hover, down) = if base == Color32::TRANSPARENT || base == p.raised {
        (p.hover, theme::mix(p.hover, p.accent, 0.35))
    } else {
        (
            theme::mix(base, Color32::WHITE, 0.16),
            theme::mix(base, Color32::BLACK, 0.18),
        )
    };
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = base;
        w.inactive.bg_fill = base;
        w.hovered.weak_bg_fill = hover;
        w.hovered.bg_fill = hover;
        w.active.weak_bg_fill = down;
        w.active.bg_fill = down;
        ui.add_enabled(enabled, button)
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
    unfav: Option<usize>,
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
                Color32::WHITE,
            );
        }
    }

    /// Un favori. On peut le glisser sur un autre pour former un dossier.
    fn server(&self, ui: &mut egui::Ui, i: usize, out: &mut RailOut) {
        let p = pal();
        let b = &self.servers[i];
        let connected = self.current == Some(b.address.as_str());
        let active = connected && self.page == Page::Server;
        let label = Self::label(b);
        let (rect, r) =
            ui.allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click_and_drag());
        if r.drag_started() {
            r.dnd_set_drag_payload(DragServer(b.address.clone()));
        }
        let target = r
            .dnd_hover_payload::<DragServer>()
            .is_some_and(|d| d.0 != b.address);
        if active {
            rail_marker(ui, rect, 28.0);
        } else if r.hovered() {
            rail_marker(ui, rect, 14.0);
        } else if connected {
            rail_marker(ui, rect, 8.0);
        }
        let lit = active || connected || r.hovered() || target;
        // Carré arrondi quand actif, rond sinon (comme une icône de serveur).
        let radius = if lit { 14 } else { 22 };
        let square = egui::Rect::from_center_size(rect.center(), egui::vec2(44.0, 44.0));
        self.face(ui, b, square, radius, lit);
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
                    tr("arrêté, cliquez pour l'ouvrir")
                }
            )
        } else if connected {
            tf!("{}\nConnecté", label)
        } else {
            tf!("{}\n{}", label, b.address)
        };
        let r = if r.dragged() { r } else { r.on_hover_text(tip) };
        if r.clicked() && !active {
            out.go = Some(i);
        }
        r.context_menu(|ui| {
            if ui.button(tr("Modifier…")).clicked() {
                out.edit = Some(i);
                ui.close();
            }
            if b.folder != 0 && ui.button(tr("Sortir du dossier")).clicked() {
                out.dropped = Some(RailDrop::Out(b.address.clone()));
                ui.close();
            }
            if !b.hosted && ui.button(tr("Retirer des favoris")).clicked() {
                out.unfav = Some(i);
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
        if !open {
            if inside && self.page == Page::Server {
                rail_marker(ui, rect, 28.0);
            } else if r.hovered() {
                rail_marker(ui, rect, 14.0);
            } else if inside {
                rail_marker(ui, rect, 8.0);
            }
        }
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
            if ui.button(tr("Renommer…")).clicked() {
                out.rename = Some(id);
                ui.close();
            }
            if ui
                .button(tr("Défaire le dossier"))
                .on_hover_text(tr("Les serveurs restent dans vos favoris"))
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
        Color32::WHITE,
    );
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
}

/// Repère blanc sur le bord de la bande des serveurs (serveur actif ou survolé).
fn rail_marker(ui: &egui::Ui, rect: egui::Rect, height: f32) {
    let mark = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 1.5, rect.center().y),
        egui::vec2(5.0, height),
    );
    ui.painter().rect_filled(mark, 3.0, pal().strong);
}

/// Pastille en bas à droite d'une icône de la bande (compteur, état).
fn rail_badge(ui: &egui::Ui, center: egui::Pos2, text: &str, color: Color32) {
    let p = pal();
    ui.painter().circle_filled(center, 9.0, p.rail);
    ui.painter().circle_filled(center, 6.5, color);
    if !text.is_empty() {
        if text == icons::HOME {
            icons::paint(ui.painter(), text, center, 10.0, Color32::WHITE);
            return;
        }
        ui.painter().text(
            center,
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::new(9.5, egui::FontFamily::Name("bold".into())),
            Color32::WHITE,
        );
    }
}

fn card(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal();
    egui::Frame::new()
        .fill(p.panel)
        .corner_radius(14)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .inner_margin(16)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// Ligne « personne » : avatar, nom, sous-titre, pastille de présence.
fn person_row(
    ui: &mut egui::Ui,
    name: &str,
    face: Option<&pictures::Picture>,
    sub: &str,
    friend: bool,
    online: Option<bool>,
) -> egui::Response {
    let p = pal();
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 40.0), egui::Sense::click_and_drag());
    if r.hovered() {
        ui.painter().rect_filled(rect, 8.0, p.raised);
    }
    let center = egui::pos2(rect.left() + 22.0, rect.center().y);
    let dim = online == Some(false);
    paint_avatar(ui, center, 15.0, name, face);
    if dim {
        let veil = p.panel.gamma_multiply(0.55);
        ui.painter().circle_filled(center, 15.0, veil);
    }
    if let Some(on) = online {
        let dot = center + egui::vec2(11.0, 11.0);
        ui.painter()
            .circle_filled(dot, 6.0, if r.hovered() { p.raised } else { p.panel });
        ui.painter()
            .circle_filled(dot, 4.0, if on { p.green } else { p.dim });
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
        egui::FontId::proportional(14.0),
        if dim { p.dim } else { p.text },
        right - left,
    );
    emoji::paint_line(
        ui,
        egui::pos2(left, rect.center().y + 9.0),
        sub,
        egui::FontId::proportional(11.5),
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
    v.perms.move_users && v.overcomes(v.perms.move_power, c)
}

fn can_kick(v: &ServerView, c: &ClientInfo) -> bool {
    v.perms.kick && v.overcomes(v.perms.kick_power, c)
}

fn can_ban(v: &ServerView, c: &ClientInfo) -> bool {
    v.perms.ban && v.overcomes(v.perms.ban_power, c)
}

/// Menu contextuel d'un utilisateur (arbre des canaux et liste des membres).
fn user_menu(
    ui: &mut egui::Ui,
    v: &ServerView,
    c: &ClientInfo,
    controls: &Controls,
    friends: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    let p = pal();
    let my_role = v.my_role();
    ui.set_max_width(260.0);
    emoji::title(ui, &c.nickname, 14.5);
    ui.label(
        RichText::new(format!("#{}", zogmate_proto::tag_of(&c.identity)))
            .small()
            .color(p.dim),
    );
    ui.separator();
    if icons::item(ui, icons::MAIL, tr("Message privé")).clicked() {
        actions.push(Action::OpenDm(c.id));
        ui.close();
    }
    if c.sharing
        && v.may_watch(c.channel)
        && icons::item(ui, icons::EYE, tr("Regarder son écran")).clicked()
    {
        actions.push(Action::Watch(c.id));
        ui.close();
    }
    if v.can_react
        && icons::item(ui, icons::KEY, tr("Touche pour chuchoter…"))
            .on_hover_text(tr(
                "Une touche rien que pour cette personne, gardée d'une fois sur l'autre",
            ))
            .clicked()
    {
        actions.push(Action::WhisperKey(c.id));
        ui.close();
    }
    if v.perms.poke {
        let r = ui
            .add_enabled(
                v.no_poke(c).is_none(),
                egui::Button::new(icons::text(icons::POKE, tr("Poke"))),
            )
            .on_hover_text(tr("Attire son attention : un son, et sa fenêtre tremble"))
            .on_disabled_hover_text(v.no_poke(c).unwrap_or_default());
        if r.clicked() {
            actions.push(Action::AskPoke(c.id));
            ui.close();
        }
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
    if let Some(vol) = profile::volume_slider(ui, controls.user_volume(c.id), 110.0) {
        controls.set_user_volume(c.id, vol);
        ui.data_mut(|d| d.insert_temp(profile::volume_note(), (c.identity.clone(), vol)));
    }
    if can_move(v, c) || can_kick(v, c) || can_ban(v, c) {
        ui.separator();
    }
    if can_move(v, c) {
        ui.menu_button(icons::text(icons::MOVE, tr("Déplacer vers")), |ui| {
            for target in v
                .channels
                .values()
                .filter(|t| t.id != c.channel && !v.text_only(t.id))
            {
                if emoji::item(ui, icons::VOLUME, &target.name).clicked() {
                    actions.push(Action::Move(c.id, target.id));
                    ui.close();
                }
            }
        });
    }
    if my_role == Role::Admin {
        ui.menu_button(icons::text(icons::SHIELD, tr("Rôle")), |ui| {
            for role in v.role_order().into_iter().rev() {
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
    if can_kick(v, c) && icons::danger(ui, icons::LEAVE, tr("Expulser…")).clicked() {
        actions.push(Action::Kick(c.id));
        ui.close();
    }
    if can_ban(v, c) && icons::danger(ui, icons::BLOCK, tr("Bannir…")).clicked() {
        actions.push(Action::Ban(c.id));
        ui.close();
    }
}

/// Couleur stable par nom, pour les pastilles (lisible avec du texte blanc).
fn avatar_color(name: &str) -> Color32 {
    const PALETTE: [Color32; 8] = [
        Color32::from_rgb(64, 124, 220),
        Color32::from_rgb(46, 160, 100),
        Color32::from_rgb(214, 138, 40),
        Color32::from_rgb(208, 86, 116),
        Color32::from_rgb(134, 100, 214),
        Color32::from_rgb(34, 158, 168),
        Color32::from_rgb(178, 150, 40),
        Color32::from_rgb(216, 106, 66),
    ];
    let h = name
        .bytes()
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    PALETTE[h as usize % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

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
}

//! Client Zogmate : interface graphique.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
#[path = "gui/i18n.rs"]
mod i18n;
#[path = "gui/account_ui.rs"]
mod account_ui;
#[path = "gui/calls.rs"]
mod calls;
#[path = "gui/emoji.rs"]
mod emoji;
#[path = "gui/extras.rs"]
mod extras;
#[path = "gui/follow.rs"]
mod follow;
#[path = "gui/host.rs"]
mod host;
#[path = "gui/host_ui.rs"]
mod host_ui;
#[path = "gui/player.rs"]
mod player;
#[path = "gui/ptt.rs"]
mod ptt;
#[path = "gui/settings.rs"]
mod settings;
#[path = "gui/stage.rs"]
mod stage;
#[path = "gui/theme.rs"]
mod theme;
#[path = "gui/update_ui.rs"]
mod update_ui;

use eframe::egui::{self, Color32, RichText};
use i18n::tr;
use settings::Settings;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use theme::{bold, pal};
use zogmate_client::audio::{self, AudioOptions, Controls, TransmitMode};
use zogmate_client::net;
use zogmate_client::session::{Command, ConnectParams, Event, Session};
use zogmate_client::sounds::Sound;
use zogmate_proto::{
    BanInfo, ChannelId, ChannelInfo, ChatMessage, ChatTarget, ClientId, ClientInfo, ClientMsg,
    FileInfo, Permissions, Role, RoleStyle, ServerMsg, ServerSettings,
};

/// Taille maximale des images affichées automatiquement dans le chat.
/// Réactions proposées d'un clic sur un message.
const QUICK_REACTIONS: [&str; 5] = ["👍", "❤️", "😂", "😮", "😢"];
const AUTO_IMAGE_MAX: u64 = 20 * 1024 * 1024;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn,mainline=off")),
        )
        .init();

    // Lien d'invitation : zogmate://hôte:port
    let invite = std::env::args()
        .nth(1)
        .map(|a| {
            a.trim_start_matches("zogmate://")
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|a| !a.is_empty() && !a.starts_with('-'));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(tr("Zogmate"))
        .with_inner_size([1180.0, 720.0])
        .with_min_inner_size([760.0, 460.0])
        .with_drag_and_drop(true);
    if let Some(icon) = icon {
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

struct ServerView {
    me: ClientId,
    name: String,
    motd: String,
    fingerprint: String,
    channels: BTreeMap<ChannelId, ChannelInfo>,
    clients: HashMap<ClientId, ClientInfo>,
    perms: Permissions,
    channel_log: Vec<Line>,
    /// Messages envoyés à tout le serveur (onglet « Global »).
    server_log: Vec<Line>,
    channel_unread: u32,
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
    /// À qui je chuchote.
    whisper_to: Option<ClientId>,
    /// Canaux en écoute ouverte.
    open_channels: HashSet<ChannelId>,
    /// Qui écoute quel canal ouvert (moi compris).
    listening: HashMap<ClientId, ChannelId>,
    /// Réactions par message.
    reactions: HashMap<u64, Vec<zogmate_proto::Reaction>>,
}

impl ServerView {
    fn my(&self) -> Option<&ClientInfo> {
        self.clients.get(&self.me)
    }
    fn my_channel(&self) -> ChannelId {
        self.my().map(|c| c.channel).unwrap_or(0)
    }
    fn my_role(&self) -> Role {
        self.my().map(|c| c.role).unwrap_or_default()
    }
    /// Ma force suffit-elle à agir sur quelqu'un de ce rôle ? Il faut
    /// dépasser la protection du rôle ; un administrateur est intouchable.
    fn overcomes(&self, power: u8, role: Role) -> bool {
        let index = match role {
            Role::Member => 0,
            Role::Moderator => 1,
            Role::Admin => 2,
        };
        let protection = match (self.roles.get(index), role) {
            (_, Role::Admin) => zogmate_proto::ADMIN_PROTECTION,
            (Some(style), _) => style.protection,
            (None, _) => 0,
        };
        zogmate_proto::Permissions::overcomes(power, protection)
    }
    fn channel_name(&self, id: ChannelId) -> String {
        self.channels
            .get(&id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    }
    /// Nom donné à un rôle sur ce serveur.
    fn role_name(&self, role: Role) -> String {
        self.roles
            .get(role as usize)
            // Les noms par défaut du serveur sont en français.
            .map(|r| i18n::td(&r.name))
            .unwrap_or_else(|| capitalize(&i18n::td(role.label())))
    }
    fn role_color(&self, role: Role) -> Color32 {
        match self.roles.get(role as usize) {
            Some(r) => {
                Color32::from_rgb((r.color >> 16) as u8, (r.color >> 8) as u8, r.color as u8)
            }
            None => pal().dim,
        }
    }
    fn nick(&self, id: ClientId) -> String {
        self.clients
            .get(&id)
            .map(|c| c.nickname.clone())
            .unwrap_or_else(|| "?".into())
    }
}

/// Onglets de discussion, identiques à ceux du client web.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum ChatTab {
    #[default]
    Channel,
    Server,
    Dm(ClientId),
}

enum ImgState {
    Loading,
    Ready(Arc<[u8]>),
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
    },
    ChannelPassword {
        channel: ChannelId,
        password: String,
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
    /// Réglages du serveur (administrateur) et onglet affiché.
    ServerSettings(Box<ServerSettings>, usize),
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
    error: bool,
    at: Instant,
}

struct App {
    settings: Settings,
    controls: Arc<Controls>,
    ptt_key: Arc<AtomicU32>,
    whisper_key: Arc<AtomicU32>,
    /// Choix en cours d'une touche : appuyer pour parler (0) ou chuchoter (1).
    capturing_whisper: bool,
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
    toasts: Vec<Toast>,
    settings_open: bool,
    capturing_key: bool,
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
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, invite: Option<String>) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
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

        let settings = Settings::load();
        i18n::set(&settings.language);
        theme::apply(ctx, &settings.theme);
        let mut settings = settings;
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
        let my_identity = net::load_or_create_identity(&net::config_dir())
            .map(|(cert, _)| zogmate_proto::identity_of(&cert))
            .unwrap_or_default();
        let ptt_key = Arc::new(AtomicU32::new(settings.ptt_key));
        let whisper_key = Arc::new(AtomicU32::new(settings.whisper_key));
        if ptt::GLOBAL {
            // Surveille les touches même quand la fenêtre est en arrière-plan.
            let (controls, key, wkey) = (controls.clone(), ptt_key.clone(), whisper_key.clone());
            std::thread::spawn(move || {
                loop {
                    controls
                        .ptt_down
                        .store(ptt::is_down(key.load(Ordering::Relaxed)), Ordering::Relaxed);
                    controls.whisper_down.store(
                        ptt::is_down(wkey.load(Ordering::Relaxed)),
                        Ordering::Relaxed,
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            });
        }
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
            ptt_key,
            whisper_key,
            capturing_whisper: false,
            session: None,
            view: None,
            form_server,
            form_password,
            connecting: false,
            connect_error: None,
            pending_fingerprint: String::new(),
            chat_input: String::new(),
            dialog: Dialog::None,
            toasts: Vec::new(),
            settings_open: false,
            capturing_key: false,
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
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        // Les messages du serveur et du réseau arrivent en français.
        self.toasts.push(Toast {
            text: i18n::td(&text.into()),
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
            notify: Arc::new(move || ctx.request_repaint()),
        }));
    }

    fn disconnect(&mut self) {
        self.session = None;
        self.view = None;
        self.connecting = false;
        self.pending_host_connect = None;
        self.dialog = Dialog::None;
        if self.page == Page::Server {
            self.page = Page::Home;
        }
        self.extras.preview = None;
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
            Event::IconUploaded(file) => {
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
                if let Dialog::ServerSettings(settings, _) = &mut self.dialog {
                    settings.icon = Some(file.id.clone());
                }
                self.pending_icon = Some(file.id);
            }
            Event::DownloadDone { id, file, path } => {
                self.transfers.remove(&id);
                match self.downloads.remove(&path) {
                    Some(Purpose::Image(fid)) => {
                        let state = match std::fs::read(&path) {
                            Ok(bytes) => ImgState::Ready(bytes.into()),
                            Err(_) => ImgState::Failed,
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
                if let Some(e) = error {
                    self.toast(tf!("Partage d'écran arrêté : {}", e), true);
                }
            }
            Event::ShareSoundFailed(e) => {
                if let Some((_, sound)) = &mut self.stage.sharing {
                    *sound = false;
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
                self.disconnect();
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
                    self.dialog = Dialog::Rules { text: rules, hash };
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
                channel_log: Vec::new(),
                server_log: Vec::new(),
                channel_unread: 0,
                server_unread: 0,
                dms: BTreeMap::new(),
                tab: ChatTab::Channel,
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
                whisper_to: None,
                open_channels: HashSet::new(),
                listening: HashMap::new(),
            };
            if !view.motd.is_empty() {
                view.channel_log.push(Line::Info(view.motd.clone()));
            }
            let present: Vec<ClientInfo> = view.clients.values().cloned().collect();
            self.view = Some(view);
            self.set_server_icon(icon);
            self.page = Page::Server;
            for c in &present {
                self.note_friend(c, false);
                self.exchange_keys(c);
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
        let Some(v) = &mut self.view else { return };
        let mut toast: Option<(String, bool)> = None;
        let mut new_files: Vec<FileInfo> = Vec::new();
        let mut seen: Option<ClientInfo> = None;
        let mut new_friend: Option<ClientInfo> = None;
        let mut answer: Option<ClientId> = None;
        let mut server_settings: Option<ServerSettings> = None;
        let mut new_icon: Option<Option<FileInfo>> = None;
        let mut poke: Option<(String, String, u8)> = None;
        let controls = &self.controls;
        let presence = self.settings.sound_presence;
        let messages = self.settings.sound_messages;
        let focused = self.focused;
        let friends = &self.settings.friends;
        match msg {
            ServerMsg::Welcome { .. } | ServerMsg::Pong { .. } => {}
            ServerMsg::Rejected { reason } => toast = Some((reason, true)),
            ServerMsg::ChannelCreated(c) | ServerMsg::ChannelUpdated(c) => {
                v.channels.insert(c.id, c);
            }
            ServerMsg::ChannelDeleted { id } => {
                v.channels.remove(&id);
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
                v.listening.remove(&id);
                if v.whisper_to == Some(id) {
                    v.whisper_to = None;
                    controls.whisper_armed.store(false, Ordering::Relaxed);
                }
                if let Some(c) = v.clients.remove(&id) {
                    if c.channel == v.my_channel() {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.channel_log.push(Line::Info(tf!(
                            "{} est parti ({})",
                            c.nickname,
                            reason
                        )));
                    }
                    if let Some(dm) = v.dms.get_mut(&id) {
                        dm.lines
                            .push(Line::Info(tf!("{} s'est déconnecté", c.nickname)));
                    }
                }
                v.watching.remove(&id);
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
                        // Nouveau canal : l'historique arrive juste après.
                        v.channel_log.clear();
                        v.channel_unread = 0;
                        v.watching.clear();
                        v.sharing = false;
                        self.textures.clear();
                        self.scroll_to_bottom = true;
                        controls.play(Sound::Moved);
                    } else if channel == mine {
                        if presence {
                            controls.play(Sound::Join);
                        }
                        v.channel_log
                            .push(Line::Info(tf!("{} a rejoint le canal", name)));
                    } else if old == mine {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.channel_log
                            .push(Line::Info(tf!("{} a quitté le canal", name)));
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
                if !c.sharing {
                    v.watching.remove(&c.id);
                } else if c.channel == v.my_channel() && c.id != v.me && !was_sharing {
                    controls.play(Sound::ShareStart);
                    v.channel_log.push(Line::Info(tf!("{} partage son écran : cliquez sur « ÉCRAN » à côté de son nom pour regarder", c.nickname)));
                }
                v.clients.insert(c.id, c);
            }
            ServerMsg::Permissions(p) => v.perms = p,
            ServerMsg::History { channel, messages } => {
                if channel == v.my_channel() {
                    let keep_motd =
                        v.channel_log.len() == 1 && matches!(v.channel_log[0], Line::Info(_));
                    if !keep_motd {
                        v.channel_log.clear();
                    }
                    for m in messages {
                        if let Some(f) = &m.file {
                            new_files.push(f.clone());
                        }
                        v.channel_log.push(Line::Msg(m));
                    }
                    self.scroll_to_bottom = true;
                }
            }
            ServerMsg::Chat(m) => {
                if let Some(f) = &m.file {
                    new_files.push(f.clone());
                }
                let mine = m.from == v.me;
                match m.target.clone() {
                    ChatTarget::Channel(_) => {
                        // Dans le canal : un son seulement si on regarde ailleurs.
                        let shown = v.tab == ChatTab::Channel;
                        if !mine && messages && (!focused || !shown) {
                            controls.play(Sound::Message);
                        }
                        if !mine && !shown {
                            v.channel_unread += 1;
                        }
                        v.channel_log.push(Line::Msg(m))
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
                v.reactions.remove(&id);
                let keep = |l: &Line| !matches!(l, Line::Msg(m) if m.id == id);
                v.channel_log.retain(keep);
                v.server_log.retain(keep);
                for dm in v.dms.values_mut() {
                    dm.lines.retain(keep);
                }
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
            self.dialog = Dialog::ServerSettings(Box::new(s), 0);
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
        self.send(ClientMsg::SetState {
            muted: self.controls.muted.load(Ordering::Relaxed),
            deafened: self.controls.deafened.load(Ordering::Relaxed),
        });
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
        if let Ok(bytes) = std::fs::read(&path) {
            self.images
                .insert(file.id.clone(), ImgState::Ready(bytes.into()));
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
            &file.id,
            path,
            self.settings.output_device.clone(),
            &self.ctx,
        ) {
            Ok(v) => self.video = Some(v),
            Err(e) => {
                // Format que le lecteur intégré ne connaît pas : lecteur du système.
                tracing::info!("lecteur intégré : {e:#}");
                if let Err(e) = open::that(path) {
                    self.toast(tf!("Impossible d'ouvrir {} : {}", file.name, e), true);
                }
            }
        }
    }

    fn save_file(&mut self, file: &FileInfo) {
        let Some(dest) = rfd::FileDialog::new().set_file_name(&file.name).save_file() else {
            return;
        };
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
            ChatTab::Channel => ChatTarget::Channel(v.my_channel()),
        })
    }

    fn send_files(&mut self, paths: Vec<PathBuf>) {
        let Some(target) = self.chat_target() else {
            return;
        };
        let Some(v) = &self.view else { return };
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
            });
        }
        self.scroll_to_bottom = true;
    }

    fn send_chat(&mut self) {
        let text = self.chat_input.trim().to_string();
        if text.is_empty() {
            return;
        }
        if let Some(target) = self.chat_target() {
            self.send(ClientMsg::Chat {
                target,
                text,
                file: None,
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
        if std::mem::take(&mut self.auto_connect) {
            self.connect(ctx);
        }
        self.poll_events();
        self.account_tick(ctx);
        self.update_tick(ctx);
        self.load_icons(ctx);

        // Appuyer pour parler : touche globale sous Windows, sinon F9 ou le
        // bouton quand la fenêtre est au premier plan.
        if !ptt::GLOBAL {
            let key = ctx.input(|i| i.key_down(egui::Key::F9));
            self.controls
                .ptt_down
                .store(key || self.ptt_button, Ordering::Relaxed);
            let whisper = ctx.input(|i| i.key_down(egui::Key::F10));
            self.controls.whisper_down.store(whisper, Ordering::Relaxed);
        } else if self.ptt_button {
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
        if std::mem::take(&mut self.confirm_leave) && self.view.is_some() {
            self.dialog = Dialog::ConfirmLeave;
        }
        self.host_tick(ctx);
        self.calls_tick(ctx);
        self.extras_tick(ctx, frame);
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
        }
        if self.view.is_some() {
            // Voyants de parole : rafraîchissement régulier.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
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
                                if ui.button(tr("🖧  Ajouter un serveur")).clicked() {
                                    add = true;
                                    ui.close();
                                }
                                if ui.button(tr("👤  Ajouter un ami")).clicked() {
                                    add_friend = true;
                                    ui.close();
                                }
                            });
                        });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    if round_button(ui, "⚙", tr("Réglages"), None).clicked() {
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
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "🖧",
                        egui::FontId::proportional(20.0),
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
                                                        .desired_width(f32::INFINITY),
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
                                                egui::Button::new(tr("🖧  Héberger mon serveur"))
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
                                                    avatar(ui, label, 40.0, true);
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
                                                    if ui
                                                        .button(RichText::new("★").color(p.gold))
                                                        .on_hover_text(tr("Retirer des favoris"))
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
                                                avatar(ui, label, 28.0, true);
                                                ui.label(RichText::new(label).color(p.strong));
                                                ui.label(RichText::new(&b.address).color(p.dim).small());
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(egui::Align::Center),
                                                    |ui| {
                                                        if ui.button("✖").on_hover_text(tr("Oublier ce serveur")).clicked() {
                                                            forget = Some(i);
                                                        }
                                                        if ui
                                                            .button("☆")
                                                            .on_hover_text(tr("Ajouter aux favoris"))
                                                            .clicked()
                                                        {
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
                if !self.ui_stage(ui) {
                    self.ui_chat(ui);
                }
            });
    }

    fn server_menu(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let staff = v.perms.ban;
        let admin = v.my_role() == Role::Admin;
        let can_create = v.perms.create_channels;
        let address = v.address.clone();
        let name = v.name.clone();
        let web_port = v.web_port;
        let fav = self.settings.is_favorite(&address);
        let call = self.in_call();
        // Sur le serveur que j'héberge, l'invitation porte son nom public
        // (ou l'adresse Internet), pas l'adresse locale 127.0.0.1.
        let mine = self.hosted_running(&address);
        let invite = match &mine {
            Some(run) => run.name.as_ref().map(|(n, _)| n.clone()).or_else(|| {
                let reach = run.reach.lock().ok()?.clone()?;
                reach.share_ip.map(|ip| {
                    if run.port == zogmate_proto::DEFAULT_PORT {
                        ip.to_string()
                    } else {
                        format!("{ip}:{}", run.port)
                    }
                })
            }),
            None => Some(address.clone()),
        };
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
            && mine.is_none()
            && ui
                .button(if fav {
                    tr("★  Retirer des favoris")
                } else {
                    tr("☆  Ajouter aux favoris")
                })
                .clicked()
        {
            self.settings.set_favorite(&address, &name, !fav);
            self.settings.save();
            ui.close();
        }
        if !call
            && let Some(invite) = &invite
            && ui
                .button(if invite.contains('#') {
                    tr("🔗  Copier le nom du serveur")
                } else {
                    tr("🔗  Copier l'adresse d'invitation")
                })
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
            && mine.is_none()
            && ui
                .button(tr("🌐  Copier le lien navigateur"))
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
        if ui
            .button(tr("🔑  Utiliser une clé de privilège…"))
            .clicked()
        {
            self.dialog = Dialog::PrivilegeKey(String::new());
            ui.close();
        }
        if can_create && ui.button(tr("➕  Créer un canal…")).clicked() {
            self.dialog = Dialog::CreateChannel {
                parent: None,
                name: String::new(),
                password: String::new(),
                permanent: false,
            };
            ui.close();
        }
        if staff && ui.button(tr("🚫  Bannissements…")).clicked() {
            self.send(ClientMsg::ListBans);
            self.dialog = Dialog::Bans;
            ui.close();
        }
        if admin
            && ui
                .button(tr("⚙  Paramètres du serveur…"))
                .on_hover_text(tr("Nom, accueil, règlement, rôles et permissions"))
                .clicked()
        {
            self.send(ClientMsg::GetSettings);
            ui.close();
        }
        ui.separator();
        if ui
            .button(RichText::new(tr("Se déconnecter")).color(pal().red))
            .clicked()
        {
            self.disconnect();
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
                                v.my_role(),
                                v.fingerprint.clone(),
                                v.clients.len(),
                            ),
                            None => return,
                        };
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(bold(name, 16.0)).truncate())
                                    .on_hover_text(tf!("Empreinte du serveur :\n{}", fingerprint));
                                let mut sub =
                                    tf!("{} connecté{}", count, if count > 1 { "s" } else { "" });
                                if role > Role::Member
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
                                    ui.menu_button("☰", |ui| self.server_menu(ui))
                                        .response
                                        .on_hover_text(tr("Menu du serveur"));
                                },
                            );
                        });
                    });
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
                // Chuchotement choisi, canal écouté : rappel et bouton pour arrêter.
                let status = self.view.as_ref().map(|v| {
                    (
                        v.whisper_to
                            .and_then(|id| v.clients.get(&id))
                            .map(|c| c.nickname.clone()),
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
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::Vec2::splat(16.0),
                                        egui::Sense::hover(),
                                    );
                                    emoji::paint_named(ui, "🤫", r, Color32::WHITE);
                                    let active = self.controls.whispering.load(Ordering::Relaxed);
                                    let key = if !ptt::GLOBAL {
                                        "F10".to_string()
                                    } else if self.settings.whisper_key == 0 {
                                        tr("aucune touche").to_string()
                                    } else {
                                        ptt::key_name(self.settings.whisper_key)
                                    };
                                    let text = if active {
                                        tf!("Vous chuchotez à {}", name)
                                    } else {
                                        tf!("Chuchoter à {} : {}", name, key)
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
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text(tr("Ne plus chuchoter"))
                                                .clicked()
                                            {
                                                actions.push(Action::Whisper(None));
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(ch) = listen {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::Vec2::splat(16.0),
                                        egui::Sense::hover(),
                                    );
                                    emoji::paint_named(ui, "👂", r, Color32::WHITE);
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
                                            if ui
                                                .small_button("✕")
                                                .on_hover_text(tr("Arrêter d'écouter"))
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
                                draw_channels(
                                    ui,
                                    v,
                                    None,
                                    0,
                                    &speaking,
                                    me_talking,
                                    &self.controls,
                                    &friends,
                                    &mut actions,
                                );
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
                                        if ui.button(tr("➕  Créer un canal…")).clicked() {
                                            actions.push(Action::CreateRoot);
                                            ui.close();
                                        }
                                    });
                                }
                            });
                    });
            });

        if let Some(v) = &self.view {
            drag_ghost(ctx, v);
            channel_ghost(ctx, v);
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
            let r = avatar(ui, &nick, 34.0, false);
            if me_talking {
                ui.painter().circle_stroke(
                    r.rect.center(),
                    18.5,
                    egui::Stroke::new(2.0_f32, p.green),
                );
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(bold(nick.as_str(), 14.0)).truncate());
                let tag = format!("#{}", zogmate_proto::tag_of(&self.my_identity));
                let r = ui
                    .add(
                        egui::Label::new(RichText::new(&tag).color(p.dim).small())
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(tr(
                        "Votre tag : cliquez pour copier « pseudo#TAG » et le donner à vos amis",
                    ));
                if r.clicked() {
                    ui.ctx().copy_text(format!("{nick}{tag}"));
                    actions.push(Action::Toast(tr("Tag copié.").into()));
                }
            });
        });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if round_button(
                ui,
                if muted { "🔇" } else { "🎤" },
                if muted {
                    tr("Activer le micro")
                } else {
                    tr("Couper le micro")
                },
                muted.then_some(p.red),
            )
            .clicked()
            {
                actions.push(Action::ToggleMute);
            }
            if round_button(
                ui,
                if deaf { "🔕" } else { "🔊" },
                if deaf {
                    tr("Réactiver le son")
                } else {
                    tr("Couper le son")
                },
                deaf.then_some(p.red),
            )
            .clicked()
            {
                actions.push(Action::ToggleDeaf);
            }
            if v.perms.screen_share
                && round_button(
                    ui,
                    "🖥",
                    if v.sharing {
                        tr("Arrêter le partage d'écran")
                    } else {
                        tr("Partager votre écran avec le canal")
                    },
                    v.sharing.then_some(p.green),
                )
                .clicked()
            {
                actions.push(Action::ToggleShare);
            }
            if round_button(ui, "⚙", tr("Réglages"), None).clicked() {
                actions.push(Action::OpenSettings);
            }
            if round_button(ui, "✖", tr("Se déconnecter du serveur"), None).clicked() {
                actions.push(Action::Leave);
            }
        });
        if self.controls.mode() == TransmitMode::PushToTalk {
            let hint = if ptt::GLOBAL {
                tf!(
                    "Maintenir « {} » pour parler",
                    ptt::key_name(self.settings.ptt_key)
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

    /// Panneau de droite : membres du serveur, par rôle.
    fn ui_members(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut actions: Vec<Action> = Vec::new();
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
                        ui.spacing_mut().item_spacing.y = 2.0;
                        let Some(v) = &self.view else { return };
                        for role in [Role::Admin, Role::Moderator, Role::Member] {
                            let mut list: Vec<&ClientInfo> =
                                v.clients.values().filter(|c| c.role == role).collect();
                            if list.is_empty() {
                                continue;
                            }
                            list.sort_by_key(|c| c.nickname.to_lowercase());
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    v.role_name(role).to_uppercase(),
                                    list.len()
                                ))
                                .color(if role == Role::Member {
                                    p.dim
                                } else {
                                    v.role_color(role)
                                })
                                .small(),
                            );
                            for c in list {
                                let sub = v.channel_name(c.channel);
                                let r = person_row(
                                    ui,
                                    &c.nickname,
                                    &sub,
                                    friends.contains(&c.identity),
                                    Some(true),
                                );
                                if c.id == v.me || can_move(v, c) {
                                    r.dnd_set_drag_payload(DragUser(c.id));
                                }
                                if c.id != v.me {
                                    if r.double_clicked() {
                                        actions.push(Action::OpenDm(c.id));
                                    }
                                    r.context_menu(|ui| {
                                        user_menu(ui, v, c, &self.controls, &friends, &mut actions)
                                    });
                                }
                            }
                        }
                    });
            });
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
                let needs_pw = v.channels.get(&ch).is_some_and(|c| c.has_password)
                    && v.my_role() < Role::Moderator;
                if needs_pw {
                    self.dialog = Dialog::ChannelPassword {
                        channel: ch,
                        password: String::new(),
                    };
                } else {
                    self.send(ClientMsg::JoinChannel {
                        channel: ch,
                        password: None,
                    });
                }
            }
            Action::CreateSub(parent) => {
                self.dialog = Dialog::CreateChannel {
                    parent: Some(parent),
                    name: String::new(),
                    password: String::new(),
                    permanent: false,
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
                }
            }
            Action::EditChannel(ch) => {
                if let Some(c) = self.view.as_ref().and_then(|v| v.channels.get(&ch)) {
                    self.dialog = Dialog::EditChannel {
                        channel: ch,
                        name: c.name.clone(),
                        topic: c.topic.clone(),
                        protected: c.has_password,
                        change_password: false,
                        password: String::new(),
                        limit: c.max_clients.map(|n| n.to_string()).unwrap_or_default(),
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
            Action::Watch(id) => {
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
            Action::SetRole(id, role) => self.send(ClientMsg::SetRole { client: id, role }),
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
            Action::DeleteMessage(id) => self.send(ClientMsg::DeleteMessage { id }),
            Action::Whisper(target) => {
                if let Some(v) = &mut self.view {
                    v.whisper_to = target;
                }
                self.controls
                    .whisper_armed
                    .store(target.is_some(), Ordering::Relaxed);
                self.send(ClientMsg::SetWhisper { target });
                if target.is_some() && self.settings.whisper_key == 0 && ptt::GLOBAL {
                    self.toast(
                        tr("Choisissez une touche pour chuchoter dans Réglages, Audio."),
                        false,
                    );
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
                let now = !self.controls.muted.load(Ordering::Relaxed);
                self.controls
                    .play(if now { Sound::Mute } else { Sound::Unmute });
                self.controls.muted.store(now, Ordering::Relaxed);
                if !now {
                    self.controls.deafened.store(false, Ordering::Relaxed);
                }
                self.sync_state();
            }
            Action::ToggleDeaf => {
                let now = !self.controls.deafened.load(Ordering::Relaxed);
                self.controls
                    .play(if now { Sound::Deafen } else { Sound::Undeafen });
                self.controls.deafened.store(now, Ordering::Relaxed);
                self.controls.muted.store(now, Ordering::Relaxed);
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

    fn ui_chat(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut file_actions: Vec<(FileAct, FileInfo)> = Vec::new();
        let mut switch_to: Option<ChatTab> = None;
        let mut close_dm = None;
        let mut pick_files = false;
        let mut paste = false;
        let mut send_gif: Option<PathBuf> = None;
        let mut msg_actions: Vec<Action> = Vec::new();
        let mut send_now = false;
        let mut toggle_people = false;

        // En-tête : onglets (canal, tout le serveur, messages privés).
        if let Some(v) = &self.view {
            let head = egui::vec2(ui.available_width(), 32.0);
            ui.allocate_ui_with_layout(
                head,
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let mut chat_tab =
                        |ui: &mut egui::Ui, tab: ChatTab, label: String, unread: u32| {
                            let selected = v.tab == tab;
                            let text = if unread > 0 && !selected {
                                bold(tf!("{}  {}", label, unread), 14.5).color(p.accent)
                            } else if selected {
                                bold(label, 14.5)
                            } else {
                                RichText::new(label).color(p.dim).size(14.5)
                            };
                            let r = tinted(ui, true, ghost(selected), egui::Button::new(text));
                            if r.clicked() {
                                switch_to = Some(tab);
                            }
                            r
                        };
                    chat_tab(
                        ui,
                        ChatTab::Channel,
                        format!("# {}", v.channel_name(v.my_channel())),
                        v.channel_unread,
                    )
                    .on_hover_text(tr("Discussion du canal où vous êtes"));
                    chat_tab(ui, ChatTab::Server, tr("Global").into(), v.server_unread)
                        .on_hover_text(tr("Message visible par toutes les personnes connectées"));
                    for (id, dm) in &v.dms {
                        let r = chat_tab(ui, ChatTab::Dm(*id), format!("@ {}", dm.name), dm.unread)
                            .on_hover_text(tr(
                                "Message privé (clic du milieu ou clic droit pour fermer)",
                            ));
                        if r.middle_clicked() {
                            close_dm = Some(*id);
                        }
                        r.context_menu(|ui| {
                            if ui.button(tr("Fermer la conversation")).clicked() {
                                close_dm = Some(*id);
                                ui.close();
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let on = self.settings.show_people;
                        if tinted(ui, true, ghost(on), egui::Button::new("👥"))
                            .on_hover_text(tr("Afficher ou masquer la liste des membres"))
                            .clicked()
                        {
                            toggle_people = true;
                        }
                        if selected_topic(v).is_some_and(|t| !t.is_empty()) {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(selected_topic(v).unwrap_or_default())
                                        .color(p.dim)
                                        .small(),
                                )
                                .truncate(),
                            );
                        }
                    });
                },
            );
            ui.add_space(2.0);
            let (line, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
            ui.painter().rect_filled(line, 0.0, p.line);
        }
        if toggle_people {
            self.settings.show_people = !self.settings.show_people;
            self.settings.save();
        }

        // Zone de saisie (en bas), transferts en cours juste au-dessus.
        egui::TopBottomPanel::bottom("chat_input")
            .show_separator_line(false)
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| {
                ui.add_space(4.0);
                for t in self.transfers.values() {
                    let frac = if t.total == 0 {
                        1.0
                    } else {
                        t.done as f32 / t.total as f32
                    };
                    let verb = if t.upload { tr("Envoi") } else { tr("Réception") };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .fill(p.accent)
                            .text(tf!("{} de {} : {} / {}", verb, t.name, fmt_size(t.done), fmt_size(t.total)))
                            .desired_height(16.0),
                    );
                }
                let hint = match &self.view {
                    Some(v) => match v.tab {
                        ChatTab::Dm(id) => tf!("Écrire à @ {}…", v.nick(id)),
                        ChatTab::Server => tr("Écrire dans Global…").to_string(),
                        ChatTab::Channel => {
                            tf!("Écrire dans # {}…", v.channel_name(v.my_channel()))
                        }
                    },
                    None => String::new(),
                };
                egui::Frame::new()
                    .fill(p.raised)
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let can_upload = self.view.as_ref().is_some_and(|v| v.perms.upload);
                            ui.add_enabled_ui(can_upload, |ui| {
                                ui.menu_button(RichText::new("➕").size(15.0), |ui| {
                                    if ui.button(tr("📎  Envoyer des fichiers…")).clicked() {
                                        pick_files = true;
                                        ui.close();
                                    }
                                    if ui
                                        .button(tr("📋  Coller une image ou un fichier"))
                                        .on_hover_text(
                                            tr("Envoie l'image ou les fichiers copiés (comme Ctrl+V dans la zone de texte)"),
                                        )
                                        .clicked()
                                    {
                                        paste = true;
                                        ui.close();
                                    }
                                })
                                .response
                                .on_hover_text(tr("Joindre : fichier, image copiée (ou glissez un fichier dans la fenêtre)"));
                            });
                            let tools_w = 214.0;
                            // Les émojis saisis s'affichent en couleur, comme dans les messages.
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let ink = ui.visuals().widgets.inactive.text_color();
                            let mut laid: Option<emoji::Laid> = None;
                            let mut layouter =
                                |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                                    let l = emoji::layout(ui, text.as_str(), font.clone(), ink, wrap);
                                    let galley = l.galley.clone();
                                    laid = Some(l);
                                    galley
                                };
                            let edit = egui::TextEdit::multiline(&mut self.chat_input)
                                .hint_text(hint)
                                .char_limit(2000)
                                .frame(false)
                                .desired_rows(1)
                                .return_key(Some(egui::KeyboardShortcut::new(
                                    egui::Modifiers::SHIFT,
                                    egui::Key::Enter,
                                )))
                                .desired_width((ui.available_width() - tools_w).max(60.0))
                                .layouter(&mut layouter)
                                .show(ui);
                            if let Some(l) = &laid {
                                l.paint_clipped(ui, edit.galley_pos, edit.text_clip_rect);
                            }
                            let r = edit.response;
                            self.extras.chat_focused = r.has_focus();
                            if r.has_focus()
                                && ui.input(|i| {
                                    i.key_pressed(egui::Key::Enter) && !i.modifiers.shift
                                })
                            {
                                send_now = true;
                            }
                            if let Some(e) = emoji::button(
                                ui,
                                &mut self.extras.emoji_picker,
                                &self.settings.recent_emojis,
                            ) {
                                self.chat_input.push_str(e);
                                self.settings.use_emoji(e);
                                r.request_focus();
                            }
                            if can_upload {
                                send_gif = self.gif_button(ui);
                            }
                            let ready = !self.chat_input.trim().is_empty();
                            let button =
                                egui::Button::new(RichText::new(tr("Envoyer")).color(if ready {
                                    Color32::WHITE
                                } else {
                                    p.dim
                                }));
                            let base = if ready { p.accent } else { p.hover };
                            if tinted(ui, true, base, button).clicked() {
                                send_now = true;
                            }
                        });
                    });
                ui.add_space(4.0);
            });

        // Messages.
        if std::mem::take(&mut self.scroll_to_bottom) {
            self.follow.resume();
        }
        let Some(v) = &self.view else { return };
        let lines: &[Line] = match v.tab {
            ChatTab::Dm(id) => v.dms.get(&id).map(|d| d.lines.as_slice()).unwrap_or(&[]),
            ChatTab::Server => &v.server_log,
            ChatTab::Channel => &v.channel_log,
        };
        let empty_hint = match v.tab {
            ChatTab::Server => tr(
                "Aucun message dans Global. Ce que vous écrivez ici est vu par tous les connectés au serveur.",
            ),
            ChatTab::Dm(_) => tr("Aucun message privé pour l'instant."),
            ChatTab::Channel => tr("Aucun message pour l'instant. Dites bonjour !"),
        };
        let images = &self.images;
        let video = &mut self.video;
        let my_identity = self.my_identity.as_str();
        let can_delete_all = v.perms.delete_messages;
        let can_react = v.can_react;
        let reactions = &v.reactions;
        let pointer = ui.ctx().pointer_hover_pos();
        let mut hovered_msg: Option<(egui::Rect, &ChatMessage)> = None;
        // Le sélecteur de réaction ouvert garde les outils de son message.
        let pinned = self
            .extras
            .react_for
            .filter(|_| self.extras.react_picker.is_open());
        let mut pinned_msg: Option<(egui::Rect, &ChatMessage)> = None;
        let area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true);
        let image_h = follow::image_height(ui.available_height());
        let shown = area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            if lines.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(empty_hint).color(p.dim));
                });
            }
            let mut last_author: Option<(String, u64)> = None;
            for line in lines {
                match line {
                    Line::Info(text) => {
                        ui.horizontal(|ui| {
                            ui.add_space(46.0);
                            ui.add(
                                egui::Label::new(RichText::new(text).color(p.dim).small()).wrap(),
                            );
                        });
                        last_author = None;
                    }
                    Line::Msg(m) => {
                        // Regroupe les messages successifs d'un même auteur.
                        let grouped = last_author.as_ref().is_some_and(|(n, t)| {
                            *n == m.from_name && m.time.saturating_sub(*t) < 300
                        });
                        last_author = Some((m.from_name.clone(), m.time));
                        if !grouped {
                            ui.add_space(8.0);
                        }
                        let row = ui.horizontal_top(|ui| {
                            if grouped {
                                ui.add_space(38.0 + ui.spacing().item_spacing.x);
                            } else {
                                avatar(ui, &m.from_name, 38.0, false);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                if !grouped {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            bold(m.from_name.as_str(), 14.5)
                                                .color(name_color(&m.from_name)),
                                        );
                                        ui.label(
                                            RichText::new(fmt_time(m.time)).color(p.dim).small(),
                                        );
                                    });
                                }
                                if !m.text.is_empty() {
                                    emoji::label(ui, &m.text);
                                }
                                if let Some(f) = &m.file {
                                    draw_attachment(
                                        ui,
                                        f,
                                        image_h,
                                        images,
                                        video,
                                        &mut file_actions,
                                    );
                                }
                                if let Some(list) = reactions.get(&m.id)
                                    && let Some(e) =
                                        emoji::reactions(ui, list, my_identity, can_react)
                                {
                                    msg_actions.push(Action::React(m.id, e));
                                }
                            });
                        });
                        let mut rect = row.response.rect;
                        rect.max.x = ui.max_rect().right();
                        if pinned == Some(m.id) {
                            pinned_msg = Some((rect, m));
                        }
                        if pointer.is_some_and(|pos| {
                            rect.expand(2.0).contains(pos) && ui.clip_rect().contains(pos)
                        }) {
                            hovered_msg = Some((rect, m));
                        }
                    }
                }
            }
            ui.add_space(6.0);
        });
        self.follow.update(ui.ctx(), shown);
        // Outils du message survolé : réagir, copier, supprimer.
        let mut react_open: Option<u64> = None;
        if let Some((rect, m)) = pinned_msg.or(hovered_msg) {
            let mine = !m.from_identity.is_empty() && m.from_identity == my_identity;
            let can_delete = mine || can_delete_all;
            if !m.text.is_empty() || can_delete || can_react {
                egui::Area::new(egui::Id::new("msg_tools"))
                    .order(egui::Order::Foreground)
                    .pivot(egui::Align2::RIGHT_TOP)
                    .fixed_pos(egui::pos2(rect.right() - 6.0, rect.top() - 6.0))
                    .show(ui.ctx(), |ui| {
                        egui::Frame::new()
                            .fill(p.panel)
                            .stroke(egui::Stroke::new(1.0_f32, p.line))
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(4, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    if can_react {
                                        for q in QUICK_REACTIONS {
                                            if emoji::emoji_button(ui, q, 18.0, tr("Réagir")) {
                                                msg_actions
                                                    .push(Action::React(m.id, q.to_string()));
                                            }
                                        }
                                        if let Some(e) = emoji::picker_button(
                                            ui,
                                            &mut self.extras.react_picker,
                                            &self.settings.recent_emojis,
                                            "🙂",
                                            tr("Ajouter une réaction"),
                                            egui::vec2(26.0, 26.0),
                                        ) {
                                            msg_actions.push(Action::React(m.id, e.to_string()));
                                        }
                                        if self.extras.react_picker.is_open() {
                                            react_open = Some(m.id);
                                        }
                                        ui.separator();
                                    }
                                    if !m.text.is_empty()
                                        && tinted(
                                            ui,
                                            true,
                                            Color32::TRANSPARENT,
                                            egui::Button::new("📋"),
                                        )
                                        .on_hover_text(tr("Copier le texte"))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(m.text.clone());
                                        msg_actions
                                            .push(Action::Toast(tr("Message copié.").into()));
                                    }
                                    if can_delete
                                        && tinted(
                                            ui,
                                            true,
                                            Color32::TRANSPARENT,
                                            egui::Button::new(RichText::new("🗑").color(p.red)),
                                        )
                                        .on_hover_text(if mine {
                                            tr("Supprimer mon message")
                                        } else {
                                            tr("Supprimer ce message (modération)")
                                        })
                                        .clicked()
                                    {
                                        msg_actions.push(Action::DeleteMessage(m.id));
                                    }
                                });
                            });
                    });
            }
        }

        if react_open.is_some() {
            self.extras.react_for = react_open;
        }
        if let Some(to) = switch_to {
            if let Some(v) = &mut self.view {
                v.tab = to;
                match to {
                    ChatTab::Channel => v.channel_unread = 0,
                    ChatTab::Server => v.server_unread = 0,
                    ChatTab::Dm(id) => {
                        if let Some(dm) = v.dms.get_mut(&id) {
                            dm.unread = 0;
                        }
                    }
                }
            }
            self.scroll_to_bottom = true;
        }
        if let Some(id) = close_dm
            && let Some(v) = &mut self.view
        {
            v.dms.remove(&id);
            if v.tab == ChatTab::Dm(id) {
                v.tab = ChatTab::Channel;
            }
        }
        if pick_files
            && let Some(paths) = rfd::FileDialog::new()
                .set_title(tr("Envoyer des fichiers"))
                .pick_files()
        {
            self.send_files(paths);
        }
        if send_now {
            self.send_chat();
        }
        if paste {
            self.paste_clipboard(true);
        }
        if let Some(path) = send_gif {
            self.send_files(vec![path]);
        }
        for a in msg_actions {
            self.apply(a);
        }
        for (act, file) in file_actions {
            match act {
                FileAct::Open => {
                    // Affichage d'une image non encore chargée, ou ouverture.
                    let ready = matches!(self.images.get(&file.id), Some(ImgState::Ready(_)));
                    if file.is_image() && !ready {
                        self.images.remove(&file.id);
                        self.ensure_image(&file);
                    } else {
                        self.open_file(&file);
                    }
                }
                FileAct::Play => self.play_video(&file),
                FileAct::Save => self.save_file(&file),
                FileAct::KeepGif => self.keep_gif(&file),
            }
        }
    }

    fn ui_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            self.capturing_key = false;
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
        egui::Window::new(tr("Réglages"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(size)
            .show(ctx, |ui| {
              ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(170.0);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for (i, label) in [tr("Apparence"), tr("Sons"), tr("Voix et micro"), tr("Partage d'écran"), tr("Tchat et pokes"), tr("Mes appareils")].iter().enumerate() {
                        let text = if tab == i { bold(*label, 14.5) } else { RichText::new(*label).color(pal().dim).size(14.5) };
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
                changed |= update_ui::settings_section(ui, &mut s.check_updates, &mut self.updates);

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
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(tr("Écouter :")).color(pal().dim).small());
                        for (sound, label) in [
                            (Sound::Join, tr("arrivée")),
                            (Sound::Leave, tr("départ")),
                            (Sound::Message, "message"),
                            (Sound::Mute, tr("micro coupé")),
                            (Sound::Friend, "ami"),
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
                if s.mode == TransmitMode::PushToTalk {
                    ui.horizontal(|ui| {
                        if ptt::GLOBAL {
                            ui.label(tr("Touche :"));
                            if self.capturing_key {
                                ui.label(RichText::new(tr("appuyez sur une touche…")).color(pal().accent));
                                if let Some(vk) = ptt::any_down() {
                                    s.ptt_key = vk;
                                    self.capturing_key = false;
                                    changed = true;
                                }
                                ui.ctx().request_repaint_after(Duration::from_millis(30));
                            } else {
                                ui.label(RichText::new(ptt::key_name(s.ptt_key)).strong());
                                if ui.button(tr("Changer…")).clicked() {
                                    self.capturing_key = true;
                                }
                            }
                        } else {
                            ui.label(tr("Touche : F9 (quand la fenêtre est au premier plan)"));
                        }
                    });
                }
                // Chuchoter : la voix ne va qu'à la personne choisie, tant que
                // la touche est tenue (quel que soit le mode de transmission).
                ui.horizontal(|ui| {
                    ui.label(tr("Chuchoter :"));
                    if ptt::GLOBAL {
                        if self.capturing_whisper {
                            ui.label(RichText::new(tr("appuyez sur une touche…")).color(pal().accent));
                            if let Some(vk) = ptt::any_down().filter(|&vk| vk != s.ptt_key || s.mode != TransmitMode::PushToTalk) {
                                s.whisper_key = vk;
                                self.capturing_whisper = false;
                                changed = true;
                            }
                            ui.ctx().request_repaint_after(Duration::from_millis(30));
                        } else {
                            let name = if s.whisper_key == 0 {
                                tr("aucune").to_string()
                            } else {
                                ptt::key_name(s.whisper_key)
                            };
                            ui.label(RichText::new(name).strong());
                            if ui.button(tr("Changer…")).clicked() {
                                self.capturing_whisper = true;
                            }
                            if s.whisper_key != 0 && ui.button(tr("Retirer")).clicked() {
                                s.whisper_key = 0;
                                changed = true;
                            }
                        }
                    } else {
                        ui.label(tr("touche F10 (quand la fenêtre est au premier plan)"));
                    }
                });
                ui.label(
                    RichText::new(tr(
                        "Clic droit sur quelqu'un, « Chuchoter », puis maintenez la touche : \
                         seule cette personne vous entend, même dans un autre canal.",
                    ))
                    .small()
                    .color(pal().dim),
                );
                changed |= ui
                    .add(egui::Slider::new(&mut s.volume, 0.0..=2.0).text(tr("Volume de sortie")))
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
              });
              });
              });
            });
        if theme_changed {
            theme::apply(ctx, &self.settings.theme);
        }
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
            self.ptt_key.store(self.settings.ptt_key, Ordering::Relaxed);
            self.whisper_key
                .store(self.settings.whisper_key, Ordering::Relaxed);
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
            return;
        }
        let mut dialog = std::mem::replace(&mut self.dialog, Dialog::None);
        let mut keep = true;
        let mut leave = false;
        let mut pending_action: Option<Action> = None;
        let mut friend_code: Option<zogmate_client::friendcode::FriendCode> = None;
        let mut copied_code = false;
        let mut icon_error: Option<String> = None;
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
                        ui.add(egui::TextEdit::singleline(key).desired_width(f32::INFINITY));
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
                    } => {
                        ui.heading(if parent.is_some() {
                            tr("Créer un sous-canal")
                        } else {
                            tr("Créer un canal")
                        });
                        ui.label(tr("Nom"));
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(40)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Mot de passe (facultatif)"));
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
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
                        if buttons(ui, tr("Créer"), !name.trim().is_empty(), &mut keep) {
                            self.send(ClientMsg::CreateChannel {
                                name: name.trim().to_string(),
                                parent: *parent,
                                password: Some(password.clone()).filter(|p| !p.is_empty()),
                                permanent: *permanent,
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
                    } => {
                        ui.heading(tr("Modifier le canal"));
                        ui.label(tr("Nom"));
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(40)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Sujet (affiché au survol)"));
                        ui.add(
                            egui::TextEdit::singleline(topic)
                                .char_limit(200)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Mot de passe"));
                        if *protected && !*change_password {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(tr("🔒 Ce canal est protégé.")).color(pal().dim),
                                );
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
                                    .desired_width(f32::INFINITY),
                            );
                            if r.changed() {
                                *change_password = true;
                            }
                        }
                        ui.label(tr("Nombre de places (vide : illimité)"));
                        ui.add(
                            egui::TextEdit::singleline(limit)
                                .char_limit(4)
                                .hint_text(tr("Illimité"))
                                .desired_width(90.0),
                        );
                        limit.retain(|c| c.is_ascii_digit());
                        if buttons(ui, tr("Enregistrer"), !name.trim().is_empty(), &mut keep) {
                            self.send(ClientMsg::EditChannel {
                                channel: *channel,
                                name: name.trim().to_string(),
                                topic: topic.trim().to_string(),
                                password: Some(password.clone()).filter(|p| !p.is_empty()),
                                keep_password: !*change_password,
                                max_clients: limit.parse().ok().filter(|&n: &u32| n > 0),
                            });
                            keep = false;
                        }
                    }
                    Dialog::ChannelPassword { channel, password } => {
                        ui.heading(tr("Canal protégé"));
                        ui.label(tr("Mot de passe du canal"));
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                        if buttons(ui, tr("Entrer"), true, &mut keep) || enter {
                            self.send(ClientMsg::JoinChannel {
                                channel: *channel,
                                password: Some(password.clone()),
                            });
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
                        ui.add(
                            egui::TextEdit::singleline(reason)
                                .char_limit(200)
                                .desired_width(f32::INFINITY),
                        );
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
                        ui.add(
                            egui::TextEdit::singleline(reason)
                                .char_limit(200)
                                .desired_width(f32::INFINITY),
                        );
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
                                ui.add(egui::Label::new(text.as_str()).wrap());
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
                        let r = ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(32)
                                .hint_text(tr("Par exemple : Jeux"))
                                .desired_width(f32::INFINITY),
                        );
                        r.request_focus();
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
                                .desired_width(f32::INFINITY),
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
                                        if ui.button(tr("📋  Copier mon code ami")).clicked() {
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
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Adresse"));
                        ui.add(
                            egui::TextEdit::singleline(address)
                                .char_limit(80)
                                .hint_text(tr("82.64.10.20 ou mon-serveur.fr"))
                                .desired_width(f32::INFINITY),
                        );
                        ui.label(tr("Mot de passe (facultatif)"));
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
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
                    Dialog::ServerSettings(settings, tab) => {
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
                                        Ok(path) => self.cmd(Command::UploadIcon { path }),
                                        Err(e) => icon_error = Some(e),
                                    }
                                }
                            }
                        }
                        if save {
                            let mut wanted = (**settings).clone();
                            wanted.sanitize();
                            self.send(ClientMsg::UpdateSettings(wanted));
                            keep = false;
                        }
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
                        let r = ui.add(
                            egui::TextEdit::singleline(message)
                                .char_limit(100)
                                .hint_text(tr("Petit mot (facultatif) : « Tu viens ? »"))
                                .desired_width(f32::INFINITY),
                        );
                        r.request_focus();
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
                                    && ui
                                        .button(tr("▶  Écouter"))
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
                        if buttons(ui, tr("👉  Poker"), true, &mut keep) || enter {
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
                        if buttons(ui, tr("Se déconnecter"), true, &mut keep) || enter {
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
            self.disconnect();
        } else if keep {
            self.dialog = dialog;
        }
        if let Some(a) = pending_action {
            self.apply(a);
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
                    ChatTab::Channel => format!("# {}", v.channel_name(v.my_channel())),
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
        painter.text(
            c - egui::vec2(0.0, 44.0),
            egui::Align2::CENTER_CENTER,
            "⬇",
            egui::FontId::proportional(44.0),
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
        self.toasts
            .retain(|t| t.at.elapsed() < Duration::from_secs(if t.error { 8 } else { 5 }));
        if self.toasts.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::new("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -60.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for t in &self.toasts {
                    let p = pal();
                    let tint = if t.error { p.red } else { p.accent };
                    egui::Frame::popup(ui.style())
                        .fill(theme::mix(p.panel, tint, 0.22))
                        .stroke(egui::Stroke::new(1.0_f32, theme::mix(p.panel, tint, 0.6)))
                        .corner_radius(10)
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(&t.text).color(p.strong)).wrap());
                        });
                }
            });
        ctx.request_repaint_after(Duration::from_millis(500));
    }
}

// ---------------------------------------------------------------------------
// Arborescence des canaux
// ---------------------------------------------------------------------------

enum Action {
    Join(ChannelId),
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
    SetRole(ClientId, Role),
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
    Whisper(Option<ClientId>),
    SetOpenListen(ChannelId, bool),
    Listen(Option<ChannelId>),
    OpenServer,
}

#[allow(clippy::too_many_arguments)]
fn draw_channels(
    ui: &mut egui::Ui,
    v: &ServerView,
    parent: Option<ChannelId>,
    depth: usize,
    speaking: &HashSet<ClientId>,
    me_talking: bool,
    controls: &Controls,
    friends: &HashSet<String>,
    actions: &mut Vec<Action>,
) {
    if depth > 12 {
        return;
    }
    let p = pal();
    let admin = v.perms.manage_channels;
    let staff = v.my_role() >= Role::Moderator || admin;
    // Qui me chuchote en ce moment.
    let whisperers: HashSet<ClientId> = controls
        .whispers_in
        .lock()
        .map(|w| {
            w.iter()
                .filter(|(_, t)| t.elapsed() < Duration::from_millis(600))
                .map(|(id, _)| *id)
                .collect()
        })
        .unwrap_or_default();
    let my_listen = v.listening.get(&v.me).copied();
    let mut children: Vec<&ChannelInfo> =
        v.channels.values().filter(|c| c.parent == parent).collect();
    children.sort_by_key(|c| (c.position, c.id));
    for (rank, ch) in children.iter().copied().enumerate() {
        let mut members: Vec<&ClientInfo> =
            v.clients.values().filter(|c| c.channel == ch.id).collect();
        members.sort_by_key(|c| c.nickname.to_lowercase());
        let current = v.my_channel() == ch.id;
        let open = v.open_channels.contains(&ch.id);
        let listened = my_listen == Some(ch.id);
        // On peut regarder les partages d'écran de son canal, et du canal ouvert qu'on écoute.
        let can_watch = current || listened;
        let indent = depth as f32 * 14.0;

        // Ligne du canal.
        let width = ui.available_width();
        // Un administrateur peut saisir un canal pour le changer de place.
        let sense = if admin {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::click()
        };
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 30.0), sense);
        let row = rect.with_min_x(rect.left() + indent);
        if admin {
            r.dnd_set_drag_payload(DragChannel(ch.id));
        }
        // Canal glissé au-dessus de celui-ci : le tiers haut le place avant,
        // le tiers bas après, le milieu en fait un sous-canal.
        let zone = |pos: egui::Pos2| {
            let t = (pos.y - rect.top()) / rect.height();
            if t < 0.3 {
                0
            } else if t > 0.7 {
                2
            } else {
                1
            }
        };
        let pointer = ui.ctx().pointer_interact_pos();
        if let (Some(d), Some(pos)) = (r.dnd_hover_payload::<DragChannel>(), pointer)
            && d.0 != ch.id
        {
            let stroke = egui::Stroke::new(2.0_f32, p.accent);
            match zone(pos) {
                0 => ui.painter().hline(row.x_range(), rect.top(), stroke),
                2 => ui.painter().hline(row.x_range(), rect.bottom(), stroke),
                _ => ui
                    .painter()
                    .rect_stroke(row, 8.0, stroke, egui::StrokeKind::Inside),
            };
        }
        if let (Some(d), Some(pos)) = (r.dnd_release_payload::<DragChannel>(), pointer)
            && d.0 != ch.id
        {
            // « Après » ce canal : avant le suivant (autre que celui qu'on déplace).
            let after = children[rank + 1..]
                .iter()
                .map(|c| c.id)
                .find(|&id| id != d.0);
            actions.push(match zone(pos) {
                0 => Action::MoveChannel {
                    channel: d.0,
                    parent,
                    before: Some(ch.id),
                },
                2 => Action::MoveChannel {
                    channel: d.0,
                    parent,
                    before: after,
                },
                _ => Action::MoveChannel {
                    channel: d.0,
                    parent: Some(ch.id),
                    before: None,
                },
            });
        }
        // Le fond est décidé après les membres : un utilisateur glissé au-dessus
        // de n'importe quelle ligne du canal met tout le canal en évidence.
        let bg = ui.painter().add(egui::Shape::Noop);
        let base_fill = if current {
            Some(p.raised)
        } else if r.hovered() {
            Some(theme::mix(p.panel, p.raised, 0.6))
        } else {
            None
        };
        let mut drag_over: Option<ClientId> = r.dnd_hover_payload::<DragUser>().map(|d| d.0);
        let mut dropped: Option<ClientId> = r.dnd_release_payload::<DragUser>().map(|d| d.0);
        let color = if current {
            p.strong
        } else if r.hovered() {
            p.text
        } else {
            p.dim
        };
        let clip = ui.painter().with_clip_rect(row);
        clip.text(
            egui::pos2(row.left() + 10.0, row.center().y),
            egui::Align2::LEFT_CENTER,
            if ch.has_password { "🔒" } else { "🔊" },
            egui::FontId::proportional(12.5),
            if current { p.accent } else { p.dim },
        );
        clip.text(
            egui::pos2(row.left() + 32.0, row.center().y),
            egui::Align2::LEFT_CENTER,
            &ch.name,
            egui::FontId::new(
                14.5,
                if current {
                    egui::FontFamily::Name("bold".into())
                } else {
                    egui::FontFamily::Proportional
                },
            ),
            color,
        );
        let mut right_edge = row.right() - 10.0;
        if let Some(max) = ch.max_clients {
            let r = ui.painter().text(
                egui::pos2(right_edge, row.center().y),
                egui::Align2::RIGHT_CENTER,
                format!("{}/{max}", members.len()),
                egui::FontId::proportional(11.5),
                p.dim,
            );
            right_edge = r.left() - 6.0;
        }
        if open {
            // Écoute ouverte : une oreille, en couleur quand je l'écoute.
            let ear = egui::Rect::from_center_size(
                egui::pos2(right_edge - 8.0, row.center().y),
                egui::Vec2::splat(15.0),
            );
            let tint = if listened {
                Color32::WHITE
            } else {
                Color32::from_white_alpha(150)
            };
            emoji::paint_named(ui, "👂", ear, tint);
        }
        let hint = if current {
            tr("Vous êtes ici").to_string()
        } else if listened {
            tr("Vous écoutez ce canal sans y être (clic droit pour arrêter)").to_string()
        } else if open {
            tr("Écoute ouverte : clic droit, « Écouter ce canal », pour l'entendre sans le rejoindre. Double-cliquez pour rejoindre.").to_string()
        } else {
            tr("Double-cliquez pour rejoindre").to_string()
        };
        let r = r.on_hover_text(if ch.topic.is_empty() {
            hint
        } else {
            format!("{}\n{hint}", ch.topic)
        });
        if r.double_clicked() {
            actions.push(Action::Join(ch.id));
        }
        r.context_menu(|ui| {
            if !current && ui.button(tr("Rejoindre")).clicked() {
                actions.push(Action::Join(ch.id));
                ui.close();
            }
            if v.can_react && open && !current {
                if listened {
                    if ui.button(tr("Arrêter d'écouter")).clicked() {
                        actions.push(Action::Listen(None));
                        ui.close();
                    }
                } else if ui
                    .button(tr("Écouter ce canal"))
                    .on_hover_text(tr("Entendez ce canal (et regardez ses partages d'écran) en restant dans le vôtre. On ne vous y entend pas."))
                    .clicked()
                {
                    actions.push(Action::Listen(Some(ch.id)));
                    ui.close();
                }
            }
            if v.can_react && (admin || (staff && !ch.permanent)) {
                let mut on = open;
                if ui
                    .checkbox(&mut on, tr("Écoute ouverte"))
                    .on_hover_text(tr("Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream)."))
                    .changed()
                {
                    actions.push(Action::SetOpenListen(ch.id, on));
                    ui.close();
                }
            }
            if (admin || (staff && !ch.permanent)) && ui.button(tr("Modifier le canal…")).clicked()
            {
                actions.push(Action::EditChannel(ch.id));
                ui.close();
            }
            if v.perms.create_channels && ui.button(tr("Créer un sous-canal…")).clicked() {
                actions.push(Action::CreateSub(ch.id));
                ui.close();
            }
            if staff && ui.button(tr("Supprimer le canal")).clicked() {
                actions.push(Action::DeleteChannel(ch.id));
                ui.close();
            }
        });

        for c in members {
            let is_me = c.id == v.me;
            let talking = if is_me {
                me_talking
            } else {
                speaking.contains(&c.id)
            };
            // On peut glisser quelqu'un vers un autre canal si on a le droit de
            // le déplacer ; se glisser soi-même revient à rejoindre le canal.
            let movable = is_me || can_move(v, c);
            let sense = if movable {
                egui::Sense::click_and_drag()
            } else {
                egui::Sense::click()
            };
            let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 30.0), sense);
            if movable {
                r.dnd_set_drag_payload(DragUser(c.id));
            }
            if let Some(d) = r.dnd_hover_payload::<DragUser>() {
                drag_over = Some(d.0);
            }
            if let Some(d) = r.dnd_release_payload::<DragUser>() {
                dropped = Some(d.0);
            }
            let row = rect.with_min_x(rect.left() + indent + 18.0);
            if r.hovered() {
                ui.painter()
                    .rect_filled(row, 8.0, theme::mix(p.panel, p.raised, 0.6));
            }
            let center = egui::pos2(row.left() + 16.0, row.center().y);
            ui.painter()
                .circle_filled(center, 11.0, avatar_color(&c.nickname));
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                initials(&c.nickname).chars().take(1).collect::<String>(),
                egui::FontId::new(10.5, egui::FontFamily::Name("bold".into())),
                Color32::WHITE,
            );
            if talking {
                ui.painter()
                    .circle_stroke(center, 12.5, egui::Stroke::new(2.0_f32, p.green));
            }
            // Icônes d'état à droite, puis le nom dans la place restante.
            let mut right = row.right() - 8.0;
            let mut icon = |text: &str, color: Color32| {
                ui.painter().text(
                    egui::pos2(right, row.center().y),
                    egui::Align2::RIGHT_CENTER,
                    text,
                    egui::FontId::proportional(12.0),
                    color,
                );
                right -= 18.0;
            };
            if c.deafened {
                icon("🔕", p.red);
            } else if c.muted {
                icon("🔇", p.red);
            }
            if c.role == Role::Admin {
                icon("★", p.gold);
            } else if c.role == Role::Moderator {
                icon("◆", p.accent);
            }
            if friends.contains(&c.identity) {
                icon("♥", p.red);
            }
            if whisperers.contains(&c.id) || (is_me && controls.whispering.load(Ordering::Relaxed))
            {
                let r = egui::Rect::from_center_size(
                    egui::pos2(right - 7.0, row.center().y),
                    egui::Vec2::splat(15.0),
                );
                emoji::paint_named(ui, "🤫", r, Color32::WHITE);
                right -= 20.0;
            }
            let mut watch_rect = None;
            if c.sharing {
                let w = 46.0;
                let live = egui::Rect::from_min_size(
                    egui::pos2(right - w, row.center().y - 9.0),
                    egui::vec2(w, 18.0),
                );
                let watching = v.watching.contains(&c.id);
                ui.painter()
                    .rect_filled(live, 9.0, if watching { p.green } else { p.red });
                ui.painter().text(
                    live.center(),
                    egui::Align2::CENTER_CENTER,
                    tr("ÉCRAN"),
                    egui::FontId::new(9.5, egui::FontFamily::Name("bold".into())),
                    Color32::WHITE,
                );
                right -= w + 6.0;
                watch_rect = Some(live);
            }
            let name_clip = egui::Rect::from_min_max(
                egui::pos2(row.left() + 34.0, row.top()),
                egui::pos2(right, row.bottom()),
            );
            ui.painter().with_clip_rect(name_clip).text(
                egui::pos2(row.left() + 34.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                &c.nickname,
                egui::FontId::new(
                    14.0,
                    if is_me {
                        egui::FontFamily::Name("bold".into())
                    } else {
                        egui::FontFamily::Proportional
                    },
                ),
                if talking { p.strong } else { p.text },
            );
            let tip = format!(
                "{}#{}{}",
                c.nickname,
                zogmate_proto::tag_of(&c.identity),
                if c.sharing && !is_me {
                    if can_watch {
                        tr("\nCliquez sur ÉCRAN pour regarder son partage")
                    } else {
                        tr("\nRejoignez son canal pour regarder son écran")
                    }
                } else if is_me {
                    tr("\nGlissez-vous sur un canal pour le rejoindre")
                } else if movable {
                    tr("\nDouble-clic : message privé · glissez-le sur un canal pour le déplacer")
                } else {
                    tr("\nDouble-clic : message privé")
                }
            );
            let r = r.on_hover_text(tip);
            if !is_me {
                let on_live = watch_rect
                    .is_some_and(|w| r.interact_pointer_pos().is_some_and(|pos| w.contains(pos)));
                if r.clicked() && on_live && can_watch {
                    actions.push(Action::Watch(c.id));
                } else if r.double_clicked() {
                    actions.push(Action::OpenDm(c.id));
                }
                r.context_menu(|ui| user_menu(ui, v, c, controls, friends, actions));
            }
        }
        // Ceux qui écoutent ce canal depuis le leur.
        let mut listeners: Vec<&ClientInfo> = v
            .listening
            .iter()
            .filter(|(_, l)| **l == ch.id)
            .filter_map(|(id, _)| v.clients.get(id))
            .collect();
        listeners.sort_by_key(|c| c.nickname.to_lowercase());
        for c in listeners {
            let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 22.0), egui::Sense::click());
            let row = rect.with_min_x(rect.left() + indent + 18.0);
            let ear = egui::Rect::from_center_size(
                egui::pos2(row.left() + 16.0, row.center().y),
                egui::Vec2::splat(13.0),
            );
            emoji::paint_named(ui, "👂", ear, Color32::from_white_alpha(170));
            ui.painter().with_clip_rect(row).text(
                egui::pos2(row.left() + 34.0, row.center().y),
                egui::Align2::LEFT_CENTER,
                &c.nickname,
                egui::FontId::proportional(12.5),
                p.dim,
            );
            let r = r.on_hover_text(tf!(
                "{} écoute ce canal depuis « {} »",
                c.nickname,
                v.channel_name(c.channel)
            ));
            if c.id != v.me {
                r.context_menu(|ui| user_menu(ui, v, c, controls, friends, actions));
            }
        }
        // Dépôt d'un utilisateur glissé sur ce canal.
        let elsewhere = |id: ClientId| v.clients.get(&id).is_some_and(|c| c.channel != ch.id);
        if drag_over.is_some_and(elsewhere) {
            ui.painter().set(
                bg,
                egui::Shape::Rect(egui::epaint::RectShape::new(
                    row,
                    8.0,
                    theme::mix(p.panel, p.accent, 0.28),
                    egui::Stroke::new(1.5_f32, p.accent),
                    egui::StrokeKind::Inside,
                )),
            );
        } else if let Some(fill) = base_fill {
            ui.painter()
                .set(bg, egui::Shape::rect_filled(row, 8.0, fill));
        }
        if let Some(id) = dropped.filter(|id| elsewhere(*id)) {
            actions.push(if id == v.me {
                Action::Join(ch.id)
            } else {
                Action::Move(id, ch.id)
            });
        }
        draw_channels(
            ui,
            v,
            Some(ch.id),
            depth + 1,
            speaking,
            me_talking,
            controls,
            friends,
            actions,
        );
    }
}

// ---------------------------------------------------------------------------
// Petits composants
// ---------------------------------------------------------------------------

/// Types que l'on accepte d'ouvrir directement avec l'application par
/// défaut. Tout le reste (exécutables, scripts, archives…) doit être
/// enregistré explicitement : on n'exécute jamais un fichier reçu.
fn safe_to_open(f: &FileInfo) -> bool {
    f.mime.starts_with("image/")
        || f.mime.starts_with("video/")
        || f.mime.starts_with("audio/")
        || f.mime == "application/pdf"
        || f.mime == "text/plain"
}

enum FileAct {
    Open,
    /// Lire la vidéo sur place.
    Play,
    Save,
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
    if f.is_image() {
        match images.get(&f.id) {
            Some(ImgState::Ready(bytes)) => {
                // L'extension dans l'adresse fait jouer les GIF et WebP animés.
                let ext = match f.mime.as_str() {
                    "image/gif" => ".gif",
                    "image/webp" => ".webp",
                    _ => "",
                };
                // Taille fixe : par défaut, egui réduit l'image à la hauteur encore
                // libre sous les messages, jusqu'à la faire disparaître.
                let size = egui::vec2(ui.available_width().min(420.0), max_height);
                let img = egui::Image::from_bytes(format!("bytes://{}{ext}", f.id), bytes.clone())
                    .fit_to_exact_size(size)
                    .corner_radius(6)
                    .sense(egui::Sense::click());
                let r = ui
                    .add(img)
                    .on_hover_text(tf!("{} (cliquer pour ouvrir)", f.name));
                if r.clicked() {
                    actions.push((FileAct::Open, f.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button(tr("Enregistrer sous…")).clicked() {
                        actions.push((FileAct::Save, f.clone()));
                        ui.close();
                    }
                    if f.mime == "image/gif" && ui.button(tr("★  Ajouter à mes GIF")).clicked() {
                        actions.push((FileAct::KeepGif, f.clone()));
                        ui.close();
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
        "🖼"
    } else if video {
        "🎞"
    } else if audio {
        "🎵"
    } else {
        "📄"
    };
    if video
        && let Some(v) = playing
        && v.file_id == f.id
    {
        if v.ui(ui) {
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
        ui.painter().text(
            c + egui::vec2(2.0, 0.0),
            egui::Align2::CENTER_CENTER,
            "▶",
            egui::FontId::proportional(22.0),
            Color32::WHITE,
        );
        ui.painter().with_clip_rect(rect.shrink(8.0)).text(
            rect.left_bottom() + egui::vec2(12.0, -10.0),
            egui::Align2::LEFT_BOTTOM,
            format!("{}  ·  {}", f.name, fmt_size(f.size)),
            egui::FontId::proportional(12.0),
            Color32::from_gray(210),
        );
        let r = r.on_hover_text(tr("Lire la vidéo (clic droit pour l'enregistrer)"));
        if r.clicked() {
            actions.push((FileAct::Play, f.clone()));
        }
        r.context_menu(|ui| {
            if ui.button(tr("Ouvrir avec le lecteur du système")).clicked() {
                actions.push((FileAct::Open, f.clone()));
                ui.close();
            }
            if ui.button(tr("Enregistrer sous…")).clicked() {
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
                ui.label(RichText::new(icon).size(22.0));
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
                        tr("▶  Écouter")
                    } else {
                        tr("Ouvrir")
                    };
                    if tinted(ui, true, p.hover, egui::Button::new(label)).clicked() {
                        actions.push((FileAct::Open, f.clone()));
                    }
                }
                if tinted(ui, true, p.hover, egui::Button::new(tr("⬇  Enregistrer"))).clicked() {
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

/// Sujet du canal courant (rien pour une conversation privée).
fn selected_topic(v: &ServerView) -> Option<String> {
    if v.tab != ChatTab::Channel {
        return None;
    }
    v.channels.get(&v.my_channel()).map(|c| c.topic.clone())
}

// ---------------------------------------------------------------------------
// Composants de l'interface
// ---------------------------------------------------------------------------

/// Une ou deux initiales pour les icônes de serveur et les avatars.
/// Fichier du cache où est rangée l'image d'un serveur.
fn icon_path(id: &str) -> PathBuf {
    zogmate_client::net::config_dir().join("icones").join(id)
}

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

/// Pastille colorée avec les initiales. `square` : coins arrondis (serveur).
fn avatar(ui: &mut egui::Ui, name: &str, size: f32, square: bool) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let radius = if square { size * 0.28 } else { size / 2.0 };
    ui.painter().rect_filled(rect, radius, avatar_color(name));
    let text = if square {
        initials(name)
    } else {
        initials(name).chars().take(1).collect()
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::new(size * 0.42, egui::FontFamily::Name("bold".into())),
        Color32::WHITE,
    );
    r
}

/// Bouton rond à icône. `active` : couleur de fond quand l'état est enclenché.
fn round_button(
    ui: &mut egui::Ui,
    icon: &str,
    tip: &str,
    active: Option<Color32>,
) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::click());
    let down = r.is_pointer_button_down_on();
    let fill = match active {
        Some(c) if r.hovered() => c,
        Some(c) => theme::mix(p.raised, c, 0.75),
        None if down => theme::mix(p.hover, p.accent, 0.35),
        None if r.hovered() => theme::mix(p.hover, p.strong, 0.10),
        None => p.raised,
    };
    ui.painter().circle_filled(rect.center(), 18.0, fill);
    if r.hovered() {
        ui.painter().circle_stroke(
            rect.center(),
            17.5,
            egui::Stroke::new(1.0_f32, theme::mix(fill, p.strong, 0.30)),
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(16.0),
        if active.is_some() {
            Color32::WHITE
        } else {
            p.text
        },
    );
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

/// Repère blanc sur le bord de la bande des serveurs (serveur actif ou survolé).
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
            rail_badge(ui, rect.center() + egui::vec2(16.0, 16.0), "⌂", color);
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
            emoji::paint_named(
                ui,
                "📂",
                egui::Rect::from_center_size(square.center(), egui::Vec2::splat(side)),
                Color32::WHITE,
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
    let color = if dim {
        theme::mix(avatar_color(name), p.panel, 0.55)
    } else {
        avatar_color(name)
    };
    ui.painter().circle_filled(center, 15.0, color);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        initials(name).chars().take(1).collect::<String>(),
        egui::FontId::new(13.0, egui::FontFamily::Name("bold".into())),
        Color32::WHITE,
    );
    if let Some(on) = online {
        let dot = center + egui::vec2(11.0, 11.0);
        ui.painter()
            .circle_filled(dot, 6.0, if r.hovered() { p.raised } else { p.panel });
        ui.painter()
            .circle_filled(dot, 4.0, if on { p.green } else { p.dim });
    }
    let clip = ui
        .painter()
        .with_clip_rect(rect.shrink2(egui::vec2(4.0, 0.0)));
    let title = if friend {
        tf!("{} ★", name)
    } else {
        name.to_string()
    };
    clip.text(
        egui::pos2(rect.left() + 46.0, rect.center().y - 8.0),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(14.0),
        if dim { p.dim } else { p.text },
    );
    clip.text(
        egui::pos2(rect.left() + 46.0, rect.center().y + 9.0),
        egui::Align2::LEFT_CENTER,
        sub,
        egui::FontId::proportional(11.5),
        p.dim,
    );
    r
}

/// Canal en cours de glisser-déposer (pour le changer de place).
#[derive(Clone, Copy)]
struct DragChannel(ChannelId);

/// Étiquette qui suit le pointeur pendant qu'on déplace un canal.
fn channel_ghost(ctx: &egui::Context, v: &ServerView) {
    let Some(d) = egui::DragAndDrop::payload::<DragChannel>(ctx) else {
        return;
    };
    let (Some(pos), Some(c)) = (ctx.pointer_interact_pos(), v.channels.get(&d.0)) else {
        return;
    };
    let p = pal();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("drag_channel"),
    ));
    let font = egui::FontId::new(13.5, egui::FontFamily::Name("bold".into()));
    let galley = painter.layout_no_wrap(format!("🔊  {}", c.name), font, p.strong);
    let rect = egui::Rect::from_min_size(
        pos + egui::vec2(14.0, 10.0),
        galley.size() + egui::vec2(24.0, 12.0),
    );
    painter.rect(
        rect,
        8.0,
        p.raised,
        egui::Stroke::new(1.5_f32, p.accent),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + egui::vec2(12.0, 6.0), galley, p.strong);
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
}

/// Utilisateur en cours de glisser-déposer vers un canal.
#[derive(Clone, Copy)]
struct DragUser(ClientId);

/// Ai-je le droit de déplacer cette personne (modérateur ou plus, et rang supérieur) ?
fn can_move(v: &ServerView, c: &ClientInfo) -> bool {
    v.perms.move_users && v.overcomes(v.perms.move_power, c.role)
}

fn can_kick(v: &ServerView, c: &ClientInfo) -> bool {
    v.perms.kick && v.overcomes(v.perms.kick_power, c.role)
}

fn can_ban(v: &ServerView, c: &ClientInfo) -> bool {
    v.perms.ban && v.overcomes(v.perms.ban_power, c.role)
}

/// Étiquette qui suit le curseur pendant qu'on glisse un utilisateur.
fn drag_ghost(ctx: &egui::Context, v: &ServerView) {
    let Some(d) = egui::DragAndDrop::payload::<DragUser>(ctx) else {
        return;
    };
    let (Some(pos), Some(c)) = (ctx.pointer_interact_pos(), v.clients.get(&d.0)) else {
        return;
    };
    let p = pal();
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("drag_user"),
    ));
    let font = egui::FontId::new(13.5, egui::FontFamily::Name("bold".into()));
    let galley = painter.layout_no_wrap(c.nickname.clone(), font, p.strong);
    let rect = egui::Rect::from_min_size(
        pos + egui::vec2(14.0, 10.0),
        egui::vec2(galley.size().x + 46.0, 30.0),
    );
    painter.rect(
        rect,
        15.0,
        p.raised,
        egui::Stroke::new(1.5_f32, p.accent),
        egui::StrokeKind::Inside,
    );
    let center = egui::pos2(rect.left() + 16.0, rect.center().y);
    painter.circle_filled(center, 10.0, avatar_color(&c.nickname));
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initials(&c.nickname).chars().take(1).collect::<String>(),
        egui::FontId::new(10.0, egui::FontFamily::Name("bold".into())),
        Color32::WHITE,
    );
    painter.galley(
        egui::pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.strong,
    );
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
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
    let current = c.channel == v.my_channel();
    ui.label(bold(c.nickname.as_str(), 14.5));
    ui.label(
        RichText::new(format!("#{}", zogmate_proto::tag_of(&c.identity)))
            .small()
            .color(p.dim),
    );
    ui.separator();
    if ui.button(tr("✉  Message privé")).clicked() {
        actions.push(Action::OpenDm(c.id));
        ui.close();
    }
    let listened = v.listening.get(&v.me) == Some(&c.channel);
    if c.sharing && (current || listened) && ui.button(tr("🖥  Regarder son écran")).clicked() {
        actions.push(Action::Watch(c.id));
        ui.close();
    }
    if v.can_react {
        if v.whisper_to == Some(c.id) {
            if ui.button(tr("Ne plus chuchoter")).clicked() {
                actions.push(Action::Whisper(None));
                ui.close();
            }
        } else if ui
            .button(tr("Chuchoter"))
            .on_hover_text(tr(
                "Maintenez votre touche « Chuchoter » : seule cette personne vous entend.",
            ))
            .clicked()
        {
            actions.push(Action::Whisper(Some(c.id)));
            ui.close();
        }
    }
    if v.perms.poke
        && ui
            .button(tr("👉  Poke"))
            .on_hover_text(tr("Attire son attention : un son, et sa fenêtre tremble"))
            .clicked()
    {
        actions.push(Action::AskPoke(c.id));
        ui.close();
    }
    if friends.contains(&c.identity) {
        if ui.button(tr("Retirer des amis")).clicked() {
            actions.push(Action::RemoveFriend(c.identity.clone()));
            ui.close();
        }
    } else if v.sent_requests.contains(&c.id) {
        ui.add_enabled(false, egui::Button::new(tr("Demande d'ami envoyée")));
    } else if ui.button(tr("★  Ajouter en ami")).clicked() {
        actions.push(Action::AddFriend(c.id));
        ui.close();
    }
    if let Ok(mut vols) = controls.user_volume.lock() {
        let mut vol = vols.get(&c.id).copied().unwrap_or(1.0);
        let slider = egui::Slider::new(&mut vol, 0.0..=2.0).text(tr("Volume"));
        if ui.add(slider).changed() {
            vols.insert(c.id, vol);
        }
    }
    if can_move(v, c) || can_kick(v, c) || can_ban(v, c) {
        ui.separator();
    }
    if can_move(v, c) {
        ui.menu_button(tr("Déplacer vers"), |ui| {
            for target in v.channels.values().filter(|t| t.id != c.channel) {
                if ui.button(&target.name).clicked() {
                    actions.push(Action::Move(c.id, target.id));
                    ui.close();
                }
            }
        });
    }
    if can_kick(v, c) && ui.button(tr("Expulser…")).clicked() {
        actions.push(Action::Kick(c.id));
        ui.close();
    }
    if can_ban(v, c) && ui.button(tr("Bannir…")).clicked() {
        actions.push(Action::Ban(c.id));
        ui.close();
    }
    if my_role == Role::Admin {
        ui.menu_button(tr("Rôle"), |ui| {
            for role in [Role::Member, Role::Moderator, Role::Admin] {
                if ui.radio(c.role == role, v.role_name(role)).clicked() {
                    actions.push(Action::SetRole(c.id, role));
                    ui.close();
                }
            }
        });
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
        egui_extras::install_image_loaders(&ctx);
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
            .map(|f| (f.id.clone(), ImgState::Ready(bytes.clone())))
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

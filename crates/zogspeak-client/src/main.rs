//! Client ZOGSPEAK : interface graphique.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[path = "gui/ptt.rs"]
mod ptt;
#[path = "gui/settings.rs"]
mod settings;
#[path = "gui/theme.rs"]
mod theme;

use eframe::egui::{self, Color32, RichText};
use settings::Settings;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use theme::{bold, pal};
use zogspeak_client::audio::{self, AudioOptions, Controls, TransmitMode};
use zogspeak_client::net;
use zogspeak_client::screen::ShareOptions;
use zogspeak_client::session::{Command, ConnectParams, Event, Session};
use zogspeak_client::sounds::Sound;
use zogspeak_proto::{
    BanInfo, ChannelId, ChannelInfo, ChatMessage, ChatTarget, ClientId, ClientInfo, ClientMsg,
    FileInfo, Permissions, Role, ServerMsg,
};

/// Taille maximale des images affichées automatiquement dans le chat.
const AUTO_IMAGE_MAX: u64 = 20 * 1024 * 1024;

fn main() -> eframe::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    // Lien d'invitation : zogspeak://hôte:port
    let invite = std::env::args()
        .nth(1)
        .map(|a| {
            a.trim_start_matches("zogspeak://")
                .trim_end_matches('/')
                .to_string()
        })
        .filter(|a| !a.is_empty() && !a.starts_with('-'));

    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png")).ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("ZOGSPEAK")
        .with_inner_size([1180.0, 720.0])
        .with_min_inner_size([760.0, 460.0])
        .with_drag_and_drop(true);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "ZOGSPEAK",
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
    /// Messages envoyés à tout le serveur (onglet « Tout le serveur »).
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
    PrivilegeKey(String),
    CreateChannel {
        parent: Option<ChannelId>,
        name: String,
        password: String,
        permanent: bool,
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
    logo: egui::TextureHandle,
    ptt_button: bool,
    scroll_to_bottom: bool,
    /// Lancé depuis un lien d'invitation : connexion directe.
    auto_connect: bool,
    /// Identité de cet ordinateur (d'où vient le tag `pseudo#TAG`).
    my_identity: String,
    people_tab: PeopleTab,
    confirm_leave: bool,
    /// La fenêtre est au premier plan.
    focused: bool,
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

        let settings = Settings::load();
        theme::apply(ctx, &settings.theme);
        let controls = Controls::new(settings.mode, settings.vad_db, settings.volume);
        controls.set_sfx_volume(if settings.sounds {
            settings.sound_volume
        } else {
            0.0
        });
        let my_identity = net::load_or_create_identity(&net::config_dir())
            .map(|(cert, _)| zogspeak_proto::identity_of(&cert))
            .unwrap_or_default();
        let ptt_key = Arc::new(AtomicU32::new(settings.ptt_key));
        if ptt::GLOBAL {
            // Surveille la touche même quand la fenêtre est en arrière-plan.
            let (controls, key) = (controls.clone(), ptt_key.clone());
            std::thread::spawn(move || {
                loop {
                    controls
                        .ptt_down
                        .store(ptt::is_down(key.load(Ordering::Relaxed)), Ordering::Relaxed);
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
            logo,
            ptt_button: false,
            scroll_to_bottom: false,
            auto_connect,
            my_identity,
            people_tab: PeopleTab::Members,
            confirm_leave: false,
            focused: true,
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toasts.push(Toast {
            text: text.into(),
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
            self.connect_error = Some("Indiquez l'adresse du serveur.".into());
            return;
        }
        if nick.is_empty() {
            self.connect_error = Some("Choisissez un pseudo.".into());
            return;
        }
        self.settings.save();
        self.connect_error = None;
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
                test_tone: std::env::var_os("ZOGSPEAK_TEST_TONE").is_some(),
                null_output: std::env::var_os("ZOGSPEAK_NO_PLAYBACK").is_some(),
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
        self.dialog = Dialog::None;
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
                    self.toast("Nouveau serveur : son identité a été enregistrée.", false);
                }
            }
            Event::Server(msg) => self.handle_server(msg),
            Event::AudioError(e) => self.toast(format!("Audio indisponible : {e}"), true),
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
                    Some(Purpose::Open) => {
                        if let Err(e) = open::that(&path) {
                            self.toast(format!("Impossible d'ouvrir {} : {e}", file.name), true);
                        }
                    }
                    Some(Purpose::Save) | None => {
                        self.toast(format!("« {} » enregistré.", file.name), false)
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
                    format!("Transfert de « {name} » impossible : {error}"),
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
                if let Some(e) = error {
                    self.toast(format!("Partage d'écran arrêté : {e}"), true);
                }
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
                        format!("Déconnecté : {reason}")
                    } else {
                        capitalize(&reason)
                    });
                }
            }
        }
    }

    fn handle_server(&mut self, msg: ServerMsg) {
        if let ServerMsg::Welcome {
            your_id,
            server_name,
            motd,
            rules,
            channels,
            clients,
            permissions,
            web_port,
            ..
        } = msg
        {
            self.connecting = false;
            let fingerprint = std::mem::take(&mut self.pending_fingerprint);
            let pw = Some(self.form_password.clone()).filter(|p| !p.is_empty());
            let address = self.form_server.trim().to_string();
            self.settings.remember_server(&address, &server_name, pw);
            self.settings.save();
            if !rules.is_empty() {
                let hash = zogspeak_proto::identity_of(rules.as_bytes());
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
            };
            if !view.motd.is_empty() {
                view.channel_log.push(Line::Info(view.motd.clone()));
            }
            let present: Vec<ClientInfo> = view.clients.values().cloned().collect();
            self.view = Some(view);
            self.people_tab = PeopleTab::Members;
            for c in &present {
                self.note_friend(c, false);
            }
            self.controls.play(Sound::Connected);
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
        let controls = &self.controls;
        let presence = self.settings.sound_presence;
        let messages = self.settings.sound_messages;
        let focused = self.focused;
        let friends = &self.settings.friends;
        match msg {
            ServerMsg::Welcome { .. } | ServerMsg::Pong { .. } => {}
            ServerMsg::Rejected { reason } => toast = Some((reason, true)),
            ServerMsg::ChannelCreated(c) => {
                v.channels.insert(c.id, c);
            }
            ServerMsg::ChannelDeleted { id } => {
                v.channels.remove(&id);
            }
            ServerMsg::ClientJoined(c) => {
                if friends.iter().any(|f| f.identity == c.identity) {
                    controls.play(Sound::Friend);
                    toast = Some((format!("{} vient de se connecter.", c.nickname), false));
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
                if let Some(c) = v.clients.remove(&id) {
                    if c.channel == v.my_channel() {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.channel_log
                            .push(Line::Info(format!("{} est parti ({reason})", c.nickname)));
                    }
                    if let Some(dm) = v.dms.get_mut(&id) {
                        dm.lines
                            .push(Line::Info(format!("{} s'est déconnecté", c.nickname)));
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
                            .push(Line::Info(format!("{name} a rejoint le canal")));
                    } else if old == mine {
                        if presence {
                            controls.play(Sound::Leave);
                        }
                        v.channel_log
                            .push(Line::Info(format!("{name} a quitté le canal")));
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
                    v.channel_log.push(Line::Info(format!(
                        "{} partage son écran : cliquez sur « ÉCRAN » à côté de son nom pour regarder",
                        c.nickname
                    )));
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
            ServerMsg::Error { message } => toast = Some((capitalize(&message), true)),
            ServerMsg::FriendRequest { from } => {
                if let Some(c) = v.clients.get(&from) {
                    if friends.iter().any(|f| f.identity == c.identity) {
                        // Déjà ami de notre côté : on confirme sans redemander.
                        answer = Some(from);
                    } else if !v.friend_requests.contains(&from) {
                        v.friend_requests.push(from);
                        controls.play(Sound::Friend);
                        toast = Some((
                            format!(
                                "{}#{} veut vous ajouter en ami : répondez dans l'onglet « Amis ».",
                                c.nickname,
                                zogspeak_proto::tag_of(&c.identity)
                            ),
                            false,
                        ));
                    }
                }
            }
            ServerMsg::FriendAnswer { from, accept } => {
                // On ignore les réponses à des demandes qu'on n'a pas envoyées.
                if v.sent_requests.remove(&from)
                    && let Some(c) = v.clients.get(&from)
                {
                    if accept {
                        controls.play(Sound::Friend);
                        toast = Some((
                            format!("{} a accepté votre demande d'ami.", c.nickname),
                            false,
                        ));
                        new_friend = Some(c.clone());
                    } else {
                        toast = Some((
                            format!("{} a refusé votre demande d'ami.", c.nickname),
                            false,
                        ));
                    }
                }
            }
        }
        if let Some(c) = seen {
            self.note_friend(&c, false);
        }
        if let Some(c) = new_friend {
            self.note_friend(&c, true);
        }
        if let Some(client) = answer {
            self.send(ClientMsg::FriendAnswer {
                client,
                accept: true,
            });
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

    /// Met à jour (ou ajoute) un ami vu sur le serveur courant.
    fn note_friend(&mut self, c: &ClientInfo, add: bool) {
        let Some(v) = &self.view else { return };
        if c.id == v.me {
            return;
        }
        let (address, server) = (v.address.clone(), v.name.clone());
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
                f.last_server = address;
                f.last_server_name = server;
                f.last_seen = now;
            }
            None if add => self.settings.friends.push(settings::Friend {
                identity: c.identity.clone(),
                name: c.nickname.clone(),
                last_server: address,
                last_server_name: server,
                last_seen: now,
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
        if self.images.contains_key(&file.id) || !zogspeak_proto::valid_file_id(&file.id) {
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
        if !zogspeak_proto::valid_file_id(&file.id) {
            return;
        }
        let path = Self::cache_path(file);
        if path.exists() {
            if let Err(e) = open::that(&path) {
                self.toast(format!("Impossible d'ouvrir le fichier : {e}"), true);
            }
            return;
        }
        self.downloads.insert(path.clone(), Purpose::Open);
        self.cmd(Command::Download {
            file: file.clone(),
            dest: path,
        });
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
            self.toast("L'envoi de fichiers est désactivé sur ce serveur.", true);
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
                    format!(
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if std::mem::take(&mut self.auto_connect) {
            self.connect(ctx);
        }
        self.poll_events();

        // Appuyer pour parler : touche globale sous Windows, sinon F9 ou le
        // bouton quand la fenêtre est au premier plan.
        if !ptt::GLOBAL {
            let key = ctx.input(|i| i.key_down(egui::Key::F9));
            self.controls
                .ptt_down
                .store(key || self.ptt_button, Ordering::Relaxed);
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
        if !dropped.is_empty() && self.view.is_some() {
            self.send_files(dropped);
        }

        self.focused = ctx.input(|i| i.focused);
        if std::mem::take(&mut self.confirm_leave) && self.view.is_some() {
            self.dialog = Dialog::ConfirmLeave;
        }
        self.ui_rail(ctx);
        if self.view.is_some() {
            self.ui_main(ctx);
            // Voyants de parole : rafraîchissement régulier.
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            self.ui_people(ctx);
            self.ui_home(ctx);
        }
        self.ui_settings(ctx);
        self.ui_dialog(ctx);
        self.ui_toasts(ctx);
        self.ui_drop_overlay(ctx);
    }
}

impl App {
    /// Bande de gauche : accueil, serveurs favoris, réglages.
    fn ui_rail(&mut self, ctx: &egui::Context) {
        let p = pal();
        let current = self.view.as_ref().map(|v| v.address.clone());
        let on_home = self.view.is_none();
        let mut go: Option<usize> = None;
        let mut go_home = false;
        let mut edit: Option<usize> = None;
        let mut unfav: Option<usize> = None;
        let mut add = false;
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
                    if on_home {
                        rail_marker(ui, rect, 28.0);
                    } else if r.hovered() {
                        rail_marker(ui, rect, 14.0);
                    }
                    egui::Image::new((self.logo.id(), egui::vec2(44.0, 44.0))).paint_at(
                        ui,
                        egui::Rect::from_center_size(center, egui::vec2(44.0, 44.0)),
                    );
                    if r.on_hover_text("Accueil : serveurs et amis").clicked() {
                        go_home = true;
                    }
                    let (line, _) =
                        ui.allocate_exact_size(egui::vec2(30.0, 2.0), egui::Sense::hover());
                    ui.painter().rect_filled(line, 1.0, p.line);

                    egui::ScrollArea::vertical()
                        .max_height((ui.available_height() - 60.0).max(40.0))
                        .show(ui, |ui| {
                            for (i, b) in self.settings.servers.iter().enumerate() {
                                if !b.favorite {
                                    continue;
                                }
                                let active = current.as_deref() == Some(b.address.as_str());
                                let label = if b.name.is_empty() {
                                    &b.address
                                } else {
                                    &b.name
                                };
                                let (rect, r) = ui.allocate_exact_size(
                                    egui::vec2(66.0, 46.0),
                                    egui::Sense::click(),
                                );
                                if active {
                                    rail_marker(ui, rect, 28.0);
                                } else if r.hovered() {
                                    rail_marker(ui, rect, 14.0);
                                }
                                let fill = if active || r.hovered() {
                                    name_color(label)
                                } else {
                                    theme::mix(p.raised, name_color(label), 0.35)
                                };
                                // Carré arrondi quand actif, rond sinon (comme une icône de serveur).
                                let radius = if active || r.hovered() { 14 } else { 22 };
                                ui.painter().rect_filled(
                                    egui::Rect::from_center_size(
                                        rect.center(),
                                        egui::vec2(44.0, 44.0),
                                    ),
                                    radius,
                                    fill,
                                );
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    initials(label),
                                    egui::FontId::new(15.0, egui::FontFamily::Name("bold".into())),
                                    Color32::WHITE,
                                );
                                let r = r.on_hover_text(format!("{label}\n{}", b.address));
                                if r.clicked() && !active {
                                    go = Some(i);
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Modifier…").clicked() {
                                        edit = Some(i);
                                        ui.close();
                                    }
                                    if ui.button("Retirer des favoris").clicked() {
                                        unfav = Some(i);
                                        ui.close();
                                    }
                                });
                            }
                            let (rect, r) = ui
                                .allocate_exact_size(egui::vec2(66.0, 46.0), egui::Sense::click());
                            let fill = if r.hovered() { p.green } else { p.raised };
                            ui.painter().circle_filled(rect.center(), 22.0, fill);
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "+",
                                egui::FontId::proportional(24.0),
                                if r.hovered() { Color32::WHITE } else { p.green },
                            );
                            if r.on_hover_text("Ajouter un serveur aux favoris").clicked() {
                                add = true;
                            }
                        });
                });
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                    if round_button(ui, "⚙", "Réglages", None).clicked() {
                        self.settings_open = true;
                    }
                });
            });
        if go_home && self.view.is_some() {
            self.confirm_leave = true;
        }
        if let Some(i) = go {
            let b = self.settings.servers[i].clone();
            self.disconnect();
            self.form_server = b.address;
            self.form_password = b.password.unwrap_or_default();
            self.connect(ctx);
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
        if let Some(i) = unfav {
            let b = self.settings.servers[i].clone();
            self.settings.set_favorite(&b.address, &b.name, false);
            self.settings.save();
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
                            ui.horizontal(|ui| {
                                ui.image((self.logo.id(), egui::vec2(56.0, 56.0)));
                                ui.vertical(|ui| {
                                    ui.add_space(4.0);
                                    ui.label(bold("ZOGSPEAK", 26.0));
                                    ui.label(
                                        RichText::new("Chat vocal léger, libre et sans compte")
                                            .color(p.dim),
                                    );
                                });
                            });
                            ui.add_space(14.0);

                            card(ui, |ui| {
                                ui.label(bold("Rejoindre un serveur", 16.0));
                                ui.add_space(2.0);
                                let enabled = !self.connecting;
                                ui.add_enabled_ui(enabled, |ui| {
                                    let col = (ui.available_width() - 16.0) / 3.0;
                                    let mut lost = false;
                                    ui.horizontal(|ui| {
                                        for (label, value, hint, pw) in [
                                            ("Adresse du serveur", &mut self.form_server, "82.64.10.20 ou mon-serveur.fr", false),
                                            ("Pseudo", &mut self.settings.nickname, "", false),
                                            ("Mot de passe (si demandé)", &mut self.form_password, "", true),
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
                                        let label = if self.connecting { "Connexion…" } else { "Se connecter" };
                                        let button = egui::Button::new(
                                            RichText::new(label).color(Color32::WHITE).size(15.0),
                                        )
                                        .min_size(egui::vec2(170.0, 36.0));
                                        if tinted(ui, true, p.accent, button).clicked() {
                                            do_connect = true;
                                        }
                                        if server_exe().is_some()
                                            && ui
                                                .add(
                                                    egui::Button::new("🖧  Héberger un serveur sur ce PC")
                                                        .min_size(egui::vec2(0.0, 36.0)),
                                                )
                                                .on_hover_text(
                                                    "Lance un serveur ZOGSPEAK sur ce PC et s'y connecte. \
                                                     Le port est ouvert automatiquement sur la box.",
                                                )
                                                .clicked()
                                        {
                                            self.host_server();
                                            do_connect = self.connect_error.is_none();
                                        }
                                    });
                                });
                                if self.connecting {
                                    ui.horizontal(|ui| {
                                        ui.spinner();
                                        if ui.button("Annuler").clicked() {
                                            self.disconnect();
                                        }
                                    });
                                }
                                if let Some(err) = self.connect_error.clone() {
                                    ui.add(egui::Label::new(RichText::new(&err).color(p.red)).wrap());
                                    if err.contains(net::IDENTITY_CHANGED)
                                        && ui
                                            .button("Faire confiance à la nouvelle identité")
                                            .on_hover_text(
                                                "Uniquement si vous savez que le serveur a été réinstallé",
                                            )
                                            .clicked()
                                    {
                                        net::forget_server(&net::config_dir(), &self.form_server);
                                        do_connect = true;
                                    }
                                }
                            });

                            ui.add_space(16.0);
                            ui.label(bold("Favoris", 16.0));
                            let favs: Vec<usize> = (0..self.settings.servers.len())
                                .filter(|i| self.settings.servers[*i].favorite)
                                .collect();
                            if favs.is_empty() {
                                ui.label(
                                    RichText::new(
                                        "Aucun favori pour l'instant. Cliquez sur l'étoile d'un serveur \
                                         récent, ou sur le « + » de la barre de gauche.",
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
                                                        RichText::new("Rejoindre").color(Color32::WHITE),
                                                    );
                                                    if tinted(ui, !self.connecting, p.accent, b1).clicked() {
                                                        join = Some(i);
                                                    }
                                                    if ui.button("Modifier").clicked() {
                                                        edit = Some(i);
                                                    }
                                                    if ui
                                                        .button(RichText::new("★").color(p.gold))
                                                        .on_hover_text("Retirer des favoris")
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
                                ui.label(bold("Récents", 16.0));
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
                                                        if ui.button("✖").on_hover_text("Oublier ce serveur").clicked() {
                                                            forget = Some(i);
                                                        }
                                                        if ui
                                                            .button("☆")
                                                            .on_hover_text("Ajouter aux favoris")
                                                            .clicked()
                                                        {
                                                            toggle_fav = Some(i);
                                                        }
                                                        if ui
                                                            .add_enabled(!self.connecting, egui::Button::new("Rejoindre"))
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

    fn host_server(&mut self) {
        let Some(exe) = server_exe() else { return };
        match std::process::Command::new(&exe).spawn() {
            Ok(_) => {
                // Laisse au serveur le temps d'ouvrir son port.
                std::thread::sleep(Duration::from_millis(1200));
                self.form_server = "127.0.0.1".into();
                self.form_password.clear();
                self.connect_error = None;
                self.toast(
                    "Serveur lancé dans une nouvelle fenêtre : elle affiche l'adresse à donner \
                     à vos amis et la clé administrateur.",
                    false,
                );
            }
            Err(e) => {
                self.connect_error = Some(format!("Impossible de lancer le serveur : {e}"));
            }
        }
    }

    fn ui_main(&mut self, ctx: &egui::Context) {
        self.ui_tree(ctx);
        if self.settings.show_people {
            self.ui_people(ctx);
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(pal().chat)
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                self.ui_screens(ui);
                self.ui_chat(ui);
            });
    }

    fn server_menu(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        let staff = v.my_role() >= Role::Moderator;
        let can_create = v.perms.create_channels;
        let address = v.address.clone();
        let name = v.name.clone();
        let web_port = v.web_port;
        let fav = self.settings.is_favorite(&address);
        if ui
            .button(if fav {
                "★  Retirer des favoris"
            } else {
                "☆  Ajouter aux favoris"
            })
            .clicked()
        {
            self.settings.set_favorite(&address, &name, !fav);
            self.settings.save();
            ui.close();
        }
        if ui
            .button("🔗  Copier le lien d'invitation")
            .on_hover_text("Lien zogspeak:// : ouvre l'application et rejoint ce serveur")
            .clicked()
        {
            ui.ctx().copy_text(format!("zogspeak://{address}"));
            self.toast("Lien d'invitation copié.", false);
            ui.close();
        }
        if web_port != 0
            && ui
                .button("🌐  Copier le lien navigateur")
                .on_hover_text("Permet de rejoindre depuis un navigateur, sans rien installer")
                .clicked()
        {
            ui.ctx()
                .copy_text(format!("https://{}:{web_port}", host_only(&address)));
            self.toast("Lien navigateur copié.", false);
            ui.close();
        }
        ui.separator();
        if ui.button("🔑  Utiliser une clé de privilège…").clicked() {
            self.dialog = Dialog::PrivilegeKey(String::new());
            ui.close();
        }
        if can_create && ui.button("➕  Créer un canal…").clicked() {
            self.dialog = Dialog::CreateChannel {
                parent: None,
                name: String::new(),
                password: String::new(),
                permanent: false,
            };
            ui.close();
        }
        if staff && ui.button("🚫  Bannissements…").clicked() {
            self.send(ClientMsg::ListBans);
            self.dialog = Dialog::Bans;
            ui.close();
        }
        ui.separator();
        if ui
            .button(RichText::new("Se déconnecter").color(pal().red))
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

        egui::SidePanel::left("tree")
            .resizable(true)
            .default_width(270.0)
            .min_width(220.0)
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
                                    .on_hover_text(format!(
                                        "Empreinte du serveur :\n{fingerprint}"
                                    ));
                                let mut sub =
                                    format!("{count} connecté{}", if count > 1 { "s" } else { "" });
                                if role > Role::Member {
                                    sub.push_str(&format!(" · {}", role.label()));
                                }
                                ui.label(RichText::new(sub).color(p.dim).small());
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.menu_button("☰", |ui| self.server_menu(ui))
                                        .response
                                        .on_hover_text("Menu du serveur");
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
                            });
                    });
            });

        if let Some(v) = &self.view {
            drag_ghost(ctx, v);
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
                let tag = format!("#{}", zogspeak_proto::tag_of(&self.my_identity));
                let r = ui
                    .add(
                        egui::Label::new(RichText::new(&tag).color(p.dim).small())
                            .sense(egui::Sense::click()),
                    )
                    .on_hover_text(
                        "Votre tag : cliquez pour copier « pseudo#TAG » et le donner à vos amis",
                    );
                if r.clicked() {
                    ui.ctx().copy_text(format!("{nick}{tag}"));
                    actions.push(Action::Toast("Tag copié.".into()));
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
                    "Activer le micro"
                } else {
                    "Couper le micro"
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
                    "Réactiver le son"
                } else {
                    "Couper le son"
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
                        "Arrêter le partage d'écran"
                    } else {
                        "Partager votre écran avec le canal"
                    },
                    v.sharing.then_some(p.green),
                )
                .clicked()
            {
                actions.push(Action::ToggleShare);
            }
            if round_button(ui, "⚙", "Réglages", None).clicked() {
                actions.push(Action::OpenSettings);
            }
            if round_button(ui, "✖", "Se déconnecter du serveur", None).clicked() {
                actions.push(Action::Leave);
            }
        });
        if self.controls.mode() == TransmitMode::PushToTalk {
            let hint = if ptt::GLOBAL {
                format!(
                    "Maintenir « {} » pour parler",
                    ptt::key_name(self.settings.ptt_key)
                )
            } else {
                "Maintenir F9 ou ce bouton pour parler".to_string()
            };
            let r =
                ui.add(egui::Button::new(RichText::new(hint).small()).sense(egui::Sense::drag()));
            self.ptt_button = r.is_pointer_button_down_on();
        } else {
            self.ptt_button = false;
        }
    }

    /// Panneau de droite : membres du serveur et amis.
    fn ui_people(&mut self, ctx: &egui::Context) {
        let p = pal();
        let mut actions: Vec<Action> = Vec::new();
        let friends: HashSet<String> = self
            .settings
            .friends
            .iter()
            .map(|f| f.identity.clone())
            .collect();
        let connected = self.view.is_some();
        if !connected {
            self.people_tab = PeopleTab::Friends;
        }
        egui::SidePanel::right("people")
            .resizable(true)
            .default_width(236.0)
            .min_width(200.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(p.panel).inner_margin(egui::Margin::symmetric(10, 10)))
            .show(ctx, |ui| {
                let pending = self.view.as_ref().map(|v| v.friend_requests.len()).unwrap_or(0);
                ui.horizontal(|ui| {
                    if connected {
                        tab(ui, &mut self.people_tab, PeopleTab::Members, "Membres".into());
                    }
                    let label = if pending > 0 { format!("Amis ({pending})") } else { "Amis".to_string() };
                    tab(ui, &mut self.people_tab, PeopleTab::Friends, label);
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    match self.people_tab {
                        PeopleTab::Members => {
                            let Some(v) = &self.view else { return };
                            for (role, title) in [
                                (Role::Admin, "ADMINISTRATEURS"),
                                (Role::Moderator, "MODÉRATEURS"),
                                (Role::Member, "MEMBRES"),
                            ] {
                                let mut list: Vec<&ClientInfo> =
                                    v.clients.values().filter(|c| c.role == role).collect();
                                if list.is_empty() {
                                    continue;
                                }
                                list.sort_by_key(|c| c.nickname.to_lowercase());
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new(format!("{title} · {}", list.len())).color(p.dim).small(),
                                );
                                for c in list {
                                    let sub = v.channel_name(c.channel);
                                    let r = person_row(ui, &c.nickname, &sub, friends.contains(&c.identity), Some(true));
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
                        }
                        PeopleTab::Friends => {
                            // Mon identité, à donner aux amis.
                            egui::Frame::new().fill(p.raised).corner_radius(10).inner_margin(10).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("VOTRE TAG").color(p.dim).small());
                                let me = format!(
                                    "{}#{}",
                                    self.settings.nickname.trim(),
                                    zogspeak_proto::tag_of(&self.my_identity)
                                );
                                ui.add(egui::Label::new(bold(me.as_str(), 15.0)).truncate());
                                ui.horizontal(|ui| {
                                    if ui.small_button("Copier").clicked() {
                                        ui.ctx().copy_text(me.clone());
                                        actions.push(Action::Toast("Tag copié.".into()));
                                    }
                                    if ui.small_button("Ajouter un ami").clicked() {
                                        actions.push(Action::AskAddFriend);
                                    }
                                });
                            });
                            if let Some(v) = &self.view {
                                for id in &v.friend_requests {
                                    let Some(c) = v.clients.get(id) else { continue };
                                    ui.add_space(6.0);
                                    egui::Frame::new()
                                        .fill(theme::mix(p.panel, p.accent, 0.18))
                                        .corner_radius(10)
                                        .inner_margin(10)
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                egui::Label::new(format!(
                                                    "{}#{} veut vous ajouter en ami.",
                                                    c.nickname,
                                                    zogspeak_proto::tag_of(&c.identity)
                                                ))
                                                .wrap(),
                                            );
                                            ui.horizontal(|ui| {
                                                let ok = egui::Button::new(
                                                    RichText::new("Accepter").color(Color32::WHITE),
                                                );
                                                if tinted(ui, true, p.accent, ok).clicked() {
                                                    actions.push(Action::AnswerFriend(*id, true));
                                                }
                                                if ui.button("Refuser").clicked() {
                                                    actions.push(Action::AnswerFriend(*id, false));
                                                }
                                            });
                                        });
                                }
                            }
                            if self.settings.friends.is_empty() {
                                ui.add_space(10.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            "Pas encore d'amis. Sur un serveur, faites un clic droit sur \
                                             quelqu'un puis « Ajouter en ami », ou saisissez son tag.",
                                        )
                                        .color(p.dim),
                                    )
                                    .wrap(),
                                );
                            }
                            // En ligne sur ce serveur, puis les autres.
                            let online: Vec<(&settings::Friend, Option<&ClientInfo>)> = self
                                .settings
                                .friends
                                .iter()
                                .map(|f| {
                                    let c = self.view.as_ref().and_then(|v| {
                                        v.clients.values().find(|c| c.identity == f.identity)
                                    });
                                    (f, c)
                                })
                                .collect();
                            let here = online.iter().filter(|(_, c)| c.is_some()).count();
                            if here > 0 {
                                ui.add_space(8.0);
                                ui.label(RichText::new(format!("EN LIGNE ICI · {here}")).color(p.dim).small());
                            }
                            for (f, c) in online.iter().filter(|(_, c)| c.is_some()) {
                                let (Some(c), Some(v)) = (c, &self.view) else { continue };
                                let sub = v.channel_name(c.channel);
                                let r = person_row(ui, &c.nickname, &sub, true, Some(true));
                                if r.double_clicked() {
                                    actions.push(Action::OpenDm(c.id));
                                }
                                r.context_menu(|ui| {
                                    ui.label(RichText::new(format!("{}#{}", c.nickname, f.tag())).color(p.dim).small());
                                    if ui.button("✉  Message privé").clicked() {
                                        actions.push(Action::OpenDm(c.id));
                                        ui.close();
                                    }
                                    if c.channel != v.my_channel() && ui.button("Rejoindre son canal").clicked() {
                                        actions.push(Action::Join(c.channel));
                                        ui.close();
                                    }
                                    if ui.button("Retirer des amis").clicked() {
                                        actions.push(Action::RemoveFriend(f.identity.clone()));
                                        ui.close();
                                    }
                                });
                            }
                            let away = online.len() - here;
                            if away > 0 {
                                ui.add_space(8.0);
                                let title = if connected { "AILLEURS OU HORS LIGNE" } else { "AMIS" };
                                ui.label(RichText::new(format!("{title} · {away}")).color(p.dim).small());
                            }
                            for (f, _) in online.iter().filter(|(_, c)| c.is_none()) {
                                let sub = if f.last_server_name.is_empty() {
                                    format!("#{}", f.tag())
                                } else {
                                    format!("vu sur {} · {}", f.last_server_name, fmt_time(f.last_seen))
                                };
                                let r = person_row(ui, &f.name, &sub, true, Some(false));
                                let elsewhere = !f.last_server.is_empty()
                                    && self.view.as_ref().is_none_or(|v| v.address != f.last_server);
                                let r = r.on_hover_text(format!("{}#{}", f.name, f.tag()));
                                r.context_menu(|ui| {
                                    ui.label(RichText::new(format!("{}#{}", f.name, f.tag())).color(p.dim).small());
                                    if elsewhere
                                        && ui
                                            .button(format!("Aller sur {}", f.last_server_name))
                                            .on_hover_text("Dernier serveur où cet ami a été vu")
                                            .clicked()
                                    {
                                        actions.push(Action::ConnectTo(f.last_server.clone()));
                                        ui.close();
                                    }
                                    if ui.button("Retirer des amis").clicked() {
                                        actions.push(Action::RemoveFriend(f.identity.clone()));
                                        ui.close();
                                    }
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
            self.form_server = address;
            self.form_password = password;
            self.connect(ctx);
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
            Action::OpenDm(id) => {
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
                    self.send(ClientMsg::FriendRequest { client: id });
                    self.toast(format!("Demande d'ami envoyée à {name}."), false);
                }
            }
            Action::AnswerFriend(id, accept) => {
                let client = self.view.as_mut().and_then(|v| {
                    v.friend_requests.retain(|r| *r != id);
                    v.clients.get(&id).cloned()
                });
                self.send(ClientMsg::FriendAnswer { client: id, accept });
                if let (true, Some(c)) = (accept, client) {
                    self.note_friend(&c, true);
                    self.toast(
                        format!("{} fait maintenant partie de vos amis.", c.nickname),
                        false,
                    );
                }
            }
            Action::RemoveFriend(identity) => {
                self.settings.friends.retain(|f| f.identity != identity);
                self.settings.save();
            }
            Action::AskAddFriend => {
                if self.view.is_some() {
                    self.dialog = Dialog::AddFriend(String::new());
                } else {
                    self.toast(
                        "Connectez-vous d'abord à un serveur où se trouve votre ami : la demande \
                         passe par ce serveur.",
                        false,
                    );
                }
            }
            Action::ConnectTo(_) => {}
            Action::Toast(text) => self.toast(text, false),
            Action::OpenSettings => self.settings_open = true,
            Action::Leave => self.dialog = Dialog::ConfirmLeave,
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
                    self.cmd(Command::StartShare(ShareOptions {
                        max_height: self.settings.share_height,
                        fps: self.settings.share_fps,
                        quality: 70,
                        test_pattern: std::env::var_os("ZOGSPEAK_TEST_PATTERN").is_some(),
                    }));
                }
            }
        }
    }

    /// Écrans partagés en cours de visionnage, au-dessus du chat.
    fn ui_screens(&mut self, ui: &mut egui::Ui) {
        let Some(v) = &self.view else { return };
        if v.watching.is_empty() {
            return;
        }
        let Some(session) = &self.session else { return };
        let watching: Vec<ClientId> = v.watching.iter().copied().collect();
        let mut close = None;
        let max_h = (ui.available_height() * 0.62).max(160.0) / watching.len() as f32;
        for id in watching {
            // Mise à jour de la texture si une nouvelle image est arrivée.
            {
                let screens = session.screens.lock().unwrap();
                if let Some(view) = screens.get(&id).filter(|s| s.width > 0) {
                    let stale = self
                        .textures
                        .get(&id)
                        .is_none_or(|(_, ver)| *ver != view.version);
                    if stale {
                        let img = egui::ColorImage::from_rgba_unmultiplied(
                            [view.width, view.height],
                            &view.rgba,
                        );
                        match self.textures.get_mut(&id) {
                            Some((tex, ver)) => {
                                tex.set(img, egui::TextureOptions::LINEAR);
                                *ver = view.version;
                            }
                            None => {
                                let tex = ui.ctx().load_texture(
                                    format!("screen-{id}"),
                                    img,
                                    egui::TextureOptions::LINEAR,
                                );
                                self.textures.insert(id, (tex, view.version));
                            }
                        }
                    }
                }
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("🖥 Écran de {}", v.nick(id))).strong());
                if ui.small_button("✖ Fermer").clicked() {
                    close = Some(id);
                }
            });
            match self.textures.get(&id) {
                Some((tex, _)) => {
                    let size = tex.size_vec2();
                    let scale = (ui.available_width() / size.x).min(max_h / size.y).min(1.0);
                    ui.vertical_centered(|ui| ui.image((tex.id(), size * scale)));
                }
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("En attente de l'image…");
                    });
                }
            }
            ui.separator();
        }
        if let Some(id) = close {
            if let Some(v) = &mut self.view {
                v.watching.remove(&id);
            }
            self.textures.remove(&id);
            self.cmd(Command::Unwatch(id));
        }
    }

    fn ui_chat(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut file_actions: Vec<(bool, FileInfo)> = Vec::new();
        let mut switch_to: Option<ChatTab> = None;
        let mut close_dm = None;
        let mut pick_files = false;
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
                                bold(format!("{label}  {unread}"), 14.5).color(p.accent)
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
                    .on_hover_text("Discussion du canal où vous êtes");
                    chat_tab(
                        ui,
                        ChatTab::Server,
                        "Tout le serveur".into(),
                        v.server_unread,
                    )
                    .on_hover_text("Message visible par toutes les personnes connectées");
                    for (id, dm) in &v.dms {
                        let r = chat_tab(ui, ChatTab::Dm(*id), format!("@ {}", dm.name), dm.unread)
                            .on_hover_text(
                                "Message privé (clic du milieu ou clic droit pour fermer)",
                            );
                        if r.middle_clicked() {
                            close_dm = Some(*id);
                        }
                        r.context_menu(|ui| {
                            if ui.button("Fermer la conversation").clicked() {
                                close_dm = Some(*id);
                                ui.close();
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let on = self.settings.show_people;
                        if tinted(ui, true, ghost(on), egui::Button::new("👥"))
                            .on_hover_text("Afficher ou masquer les membres et les amis")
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
                    let verb = if t.upload { "Envoi" } else { "Réception" };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .fill(p.accent)
                            .text(format!(
                                "{verb} de {} : {} / {}",
                                t.name,
                                fmt_size(t.done),
                                fmt_size(t.total)
                            ))
                            .desired_height(16.0),
                    );
                }
                let hint = match &self.view {
                    Some(v) => match v.tab {
                        ChatTab::Dm(id) => format!("Écrire à @ {}…", v.nick(id)),
                        ChatTab::Server => "Écrire à tout le serveur…".to_string(),
                        ChatTab::Channel => {
                            format!("Écrire dans # {}…", v.channel_name(v.my_channel()))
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
                            if tinted(
                                ui,
                                can_upload,
                                Color32::TRANSPARENT,
                                egui::Button::new(RichText::new("📎").size(16.0)),
                            )
                            .on_hover_text("Envoyer un fichier (ou glissez-le dans la fenêtre)")
                            .clicked()
                            {
                                pick_files = true;
                            }
                            let send_w = 92.0;
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.chat_input)
                                    .hint_text(hint)
                                    .char_limit(2000)
                                    .frame(false)
                                    .desired_width((ui.available_width() - send_w).max(60.0)),
                            );
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                send_now = true;
                                r.request_focus();
                            }
                            let ready = !self.chat_input.trim().is_empty();
                            let button =
                                egui::Button::new(RichText::new("Envoyer").color(if ready {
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
        let stick = std::mem::take(&mut self.scroll_to_bottom);
        let Some(v) = &self.view else { return };
        let lines: &[Line] = match v.tab {
            ChatTab::Dm(id) => v.dms.get(&id).map(|d| d.lines.as_slice()).unwrap_or(&[]),
            ChatTab::Server => &v.server_log,
            ChatTab::Channel => &v.channel_log,
        };
        let empty_hint = match v.tab {
            ChatTab::Server => {
                "Aucun message pour tout le serveur. Ce que vous écrivez ici est vu par tous les connectés."
            }
            ChatTab::Dm(_) => "Aucun message privé pour l'instant.",
            ChatTab::Channel => "Aucun message pour l'instant. Dites bonjour !",
        };
        let images = &self.images;
        let area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true);
        area.show(ui, |ui| {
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
                        ui.horizontal_top(|ui| {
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
                                    ui.add(egui::Label::new(&m.text).wrap().selectable(true));
                                }
                                if let Some(f) = &m.file {
                                    draw_attachment(ui, f, images, &mut file_actions);
                                }
                            });
                        });
                    }
                }
            }
            ui.add_space(6.0);
            if stick {
                ui.scroll_to_cursor_animation(
                    Some(egui::Align::BOTTOM),
                    egui::style::ScrollAnimation::none(),
                );
            }
        });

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
                .set_title("Envoyer des fichiers")
                .pick_files()
        {
            self.send_files(paths);
        }
        if send_now {
            self.send_chat();
        }
        for (open, file) in file_actions {
            if open {
                // Affichage d'une image non encore chargée, ou ouverture.
                let ready = matches!(self.images.get(&file.id), Some(ImgState::Ready(_)));
                if file.is_image() && !ready {
                    self.images.remove(&file.id);
                    self.ensure_image(&file);
                } else {
                    self.open_file(&file);
                }
            } else {
                self.save_file(&file);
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
        let max_height = (ctx.screen_rect().height() - 110.0).max(240.0);
        egui::Window::new("Réglages")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(460.0)
            .show(ctx, |ui| {
              egui::ScrollArea::vertical().max_height(max_height).min_scrolled_height(max_height.min(600.0)).show(ui, |ui| {
                let s = &mut self.settings;
                ui.heading("Apparence");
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
                            t.name,
                            egui::FontId::proportional(11.0),
                            t.text,
                        );
                        ui.painter().rect_stroke(
                            rect,
                            8.0,
                            egui::Stroke::new(2.0_f32, if selected { pal().accent } else { pal().line }),
                            egui::StrokeKind::Inside,
                        );
                        if r.on_hover_text(t.name).clicked() && !selected {
                            s.theme = t.id.to_string();
                            theme_changed = true;
                            changed = true;
                        }
                    }
                });

                ui.separator();
                ui.heading("Sons de notification");
                changed |= ui.checkbox(&mut s.sounds, "Activer les sons").changed();
                ui.add_enabled_ui(s.sounds, |ui| {
                    changed |= ui
                        .add(egui::Slider::new(&mut s.sound_volume, 0.1..=1.5).text("Volume des sons"))
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.sound_presence, "Arrivées et départs dans mon canal")
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.sound_messages, "Nouveaux messages")
                        .changed();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Écouter :").color(pal().dim).small());
                        for (sound, label) in [
                            (Sound::Join, "arrivée"),
                            (Sound::Leave, "départ"),
                            (Sound::Message, "message"),
                            (Sound::Mute, "micro coupé"),
                            (Sound::Friend, "ami"),
                        ] {
                            if ui.small_button(label).clicked() {
                                preview = Some(sound);
                            }
                        }
                    });
                    if !connected {
                        ui.label(
                            RichText::new("L'écoute fonctionne une fois connecté à un serveur.")
                                .color(pal().dim)
                                .small(),
                        );
                    }
                });

                ui.separator();
                ui.heading("Voix");
                ui.horizontal(|ui| {
                    for (mode, label) in [
                        (TransmitMode::Vad, "Détection de la voix"),
                        (TransmitMode::PushToTalk, "Appuyer pour parler"),
                        (TransmitMode::Continuous, "Continu"),
                    ] {
                        changed |= ui.selectable_value(&mut s.mode, mode, label).changed();
                    }
                });
                if s.mode == TransmitMode::Vad {
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut s.vad_db, -70..=-10)
                                .suffix(" dB")
                                .text("Seuil de déclenchement"),
                        )
                        .changed();
                    let level = self.controls.input_level_db.load(Ordering::Relaxed);
                    let frac = ((level + 70) as f32 / 60.0).clamp(0.0, 1.0);
                    let color = if level > s.vad_db { pal().green } else { Color32::from_gray(110) };
                    ui.add(egui::ProgressBar::new(frac).fill(color).desired_height(8.0))
                        .on_hover_text(
                            "Niveau du micro (visible une fois connecté). Vert : vous êtes entendu.",
                        );
                }
                if s.mode == TransmitMode::PushToTalk {
                    ui.horizontal(|ui| {
                        if ptt::GLOBAL {
                            ui.label("Touche :");
                            if self.capturing_key {
                                ui.label(RichText::new("appuyez sur une touche…").color(pal().accent));
                                if let Some(vk) = ptt::any_down() {
                                    s.ptt_key = vk;
                                    self.capturing_key = false;
                                    changed = true;
                                }
                                ui.ctx().request_repaint_after(Duration::from_millis(30));
                            } else {
                                ui.label(RichText::new(ptt::key_name(s.ptt_key)).strong());
                                if ui.button("Changer…").clicked() {
                                    self.capturing_key = true;
                                }
                            }
                        } else {
                            ui.label("Touche : F9 (quand la fenêtre est au premier plan)");
                        }
                    });
                }
                changed |= ui
                    .add(egui::Slider::new(&mut s.volume, 0.0..=2.0).text("Volume de sortie"))
                    .changed();

                ui.separator();
                ui.heading("Périphériques");
                ui.label(
                    RichText::new("Pris en compte à la prochaine connexion.").color(pal().dim).small(),
                );
                if let Some((inputs, outputs)) = &self.devices {
                    changed |= device_combo(ui, "Micro", &mut s.input_device, inputs);
                    changed |= device_combo(ui, "Sortie", &mut s.output_device, outputs);
                }
                changed |=
                    ui.checkbox(&mut s.denoise, "Suppression du bruit de fond (RNNoise)").changed();
                ui.horizontal(|ui| {
                    ui.label("Qualité de la voix");
                    egui::ComboBox::from_id_salt("bitrate")
                        .selected_text(format!("{} kbit/s", s.bitrate / 1000))
                        .show_ui(ui, |ui| {
                            for (b, label) in [
                                (24_000, "24 kbit/s (économe)"),
                                (48_000, "48 kbit/s (recommandé)"),
                                (64_000, "64 kbit/s (haute qualité)"),
                                (96_000, "96 kbit/s (musique)"),
                            ] {
                                changed |= ui.selectable_value(&mut s.bitrate, b, label).changed();
                            }
                        });
                });

                ui.separator();
                ui.heading("Partage d'écran");
                ui.horizontal(|ui| {
                    ui.label("Résolution");
                    for (h, label) in [(720, "720p"), (1080, "1080p"), (0, "Native")] {
                        changed |= ui.selectable_value(&mut s.share_height, h, label).changed();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Images par seconde");
                    for fps in [5, 10, 15, 30] {
                        changed |=
                            ui.selectable_value(&mut s.share_fps, fps, fps.to_string()).changed();
                    }
                });

                ui.separator();
                ui.heading("Chat");
                changed |= ui
                    .checkbox(&mut s.auto_download_images, "Afficher automatiquement les images")
                    .changed();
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
            self.settings.save();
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
        let admin = self
            .view
            .as_ref()
            .is_some_and(|v| v.my_role() == Role::Admin);
        let modal_frame = egui::Frame::popup(&ctx.style())
            .inner_margin(20)
            .corner_radius(14);
        let modal = egui::Modal::new(egui::Id::new("dialog"))
            .frame(modal_frame)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.set_width(390.0);
                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                match &mut dialog {
                    Dialog::None => keep = false,
                    Dialog::PrivilegeKey(key) => {
                        ui.heading("Clé de privilège");
                        ui.label(
                            "Collez la clé affichée par le serveur à son premier démarrage pour \
                         devenir administrateur.",
                        );
                        ui.add(egui::TextEdit::singleline(key).desired_width(f32::INFINITY));
                        let valid = !key.trim().is_empty();
                        if buttons(ui, "Valider", valid, &mut keep) || (enter && valid) {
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
                            "Créer un sous-canal"
                        } else {
                            "Créer un canal"
                        });
                        ui.label("Nom");
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(40)
                                .desired_width(f32::INFINITY),
                        );
                        ui.label("Mot de passe (facultatif)");
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                        if admin {
                            ui.checkbox(permanent, "Canal permanent");
                        }
                        if !*permanent {
                            ui.label(
                                RichText::new("Un canal temporaire disparaît quand il est vide.")
                                    .color(pal().dim)
                                    .small(),
                            );
                        }
                        if buttons(ui, "Créer", !name.trim().is_empty(), &mut keep) {
                            self.send(ClientMsg::CreateChannel {
                                name: name.trim().to_string(),
                                parent: *parent,
                                password: Some(password.clone()).filter(|p| !p.is_empty()),
                                permanent: *permanent,
                            });
                            keep = false;
                        }
                    }
                    Dialog::ChannelPassword { channel, password } => {
                        ui.heading("Canal protégé");
                        ui.label("Mot de passe du canal");
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                        if buttons(ui, "Entrer", true, &mut keep) || enter {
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
                        ui.heading(format!("Expulser {nick}"));
                        ui.label("Motif (facultatif)");
                        ui.add(
                            egui::TextEdit::singleline(reason)
                                .char_limit(200)
                                .desired_width(f32::INFINITY),
                        );
                        if buttons(ui, "Expulser", true, &mut keep) {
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
                        ui.heading(format!("Bannir {nick}"));
                        ui.label("Motif");
                        ui.add(
                            egui::TextEdit::singleline(reason)
                                .char_limit(200)
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Durée");
                            for (m, label) in [
                                (Some(60), "1 heure"),
                                (Some(1440), "1 jour"),
                                (Some(10080), "1 semaine"),
                                (None, "Définitif"),
                            ] {
                                ui.selectable_value(minutes, m, label);
                            }
                        });
                        if buttons(ui, "Bannir", true, &mut keep) {
                            self.send(ClientMsg::Ban {
                                client: *client,
                                reason: reason.clone(),
                                minutes: *minutes,
                            });
                            keep = false;
                        }
                    }
                    Dialog::Rules { text, hash } => {
                        ui.heading("Règlement du serveur");
                        egui::ScrollArea::vertical()
                            .max_height(300.0)
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(text.as_str()).wrap());
                            });
                        ui.separator();
                        ui.horizontal(|ui| {
                            let accept =
                                egui::Button::new(RichText::new("J'accepte").color(Color32::WHITE));
                            if tinted(ui, true, pal().accent, accept).clicked() {
                                if let Some(v) = &self.view {
                                    self.settings
                                        .accepted_rules
                                        .insert(v.fingerprint.clone(), hash.clone());
                                    self.settings.save();
                                }
                                keep = false;
                            }
                            if ui.button("Refuser et quitter le serveur").clicked() {
                                keep = false;
                                leave = true;
                            }
                        });
                    }
                    Dialog::AddFriend(input) => {
                        ui.heading("Ajouter un ami");
                        ui.label(
                        "Saisissez son tag, par exemple TOMAZKI#EUW99. Il doit être connecté au \
                         même serveur que vous : la demande lui est envoyée tout de suite.",
                    );
                        ui.add(
                            egui::TextEdit::singleline(input)
                                .hint_text("PSEUDO#TAG")
                                .desired_width(f32::INFINITY),
                        );
                        let valid = input.contains('#') || input.trim().len() == 5;
                        if buttons(ui, "Envoyer la demande", valid, &mut keep) || (enter && valid) {
                            let wanted = input.trim().to_string();
                            let (name, tag) = match wanted.rsplit_once('#') {
                                Some((n, t)) => {
                                    (n.trim().to_lowercase(), zogspeak_proto::normalize_tag(t))
                                }
                                None => (String::new(), zogspeak_proto::normalize_tag(&wanted)),
                            };
                            let found = self.view.as_ref().and_then(|v| {
                                v.clients
                                    .values()
                                    .find(|c| {
                                        c.id != v.me
                                            && zogspeak_proto::tag_of(&c.identity) == tag
                                            && (name.is_empty()
                                                || c.nickname.to_lowercase() == name)
                                    })
                                    .or_else(|| {
                                        v.clients.values().find(|c| {
                                            c.id != v.me
                                                && zogspeak_proto::tag_of(&c.identity) == tag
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
                                "Personne avec ce tag n'est connecté à ce serveur pour l'instant.",
                                true,
                            ),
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
                            "Modifier le serveur"
                        } else {
                            "Ajouter un serveur aux favoris"
                        });
                        ui.label("Nom affiché");
                        ui.add(
                            egui::TextEdit::singleline(name)
                                .char_limit(40)
                                .hint_text("Le serveur des copains")
                                .desired_width(f32::INFINITY),
                        );
                        ui.label("Adresse");
                        ui.add(
                            egui::TextEdit::singleline(address)
                                .char_limit(80)
                                .hint_text("82.64.10.20 ou mon-serveur.fr")
                                .desired_width(f32::INFINITY),
                        );
                        ui.label("Mot de passe (facultatif)");
                        ui.add(
                            egui::TextEdit::singleline(password)
                                .password(true)
                                .desired_width(f32::INFINITY),
                        );
                        let valid = !address.trim().is_empty();
                        if buttons(ui, "Enregistrer", valid, &mut keep) || (enter && valid) {
                            let addr = address
                                .trim()
                                .trim_start_matches("zogspeak://")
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
                    Dialog::ConfirmLeave => {
                        ui.heading("Quitter le serveur ?");
                        ui.label("Vous serez déconnecté du salon vocal.");
                        if buttons(ui, "Se déconnecter", true, &mut keep) || enter {
                            leave = true;
                        }
                    }
                    Dialog::Bans => {
                        ui.heading("Bannissements");
                        let bans = self.view.as_ref().and_then(|v| v.bans.clone());
                        match bans {
                            None => {
                                ui.spinner();
                            }
                            Some(b) if b.is_empty() => {
                                ui.label("Personne n'est banni.");
                            }
                            Some(bans) => {
                                egui::ScrollArea::vertical()
                                    .max_height(300.0)
                                    .show(ui, |ui| {
                                        for (i, b) in bans.iter().enumerate() {
                                            ui.horizontal(|ui| {
                                                if ui.small_button("Lever").clicked() {
                                                    self.send(ClientMsg::Unban { index: i as u32 });
                                                }
                                                let until = match b.until {
                                                    Some(u) => format!("jusqu'au {}", fmt_time(u)),
                                                    None => "définitif".into(),
                                                };
                                                let reason = if b.reason.is_empty() {
                                                    "sans motif"
                                                } else {
                                                    &b.reason
                                                };
                                                ui.label(format!(
                                                    "{} : {reason}, par {} ({until})",
                                                    b.nickname, b.by
                                                ));
                                            });
                                        }
                                    });
                            }
                        }
                        ui.add_space(6.0);
                        if ui.button("Fermer").clicked() {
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
    }

    /// Voile affiché pendant qu'on survole la fenêtre avec des fichiers.
    fn ui_drop_overlay(&self, ctx: &egui::Context) {
        let count = ctx.input(|i| i.raw.hovered_files.len());
        if count == 0 && std::env::var_os("ZOGSPEAK_TEST_DROP").is_none() {
            return;
        }
        let p = pal();
        let (title, sub) = match &self.view {
            Some(v) if !v.perms.upload => (
                "Envoi de fichiers désactivé".to_string(),
                "Ce serveur n'accepte pas les fichiers.".to_string(),
            ),
            Some(v) => {
                let dest = match v.tab {
                    ChatTab::Channel => format!("# {}", v.channel_name(v.my_channel())),
                    ChatTab::Server => "tout le serveur".to_string(),
                    ChatTab::Dm(id) => format!("@ {}", v.nick(id)),
                };
                (
                    format!("Déposez pour envoyer dans {dest}"),
                    "Images, vidéos, sons ou tout autre fichier".to_string(),
                )
            }
            None => (
                "Rejoignez d'abord un serveur".to_string(),
                "Les fichiers s'envoient dans une discussion.".to_string(),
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
    RemoveFriend(String),
    AskAddFriend,
    ConnectTo(String),
    Toast(String),
    OpenSettings,
    Leave,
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
    let staff = v.my_role() >= Role::Moderator;
    for ch in v.channels.values().filter(|c| c.parent == parent) {
        let mut members: Vec<&ClientInfo> =
            v.clients.values().filter(|c| c.channel == ch.id).collect();
        members.sort_by_key(|c| c.nickname.to_lowercase());
        let current = v.my_channel() == ch.id;
        let indent = depth as f32 * 14.0;

        // Ligne du canal.
        let width = ui.available_width();
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 30.0), egui::Sense::click());
        let row = rect.with_min_x(rect.left() + indent);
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
        if let Some(max) = ch.max_clients {
            ui.painter().text(
                egui::pos2(row.right() - 10.0, row.center().y),
                egui::Align2::RIGHT_CENTER,
                format!("{}/{max}", members.len()),
                egui::FontId::proportional(11.5),
                p.dim,
            );
        }
        let r = r.on_hover_text(if current {
            "Vous êtes ici".to_string()
        } else if ch.topic.is_empty() {
            "Double-cliquez pour rejoindre".to_string()
        } else {
            format!("{}\nDouble-cliquez pour rejoindre", ch.topic)
        });
        if r.double_clicked() {
            actions.push(Action::Join(ch.id));
        }
        r.context_menu(|ui| {
            if !current && ui.button("Rejoindre").clicked() {
                actions.push(Action::Join(ch.id));
                ui.close();
            }
            if v.perms.create_channels && ui.button("Créer un sous-canal…").clicked() {
                actions.push(Action::CreateSub(ch.id));
                ui.close();
            }
            if staff && ui.button("Supprimer le canal").clicked() {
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
                    "ÉCRAN",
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
                zogspeak_proto::tag_of(&c.identity),
                if c.sharing && !is_me {
                    if current {
                        "\nCliquez sur ÉCRAN pour regarder son partage"
                    } else {
                        "\nRejoignez son canal pour regarder son écran"
                    }
                } else if is_me {
                    "\nGlissez-vous sur un canal pour le rejoindre"
                } else if movable {
                    "\nDouble-clic : message privé · glissez-le sur un canal pour le déplacer"
                } else {
                    "\nDouble-clic : message privé"
                }
            );
            let r = r.on_hover_text(tip);
            if !is_me {
                let on_live = watch_rect
                    .is_some_and(|w| r.interact_pointer_pos().is_some_and(|pos| w.contains(pos)));
                if r.clicked() && on_live && current {
                    actions.push(Action::Watch(c.id));
                } else if r.double_clicked() {
                    actions.push(Action::OpenDm(c.id));
                }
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

fn draw_attachment(
    ui: &mut egui::Ui,
    f: &FileInfo,
    images: &HashMap<String, ImgState>,
    actions: &mut Vec<(bool, FileInfo)>,
) {
    if f.is_image() {
        match images.get(&f.id) {
            Some(ImgState::Ready(bytes)) => {
                let img = egui::Image::from_bytes(format!("bytes://{}", f.id), bytes.clone())
                    .max_size(egui::vec2(ui.available_width().min(420.0), 280.0))
                    .corner_radius(6)
                    .sense(egui::Sense::click());
                let r = ui
                    .add(img)
                    .on_hover_text(format!("{} (cliquer pour ouvrir)", f.name));
                if r.clicked() {
                    actions.push((true, f.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button("Enregistrer sous…").clicked() {
                        actions.push((false, f.clone()));
                        ui.close();
                    }
                });
                return;
            }
            Some(ImgState::Loading) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(format!("Chargement de {}…", f.name)).color(pal().dim));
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
    if video {
        // Vignette cliquable : la lecture se fait dans le lecteur du système.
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
        let r = r.on_hover_text("Lire la vidéo (clic droit pour l'enregistrer)");
        if r.clicked() {
            actions.push((true, f.clone()));
        }
        r.context_menu(|ui| {
            if ui.button("Enregistrer sous…").clicked() {
                actions.push((false, f.clone()));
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
                        "Afficher"
                    } else if audio {
                        "▶  Écouter"
                    } else {
                        "Ouvrir"
                    };
                    if tinted(ui, true, p.hover, egui::Button::new(label)).clicked() {
                        actions.push((true, f.clone()));
                    }
                }
                if tinted(ui, true, p.hover, egui::Button::new("⬇  Enregistrer")).clicked() {
                    actions.push((false, f.clone()));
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
                    .unwrap_or_else(|| "Par défaut du système".into()),
            )
            .show_ui(ui, |ui| {
                changed |= ui
                    .selectable_value(value, None, "Par défaut du système")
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
        if ui.button("Annuler").clicked() {
            *keep = false;
        }
    });
    confirmed
}

/// Exécutable du serveur installé à côté du client, s'il existe.
fn server_exe() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let exe = dir.join(if cfg!(windows) {
        "zogspeak-server.exe"
    } else {
        "zogspeak-server"
    });
    exe.exists().then_some(exe)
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
    const UNITS: [&str; 4] = ["o", "Ko", "Mo", "Go"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} o")
    } else {
        format!("{v:.1} {}", UNITS[u])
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum PeopleTab {
    Members,
    Friends,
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
fn rail_marker(ui: &egui::Ui, rect: egui::Rect, height: f32) {
    let mark = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 1.5, rect.center().y),
        egui::vec2(5.0, height),
    );
    ui.painter().rect_filled(mark, 3.0, pal().strong);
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

fn tab(ui: &mut egui::Ui, current: &mut PeopleTab, value: PeopleTab, label: String) {
    let p = pal();
    let selected = *current == value;
    let text = if selected {
        bold(label, 14.0)
    } else {
        RichText::new(label).color(p.dim)
    };
    if tinted(ui, true, ghost(selected), egui::Button::new(text)).clicked() {
        *current = value;
    }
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
        format!("{name} ★")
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

/// Utilisateur en cours de glisser-déposer vers un canal.
#[derive(Clone, Copy)]
struct DragUser(ClientId);

/// Ai-je le droit de déplacer cette personne (modérateur ou plus, et rang supérieur) ?
fn can_move(v: &ServerView, c: &ClientInfo) -> bool {
    let mine = v.my_role();
    mine >= Role::Moderator && c.role < mine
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
        RichText::new(format!("#{}", zogspeak_proto::tag_of(&c.identity)))
            .small()
            .color(p.dim),
    );
    ui.separator();
    if ui.button("✉  Message privé").clicked() {
        actions.push(Action::OpenDm(c.id));
        ui.close();
    }
    if c.sharing && current && ui.button("🖥  Regarder son écran").clicked() {
        actions.push(Action::Watch(c.id));
        ui.close();
    }
    if friends.contains(&c.identity) {
        if ui.button("Retirer des amis").clicked() {
            actions.push(Action::RemoveFriend(c.identity.clone()));
            ui.close();
        }
    } else if v.sent_requests.contains(&c.id) {
        ui.add_enabled(false, egui::Button::new("Demande d'ami envoyée"));
    } else if ui.button("★  Ajouter en ami").clicked() {
        actions.push(Action::AddFriend(c.id));
        ui.close();
    }
    if let Ok(mut vols) = controls.user_volume.lock() {
        let mut vol = vols.get(&c.id).copied().unwrap_or(1.0);
        let slider = egui::Slider::new(&mut vol, 0.0..=2.0).text("Volume");
        if ui.add(slider).changed() {
            vols.insert(c.id, vol);
        }
    }
    if can_move(v, c) {
        ui.separator();
        ui.menu_button("Déplacer vers", |ui| {
            for target in v.channels.values().filter(|t| t.id != c.channel) {
                if ui.button(&target.name).clicked() {
                    actions.push(Action::Move(c.id, target.id));
                    ui.close();
                }
            }
        });
        if ui.button("Expulser…").clicked() {
            actions.push(Action::Kick(c.id));
            ui.close();
        }
        if ui.button("Bannir…").clicked() {
            actions.push(Action::Ban(c.id));
            ui.close();
        }
    }
    if my_role == Role::Admin {
        ui.menu_button("Rôle", |ui| {
            for role in [Role::Member, Role::Moderator, Role::Admin] {
                if ui.radio(c.role == role, capitalize(role.label())).clicked() {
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

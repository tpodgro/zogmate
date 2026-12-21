//! Client ZOGSPEAK : interface graphique.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[path = "gui/ptt.rs"]
mod ptt;
#[path = "gui/settings.rs"]
mod settings;

use eframe::egui::{self, Color32, RichText};
use settings::Settings;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use zogspeak_client::audio::{self, AudioOptions, Controls, TransmitMode};
use zogspeak_client::net;
use zogspeak_client::screen::ShareOptions;
use zogspeak_client::session::{Command, ConnectParams, Event, Session};
use zogspeak_proto::{
    BanInfo, ChannelId, ChannelInfo, ChatMessage, ChatTarget, ClientId, ClientInfo, ClientMsg,
    FileInfo, Permissions, Role, ServerMsg,
};

const ACCENT: Color32 = Color32::from_rgb(64, 132, 230);
const GREEN: Color32 = Color32::from_rgb(80, 200, 120);
const RED: Color32 = Color32::from_rgb(230, 90, 90);
const DIM: Color32 = Color32::from_rgb(140, 148, 160);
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
        .with_inner_size([1040.0, 680.0])
        .with_min_inner_size([640.0, 420.0])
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
    dms: BTreeMap<ClientId, Dm>,
    /// Conversation affichée : `None` = canal courant, sinon message privé.
    active_dm: Option<ClientId>,
    watching: HashSet<ClientId>,
    sharing: bool,
    bans: Option<Vec<BanInfo>>,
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
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, invite: Option<String>) -> Self {
        let ctx = &cc.egui_ctx;
        egui_extras::install_image_loaders(ctx);
        apply_theme(ctx);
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
        let controls = Controls::new(settings.mode, settings.vad_db, settings.volume);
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
                dms: BTreeMap::new(),
                active_dm: None,
                watching: HashSet::new(),
                sharing: false,
                bans: None,
            };
            if !view.motd.is_empty() {
                view.channel_log.push(Line::Info(view.motd.clone()));
            }
            self.view = Some(view);
            // Applique l'état micro/son déjà choisi.
            self.sync_state();
            return;
        }
        let Some(v) = &mut self.view else { return };
        let mut toast: Option<(String, bool)> = None;
        let mut new_files: Vec<FileInfo> = Vec::new();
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
                v.clients.insert(c.id, c);
            }
            ServerMsg::ClientLeft { id, reason } => {
                if let Some(c) = v.clients.remove(&id) {
                    if c.channel == v.my_channel() {
                        v.channel_log
                            .push(Line::Info(format!("{} est parti ({reason})", c.nickname)));
                    }
                    if let Some(dm) = v.dms.get_mut(&id) {
                        dm.lines
                            .push(Line::Info(format!("{} s'est déconnecté", c.nickname)));
                    }
                }
                v.watching.remove(&id);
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
                        v.watching.clear();
                        v.sharing = false;
                        self.textures.clear();
                        self.scroll_to_bottom = true;
                    } else if channel == mine {
                        v.channel_log
                            .push(Line::Info(format!("{name} a rejoint le canal")));
                    } else if old == mine {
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
                    v.channel_log.push(Line::Info(format!(
                        "{} partage son écran : cliquez sur l'icône à côté de son nom pour regarder",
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
                match m.target.clone() {
                    ChatTarget::Channel(_) | ChatTarget::Server => v.channel_log.push(Line::Msg(m)),
                    ChatTarget::Client(to) => {
                        let other = if m.from == v.me { to } else { m.from };
                        let name = v.nick(other);
                        let unread = v.active_dm != Some(other) && m.from != v.me;
                        let dm = v.dms.entry(other).or_default();
                        dm.name = name;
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
        Some(match v.active_dm {
            Some(id) => ChatTarget::Client(id),
            None => ChatTarget::Channel(v.my_channel()),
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

        if self.view.is_some() {
            self.ui_main(ctx);
            // Voyants de parole : rafraîchissement régulier.
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            self.ui_connect(ctx);
        }
        self.ui_settings(ctx);
        self.ui_dialog(ctx);
        self.ui_toasts(ctx);
    }
}

fn apply_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = Color32::from_rgb(24, 27, 33);
    visuals.window_fill = Color32::from_rgb(30, 34, 42);
    visuals.extreme_bg_color = Color32::from_rgb(16, 18, 23);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.55);
    visuals.hyperlink_color = ACCENT;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 60, 76);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 6.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        for (style, font) in s.text_styles.iter_mut() {
            font.size = match style {
                egui::TextStyle::Heading => 20.0,
                egui::TextStyle::Small => 11.5,
                egui::TextStyle::Monospace => 13.0,
                _ => 14.5,
            };
        }
    });
}

impl App {
    fn ui_connect(&mut self, ctx: &egui::Context) {
        let mut do_connect = false;
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.08).max(8.0));
                ui.image((self.logo.id(), egui::vec2(110.0, 110.0)));
                ui.add_space(4.0);
                ui.label(RichText::new("ZOGSPEAK").size(30.0).strong());
                ui.label(RichText::new("Chat vocal léger et libre").color(DIM));
                ui.add_space(14.0);

                let width = 340.0;
                egui::Frame::group(ui.style())
                    .inner_margin(16.0)
                    .show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let enabled = !self.connecting;
                        ui.add_enabled_ui(enabled, |ui| {
                            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                ui.label("Adresse du serveur");
                                let r1 = ui.add(
                                    egui::TextEdit::singleline(&mut self.form_server)
                                        .hint_text("ex. 82.64.10.20 ou mon-serveur.fr")
                                        .desired_width(f32::INFINITY),
                                );
                                ui.label("Pseudo");
                                let r2 = ui.add(
                                    egui::TextEdit::singleline(&mut self.settings.nickname)
                                        .char_limit(32)
                                        .desired_width(f32::INFINITY),
                                );
                                ui.label("Mot de passe du serveur (s'il y en a un)");
                                let r3 = ui.add(
                                    egui::TextEdit::singleline(&mut self.form_password)
                                        .password(true)
                                        .desired_width(f32::INFINITY),
                                );
                                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if enter && (r1.lost_focus() || r2.lost_focus() || r3.lost_focus())
                                {
                                    do_connect = true;
                                }
                                ui.add_space(4.0);
                                let label = if self.connecting {
                                    "Connexion…"
                                } else {
                                    "Se connecter"
                                };
                                let button = egui::Button::new(
                                    RichText::new(label).strong().color(Color32::WHITE),
                                )
                                .fill(ACCENT)
                                .min_size(egui::vec2(ui.available_width(), 34.0));
                                if ui.add(button).clicked() {
                                    do_connect = true;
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
                            ui.add(egui::Label::new(RichText::new(&err).color(RED)).wrap());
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

                if !self.settings.servers.is_empty() && !self.connecting {
                    ui.add_space(10.0);
                    ui.label(RichText::new("Serveurs récents").color(DIM));
                    let mut pick = None;
                    let mut forget = None;
                    for (i, b) in self.settings.servers.iter().enumerate().take(5) {
                        let text = if b.name.is_empty() {
                            b.address.clone()
                        } else {
                            format!("{}  ({})", b.name, b.address)
                        };
                        let r = ui.add(egui::Button::new(text).min_size(egui::vec2(width, 26.0)));
                        if r.clicked() {
                            pick = Some(i);
                        }
                        r.context_menu(|ui| {
                            if ui.button("Oublier ce serveur").clicked() {
                                forget = Some(i);
                                ui.close();
                            }
                        });
                    }
                    if let Some(i) = pick {
                        let b = self.settings.servers[i].clone();
                        self.form_server = b.address;
                        self.form_password = b.password.unwrap_or_default();
                        do_connect = true;
                    }
                    if let Some(i) = forget {
                        self.settings.servers.remove(i);
                        self.settings.save();
                    }
                }

                ui.add_space(14.0);
                if ui.button("⚙ Réglages audio").clicked() {
                    self.settings_open = true;
                }
                if server_exe().is_some()
                    && ui
                        .button("🖧 Héberger un serveur sur ce PC")
                        .on_hover_text("Lance un serveur ZOGSPEAK sur ce PC et s'y connecte")
                        .clicked()
                {
                    self.host_server();
                    do_connect = self.connect_error.is_none();
                }
            });
        });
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
        self.ui_top_bar(ctx);
        self.ui_tree(ctx);
        egui::CentralPanel::default().show(ctx, |ui| {
            self.ui_screens(ui);
            self.ui_chat(ui);
        });
    }

    fn ui_top_bar(&mut self, ctx: &egui::Context) {
        let Some(v) = &self.view else { return };
        let (name, role, staff) = (v.name.clone(), v.my_role(), v.my_role() >= Role::Moderator);
        let fingerprint = v.fingerprint.clone();
        let can_create = v.perms.create_channels;
        let mut action = 0;
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.image((self.logo.id(), egui::vec2(22.0, 22.0)));
                ui.label(RichText::new(&name).strong().size(16.0))
                    .on_hover_text(format!("Empreinte du serveur :\n{fingerprint}"));
                if role > Role::Member {
                    ui.label(RichText::new(role.label()).color(ACCENT).small());
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Déconnexion").clicked() {
                        action = 1;
                    }
                    if ui.button("⚙ Réglages").clicked() {
                        action = 2;
                    }
                    ui.menu_button("Serveur", |ui| {
                        if ui.button("🔑 Utiliser une clé de privilège…").clicked() {
                            action = 3;
                            ui.close();
                        }
                        if can_create && ui.button("➕ Créer un canal…").clicked() {
                            action = 4;
                            ui.close();
                        }
                        if staff && ui.button("🚫 Bannissements…").clicked() {
                            action = 5;
                            ui.close();
                        }
                    });
                });
            });
            ui.add_space(3.0);
        });
        match action {
            1 => self.disconnect(),
            2 => self.settings_open = true,
            3 => self.dialog = Dialog::PrivilegeKey(String::new()),
            4 => {
                self.dialog = Dialog::CreateChannel {
                    parent: None,
                    name: String::new(),
                    password: String::new(),
                    permanent: false,
                }
            }
            5 => {
                self.send(ClientMsg::ListBans);
                self.dialog = Dialog::Bans;
            }
            _ => {}
        }
    }

    fn ui_tree(&mut self, ctx: &egui::Context) {
        let speaking = self
            .controls
            .speaking
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let me_talking = self.controls.transmitting.load(Ordering::Relaxed);
        let mut actions: Vec<Action> = Vec::new();

        egui::SidePanel::left("tree")
            .resizable(true)
            .default_width(280.0)
            .min_width(210.0)
            .show(ctx, |ui| {
                // Barre de contrôle en bas du panneau.
                egui::TopBottomPanel::bottom("self_bar").show_inside(ui, |ui| {
                    ui.add_space(6.0);
                    self.ui_self_bar(ui, me_talking, &mut actions);
                    ui.add_space(4.0);
                });
                let Some(v) = &self.view else { return };
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        draw_channels(
                            ui,
                            v,
                            None,
                            0,
                            &speaking,
                            me_talking,
                            &self.controls,
                            &mut actions,
                        );
                    });
            });

        for a in actions {
            self.apply(a);
        }
    }

    fn ui_self_bar(&mut self, ui: &mut egui::Ui, me_talking: bool, actions: &mut Vec<Action>) {
        let Some(v) = &self.view else { return };
        let muted = self.controls.muted.load(Ordering::Relaxed);
        let deaf = self.controls.deafened.load(Ordering::Relaxed);
        let idle = Color32::from_gray(52);
        ui.horizontal(|ui| {
            let dot = if me_talking {
                GREEN
            } else {
                Color32::from_gray(70)
            };
            let (rect, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 5.0, dot);
            ui.label(RichText::new(v.nick(v.me)).strong());
        });
        ui.horizontal(|ui| {
            let mic =
                egui::Button::new(if muted { "🔇 Micro" } else { "🎤 Micro" }).fill(if muted {
                    RED.gamma_multiply(0.45)
                } else {
                    idle
                });
            if ui
                .add(mic)
                .on_hover_text("Couper / activer le micro")
                .clicked()
            {
                actions.push(Action::ToggleMute);
            }
            let snd = egui::Button::new(if deaf { "🔕 Son" } else { "🔊 Son" }).fill(if deaf {
                RED.gamma_multiply(0.45)
            } else {
                idle
            });
            if ui
                .add(snd)
                .on_hover_text("Couper / activer le son")
                .clicked()
            {
                actions.push(Action::ToggleDeaf);
            }
            if v.perms.screen_share {
                let share = egui::Button::new(if v.sharing {
                    "⏹ Écran"
                } else {
                    "🖥 Écran"
                })
                .fill(if v.sharing {
                    GREEN.gamma_multiply(0.45)
                } else {
                    idle
                });
                if ui
                    .add(share)
                    .on_hover_text("Partager votre écran avec le canal / arrêter")
                    .clicked()
                {
                    actions.push(Action::ToggleShare);
                }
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
                    let dm = v.dms.entry(id).or_default();
                    dm.name = name;
                    dm.unread = 0;
                    v.active_dm = Some(id);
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
            Action::ToggleMute => {
                let now = !self.controls.muted.load(Ordering::Relaxed);
                self.controls.muted.store(now, Ordering::Relaxed);
                if !now {
                    self.controls.deafened.store(false, Ordering::Relaxed);
                }
                self.sync_state();
            }
            Action::ToggleDeaf => {
                let now = !self.controls.deafened.load(Ordering::Relaxed);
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
        let mut file_actions: Vec<(bool, FileInfo)> = Vec::new();
        let mut switch_to: Option<Option<ClientId>> = None;
        let mut close_dm = None;
        let mut pick_files = false;
        let mut send_now = false;

        // Onglets : canal + messages privés.
        if let Some(v) = &self.view {
            ui.horizontal_wrapped(|ui| {
                let label = format!("# {}", v.channel_name(v.my_channel()));
                if ui
                    .selectable_label(v.active_dm.is_none(), RichText::new(label).strong())
                    .clicked()
                {
                    switch_to = Some(None);
                }
                for (id, dm) in &v.dms {
                    let mut text = RichText::new(format!("@ {}", dm.name));
                    if dm.unread > 0 {
                        text = RichText::new(format!("@ {} ({})", dm.name, dm.unread))
                            .color(ACCENT)
                            .strong();
                    }
                    let r = ui.selectable_label(v.active_dm == Some(*id), text);
                    if r.clicked() {
                        switch_to = Some(Some(*id));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Fermer la conversation").clicked() {
                            close_dm = Some(*id);
                            ui.close();
                        }
                    });
                }
            });
            ui.separator();
        }

        // Zone de saisie (en bas), transferts en cours juste au-dessus.
        egui::TopBottomPanel::bottom("chat_input")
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
                            .text(format!(
                                "{verb} de {} : {} / {}",
                                t.name,
                                fmt_size(t.done),
                                fmt_size(t.total)
                            ))
                            .desired_height(16.0),
                    );
                }
                ui.horizontal(|ui| {
                    let can_upload = self.view.as_ref().is_some_and(|v| v.perms.upload);
                    if ui
                        .add_enabled(can_upload, egui::Button::new("📎"))
                        .on_hover_text("Envoyer un fichier (ou glissez-le dans la fenêtre)")
                        .clicked()
                    {
                        pick_files = true;
                    }
                    let send_w = 96.0;
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.chat_input)
                            .hint_text("Écrire un message…")
                            .char_limit(2000)
                            .desired_width((ui.available_width() - send_w).max(60.0)),
                    );
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        send_now = true;
                        r.request_focus();
                    }
                    if ui
                        .add(egui::Button::new("Envoyer").fill(ACCENT.gamma_multiply(0.8)))
                        .clicked()
                    {
                        send_now = true;
                    }
                });
                ui.add_space(4.0);
            });

        // Messages.
        let stick = std::mem::take(&mut self.scroll_to_bottom);
        let Some(v) = &self.view else { return };
        let lines: &[Line] = match v.active_dm {
            Some(id) => v.dms.get(&id).map(|d| d.lines.as_slice()).unwrap_or(&[]),
            None => &v.channel_log,
        };
        let images = &self.images;
        let mut area = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .stick_to_bottom(true);
        if stick {
            area = area.vertical_scroll_offset(f32::MAX);
        }
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if lines.is_empty() {
                ui.add_space(20.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Aucun message pour l'instant. Dites bonjour !").color(DIM),
                    );
                });
            }
            let mut last_author: Option<(String, u64)> = None;
            for line in lines {
                match line {
                    Line::Info(text) => {
                        ui.label(RichText::new(text).color(DIM).italics().small());
                        last_author = None;
                    }
                    Line::Msg(m) => {
                        // Regroupe les messages successifs d'un même auteur.
                        let grouped = last_author.as_ref().is_some_and(|(n, t)| {
                            *n == m.from_name && m.time.saturating_sub(*t) < 300
                        });
                        if !grouped {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&m.from_name)
                                        .strong()
                                        .color(name_color(&m.from_name)),
                                );
                                ui.label(RichText::new(fmt_time(m.time)).color(DIM).small());
                                if m.target == ChatTarget::Server {
                                    ui.label(
                                        RichText::new("annonce serveur").color(ACCENT).small(),
                                    );
                                }
                            });
                        }
                        last_author = Some((m.from_name.clone(), m.time));
                        if !m.text.is_empty() {
                            ui.add(egui::Label::new(&m.text).wrap());
                        }
                        if let Some(f) = &m.file {
                            draw_attachment(ui, f, images, &mut file_actions);
                        }
                    }
                }
            }
            ui.add_space(4.0);
        });

        if let Some(to) = switch_to {
            if let Some(v) = &mut self.view {
                v.active_dm = to;
                if let Some(dm) = to.and_then(|id| v.dms.get_mut(&id)) {
                    dm.unread = 0;
                }
            }
            self.scroll_to_bottom = true;
        }
        if let Some(id) = close_dm
            && let Some(v) = &mut self.view
        {
            v.dms.remove(&id);
            if v.active_dm == Some(id) {
                v.active_dm = None;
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
        egui::Window::new("Réglages")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(440.0)
            .show(ctx, |ui| {
                let s = &mut self.settings;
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
                    let color = if level > s.vad_db { GREEN } else { Color32::from_gray(110) };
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
                                ui.label(RichText::new("appuyez sur une touche…").color(ACCENT));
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
                    RichText::new("Pris en compte à la prochaine connexion.").color(DIM).small(),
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
        if changed {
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
        let admin = self
            .view
            .as_ref()
            .is_some_and(|v| v.my_role() == Role::Admin);
        let modal = egui::Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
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
                                .color(DIM)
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
                            egui::Button::new("J'accepte").fill(ACCENT.gamma_multiply(0.8));
                        if ui.add(accept).clicked() {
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
                    let fill = if t.error {
                        Color32::from_rgb(92, 38, 38)
                    } else {
                        Color32::from_rgb(36, 56, 92)
                    };
                    egui::Frame::popup(ui.style()).fill(fill).show(ui, |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&t.text).color(Color32::WHITE)).wrap(),
                        );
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
    actions: &mut Vec<Action>,
) {
    if depth > 12 {
        return;
    }
    let my_role = v.my_role();
    let staff = my_role >= Role::Moderator;
    for ch in v.channels.values().filter(|c| c.parent == parent) {
        let mut members: Vec<&ClientInfo> =
            v.clients.values().filter(|c| c.channel == ch.id).collect();
        members.sort_by_key(|c| c.nickname.to_lowercase());
        let current = v.my_channel() == ch.id;

        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 16.0);
            let mut label = format!("{} {}", if ch.has_password { "🔒" } else { "#" }, ch.name);
            if let Some(max) = ch.max_clients {
                label.push_str(&format!("  {}/{max}", members.len()));
            }
            let mut text = RichText::new(label);
            if current {
                text = text.strong().color(Color32::WHITE);
            }
            let r = ui
                .selectable_label(current, text)
                .on_hover_text(if current {
                    "Vous êtes ici"
                } else {
                    "Double-cliquez pour rejoindre"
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
        });

        for c in members {
            let is_me = c.id == v.me;
            let talking = if is_me {
                me_talking
            } else {
                speaking.contains(&c.id)
            };
            ui.horizontal(|ui| {
                ui.add_space(depth as f32 * 16.0 + 18.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                let dot = if talking {
                    GREEN
                } else if c.muted || c.deafened {
                    RED.gamma_multiply(0.7)
                } else {
                    Color32::from_gray(80)
                };
                ui.painter().circle_filled(rect.center(), 4.5, dot);
                let mut text = RichText::new(&c.nickname);
                if talking {
                    text = text.color(GREEN);
                }
                if is_me {
                    text = text.strong();
                }
                let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                if c.role == Role::Admin {
                    ui.label(RichText::new("★").color(Color32::from_rgb(240, 190, 70)))
                        .on_hover_text("Administrateur");
                } else if c.role == Role::Moderator {
                    ui.label(RichText::new("◆").color(ACCENT))
                        .on_hover_text("Modérateur");
                }
                if c.deafened {
                    ui.label(RichText::new("🔕").small())
                        .on_hover_text("Son coupé");
                } else if c.muted {
                    ui.label(RichText::new("🔇").small())
                        .on_hover_text("Micro coupé");
                }
                if c.sharing && !is_me {
                    let watching = v.watching.contains(&c.id);
                    let b = egui::Button::new(RichText::new("🖥 Voir").small()).fill(if watching {
                        GREEN.gamma_multiply(0.4)
                    } else {
                        ACCENT.gamma_multiply(0.5)
                    });
                    let r = ui.add_enabled(current, b).on_hover_text(if current {
                        "Regarder son écran"
                    } else {
                        "Rejoignez son canal pour regarder son écran"
                    });
                    if r.clicked() {
                        actions.push(Action::Watch(c.id));
                    }
                } else if c.sharing {
                    ui.label(RichText::new("🖥").small().color(GREEN))
                        .on_hover_text("Vous partagez votre écran");
                }
                if !is_me {
                    if r.double_clicked() {
                        actions.push(Action::OpenDm(c.id));
                    }
                    r.context_menu(|ui| {
                        ui.label(RichText::new(&c.nickname).strong());
                        let short = &c.identity[..c.identity.len().min(12)];
                        ui.label(RichText::new(format!("ID {short}")).small().color(DIM));
                        ui.separator();
                        if ui.button("✉ Message privé").clicked() {
                            actions.push(Action::OpenDm(c.id));
                            ui.close();
                        }
                        if c.sharing && current && ui.button("🖥 Regarder son écran").clicked() {
                            actions.push(Action::Watch(c.id));
                            ui.close();
                        }
                        if let Ok(mut vols) = controls.user_volume.lock() {
                            let mut vol = vols.get(&c.id).copied().unwrap_or(1.0);
                            let slider = egui::Slider::new(&mut vol, 0.0..=2.0).text("Volume");
                            if ui.add(slider).changed() {
                                vols.insert(c.id, vol);
                            }
                        }
                        if staff && c.role < my_role {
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
                                    if ui.radio(c.role == role, capitalize(role.label())).clicked()
                                    {
                                        actions.push(Action::SetRole(c.id, role));
                                        ui.close();
                                    }
                                }
                            });
                        }
                    });
                }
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
                    ui.label(RichText::new(format!("Chargement de {}…", f.name)).color(DIM));
                });
                return;
            }
            _ => {}
        }
    }
    let icon = if f.is_image() {
        "🖼"
    } else if f.mime.starts_with("video/") {
        "🎞"
    } else if f.mime.starts_with("audio/") {
        "🎵"
    } else {
        "📄"
    };
    egui::Frame::group(ui.style())
        .inner_margin(8.0)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon).size(22.0));
                ui.vertical(|ui| {
                    ui.label(RichText::new(&f.name).strong());
                    ui.label(RichText::new(fmt_size(f.size)).color(DIM).small());
                });
                if safe_to_open(f) {
                    let label = if f.is_image() { "Afficher" } else { "Ouvrir" };
                    if ui.button(label).clicked() {
                        actions.push((true, f.clone()));
                    }
                }
                if ui.button("Enregistrer…").clicked() {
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
        let button = egui::Button::new(ok).fill(ACCENT.gamma_multiply(0.8));
        if ui.add_enabled(enabled, button).clicked() {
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
    PALETTE[h as usize % PALETTE.len()]
}

//! Session client : tout le réseau et l'audio tournent dans un thread dédié.
//! L'interface envoie des [`Command`] et reçoit des [`Event`].

use crate::audio::{self, AudioOptions, Controls};
use crate::net;
use crate::saver::{self, Brake};
use crate::screen::{self, ScreenView, ShareOptions, Source};
use crate::share_audio::Target;
use crate::traffic::{self, Use};
use anyhow::{Context, Result, anyhow, bail};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use zogmate_proto::{
    ChatTarget, ClientId, ClientMsg, FileInfo, MIN_PROTOCOL_VERSION, PROTOCOL_VERSION,
    ScreenStreamHeader, ServerMsg, StreamRequest, StreamResponse, decode_screen_frame,
    encode_screen_frame, guess_mime, read_msg, read_screen_frame_raw, sanitize_filename,
    screen_frame_h264, write_msg,
};

/// À quoi servira un fichier déposé sans être publié.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deposit {
    /// Image du serveur (administrateur).
    Icon,
    Banner,
    /// Mon image de profil.
    Avatar,
}

pub enum Command {
    /// Message de contrôle simple (rejoindre un canal, chat, modération…).
    Send(ClientMsg),
    /// Choisit à qui vont mes chuchotements (voir [`whisper`]).
    Whisper(Option<ClientId>),
    /// Envoie un fichier puis le publie dans le chat.
    SendFile {
        target: ChatTarget,
        path: PathBuf,
        text: String,
        marks: zogmate_proto::Marks,
    },
    /// Dépose un fichier sur le serveur sans le publier dans le chat.
    Upload {
        kind: Deposit,
        path: PathBuf,
    },
    /// Télécharge un fichier vers `dest`.
    Download {
        file: FileInfo,
        dest: PathBuf,
    },
    StartShare(ShareOptions),
    /// Partage autre chose sans interrompre le partage en cours (en démarre un
    /// s'il vient de s'arrêter).
    ChangeShare(ShareOptions),
    /// Déplace la webcam jointe au partage en cours, sans rien reprendre d'autre.
    PlaceCamera(screen::CameraPlace),
    StopShare,
    Watch(ClientId),
    Unwatch(ClientId),
    /// Rend le micro et la sortie sans quitter le serveur, ou les reprend.
    /// Répond une fois que c'est fait.
    Aside(bool, std::sync::mpsc::Sender<()>),
    Disconnect,
}

#[derive(Debug)]
pub enum Event {
    Connected {
        fingerprint: String,
        first_time: bool,
    },
    /// Un nom de domaine, plus court que l'adresse tapée, mène aussi au serveur.
    Shorter(String),
    /// Le serveur est sur la machine de la passerelle web du projet.
    BesideGateway,
    Server(ServerMsg),
    /// Le micro ou la sortie manque : on reste connecté, et il est repris dès
    /// qu'il revient.
    AudioError(String),
    Transfer {
        id: u64,
        name: String,
        done: u64,
        total: u64,
        upload: bool,
    },
    UploadDone {
        id: u64,
    },
    /// Un fichier est déposé : reste à dire au serveur à quoi il sert.
    Deposited {
        kind: Deposit,
        file: FileInfo,
    },
    DownloadDone {
        id: u64,
        file: FileInfo,
        path: PathBuf,
    },
    TransferFailed {
        id: u64,
        name: String,
        error: String,
    },
    ShareStarted,
    /// Le partage montre maintenant cette source.
    ShareChanged(Source),
    /// La nouvelle source n'a pas pu s'ouvrir ; le partage n'a pas bougé.
    ShareChangeFailed(String),
    ShareStopped {
        error: Option<String>,
        /// C'est la connexion qui a coupé : il reprendra avec elle.
        lost: bool,
    },
    /// Le son du partage n'a pas pu démarrer (l'image continue).
    ShareSoundFailed(String),
    /// Le partage continue, sans la webcam.
    ShareCameraFailed(String),
    /// Ce que capte le son de mon partage.
    ShareHearing(crate::share_audio::Hearing),
    /// Le flux d'écran d'un utilisateur s'est terminé.
    ScreenEnded {
        sharer: ClientId,
    },
    Disconnected {
        reason: String,
        /// Coupure subie (réseau, serveur qui redémarre) : revenir a un sens.
        /// Faux après un départ voulu, une expulsion ou un refus.
        lost: bool,
    },
}

/// Refus auquel insister ne changerait rien.
#[derive(Debug)]
struct Refused(String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

pub struct ConnectParams {
    pub server: String,
    pub nickname: String,
    pub password: Option<String>,
    /// Dossier de configuration (identité, serveurs connus).
    pub home: PathBuf,
    pub audio: AudioOptions,
    pub controls: Arc<Controls>,
    /// Appelé à chaque nouvel événement (pour réveiller l'interface).
    pub notify: Arc<dyn Fn() + Send + Sync>,
    /// Voit passer chaque évènement avant l'interface, sans l'attendre.
    pub follow: Arc<dyn Fn(&Event) + Send + Sync>,
}

/// De quoi régler un serveur sans y entrer.
pub struct ManageParams {
    pub server: String,
    pub nickname: String,
    pub password: Option<String>,
    pub home: PathBuf,
    pub controls: Arc<Controls>,
    pub notify: Arc<dyn Fn() + Send + Sync>,
}

/// Largeur maximale de l'aperçu de mon partage.
const PREVIEW_WIDTH: usize = 1280;

pub type Screens = Arc<Mutex<HashMap<ClientId, ScreenView>>>;

pub struct Session {
    cmd: mpsc::UnboundedSender<Command>,
    pub events: std::sync::mpsc::Receiver<Event>,
    pub controls: Arc<Controls>,
    /// Écrans partagés en cours de visionnage.
    pub screens: Screens,
    /// Aperçu de mon propre partage d'écran.
    pub preview: Arc<Mutex<ScreenView>>,
    /// Faux : l'aperçu est masqué, il n'est plus calculé.
    pub show_preview: Arc<AtomicBool>,
    next_transfer: Arc<AtomicU64>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Session {
    pub fn connect(params: ConnectParams) -> Session {
        let (notify, follow) = (params.notify.clone(), params.follow.clone());
        Self::launch(params.controls.clone(), notify, follow, |rx, ctx| {
            run(params, rx, ctx)
        })
    }

    /// Ouvre les réglages d'un serveur sans y entrer. Seules les commandes
    /// `Send`, `Upload` et `Download` y servent.
    pub fn manage(params: ManageParams) -> Session {
        let (controls, notify) = (params.controls.clone(), params.notify.clone());
        let mut s = Self::launch(controls, notify, Arc::new(|_| {}), |rx, ctx| {
            manage(params, rx, ctx)
        });
        // Rien à libérer avant la suite : fermer n'attend pas le réseau.
        s.thread = None;
        s
    }

    fn launch<F>(
        controls: Arc<Controls>,
        notify: Arc<dyn Fn() + Send + Sync>,
        follow: Arc<dyn Fn(&Event) + Send + Sync>,
        job: impl FnOnce(mpsc::UnboundedReceiver<Command>, Ctx) -> F + Send + 'static,
    ) -> Session
    where
        F: Future<Output = Result<(String, bool)>>,
    {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let (ev_tx, ev_rx) = std::sync::mpsc::channel();
        let screens: Screens = Arc::default();
        let preview: Arc<Mutex<ScreenView>> = Arc::default();
        let show_preview = Arc::new(AtomicBool::new(true));
        let next_transfer = Arc::new(AtomicU64::new(1));
        let ctx = Ctx {
            events: ev_tx,
            notify,
            follow,
            screens: screens.clone(),
            preview: preview.clone(),
            show_preview: show_preview.clone(),
            next_transfer: next_transfer.clone(),
        };
        let thread = std::thread::Builder::new()
            .name("zog-session".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        ctx.emit(Event::Disconnected {
                            reason: e.to_string(),
                            lost: false,
                        });
                        return;
                    }
                };
                let (reason, lost) = match rt.block_on(job(cmd_rx, ctx.clone())) {
                    Ok(end) => end,
                    Err(e) => (
                        format!("{e:#}"),
                        !e.is::<Refused>() && !e.to_string().contains(net::IDENTITY_CHANGED),
                    ),
                };
                ctx.emit(Event::Disconnected { reason, lost });
            })
            .expect("création du thread de session");
        Session {
            cmd: cmd_tx,
            events: ev_rx,
            controls,
            screens,
            preview,
            show_preview,
            next_transfer,
            thread: Some(thread),
        }
    }

    pub fn send(&self, cmd: Command) {
        let _ = self.cmd.send(cmd);
    }

    /// Pour envoyer des commandes depuis un autre fil.
    pub fn sender(&self) -> mpsc::UnboundedSender<Command> {
        self.cmd.clone()
    }

    pub fn msg(&self, msg: ClientMsg) {
        self.send(Command::Send(msg));
    }

    /// Met la connexion de côté le temps d'un appel : elle reste ouverte, sans
    /// micro ni son. Attend que le micro et la sortie soient libres.
    pub fn step_aside(&self) {
        let (done, wait) = std::sync::mpsc::channel();
        self.send(Command::Aside(true, done));
        let _ = wait.recv();
    }

    /// Reprend le micro et la sortie.
    pub fn step_back(&self) {
        let (done, _) = std::sync::mpsc::channel();
        self.send(Command::Aside(false, done));
    }

    /// Identifiant qu'aura le prochain transfert (pour suivre sa progression).
    pub fn peek_transfer_id(&self) -> u64 {
        self.next_transfer.load(Ordering::Relaxed)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.cmd.send(Command::Disconnect);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Dit au serveur à qui vont mes chuchotements, s'il ne le sait pas déjà.
pub fn whisper(
    controls: &Controls,
    link: &mpsc::UnboundedSender<Command>,
    target: Option<ClientId>,
) {
    if controls.whisper.ask(target.unwrap_or(0)) {
        let _ = link.send(Command::Whisper(target));
    }
}

/// Appel direct : fait sonner le salon privé d'un ami (`server` au format
/// `ami:<clé de rendez-vous>:<identité>`) en lui indiquant où nous rejoindre.
pub fn ring_blocking(
    server: &str,
    home: &std::path::Path,
    nickname: &str,
    ticket: &str,
) -> Result<()> {
    ring_if(server, home, nickname, ticket, || true)
}

/// Comme [`ring_blocking`], mais demande `still` une fois l'ami joint, juste
/// avant de sonner : l'appel a pu être abandonné entre-temps.
pub fn ring_if(
    server: &str,
    home: &std::path::Path,
    nickname: &str,
    ticket: &str,
    still: impl FnOnce() -> bool,
) -> Result<()> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async {
        let c = net::connect(server, home).await?;
        if !still() {
            c.conn.close(0u32.into(), b"");
            let _ = tokio::time::timeout(Duration::from_secs(1), c.endpoint.wait_idle()).await;
            return Ok(());
        }
        ring(c, nickname, ticket).await
    })
}

/// Fait sonner le salon auquel on vient de se connecter.
pub async fn ring(c: net::Connected, nickname: &str, ticket: &str) -> Result<()> {
    let (mut send, mut recv) = c.conn.open_bi().await?;
    write_msg(
        &mut send,
        &ClientMsg::Ring {
            nickname: nickname.to_string(),
            ticket: ticket.to_string(),
        },
    )
    .await?;
    let answer = tokio::time::timeout(Duration::from_secs(8), read_msg::<ServerMsg>(&mut recv))
        .await
        .context("pas de réponse")??;
    c.conn.close(0u32.into(), b"");
    let _ = tokio::time::timeout(Duration::from_secs(1), c.endpoint.wait_idle()).await;
    match answer {
        Some(ServerMsg::Notice { .. }) => Ok(()),
        Some(ServerMsg::Rejected { reason }) => bail!("{reason}"),
        _ => bail!("réponse inattendue"),
    }
}

#[derive(Clone)]
struct Ctx {
    events: std::sync::mpsc::Sender<Event>,
    notify: Arc<dyn Fn() + Send + Sync>,
    follow: Arc<dyn Fn(&Event) + Send + Sync>,
    screens: Screens,
    preview: Arc<Mutex<ScreenView>>,
    show_preview: Arc<AtomicBool>,
    next_transfer: Arc<AtomicU64>,
}

impl Ctx {
    fn emit(&self, ev: Event) {
        (self.follow)(&ev);
        let _ = self.events.send(ev);
        (self.notify)();
    }
}

struct ShareHandle {
    stop: Arc<AtomicBool>,
    /// Source demandée en cours de partage, prise par le thread de capture.
    change: Arc<Mutex<Option<ShareOptions>>>,
    /// Nouvelle place de la webcam, prise à l'image suivante.
    place: Arc<Mutex<Option<screen::CameraPlace>>>,
}

/// Tant qu'on est sur un serveur, les sons passent par sa sortie audio.
struct MixedSounds(Arc<Controls>);

impl MixedSounds {
    fn new(controls: Arc<Controls>) -> Self {
        controls.mix_sounds(true);
        Self(controls)
    }
}

impl Drop for MixedSounds {
    fn drop(&mut self) {
        self.0.mix_sounds(false);
    }
}

async fn run(
    params: ConnectParams,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    ctx: Ctx,
) -> Result<(String, bool)> {
    // Version du protocole : la plus récente, puis la précédente si le
    // serveur est plus ancien (il refuse alors la connexion).
    let mut protocol = PROTOCOL_VERSION;
    let (conn, endpoint, fingerprint, first_time, mut send, mut recv, welcome) = loop {
        let net::Connected {
            conn,
            endpoint,
            fingerprint,
            first_time,
        } = net::connect(&params.server, &params.home).await?;
        let (mut send, mut recv) = conn.open_bi().await?;
        write_msg(
            &mut send,
            &ClientMsg::Hello {
                protocol,
                nickname: params.nickname.clone(),
                server_password: params.password.clone(),
                client_name: format!("Zogmate {}", env!("CARGO_PKG_VERSION")),
            },
        )
        .await?;
        let welcome =
            tokio::time::timeout(Duration::from_secs(10), read_msg::<ServerMsg>(&mut recv))
                .await
                .context("le serveur ne répond pas")??
                .context("connexion fermée par le serveur")?;
        match &welcome {
            ServerMsg::Welcome { .. } => {}
            ServerMsg::Rejected { reason }
                if protocol > MIN_PROTOCOL_VERSION
                    && reason.contains("ce serveur est trop ancien") =>
            {
                conn.close(0u32.into(), b"version");
                protocol -= 1;
                continue;
            }
            ServerMsg::Rejected { reason } => {
                let text = format!("connexion refusée : {reason}");
                // Une place peut se libérer ; le reste ne changera pas.
                if reason.contains("serveur plein") || reason.contains("trop de connexions") {
                    bail!(text);
                }
                return Err(Refused(text).into());
            }
            other => bail!("réponse inattendue du serveur : {other:?}"),
        }
        break (conn, endpoint, fingerprint, first_time, send, recv, welcome);
    };
    let controls = params.controls.clone();
    let mut sounds = Some(MixedSounds::new(controls.clone()));
    ctx.emit(Event::Connected {
        fingerprint,
        first_time,
    });
    ctx.emit(Event::Server(welcome));
    {
        let (teller, server) = (ctx.clone(), params.server.clone());
        tokio::spawn(async move {
            if let Some(name) = zogmate_server::alias::shorter(&server).await {
                teller.emit(Event::Shorter(name));
            }
        });
        let (ctx, ip) = (ctx.clone(), conn.remote_address().ip());
        tokio::spawn(async move {
            if zogmate_server::detour::beside_gateway(ip).await {
                ctx.emit(Event::BesideGateway);
            }
        });
    }

    controls.whisper.reset();
    let teller = ctx.clone();
    let tell = move |e| teller.emit(Event::AudioError(e));
    // Où vont les voix reçues. Vide pendant que la connexion est de côté.
    let ear: Arc<Mutex<Option<audio::VoiceRx>>> = Arc::default();
    let listen = || {
        let (options, link) = (params.audio.clone(), conn.clone());
        let audio = match audio::start(options, params.controls.clone(), link, tell.clone()) {
            Ok(a) => Some(a),
            Err(e) => {
                controls.mix_sounds(false);
                ctx.emit(Event::AudioError(format!("{e:#}")));
                None
            }
        };
        *ear.lock().unwrap() = audio.as_ref().map(|a| a.receiver());
        audio
    };
    let mut audio = listen();
    tokio::spawn(traffic::follow(conn.clone()));
    {
        let (voice_conn, ear) = (conn.clone(), ear.clone());
        tokio::spawn(async move {
            while let Ok(d) = voice_conn.read_datagram().await {
                traffic::received(Use::Sound, d.len());
                if let Some(rx) = &*ear.lock().unwrap() {
                    rx.on_datagram(&d);
                }
            }
        });
    }

    // Flux de contrôle : lecture.
    let (srv_tx, mut srv_rx) = mpsc::channel::<Result<Option<ServerMsg>>>(64);
    tokio::spawn(async move {
        loop {
            let r = read_msg::<ServerMsg>(&mut recv).await;
            let stop = !matches!(r, Ok(Some(_)));
            if srv_tx.send(r).await.is_err() || stop {
                break;
            }
        }
    });

    // Flux de contrôle : écriture (partagée avec les tâches d'envoi de fichiers).
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<ClientMsg>();
    tokio::spawn(async move {
        while let Some(m) = out_rx.recv().await {
            if write_msg(&mut send, &m).await.is_err() {
                break;
            }
        }
        let _ = send.finish();
    });

    if protocol >= 20 {
        let _ = out_tx.send(ClientMsg::CanH264(true));
    }

    // Partages d'écran entrants.
    {
        let conn = conn.clone();
        let ctx = ctx.clone();
        let controls = controls.clone();
        let link = out_tx.clone();
        let unread: Unread = Arc::default();
        tokio::spawn(async move {
            while let Ok(stream) = conn.accept_uni().await {
                let (ctx, controls) = (ctx.clone(), controls.clone());
                let (link, unread) = (link.clone(), unread.clone());
                tokio::spawn(watch_stream(stream, ctx, controls, link, unread));
            }
        });
    }

    let mut share: Option<ShareHandle> = None;
    let reason = loop {
        tokio::select! {
            msg = srv_rx.recv() => match msg {
                // De côté, les réglages du micro servent à l'appel.
                Some(Ok(Some(ServerMsg::WhisperTo { .. } | ServerMsg::WhisperAway { .. })))
                    if sounds.is_none() => {}
                Some(Ok(Some(ServerMsg::WhisperTo { target }))) => {
                    controls.whisper.answered(target.unwrap_or(0));
                }
                Some(Ok(Some(ServerMsg::WhisperAway { identity }))) => {
                    controls.whisper.answered(controls.whisper.away(&identity));
                }
                Some(Ok(Some(m))) => ctx.emit(Event::Server(m)),
                _ => break (close_reason(&conn), !dismissed(&conn)),
            },
            cmd = cmd_rx.recv() => match cmd {
                None | Some(Command::Disconnect) => break (String::new(), false),
                Some(Command::Send(m)) => { let _ = out_tx.send(m); }
                Some(Command::Aside(true, done)) => {
                    *ear.lock().unwrap() = None;
                    audio = None;
                    sounds = None;
                    let _ = done.send(());
                }
                Some(Command::Aside(false, done)) => {
                    if sounds.is_none() {
                        sounds = Some(MixedSounds::new(controls.clone()));
                        controls.whisper.reset();
                        audio = listen();
                    }
                    let _ = done.send(());
                }
                Some(Command::Whisper(target)) => {
                    let away = target.and_then(|id| controls.whisper.away_identity(id));
                    let _ = out_tx.send(match away {
                        Some(identity) => ClientMsg::SetWhisperAway { identity },
                        None => ClientMsg::SetWhisper { target },
                    });
                }
                Some(Command::SendFile { target, path, text, marks }) => {
                    let id = ctx.next_transfer.fetch_add(1, Ordering::Relaxed);
                    let (conn, ctx, out_tx) = (conn.clone(), ctx.clone(), out_tx.clone());
                    tokio::spawn(async move {
                        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        match upload(&conn, &ctx, id, &path).await {
                            Ok(info) => {
                                let file = Some(info.id);
                                let _ = out_tx.send(if marks == Default::default() {
                                    ClientMsg::Chat { target, text, file }
                                } else {
                                    ClientMsg::ChatMarked { target, text, file, marks }
                                });
                                ctx.emit(Event::UploadDone { id });
                            }
                            Err(e) => ctx.emit(Event::TransferFailed { id, name, error: format!("{e:#}") }),
                        }
                    });
                }
                Some(Command::Upload { kind, path }) => deposit(&conn, &ctx, kind, path),
                Some(Command::Download { file, dest }) => fetch(&conn, &ctx, file, dest),
                Some(Command::ChangeShare(opts))
                    if share.as_ref().is_some_and(|s| !s.stop.load(Ordering::Relaxed)) =>
                {
                    if let Some(s) = &share {
                        *s.place.lock().unwrap() = None;
                        *s.change.lock().unwrap() = Some(opts);
                    }
                }
                Some(Command::PlaceCamera(place)) => {
                    if let Some(s) = &share {
                        // Un changement pas encore pris part avec cette place.
                        if let Some(o) = s.change.lock().unwrap().as_mut() {
                            o.place_camera(place);
                        }
                        *s.place.lock().unwrap() = Some(place);
                    }
                }
                Some(Command::StartShare(opts) | Command::ChangeShare(opts)) => {
                    if let Some(old) = share.take() {
                        old.stop.store(true, Ordering::Relaxed);
                    }
                    let stop = Arc::new(AtomicBool::new(false));
                    let change = Arc::new(Mutex::new(None));
                    let place = Arc::new(Mutex::new(None));
                    share = Some(ShareHandle {
                        stop: stop.clone(),
                        change: change.clone(),
                        place: place.clone(),
                    });
                    let (conn, ctx) = (conn.clone(), ctx.clone());
                    tokio::spawn(async move {
                        let error = share_screen(&conn, &ctx, opts, stop, change, place).await.err().map(|e| format!("{e:#}"));
                        let lost = conn.close_reason().is_some();
                        ctx.emit(Event::ShareStopped { error, lost });
                    });
                }
                Some(Command::StopShare) => {
                    if let Some(old) = share.take() {
                        old.stop.store(true, Ordering::Relaxed);
                    }
                }
                Some(Command::Watch(client)) => {
                    let _ = out_tx.send(ClientMsg::ScreenWatch { client, watch: true });
                }
                Some(Command::Unwatch(client)) => {
                    let _ = out_tx.send(ClientMsg::ScreenWatch { client, watch: false });
                    ctx.screens.lock().unwrap().remove(&client);
                    controls.clips.forget(client);
                }
            },
        }
    };

    if let Some(s) = share.take() {
        s.stop.store(true, Ordering::Relaxed);
    }
    // De côté, le micro et la sortie sont à quelqu'un d'autre.
    drop(audio);
    drop(sounds);
    conn.close(0u32.into(), b"bye");
    let _ = tokio::time::timeout(Duration::from_secs(1), endpoint.wait_idle()).await;
    Ok(reason)
}

fn deposit(conn: &quinn::Connection, ctx: &Ctx, kind: Deposit, path: PathBuf) {
    let id = ctx.next_transfer.fetch_add(1, Ordering::Relaxed);
    let (conn, ctx) = (conn.clone(), ctx.clone());
    tokio::spawn(async move {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string());
        match upload(&conn, &ctx, id, &path).await {
            Ok(info) => {
                ctx.emit(Event::UploadDone { id });
                ctx.emit(Event::Deposited { kind, file: info });
            }
            Err(e) => ctx.emit(Event::TransferFailed {
                id,
                name: name.unwrap_or_default(),
                error: format!("{e:#}"),
            }),
        }
    });
}

fn fetch(conn: &quinn::Connection, ctx: &Ctx, file: FileInfo, dest: PathBuf) {
    let id = ctx.next_transfer.fetch_add(1, Ordering::Relaxed);
    let (conn, ctx) = (conn.clone(), ctx.clone());
    tokio::spawn(async move {
        match download(&conn, &ctx, id, &file, &dest).await {
            Ok(()) => ctx.emit(Event::DownloadDone {
                id,
                file,
                path: dest,
            }),
            Err(e) => {
                let _ = tokio::fs::remove_file(part_path(&dest)).await;
                ctx.emit(Event::TransferFailed {
                    id,
                    name: file.name,
                    error: format!("{e:#}"),
                })
            }
        }
    });
}

/// Le serveur ne connaît pas encore le bureau : ses réglages demandent d'y entrer.
pub const NO_DESK: &str = "ce serveur est trop ancien pour ouvrir ses réglages sans y entrer";

/// Règle un serveur sans y être : ni voix, ni partage, et personne ne me voit.
async fn manage(
    params: ManageParams,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    ctx: Ctx,
) -> Result<(String, bool)> {
    let c = tokio::select! {
        c = net::connect(&params.server, &params.home) => c?,
        // Rien d'autre n'est demandé avant la réponse du serveur.
        _ = cmd_rx.recv() => return Ok((String::new(), false)),
    };
    if c.first_time {
        net::forget_server(&params.home, &params.server);
    }
    let out = at_desk(&params, &c, cmd_rx, &ctx).await;
    c.conn.close(0u32.into(), b"");
    let _ = tokio::time::timeout(Duration::from_secs(1), c.endpoint.wait_idle()).await;
    out
}

async fn at_desk(
    params: &ManageParams,
    c: &net::Connected,
    mut cmd_rx: mpsc::UnboundedReceiver<Command>,
    ctx: &Ctx,
) -> Result<(String, bool)> {
    let (mut send, mut recv) = c.conn.open_bi().await?;
    let hello = ClientMsg::Manage {
        protocol: PROTOCOL_VERSION,
        nickname: params.nickname.clone(),
        password: params.password.clone(),
    };
    write_msg(&mut send, &hello).await?;
    let first = tokio::time::timeout(Duration::from_secs(10), read_msg::<ServerMsg>(&mut recv))
        .await
        .context("le serveur ne répond pas")?;
    let welcome = match first {
        Ok(Some(m @ ServerMsg::Welcome { .. })) => m,
        Ok(Some(ServerMsg::Rejected { reason })) => {
            return Err(Refused(format!("connexion refusée : {reason}")).into());
        }
        // Un serveur d'avant ferme à ce message, qu'il ne comprend pas.
        _ => return Err(Refused(NO_DESK.into()).into()),
    };
    ctx.emit(Event::Connected {
        fingerprint: c.fingerprint.clone(),
        first_time: false,
    });
    ctx.emit(Event::Server(welcome));
    // Lu à part : une lecture interrompue perdrait le début d'un message.
    let (heard, mut hears) = mpsc::channel::<ServerMsg>(64);
    tokio::spawn(async move {
        while let Ok(Some(m)) = read_msg::<ServerMsg>(&mut recv).await {
            if heard.send(m).await.is_err() {
                break;
            }
        }
    });
    loop {
        tokio::select! {
            msg = hears.recv() => match msg {
                Some(m) => ctx.emit(Event::Server(m)),
                None => {
                    // La fin du flux peut arriver juste avant la raison du départ.
                    let _ = tokio::time::timeout(Duration::from_secs(1), c.conn.closed()).await;
                    return Ok((close_reason(&c.conn), !dismissed(&c.conn)));
                }
            },
            cmd = cmd_rx.recv() => match cmd {
                None | Some(Command::Disconnect) => {
                    // Ce qui vient d'être enregistré part avant l'adieu.
                    let _ = send.finish();
                    let _ = tokio::time::timeout(Duration::from_secs(2), send.stopped()).await;
                    return Ok((String::new(), false));
                }
                Some(Command::Send(m)) => write_msg(&mut send, &m).await?,
                Some(Command::Upload { kind, path }) => deposit(&c.conn, ctx, kind, path),
                Some(Command::Download { file, dest }) => fetch(&c.conn, ctx, file, dest),
                // Le reste demande d'être entré.
                Some(_) => {}
            },
        }
    }
}

/// Expulsé (2) ou banni (3) : ce n'est pas une panne.
fn dismissed(conn: &quinn::Connection) -> bool {
    matches!(conn.close_reason(), Some(quinn::ConnectionError::ApplicationClosed(c))
        if matches!(c.error_code.into_inner(), 2 | 3))
}

/// Raison lisible de la fin de connexion (expulsion, arrêt du serveur…).
fn close_reason(conn: &quinn::Connection) -> String {
    match conn.close_reason() {
        Some(quinn::ConnectionError::ApplicationClosed(c)) => {
            let text = String::from_utf8_lossy(&c.reason).to_string();
            match text.as_str() {
                "" | "bye" => "le serveur a fermé la connexion".into(),
                _ => text,
            }
        }
        Some(quinn::ConnectionError::TimedOut) => {
            "connexion perdue (plus de réponse du serveur)".into()
        }
        Some(e) => format!("connexion perdue : {e}"),
        None => "le serveur a fermé la connexion".into(),
    }
}

fn part_path(dest: &std::path::Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

async fn upload(
    conn: &quinn::Connection,
    ctx: &Ctx,
    id: u64,
    path: &std::path::Path,
) -> Result<FileInfo> {
    let mut file = tokio::fs::File::open(path)
        .await
        .context("ouverture du fichier")?;
    let size = file.metadata().await?.len();
    let name = sanitize_filename(
        &path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
    );
    let (mut send, mut recv) = conn.open_bi().await?;
    write_msg(
        &mut send,
        &StreamRequest::Upload {
            name: name.clone(),
            size,
            mime: guess_mime(&name).into(),
        },
    )
    .await?;
    match read_msg::<StreamResponse>(&mut recv)
        .await?
        .context("pas de réponse")?
    {
        StreamResponse::UploadReady => {}
        StreamResponse::Error { message } => bail!("{message}"),
        other => bail!("réponse inattendue : {other:?}"),
    }
    let mut buf = vec![0u8; 64 * 1024];
    let mut brake = Brake::default();
    let mut done = 0u64;
    let mut last = Instant::now();
    ctx.emit(Event::Transfer {
        id,
        name: name.clone(),
        done,
        total: size,
        upload: true,
    });
    loop {
        let piece = saver::piece(buf.len());
        let n = file.read(&mut buf[..piece]).await?;
        if n == 0 {
            break;
        }
        send.write_all(&buf[..n])
            .await
            .map_err(|_| anyhow!("envoi interrompu"))?;
        traffic::sent(Use::Files, n);
        brake.upload(n).await;
        done += n as u64;
        if last.elapsed() > Duration::from_millis(100) {
            last = Instant::now();
            ctx.emit(Event::Transfer {
                id,
                name: name.clone(),
                done,
                total: size,
                upload: true,
            });
        }
    }
    if done != size {
        bail!("le fichier a changé pendant l'envoi");
    }
    match read_msg::<StreamResponse>(&mut recv)
        .await?
        .context("pas de réponse")?
    {
        StreamResponse::UploadDone(info) => {
            let _ = send.finish();
            Ok(info)
        }
        StreamResponse::Error { message } => bail!("{message}"),
        other => bail!("réponse inattendue : {other:?}"),
    }
}

async fn download(
    conn: &quinn::Connection,
    ctx: &Ctx,
    id: u64,
    file: &FileInfo,
    dest: &std::path::Path,
) -> Result<()> {
    let (mut send, mut recv) = conn.open_bi().await?;
    write_msg(
        &mut send,
        &StreamRequest::Download {
            file_id: file.id.clone(),
        },
    )
    .await?;
    let _ = send.finish();
    let info = match read_msg::<StreamResponse>(&mut recv)
        .await?
        .context("pas de réponse")?
    {
        StreamResponse::DownloadReady(info) => info,
        StreamResponse::Error { message } => bail!("{message}"),
        other => bail!("réponse inattendue : {other:?}"),
    };
    if let Some(dir) = dest.parent() {
        tokio::fs::create_dir_all(dir).await.ok();
    }
    let part = part_path(dest);
    let mut out = tokio::fs::File::create(&part)
        .await
        .context("création du fichier")?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut brake = Brake::default();
    let mut done = 0u64;
    let mut last = Instant::now();
    while let Some(n) = recv
        .read(&mut buf)
        .await
        .map_err(|_| anyhow!("téléchargement interrompu"))?
    {
        done += n as u64;
        if done > info.size {
            bail!("le serveur envoie plus de données que prévu");
        }
        out.write_all(&buf[..n]).await?;
        traffic::received(Use::Files, n);
        brake.download(n).await;
        if last.elapsed() > Duration::from_millis(100) {
            last = Instant::now();
            ctx.emit(Event::Transfer {
                id,
                name: info.name.clone(),
                done,
                total: info.size,
                upload: false,
            });
        }
    }
    out.flush().await?;
    drop(out);
    if done != info.size {
        bail!("téléchargement incomplet");
    }
    tokio::fs::rename(&part, dest).await?;
    Ok(())
}

/// Son d'un partage, dans son propre thread ; il s'arrête avec cette valeur.
struct ShareSound {
    target: Option<Target>,
    seq: Arc<AtomicU16>,
    running: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
}

impl ShareSound {
    /// Fait suivre le son de ce qui est partagé. Rien ne bouge si c'est déjà
    /// ce son-là (d'un écran à l'autre, par exemple).
    fn follow(&mut self, opts: &ShareOptions, conn: &quinn::Connection, ctx: &Ctx) {
        let target = match opts.source {
            _ if !opts.audio => None,
            screen::Source::Camera(_) | screen::Source::Fed => None,
            screen::Source::Pattern => Some(Target::Tone),
            screen::Source::Window(_) if opts.all_sound => Some(Target::Desktop),
            screen::Source::Window(_) => match screen::source_pid(opts.source) {
                Some(pid) => crate::share_audio::of_program(pid),
                None => {
                    ctx.emit(Event::ShareSoundFailed(
                        "programme de la fenêtre introuvable".into(),
                    ));
                    None
                }
            },
            _ => Some(Target::Desktop),
        };
        let alive = self.running.as_ref().is_some_and(|(_, t)| !t.is_finished());
        if target == self.target && (alive || target.is_none()) {
            return;
        }
        self.target = target;
        let old = self.running.take();
        if let Some((stop, _)) = &old {
            stop.store(true, Ordering::Relaxed);
        }
        let Some(target) = target else { return };
        let stop = Arc::new(AtomicBool::new(false));
        let (conn, ctx, seq, flag) = (conn.clone(), ctx.clone(), self.seq.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("zog-share-son".into())
            .spawn(move || {
                // Jamais deux sons à la fois.
                if let Some((_, old)) = old {
                    let _ = old.join();
                }
                if let Err(e) = crate::share_audio::run(target, conn, flag.clone(), seq, |h| {
                    ctx.emit(Event::ShareHearing(h))
                }) && !flag.load(Ordering::Relaxed)
                {
                    ctx.emit(Event::ShareSoundFailed(format!("{e:#}")));
                }
            });
        self.running = thread.ok().map(|t| (stop, t));
    }
}

impl Drop for ShareSound {
    fn drop(&mut self) {
        if let Some((stop, _)) = &self.running {
            stop.store(true, Ordering::Relaxed);
        }
    }
}

async fn share_screen(
    conn: &quinn::Connection,
    ctx: &Ctx,
    mut opts: ShareOptions,
    stop: Arc<AtomicBool>,
    change: Arc<Mutex<Option<ShareOptions>>>,
    place: Arc<Mutex<Option<screen::CameraPlace>>>,
) -> Result<()> {
    let (mut send, mut recv) = conn.open_bi().await?;
    let request = match opts.reach {
        Some((reach, channel)) => StreamRequest::ScreenShareTo { reach, channel },
        None => StreamRequest::ScreenShare,
    };
    write_msg(&mut send, &request).await?;
    match read_msg::<StreamResponse>(&mut recv)
        .await?
        .context("pas de réponse")?
    {
        StreamResponse::ScreenReady => {}
        StreamResponse::Error { message } => bail!("{message}"),
        other => bail!("réponse inattendue : {other:?}"),
    }

    // Le serveur demande une image complète quand un spectateur arrive, et dit si
    // tous ceux qui regardent lisent le H.264.
    let force_key = Arc::new(AtomicBool::new(true));
    let video = Arc::new(AtomicBool::new(false));
    // Le serveur a mis fin au partage : ni celui qui partage, ni une panne d'ici.
    let ended = Arc::new(AtomicBool::new(false));
    {
        let (force_key, video, stop) = (force_key.clone(), video.clone(), stop.clone());
        let ended = ended.clone();
        tokio::spawn(async move {
            loop {
                match read_msg::<StreamResponse>(&mut recv).await {
                    Ok(Some(StreamResponse::KeyframeRequest)) => {
                        force_key.store(true, Ordering::Relaxed)
                    }
                    Ok(Some(StreamResponse::H264(on))) => video.store(on, Ordering::Relaxed),
                    Ok(Some(_)) => {}
                    // Flux fermé par le serveur (changement de canal, etc.).
                    _ => {
                        if !stop.load(Ordering::Relaxed) {
                            ended.store(true, Ordering::Relaxed);
                        }
                        stop.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            }
        });
    }

    // Capture + encodage dans un thread ; la file de taille 1 fait que la
    // cadence s'adapte toute seule au débit montant disponible.
    let (frame_tx, mut frame_rx) = mpsc::channel::<Result<bytes::Bytes>>(1);
    let capture_stop = stop.clone();
    let (preview, notify) = (ctx.preview.clone(), ctx.notify.clone());
    let show_preview = ctx.show_preview.clone();
    let (sound_conn, events) = (conn.clone(), ctx.clone());
    let thread = std::thread::Builder::new()
        .name("zog-screen".into())
        .spawn(move || {
            let mut run = || -> Result<()> {
                let period =
                    |o: &ShareOptions| Duration::from_secs_f64(1.0 / o.fps.clamp(1, 60) as f64);
                let mut interval = period(&opts);
                screen::forget_cost();
                let mut captured = capture_frames(opts.source, interval, capture_stop.clone())?;
                let mut encoder = screen::Encoder::new(opts);
                let mut pace = screen::Pace::new(opts.quality);
                let mut last_key = Instant::now();
                let mut last_change = Instant::now();
                // Des zones affichées ont été envoyées en qualité réduite.
                let mut degraded = false;
                let mut last_preview: Option<Instant> = None;
                let mut stale_preview = true;
                let mut sound = ShareSound {
                    target: None,
                    seq: Arc::default(),
                    running: None,
                };
                sound.follow(&opts, &sound_conn, &events);
                encoder.set_camera(open_camera(&opts, &events));
                let mut camera_ok = opts.camera.is_some();
                // Depuis quand aucune image n'a pu être préparée.
                let mut failing: Option<Instant> = None;
                // Nouvelle source, ouverte pendant que l'ancienne continue.
                let mut next: Option<(ShareOptions, Captured)> = None;
                while !capture_stop.load(Ordering::Relaxed) {
                    let moved = place.lock().unwrap().take();
                    if let Some(place) = moved {
                        opts.place_camera(place);
                        if let Some((o, _)) = &mut next {
                            o.place_camera(place);
                        }
                        encoder.place_camera(place);
                    }
                    let asked = change.lock().unwrap().take();
                    if let Some(o) = asked {
                        match capture_frames(o.source, period(&o), capture_stop.clone()) {
                            Ok(rx) => next = Some((o, rx)),
                            Err(e) => events.emit(Event::ShareChangeFailed(format!("{e:#}"))),
                        }
                    }
                    let mut first = None;
                    if let Some((o, rx)) = next.take() {
                        match rx.frames.try_recv() {
                            // On ne bascule qu'avec une image en main.
                            Ok(Ok(frame)) => {
                                opts = o;
                                interval = period(&opts);
                                captured = rx;
                                screen::forget_cost();
                                encoder = screen::Encoder::new(opts);
                                encoder.set_camera(open_camera(&opts, &events));
                                camera_ok = opts.camera.is_some();
                                pace = screen::Pace::new(opts.quality);
                                degraded = false;
                                last_change = Instant::now();
                                last_preview = None;
                                events.emit(Event::ShareChanged(opts.source));
                                sound.follow(&opts, &sound_conn, &events);
                                first = Some(frame);
                            }
                            Ok(Err(e)) => events.emit(Event::ShareChangeFailed(format!("{e:#}"))),
                            Err(TryRecvError::Empty) => next = Some((o, rx)),
                            Err(TryRecvError::Disconnected) => {
                                events.emit(Event::ShareChangeFailed("capture interrompue".into()))
                            }
                        }
                    }
                    let received = match first {
                        Some(frame) => Ok(Ok(frame)),
                        None => captured.frames.recv_timeout(Duration::from_millis(200)),
                    };
                    let frame = match received {
                        Ok(Ok(frame)) => frame,
                        // L'ancienne source vient de disparaître : la nouvelle arrive.
                        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) if next.is_some() => {
                            std::thread::sleep(Duration::from_millis(10));
                            continue;
                        }
                        Ok(Err(e)) => return Err(e),
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => {
                            if capture_stop.load(Ordering::Relaxed) {
                                break;
                            }
                            bail!("capture interrompue");
                        }
                    };
                    // Image clé sur demande et, en JPEG, toutes les 10 s.
                    let requested = force_key.swap(false, Ordering::Relaxed);
                    if requested {
                        pace.key_requested();
                    }
                    encoder.set_video(video.load(Ordering::Relaxed));
                    // L'image s'est arrêtée : on la renvoie nette. En H.264, elle
                    // s'affine toute seule.
                    let old_way = !encoder.is_video();
                    let sharpen =
                        old_way && degraded && last_change.elapsed() > Duration::from_millis(600);
                    let quality = if sharpen {
                        opts.quality
                    } else {
                        pace.quality()
                    };
                    encoder.set_quality(quality);
                    if camera_ok && let Some(e) = encoder.camera_error() {
                        camera_ok = false;
                        encoder.set_camera(None);
                        events.emit(Event::ShareCameraFailed(e));
                    }
                    let stale = old_way && last_key.elapsed() > Duration::from_secs(10);
                    let key = requested || sharpen || stale;
                    let began = Instant::now();
                    let encoded = match encoder.encode(frame, key) {
                        Ok(encoded) => {
                            screen::encoded(began.elapsed());
                            failing = None;
                            encoded
                        }
                        // Une image ratée n'arrête pas le partage : la suivante
                        // repart complète.
                        Err(e) => {
                            let since = *failing.get_or_insert_with(|| {
                                tracing::warn!("image du partage ratée : {e:#}");
                                Instant::now()
                            });
                            if since.elapsed() > GIVE_UP {
                                return Err(e);
                            }
                            force_key.store(true, Ordering::Relaxed);
                            continue;
                        }
                    };
                    stale_preview |= encoded.is_some();
                    // Aperçu local : fluide sans peser, et rien du tout s'il est masqué.
                    if stale_preview
                        && show_preview.load(Ordering::Relaxed)
                        && last_preview.is_none_or(|t| t.elapsed() > Duration::from_millis(60))
                    {
                        last_preview = Some(Instant::now());
                        stale_preview = false;
                        if let Ok(mut view) = preview.lock()
                            && let Err(e) = encoder.preview_into(&mut view, PREVIEW_WIDTH)
                        {
                            tracing::debug!("aperçu du partage : {e:#}");
                        }
                        notify();
                    }
                    let Some((frame, is_key)) = encoded else {
                        continue;
                    };
                    if is_key {
                        last_key = Instant::now();
                    }
                    if !key {
                        last_change = Instant::now();
                    }
                    degraded = quality < opts.quality || (degraded && !is_key);
                    let bytes =
                        encode_screen_frame(&frame, is_key, encoder.is_video(), encoder.pane())?;
                    let queued = Instant::now();
                    if frame_tx.blocking_send(Ok(bytes)).is_err() {
                        break;
                    }
                    // Une image clé est bien plus lourde : son attente ne dit
                    // rien de la suite.
                    if !is_key {
                        pace.sent(queued.elapsed(), interval);
                    }
                }
                Ok(())
            };
            if let Err(e) = run() {
                let _ = frame_tx.blocking_send(Err(e));
            }
        })?;

    ctx.emit(Event::ShareStarted);
    let mut result = Ok(());
    while let Some(item) = frame_rx.recv().await {
        match item {
            Ok(bytes) => {
                if send.write_all(&bytes).await.is_err() {
                    if !stop.load(Ordering::Relaxed) {
                        ended.store(true, Ordering::Relaxed);
                    }
                    break;
                }
                traffic::sent(Use::Shared, bytes.len());
            }
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    stop.store(true, Ordering::Relaxed);
    drop(frame_rx);
    let _ = send.finish();
    let _ = tokio::task::spawn_blocking(move || thread.join()).await;
    // Connexion perdue : l'interface s'en occupe, et reprendra le partage.
    if result.is_ok() && ended.load(Ordering::Relaxed) && conn.close_reason().is_none() {
        bail!("le serveur y a mis fin");
    }
    result
}

/// La webcam jointe au partage. Si elle ne s'ouvre pas, l'écran part sans elle.
fn open_camera(
    opts: &ShareOptions,
    ctx: &Ctx,
) -> Option<(Arc<crate::camera::Feed>, screen::CameraOptions)> {
    let camera = opts.camera?;
    match crate::camera::open(camera.id) {
        Ok(feed) => Some((feed, camera)),
        Err(e) => {
            ctx.emit(Event::ShareCameraFailed(format!("{e:#}")));
            None
        }
    }
}

/// Sans une seule image préparée pendant ce temps, le partage s'arrête.
const GIVE_UP: Duration = Duration::from_secs(10);
/// Entre deux essais de capture après un échec.
const RETRY: Duration = Duration::from_millis(250);

/// Images d'une source. La capture s'arrête quand on lâche cette valeur.
struct Captured {
    frames: std::sync::mpsc::Receiver<Result<screen::Frame>>,
    _wanted: Arc<()>,
}

/// Capture dans son propre thread : une image se prépare pendant que la
/// précédente s'encode. Si l'encodage ou l'envoi ne suit pas, la capture attend.
fn capture_frames(
    source: screen::Source,
    interval: Duration,
    stop: Arc<AtomicBool>,
) -> Result<Captured> {
    let (tx, frames) = std::sync::mpsc::sync_channel(1);
    let wanted = Arc::new(());
    let still = Arc::downgrade(&wanted);
    std::thread::Builder::new()
        .name("zog-capture".into())
        .spawn(move || {
            screen::stay_awake();
            let mut capturer = match screen::Capturer::new(source) {
                Ok(capturer) => capturer,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            let mut next = Instant::now();
            let mut started = false;
            while !stop.load(Ordering::Relaxed) {
                let began = Instant::now();
                let mut frame = capturer.frame();
                if let Ok(frame) = &frame {
                    screen::captured(frame, capturer.by_gpu(), began.elapsed());
                }
                // Une source qui marchait et ne répond plus revient presque
                // toujours : session verrouillée, demande d'administrateur,
                // jeu qui change de définition.
                if started && let Err(e) = frame {
                    let patience = capturer.patience();
                    let wanted = || !stop.load(Ordering::Relaxed) && still.strong_count() > 0;
                    let again = || {
                        capturer.reopen()?;
                        capturer.frame()
                    };
                    match keep_trying(e, patience, wanted, again) {
                        Some(result) => frame = result,
                        None => return,
                    }
                }
                let failed = frame.is_err();
                if tx.send(frame).is_err() || failed {
                    return;
                }
                started = true;
                // Cadence régulière, sans chercher à rattraper un retard.
                next = (next + interval).max(Instant::now());
                std::thread::sleep(next - Instant::now());
            }
        })?;
    Ok(Captured {
        frames,
        _wanted: wanted,
    })
}

/// Réessaie après l'échec `first`, jusqu'à une image, la disparition de la
/// source, ou la fin de `patience`. `None` : plus personne n'attend la suite.
fn keep_trying<T>(
    first: anyhow::Error,
    patience: Option<Duration>,
    wanted: impl Fn() -> bool,
    mut again: impl FnMut() -> Result<T>,
) -> Option<Result<T>> {
    let since = Instant::now();
    let mut error = first;
    if !error.is::<screen::Gone>() {
        tracing::warn!("capture en pause : {error:#}");
    }
    while !error.is::<screen::Gone>() && patience.is_none_or(|p| since.elapsed() < p) {
        std::thread::sleep(RETRY);
        if !wanted() {
            return None;
        }
        match again() {
            Ok(got) => {
                tracing::info!("capture reprise après {:?}", since.elapsed());
                return Some(Ok(got));
            }
            Err(e) => error = e,
        }
    }
    Some(Err(error))
}

/// Partages dont une image n'a pas pu être lue, et combien de fois.
type Unread = Arc<Mutex<HashMap<ClientId, u32>>>;
/// Après autant d'échecs, on demande des images en JPEG…
const UNREAD_JPEG: u32 = 3;
/// … puis on renonce à ce partage.
const UNREAD_MAX: u32 = 6;

async fn watch_stream(
    mut stream: quinn::RecvStream,
    ctx: Ctx,
    controls: Arc<Controls>,
    link: mpsc::UnboundedSender<ClientMsg>,
    unread: Unread,
) {
    let Ok(Some(ScreenStreamHeader { sharer })) = read_msg::<ScreenStreamHeader>(&mut stream).await
    else {
        return;
    };
    // La dernière image reste affichée si ce flux en remplace un autre.
    ctx.screens.lock().unwrap().entry(sharer).or_default();
    let began = Instant::now();
    // Lâché de quelque façon qu'on sorte d'ici, coupure comprise.
    let taping = controls.clips.start(sharer);
    let mut reader = None;
    while let Ok(Some((raw, key))) = read_screen_frame_raw(&mut stream).await {
        traffic::received(Use::Watched, raw.len());
        let video = screen_frame_h264(&raw);
        // Décodage hors du thread réseau.
        let watched = taping.tape.clone();
        let decoded = tokio::task::spawn_blocking(move || {
            watched.see(raw.clone(), key);
            let decoded = decode_screen_frame(&raw).and_then(|(f, pane)| {
                if video {
                    screen::decode_video(&mut reader, &f, pane)
                } else {
                    reader = None;
                    screen::decode(&f, pane).map(Some)
                }
            });
            (decoded, reader)
        })
        .await;
        let (decoded, kept) = match decoded {
            Ok((Ok(decoded), kept)) => (decoded, kept),
            // Image illisible : on redemande le partage depuis une image
            // complète, plutôt que de le fermer.
            failed => {
                if let Ok((Err(e), _)) = failed {
                    tracing::warn!("image d'un partage illisible : {e:#}");
                }
                let times = {
                    let mut unread = unread.lock().unwrap();
                    let n = unread.entry(sharer).or_default();
                    if began.elapsed() > Duration::from_secs(60) {
                        *n = 0;
                    }
                    *n += 1;
                    *n
                };
                if times > UNREAD_MAX {
                    break;
                }
                tokio::time::sleep(RETRY).await;
                if !ctx.screens.lock().unwrap().contains_key(&sharer) {
                    break;
                }
                if times == UNREAD_JPEG {
                    let _ = link.send(ClientMsg::CanH264(false));
                }
                let watch = ClientMsg::ScreenWatch {
                    client: sharer,
                    watch: true,
                };
                let _ = link.send(watch);
                return;
            }
        };
        reader = kept;
        let Some(decoded) = decoded else { continue };
        match ctx.screens.lock().unwrap().get_mut(&sharer) {
            Some(view) => {
                view.apply(decoded);
                view.video = video;
            }
            None => break, // l'utilisateur a fermé la fenêtre
        }
        (ctx.notify)();
    }
    // Fermé puis rouvert aussitôt : la vue est déjà celle du nouveau flux.
    if taping.replaced() {
        return;
    }
    drop(taping);
    ctx.screens.lock().unwrap().remove(&sharer);
    ctx.emit(Event::ScreenEnded { sharer });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failing_capture_waits_for_the_source() {
        let failed = || anyhow!("accès refusé");
        // Elle revient au troisième essai.
        let mut left = 3;
        let got = keep_trying(
            failed(),
            None,
            || true,
            || {
                left -= 1;
                if left == 0 { Ok(7) } else { Err(failed()) }
            },
        );
        assert_eq!(got.unwrap().unwrap(), 7);
        // Une fenêtre fermée ne reviendra pas.
        let gone = capture_frames(
            Source::Window(u64::MAX),
            Duration::from_millis(50),
            Arc::default(),
        );
        assert!(gone.unwrap().frames.recv().unwrap().is_err());
        // Le partage s'est arrêté pendant l'attente, ou l'attente a trop duré.
        assert!(keep_trying::<()>(failed(), None, || false, || Err(failed())).is_none());
        let patience = Some(Duration::from_millis(300));
        let over = keep_trying::<()>(failed(), patience, || true, || Err(failed()));
        assert!(over.unwrap().is_err());
    }
}

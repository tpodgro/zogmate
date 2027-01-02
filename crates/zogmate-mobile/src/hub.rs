//! Ce que l'application demande au cœur, et ce qu'il lui répond.

use crate::account::Account;
use crate::calls::{self, Lounge};
use crate::purse::{self, Purse};
use crate::text;
use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;
use tokio::sync::oneshot;
use zogmate_client::account::{self, Bundle};
use zogmate_client::announcer::Announcer;
use zogmate_client::audio::{self, AudioOptions, Blocks, Controls, Through, TransmitMode};
use zogmate_client::camera;
use zogmate_client::clip::Cut;
use zogmate_client::courier::{self, Courier, Desk};
use zogmate_client::fed;
use zogmate_client::giphy;
use zogmate_client::glance;
use zogmate_client::mic::{Calibration, TARGET_DB};
use zogmate_client::net;
use zogmate_client::rescue;
use zogmate_client::saver::{self, InGame, Saver};
use zogmate_client::scan;
use zogmate_client::screen::{ShareOptions, Source};
use zogmate_client::session::{Command, ConnectParams, Deposit, Event, Session, whisper};
use zogmate_client::sounds::{Notice, Sound};
use zogmate_client::voice::Gate;
use zogmate_proto::games::Kind;
use zogmate_proto::{
    ChannelId, ChatTarget, ClientId, ClientMsg, FileInfo, Marks, Reach, identity_of, tag_of,
};
use zogmate_server::{chimes, names};

/// L'application qui nous porte.
pub trait Host: Send + Sync {
    /// Appelé depuis n'importe quel fil, dans l'ordre pour une même connexion.
    fn event(&self, json: String);
}

pub struct Hub {
    home: PathBuf,
    host: Arc<dyn Host>,
    controls: Arc<Controls>,
    account: Mutex<Account>,
    /// Une synchronisation à la fois.
    syncing: Mutex<()>,
    session: Mutex<Option<Session>>,
    courier: Mutex<Option<Courier>>,
    lounge: Lounge,
    purse: Purse,
    /// Numéro de la connexion en cours : ce que dit encore la précédente est à jeter.
    link: AtomicU64,
    /// Le micro ouvert pour s'écouter et se régler.
    mic: Mutex<Option<Calibration>>,
    /// Les derniers instants d'un partage, où l'on choisit un clip.
    cut: Mutex<Option<Cut>>,
    /// Dernier état des voix annoncé.
    voices: Mutex<Value>,
    /// Les réglages de la dernière copie de secours envoyée.
    rescued: Mutex<String>,
    /// Le coup d'œil en cours s'arrête quand on lâche ceci.
    glancing: Mutex<Option<oneshot::Sender<()>>>,
}

#[derive(Deserialize)]
struct Connect {
    server: String,
    nickname: String,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    bitrate: Option<i32>,
}

#[derive(Deserialize)]
struct SendFile {
    target: ChatTarget,
    path: PathBuf,
    #[serde(default)]
    text: String,
    #[serde(default)]
    lifetime: u32,
    #[serde(default)]
    sensitive: bool,
}

/// Le PC met parfois une bonne minute à déposer le compte.
const CLAIM_PATIENCE: Duration = Duration::from_secs(75);

/// Ce que le téléphone partage : les images arrivent par `fed`.
#[derive(Deserialize)]
struct Share {
    /// Changer le partage en cours, sans l'arrêter.
    #[serde(default)]
    change: bool,
    #[serde(default)]
    max_height: Option<u32>,
    #[serde(default)]
    fps: Option<u32>,
    /// À qui, et le canal où ce choix a été fait. Rien pour un vieux serveur.
    #[serde(default)]
    reach: Option<(Reach, ChannelId)>,
    /// Une mire à la place de l'écran (essais).
    #[serde(default)]
    pattern: bool,
}

/// Le numéro de ma propre caméra, qu'aucun serveur ne donne.
const STUDIO: ClientId = ClientId::MAX;

impl Share {
    fn options(&self) -> ShareOptions {
        ShareOptions {
            source: if self.pattern {
                Source::Pattern
            } else {
                Source::Fed
            },
            max_height: self.max_height.unwrap_or(720),
            fps: self.fps.unwrap_or(20).clamp(1, 60),
            reach: self.reach,
            ..ShareOptions::default()
        }
    }
}

/// Réglages de la voix : seuls ceux qui sont donnés changent.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Tune {
    mode: Option<TransmitMode>,
    vad_db: Option<i32>,
    gate: Option<Gate>,
    mic_gain: Option<f32>,
    denoise: Option<u8>,
    ease: Option<bool>,
    /// Égaliseur de ma voix, en décibels.
    bass: Option<i8>,
    treble: Option<i8>,
    low_cut: Option<bool>,
    clarity: Option<bool>,
    typing: Option<bool>,
    echo: Option<bool>,
    duck_db: Option<u8>,
    volume: Option<f32>,
    voice_volume: Option<f32>,
    even_voices: Option<bool>,
    sound_volume: Option<f32>,
    /// Voix, son ou rien, pour chaque notification (`Sound::key`).
    notices: Option<Map<String, Value>>,
    spoken: Option<Spoken>,
    /// L'ensemble de sons choisi (`chimes::Set::id`), et ceux choisis son par son.
    sound_set: Option<String>,
    sound_choices: Map<String, Value>,
    /// Économiser le réseau : voix plus légère, fichiers envoyés doucement.
    thrift: Option<bool>,
    ptt: Option<bool>,
    held: Option<bool>,
    silenced: Option<bool>,
    /// Ceux qui regardent mon partage m'entendent même micro coupé.
    on_air: Option<bool>,
    quiet_deaf: Option<bool>,
}

#[derive(Deserialize)]
struct Spoken {
    on: bool,
    #[serde(default)]
    voice: String,
    #[serde(default)]
    english: bool,
}

#[derive(Deserialize)]
struct Person {
    client: ClientId,
    #[serde(default)]
    volume: Option<f32>,
    #[serde(default)]
    pokes_blocked: bool,
    #[serde(default)]
    whispers_blocked: bool,
    #[serde(default)]
    tosses_blocked: bool,
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T> {
    serde_json::from_value(args).context("demande illisible")
}

fn field(args: &Value, name: &str) -> Result<String> {
    let text = args[name].as_str();
    Ok(text
        .with_context(|| format!("il manque « {name} »"))?
        .into())
}

/// Le nom d'un bruitage de ce jeu, gardé une fois pour toutes. Un nom inconnu ne donne rien.
fn effect(kind: Kind, name: &str) -> Option<&'static str> {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = lock(&NAMES);
    if let Some(known) = names.iter().find(|n| **n == name) {
        return Some(known);
    }
    let known = zogmate_client::styles::of(kind).has(name)
        || zogmate_client::styles::of(Kind::Poker).has(name);
    known.then(|| {
        names.push(Box::leak(name.into()));
        names[names.len() - 1]
    })
}

fn sound(key: &str) -> Option<Sound> {
    Sound::ALL.into_iter().find(|s| s.key() == key)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Un son dans un fichier, pour les haut-parleurs que seul le système sait choisir.
fn write_wav(path: &str, sound: &[f32]) -> Result<()> {
    let rate = zogmate_proto::SAMPLE_RATE;
    let size = sound.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + size as usize);
    out.extend(b"RIFF");
    out.extend((36 + size).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    out.extend((sound.iter()).flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
    std::fs::write(path, out).context("son impossible à écrire")
}

/// Pourquoi le registre n'a pas pris, ou pas rendu, une copie de secours.
fn refusal(code: &str) -> anyhow::Error {
    anyhow!(match code {
        "rescue_unknown" =>
            "aucun compte trouvé avec ce code. Vérifie-le : si tu en as créé un autre depuis, seul le dernier marche",
        "rescue_replaced" => "ce code a été changé ou supprimé depuis un autre de tes appareils",
        "too_many" => "trop d'essais aujourd'hui. Réessaie demain",
        "network" => "Zogmate ne répond pas. Vérifie ta connexion, puis réessaie",
        _ => "le code de secours n'est pas disponible pour l'instant. Réessaie plus tard",
    })
}

/// Attend une réponse de l'annuaire. À n'appeler que d'un fil qui a le temps.
fn wait<T>(work: impl Future<Output = Result<T>>) -> Result<T> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(work)
}

fn told(event: &Event) -> Option<Value> {
    Some(match event {
        Event::Connected {
            fingerprint,
            first_time,
        } => json!({ "on": "connected", "fingerprint": fingerprint, "first_time": first_time }),
        Event::Server(m) => json!({ "on": "server", "msg": m }),
        Event::AudioError(e) => json!({ "on": "audio_error", "error": e }),
        Event::Transfer {
            id,
            name,
            done,
            total,
            upload,
        } => json!({
            "on": "transfer", "id": id, "name": name, "done": done, "total": total,
            "upload": upload,
        }),
        Event::UploadDone { id } => json!({ "on": "upload_done", "id": id }),
        Event::Deposited { kind, file } => json!({
            "on": "deposited",
            "kind": match kind {
                Deposit::Icon => "icon",
                Deposit::Banner => "banner",
                Deposit::Avatar => "avatar",
            },
            "file": file,
        }),
        Event::DownloadDone { id, file, path } => {
            json!({ "on": "download_done", "id": id, "file": file, "path": path })
        }
        Event::TransferFailed { id, name, error } => {
            json!({ "on": "transfer_failed", "id": id, "name": name, "error": error })
        }
        Event::ShareStarted => json!({ "on": "share_started" }),
        Event::ShareStopped { error, lost } => {
            json!({ "on": "share_stopped", "error": error, "lost": lost })
        }
        Event::ScreenEnded { sharer } => json!({ "on": "screen_ended", "sharer": sharer }),
        Event::Disconnected { reason, lost } => json!({
            "on": "disconnected", "reason": reason, "lost": lost,
            "changed": reason.contains(net::IDENTITY_CHANGED),
        }),
        Event::Shorter(name) => json!({ "on": "shorter", "name": name }),
        _ => return None,
    })
}

impl Hub {
    pub fn new(home: PathBuf, host: Arc<dyn Host>) -> Arc<Self> {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let told = host.clone();
        let tell = Arc::new(move |v: Value| told.event(v.to_string()));
        let hub = Arc::new(Self {
            account: Mutex::new(Account::load(&home)),
            lounge: Lounge::new(home.clone(), tell),
            purse: Purse::new(home.clone(), host.clone()),
            home,
            host,
            controls,
            syncing: Mutex::default(),
            session: Mutex::default(),
            courier: Mutex::default(),
            link: AtomicU64::new(0),
            mic: Mutex::default(),
            cut: Mutex::default(),
            voices: Mutex::default(),
            rescued: Mutex::default(),
            glancing: Mutex::default(),
        });
        let me = Arc::downgrade(&hub);
        hub.controls.on_change(Arc::new(move || {
            if let Some(hub) = me.upgrade() {
                hub.tell_voices();
            }
        }));
        hub
    }

    fn tell(&self, event: Value) {
        self.host.event(event.to_string());
    }

    fn voices(&self) -> Value {
        let c = &self.controls;
        let mut speaking: Vec<ClientId> = lock(&c.speaking).iter().copied().collect();
        speaking.sort_unstable();
        let mut whisperers: Vec<ClientId> = c.whisperers().into_iter().collect();
        whisperers.sort_unstable();
        json!({
            "on": "voices", "speaking": speaking, "whisperers": whisperers,
            "me": c.transmitting.load(Ordering::Relaxed),
            "whispering": c.whispering.load(Ordering::Relaxed),
            "unheard": c.unheard.swap(false, Ordering::Relaxed),
        })
    }

    fn tell_voices(&self) {
        let now = self.voices();
        let mut last = lock(&self.voices);
        if *last != now {
            last.clone_from(&now);
            // Le verrou reste tenu : deux fils ne peuvent pas se doubler.
            self.tell(now);
        }
    }

    /// Exécute une demande. Certaines attendent le réseau (compte, annuaire) :
    /// l'application ne les fait jamais depuis le fil de l'écran.
    pub fn call(self: &Arc<Self>, name: &str, args: Value) -> Result<Value> {
        match name {
            "identity" => {
                let (cert, _) = net::load_or_create_identity(&self.home)?;
                let identity = identity_of(&cert);
                return Ok(json!({
                    "tag": tag_of(&identity),
                    "code": names::code_of(&identity),
                    "identity": identity,
                    "version": env!("CARGO_PKG_VERSION"),
                    "protocol": zogmate_proto::PROTOCOL_VERSION,
                }));
            }
            "connect" => return self.connect(read(args)?),
            "disconnect" => {
                self.leave();
                self.lounge.place(None);
                if let Some(s) = args["sound"].as_str().and_then(sound) {
                    self.controls.play_apart(s);
                }
            }
            "send" => {
                let m: ClientMsg = read(args)?;
                self.with(|s| s.msg(m))?;
            }
            "send_file" => {
                let f: SendFile = read(args)?;
                self.with(|s| {
                    s.send(Command::SendFile {
                        target: f.target,
                        path: f.path,
                        text: f.text,
                        marks: Marks {
                            lifetime: f.lifetime,
                            sensitive: f.sensitive,
                        },
                    })
                })?;
            }
            "upload" => {
                let kind = match args["kind"].as_str() {
                    Some("icon") => Deposit::Icon,
                    Some("banner") => Deposit::Banner,
                    _ => Deposit::Avatar,
                };
                let path = field(&args, "path")?.into();
                self.with(|s| s.send(Command::Upload { kind, path }))?;
            }
            "download" => {
                let file: FileInfo = read(args["file"].clone())?;
                let dest = field(&args, "dest")?.into();
                self.with(|s| s.send(Command::Download { file, dest }))?;
            }
            "tune" => self.tune(read(args)?),
            "cut" => self.cut(args["mic"].as_bool(), args["sound"].as_bool()),
            "person" => {
                let p: Person = read(args)?;
                if let Some(v) = p.volume {
                    self.controls.set_user_volume(p.client, v);
                }
                let blocks = Blocks {
                    pokes: p.pokes_blocked,
                    whispers: p.whispers_blocked,
                    tosses: p.tosses_blocked,
                };
                self.controls.set_blocked(p.client, blocks);
            }
            "whisper" => {
                let target = args["client"].as_u64().map(|c| c as ClientId);
                self.with(|s| whisper(&self.controls, &s.sender(), target))?;
                self.controls.whisper.want(target.unwrap_or(0));
            }
            "play" => {
                let preview = args["preview"].as_bool() == Some(true);
                // Une animation de poke a son bruit à elle.
                if let Some(style) = args["style"].as_u64() {
                    let style = u8::try_from(style).unwrap_or(0);
                    match preview {
                        true => self.controls.sample_poke(style),
                        false => self.controls.play_poke(style),
                    }
                } else if let Some(s) = sound(&field(&args, "sound")?) {
                    match preview {
                        true => self.controls.preview(s),
                        false => self.controls.play(s),
                    }
                }
            }
            "watch" => {
                let client = read(args["client"].clone())?;
                self.with(|s| s.send(Command::Watch(client)))?;
            }
            "unwatch" => {
                let client = read(args["client"].clone())?;
                self.with(|s| s.send(Command::Unwatch(client)))?;
            }
            "share_volume" => {
                let client = read(args["client"].clone())?;
                let volume: f32 = read(args["volume"].clone())?;
                lock(&self.controls.share_volume).insert(client, volume.clamp(0.0, 2.0));
            }
            // Le son coupé, on entend encore les voix du partage qu'on regarde.
            "through" => {
                let heard: HashMap<ClientId, (ClientId, bool)> =
                    serde_json::from_value(args["voices"].clone())?;
                let heard = heard.into_iter();
                let heard = heard.map(|(id, (sharer, near))| (id, Through { sharer, near }));
                *lock(&self.controls.through_share) = heard.collect();
            }
            "camera_look" => camera::set_look(&serde_json::from_value(args["look"].clone())?),
            "output_report" => return Ok(json!(self.controls.output_report())),
            "camera_size" => return Ok(json!(fed::raw())),
            "share" => {
                let s: Share = read(args)?;
                let options = s.options();
                // Le même partage continue avec une autre image ou une autre qualité.
                let ask = if s.change {
                    Command::ChangeShare(options)
                } else {
                    Command::StartShare(options)
                };
                self.with(|session| session.send(ask))?;
            }
            "stop_share" => self.with(|s| s.send(Command::StopShare))?,
            "voices" => return Ok(self.voices()),
            "levels" => {
                let c = &self.controls;
                return Ok(json!({
                    "mic": c.input_level_db.load(Ordering::Relaxed),
                    "people": lock(&c.levels).iter().collect::<Vec<_>>(),
                }));
            }
            "blocks" => {
                let names: Vec<String> = read(args["names"].clone())?;
                return Ok(text::blocks(&field(&args, "text")?, &names));
            }
            "expand" => {
                let text = zogmate_proto::format::expand_command(&field(&args, "text")?);
                return Ok(json!(text));
            }
            "plain" => {
                return Ok(json!(zogmate_proto::format::plain_text(&field(
                    &args, "text"
                )?)));
            }
            "forget_server" => net::forget_server(&self.home, &field(&args, "server")?),
            "account" => return Ok(lock(&self.account).json()),
            "patch" => {
                let Value::Object(changes) = args else {
                    bail!("demande illisible");
                };
                let mut account = lock(&self.account);
                account.patch(changes)?;
                return Ok(account.json());
            }
            "sync" => return self.sync(),
            "claim" => {
                let code = field(&args, "code")?;
                // Un code de secours ouvre une copie ; l'autre attend un appareil allumé.
                let bundle = match rescue::normalize_code(&code) {
                    Some(code) => {
                        let sealed = purse::seek_rescue(&code).map_err(|e| refusal(&e))?;
                        rescue::open(&code, &sealed)?
                    }
                    None => wait(account::claim_within(&code, CLAIM_PATIENCE))?,
                };
                return self.install(&bundle);
            }
            "rescue_new" => {
                let code = rescue::new_code();
                self.keep_rescue(&code, true).map_err(|e| refusal(&e))?;
                let mut account = lock(&self.account);
                let known = json!({ "rescue": code });
                account.patch(known.as_object().cloned().unwrap_or_default())?;
                return Ok(account.json());
            }
            "rescue_drop" => {
                purse::drop_rescue(&self.home).map_err(|e| refusal(&e))?;
                let mut account = lock(&self.account);
                let none = json!({ "rescue": "" });
                account.patch(none.as_object().cloned().unwrap_or_default())?;
                return Ok(account.json());
            }
            // Vrai : ce code ne vaut plus rien, un autre appareil l'a changé ou supprimé.
            "rescue_refresh" => return self.refresh_rescue().map(Value::from),
            "glance" => self.glance(field(&args, "server")?, args["password"].as_str()),
            "glance_stop" => *lock(&self.glancing) = None,
            "offer" => {
                let code = account::new_code();
                let bundle = self.bundle()?;
                wait(account::offer(&code, &bundle))?;
                return Ok(json!(code));
            }
            // L'accord a été donné sur ce téléphone, juste avant.
            "give" => {
                let (link, bundle) = (field(&args, "link")?, self.bundle()?);
                wait(scan::give(&link, &bundle, scan::TAKEN_WITHIN))?;
            }
            "withdraw" => wait(account::withdraw(&field(&args, "code")?))?,
            "export" => {
                let (path, password) = (field(&args, "path")?, field(&args, "password")?);
                account::export_file(path.as_ref(), &password, &self.bundle()?)?;
            }
            "import" => {
                let (path, password) = (field(&args, "path")?, field(&args, "password")?);
                return self.install(&account::import_file(path.as_ref(), &password)?);
            }
            "friends" => self.friends(&args),
            // Attend la fin du salon d'avant, s'il change.
            "lounge" => self.lounge.set(read::<calls::Desk>(args)?),
            "call" => return self.lounge.call(&field(&args, "identity")?),
            "answer" => return Ok(json!(self.lounge.answer())),
            "refuse" => self.lounge.refuse(),
            "ringtone" => {
                let ring = if args["back"].as_bool() == Some(true) {
                    zogmate_client::sounds::ringback()
                } else {
                    let ring = self.controls.ringtone(Sound::Ring);
                    // Un appel peut arriver avant les réglages : il sonne quand même.
                    if ring.is_empty() {
                        self.controls.set_sfx_sets(|_| chimes::chosen(""));
                        self.controls.ringtone(Sound::Ring)
                    } else {
                        ring
                    }
                };
                write_wav(&field(&args, "path")?, &ring)?;
            }
            // Les sons d'un jeu : son volume, son enregistrement à préparer, ses bruitages
            // d'affilée, et les fonds qu'on entend.
            "game_sounds" => {
                let kind = args["kind"]
                    .as_str()
                    .map(|_| read::<Kind>(args["kind"].clone()));
                if let Some(volume) = args["volume"].as_f64() {
                    self.controls.set_effects(volume as f32);
                }
                let Some(kind) = kind.transpose()? else {
                    if args["over"].as_bool() == Some(true) {
                        self.controls.forget_effects();
                    }
                    return Ok(Value::Null);
                };
                self.controls.prepare_effects(kind);
                if let Some(names) = args["names"].as_array() {
                    let names: Vec<_> = (names.iter())
                        .filter_map(|n| effect(kind, n.as_str()?))
                        .collect();
                    let level = args["level"].as_f64().unwrap_or(1.0) as f32;
                    self.controls.play_effects_at(kind, &names, level);
                }
                if let Some(beds) = args["beds"].as_object() {
                    let beds: Vec<_> = (beds.iter())
                        .filter_map(|(n, v)| Some((effect(kind, n)?, v.as_f64()? as f32)))
                        .collect();
                    self.controls.set_beds(&beds);
                }
            }
            // Le test du micro : personne ne m'entend tant qu'il est ouvert.
            "mic_open" => {
                let mut mic = lock(&self.mic);
                // L'ancien se ferme d'abord : il rendrait la parole au nouveau.
                *mic = None;
                *mic = Some(Calibration::open(None, None, self.controls.clone(), || {}));
            }
            "mic_read" => {
                let mic = lock(&self.mic);
                let Some(take) = mic.as_ref() else {
                    return Ok(Value::Null);
                };
                let now = take.reading();
                return Ok(json!({
                    "level": now.level, "voice": now.voice, "open": now.open, "part": now.part,
                    // Écart avec une voix bien réglée, volume compris.
                    "off": now.speech.map(|v| v + self.controls.mic_gain() - TARGET_DB),
                    "gain": now.tuning.map(|t| t.gain_db),
                    "vad_db": now.tuning.map(|t| t.vad_db),
                    "noisy": now.tuning.is_some_and(|t| t.noisy),
                    "live": take.live(), "playing": take.playing(), "error": take.error(),
                }));
            }
            "mic_live" => {
                if let Some(take) = lock(&self.mic).as_mut() {
                    take.set_live(args["on"].as_bool() == Some(true));
                }
            }
            "mic_play" => {
                if let Some(take) = lock(&self.mic).as_mut() {
                    match take.playing() {
                        true => take.hush(),
                        false => take.play(None, || {}),
                    }
                }
            }
            "mic_close" => *lock(&self.mic) = None,
            // Tout ce qu'on peut reprendre d'un partage, dans une vidéo à parcourir.
            // Son direct se tait pendant qu'on choisit.
            "clip_open" => {
                let client = read(args["client"].clone())?;
                let cut = self.controls.clips.cut(client)?;
                cut.save(field(&args, "path")?.as_ref())?;
                let long = cut.seconds();
                self.controls.clips.hush(Some(client));
                *lock(&self.cut) = Some(cut);
                return Ok(json!(long));
            }
            "clip_save" => {
                let (from, to) = (args["from"].as_f64(), args["to"].as_f64());
                let part = (lock(&self.cut).as_ref())
                    .context("ce partage est terminé")?
                    .trim(from.unwrap_or(0.0), to.unwrap_or(f64::MAX));
                part.save(field(&args, "path")?.as_ref())?;
            }
            "clip_close" => {
                self.controls.clips.hush(None);
                *lock(&self.cut) = None;
            }
            // Rien : il n'y a pas de clé pour chercher.
            "gifs" => {
                let Some(key) = giphy::key() else {
                    return Ok(Value::Null);
                };
                let english = args["english"].as_bool() == Some(true);
                let from = args["offset"].as_u64().unwrap_or(0) as usize;
                let found = giphy::search(key, &field(&args, "query")?, english, from)?;
                let found = found.iter().map(|g| {
                    json!({
                        "id": g.id, "title": g.title, "preview": g.preview, "full": g.full,
                        "ratio": f64::from(g.width) / f64::from(g.height),
                    })
                });
                return Ok(found.collect());
            }
            "gif_fetch" => {
                let bytes = giphy::fetch(&field(&args, "url")?, giphy::MAX_GIF)?;
                std::fs::write(field(&args, "path")?, bytes).context("image non enregistrée")?;
            }
            "sparks_catalogue" => return Ok(purse::catalogue()),
            "sparks" => self.purse.ask(read(args)?)?,
            "sparks_follow" => self.purse.follow(args["on"].as_bool() == Some(true)),
            "sparks_check" => return Ok(json!(purse::check(read(args)?))),
            "try_voice" => {
                let english = args["english"].as_bool() == Some(true);
                let volume = args["volume"].as_f64().unwrap_or(1.0) as f32;
                let voice = Announcer::load(&field(&args, "voice")?, english);
                if let Some(phrase) = voice.and_then(|v| v.phrase(Sound::Join)) {
                    audio::play_standalone(None, phrase, volume);
                }
            }
            "friend_reply" => {
                if let Some(c) = &*lock(&self.courier) {
                    c.reply(&field(&args, "identity")?);
                    c.hurry();
                }
            }
            _ => bail!("demande inconnue : {name}"),
        }
        Ok(Value::Null)
    }

    /// Copie dans `out`, en RGBA, l'image du partage de `sharer` si elle a changé
    /// depuis `seen`, et rend sa taille avec son numéro. Trop petit : `out` ne
    /// change pas, et le numéro vaut zéro. `sharer` à zéro : l'aperçu de mon partage.
    pub fn picture(
        &self,
        sharer: ClientId,
        camera: bool,
        seen: u64,
        out: &mut [u8],
    ) -> Option<([usize; 2], u64)> {
        // Ma caméra pendant que je la règle, même sans rien partager.
        if sharer == STUDIO {
            let (version, size, pixels) = fed::peek(seen)?;
            return Some(match out.get_mut(..pixels.len()) {
                Some(out) => {
                    out.copy_from_slice(&pixels);
                    (size, version)
                }
                None => (size, 0),
            });
        }
        // L'image se lit sans retenir la connexion.
        let (screens, preview) = {
            let session = lock(&self.session);
            let s = session.as_ref()?;
            (s.screens.clone(), s.preview.clone())
        };
        let (screens, preview) = (lock(&screens), lock(&preview));
        let view = match sharer {
            0 => &*preview,
            _ => screens.get(&sharer)?,
        };
        let version = if camera {
            view.camera_version
        } else {
            view.version
        };
        if version == seen {
            return None;
        }
        let (size, pixels) = view.part(camera)?;
        match out.get_mut(..pixels.len()) {
            Some(out) => out.copy_from_slice(&pixels),
            None => return Some((size, 0)),
        }
        Some((size, version))
    }

    fn with(&self, act: impl FnOnce(&Session)) -> Result<()> {
        let session = lock(&self.session);
        act(session.as_ref().ok_or_else(|| anyhow!("pas connecté"))?);
        Ok(())
    }

    fn connect(self: &Arc<Self>, c: Connect) -> Result<Value> {
        self.leave();
        self.lounge.place(Some(&c.server));
        let link = self.link.fetch_add(1, Ordering::Relaxed) + 1;
        let me: Weak<Hub> = Arc::downgrade(self);
        let drain = me.clone();
        let session = Session::connect(ConnectParams {
            server: c.server,
            nickname: c.nickname,
            password: c.password.filter(|p| !p.is_empty()),
            home: self.home.clone(),
            audio: AudioOptions {
                input_device: None,
                output_device: None,
                test_tone: false,
                null_output: false,
                bitrate: c.bitrate.unwrap_or(32_000).clamp(8_000, 256_000),
            },
            controls: self.controls.clone(),
            // Tout passe par `follow`. Il ne reste qu'à vider la file.
            notify: Arc::new(move || {
                if let Some(hub) = drain.upgrade()
                    && let Ok(s) = hub.session.try_lock()
                    && let Some(s) = &*s
                {
                    while s.events.try_recv().is_ok() {}
                }
            }),
            follow: Arc::new(move |event| {
                let Some(hub) = me.upgrade() else { return };
                if hub.link.load(Ordering::Relaxed) != link {
                    return;
                }
                if let Event::Server(m) = event {
                    hub.lounge.heard_from_server(m);
                }
                if let Some(mut v) = told(event) {
                    v["link"] = json!(link);
                    hub.tell(v);
                }
            }),
        });
        *lock(&self.session) = Some(session);
        Ok(json!(link))
    }

    fn leave(&self) {
        // Sa fin n'intéresse plus personne.
        self.link.fetch_add(1, Ordering::Relaxed);
        // Sorti d'abord : le fermer attend son fil, qui peut vouloir ce verrou.
        let old = lock(&self.session).take();
        drop(old);
        self.tell_voices();
    }

    fn tune(&self, t: Tune) {
        let c = &self.controls;
        let v = &c.treatment;
        let set = |slot: &std::sync::atomic::AtomicBool, on: Option<bool>| {
            if let Some(on) = on {
                slot.store(on, Ordering::Relaxed);
            }
        };
        set(&v.ease, t.ease);
        set(&v.low_cut, t.low_cut);
        set(&v.clarity, t.clarity);
        set(&v.typing, t.typing);
        set(&v.echo, t.echo);
        set(&c.even_voices, t.even_voices);
        set(&c.ptt_down, t.ptt);
        set(&c.held, t.held);
        set(&c.silenced, t.silenced);
        set(&c.on_air, t.on_air);
        if let Some(m) = t.mode {
            c.set_mode(m);
        }
        if let Some(db) = t.vad_db {
            c.vad_db.store(db.clamp(-90, 0), Ordering::Relaxed);
        }
        if let Some(g) = t.gate {
            v.set_gate(g);
        }
        if let Some(db) = t.mic_gain {
            c.set_mic_gain(db);
        }
        if let Some(d) = t.denoise {
            v.denoise.store(d.min(100), Ordering::Relaxed);
        }
        if let Some(db) = t.bass {
            v.bass.store(db.clamp(-8, 8), Ordering::Relaxed);
        }
        if let Some(db) = t.treble {
            v.treble.store(db.clamp(-8, 8), Ordering::Relaxed);
        }
        if let Some(d) = t.duck_db {
            v.duck_db.store(d, Ordering::Relaxed);
        }
        if let Some(x) = t.volume {
            c.set_volume(x);
        }
        if let Some(x) = t.voice_volume {
            c.set_voice_volume(x);
        }
        if let Some(x) = t.sound_volume {
            c.set_sfx_volume(x);
        }
        if let Some(on) = t.quiet_deaf {
            c.set_quiet(on, false, false, true);
        }
        if let Some(set) = t.sound_set {
            c.set_sfx_sets(|s| {
                let own = t.sound_choices.get(s.key()).and_then(Value::as_str);
                chimes::chosen(own.unwrap_or(&set))
            });
        }
        if let Some(network) = t.thrift {
            let saver = Saver {
                network,
                ..Saver::default()
            };
            saver::choose(saver, InGame::default());
        }
        if let Some(s) = t.spoken {
            c.set_sfx_voice(s.on, &s.voice, s.english);
        }
        if let Some(ways) = t.notices {
            c.set_sfx_ways(|s| {
                let way = ways.get(s.key()).cloned();
                let way = way.and_then(|w| serde_json::from_value(w).ok());
                way.unwrap_or(if s.by_default() {
                    Notice::Sound
                } else {
                    Notice::Off
                })
            });
        }
    }

    /// Coupe ou rend le micro et le son, avec leur bruit, et le dit au serveur.
    fn cut(&self, mic: Option<bool>, sound: Option<bool>) {
        let c = &self.controls;
        if mic.is_some_and(|m| m != c.muted.load(Ordering::Relaxed)) {
            c.toggle_muted();
        }
        if sound.is_some_and(|s| s != c.deafened.load(Ordering::Relaxed)) {
            c.toggle_deafened();
        }
        let (muted, deafened) = (
            c.muted.load(Ordering::Relaxed),
            c.deafened.load(Ordering::Relaxed),
        );
        // Devant le règlement, les autres me voient micro et son coupés.
        let held = c.held.load(Ordering::Relaxed);
        let _ = self.with(|s| {
            s.msg(ClientMsg::SetState {
                muted: held || muted,
                deafened: held || deafened,
            })
        });
        self.tell(json!({ "on": "cut", "mic": muted, "sound": deafened }));
    }

    fn bundle(&self) -> Result<Bundle> {
        let account = lock(&self.account);
        Bundle::from_device(&self.home, account.shared(), account.stamp())
    }

    fn install(&self, bundle: &Bundle) -> Result<Value> {
        let mut account = lock(&self.account);
        account.replace(&bundle.settings, bundle.updated)?;
        bundle.install_identity(&self.home)?;
        // Il portait l'ancienne identité.
        *lock(&self.courier) = None;
        Ok(account.json())
    }

    /// Range une copie de mon compte sous ce code. L'erreur est le code du refus.
    fn keep_rescue(&self, code: &str, fresh: bool) -> Result<(), String> {
        let sealed = {
            let account = lock(&self.account);
            Bundle::from_device(&self.home, account.rescued_by(code), account.stamp())
                .and_then(|bundle| rescue::seal(code, &bundle))
        };
        let sealed = sealed.map_err(|_| "unavailable".to_string())?;
        purse::keep_rescue(&self.home, code, &sealed, fresh)
    }

    /// La copie de secours suit mes amis, mes serveurs et mes préférences.
    fn refresh_rescue(&self) -> Result<bool> {
        let (code, now) = {
            let account = lock(&self.account);
            let code = account.json()["rescue"].as_str().unwrap_or("").to_string();
            (code, account.shared())
        };
        let mut sent = lock(&self.rescued);
        if code.is_empty() || *sent == now {
            return Ok(false);
        }
        match self.keep_rescue(&code, false) {
            Ok(()) => *sent = now,
            Err(e) if e == "rescue_replaced" => return Ok(true),
            Err(e) => bail!(refusal(&e)),
        }
        Ok(false)
    }

    /// Regarde les canaux d'un serveur sans y entrer, jusqu'à « glance_stop ».
    fn glance(self: &Arc<Self>, server: String, password: Option<&str>) {
        let (stop, stopped) = oneshot::channel();
        *lock(&self.glancing) = Some(stop);
        let (host, home) = (self.host.clone(), self.home.clone());
        let password = password.filter(|p| !p.is_empty()).map(String::from);
        std::thread::spawn(move || {
            let tell = |seen| {
                host.event(json!({ "on": "glance", "server": server, "seen": seen }).to_string());
            };
            if let Err(e) = wait(glance::watch(&server, &home, password, stopped, tell)) {
                let error = format!("{e:#}");
                let old = error.contains(glance::TOO_OLD);
                let over = json!({ "on": "glance", "server": server, "error": error, "old": old });
                host.event(over.to_string());
            }
        });
    }

    /// Prend les réglages les plus récents de mes appareils, ou dépose les miens.
    fn sync(&self) -> Result<Value> {
        let _alone = lock(&self.syncing);
        let secret = account::sync_secret(&self.home)?;
        let remote = wait(account::pull_settings(&secret))?;
        let (text, stamp) = {
            let account = lock(&self.account);
            (account.shared(), account.stamp())
        };
        match remote {
            Some((theirs, at)) if at > stamp => {
                let mut account = lock(&self.account);
                // Changé ici pendant la réponse : ce sera pour la prochaine fois.
                if account.stamp() == stamp {
                    let teach = account.follow(&theirs, at)?;
                    let (all, text, at) = (account.json(), account.shared(), account.stamp());
                    drop(account);
                    // Il ignorait ce qui est acquis ici : on le lui rend tout de suite.
                    if teach {
                        wait(account::push_settings(&secret, &text, at))?;
                    }
                    return Ok(all);
                }
            }
            Some((_, at)) if at == stamp => {}
            // Rien n'a encore été réglé : ne pas écraser les autres avec du vide.
            _ if stamp == 0 => {}
            _ => wait(account::push_settings(&secret, &text, stamp))?,
        }
        Ok(Value::Null)
    }

    /// Dit au facteur qui chercher et à qui écrire (codes ami).
    fn friends(self: &Arc<Self>, args: &Value) {
        let list = |name: &str| -> Vec<String> {
            serde_json::from_value(args[name].clone()).unwrap_or_default()
        };
        let desk = Desk {
            on: args["on"].as_bool().unwrap_or(true),
            name: args["name"].as_str().unwrap_or_default().into(),
            rendezvous: args["rendezvous"].as_str().unwrap_or_default().into(),
            wanted: list("wanted"),
            pending: list("pending"),
        };
        let mut courier = lock(&self.courier);
        let courier = courier.get_or_insert_with(|| {
            let me = Arc::downgrade(self);
            Courier::start(self.home.clone(), move || {
                if let Some(hub) = me.upgrade() {
                    hub.mail();
                }
            })
        });
        courier.set(desk);
        if args["hurry"].as_bool() == Some(true) {
            courier.hurry();
        }
    }

    fn mail(&self) {
        let news = lock(&self.courier).as_ref().map(|c| c.events());
        for e in news.unwrap_or_default() {
            self.tell(match e {
                courier::Event::Found {
                    code,
                    identity,
                    name,
                } => {
                    json!({ "on": "friend_found", "code": code, "identity": identity, "name": name })
                }
                courier::Event::Sent(identity) => {
                    json!({ "on": "friend_sent", "identity": identity })
                }
                courier::Event::Got(l) => json!({
                    "on": "friend_letter", "identity": l.from, "name": l.name,
                    "rendezvous": l.rendezvous, "answer": l.answer,
                }),
            });
        }
    }
}

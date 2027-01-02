//! Chaîne audio du client.
//!
//! ```text
//! micro ─cpal─▶ anneau ─▶ [thread capture] rééchantillonnage 48 kHz ─▶ débruitage
//!        ─▶ détection de voix ─▶ Opus ─▶ datagramme QUIC
//!
//! datagrammes ─▶ tampon de gigue par locuteur ─▶ [thread mixage] Opus/FEC/PLC
//!        ─▶ mixage ─▶ rééchantillonnage ─▶ anneau ─cpal─▶ haut-parleurs
//! ```
//!
//! Les rappels cpal (temps réel) ne font que copier dans / hors d'anneaux sans
//! verrou : tout le travail coûteux se fait dans deux threads dédiés.

use crate::dsp::{self, Limiter, Resampler};
use crate::jitter::{JitterBuffer, Next};
use crate::link::{Link, discard, tend};
use crate::opus::{Decoder, Encoder};
use crate::sounds::{Notice, Sound};
use crate::styles::Tape;
use crate::voice::{Chain, Heard, Lead, Opener, Treatment};
use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{
    AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering,
};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_proto::games::Kind;
use zogmate_proto::{
    ClientId, FRAME_SAMPLES, MAX_OPUS_PACKET, SAMPLE_RATE, VOICE_FLAG_END, VOICE_FLAG_SHARE,
    VOICE_FLAG_STREAM, VOICE_FLAG_WHISPER, VoiceDown, VoiceUp,
};

/// Clé d'un flux audio reçu : l'émetteur, et s'il s'agit du son de son
/// partage d'écran (vrai) ou de sa voix (faux).
type Speakers = Arc<Mutex<HashMap<(ClientId, bool), Speaker>>>;

type Prod = <HeapRb<f32> as Split>::Prod;
type Cons = <HeapRb<f32> as Split>::Cons;

/// Ce qui remplace le micro ou la sortie d'un thread, déposé par celui qui
/// surveille l'appareil.
type Slot<T> = Arc<Mutex<Option<T>>>;

fn swap<T>(slot: &Slot<T>, new: T) {
    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(new);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum TransmitMode {
    /// Détection automatique de la voix.
    #[default]
    Vad,
    /// Émission continue.
    Continuous,
    /// Appuyer pour parler.
    PushToTalk,
}

impl TransmitMode {
    fn to_u8(self) -> u8 {
        self as u8
    }
    fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Continuous,
            2 => Self::PushToTalk,
            _ => Self::Vad,
        }
    }
}

/// Silence après lequel un nouveau chuchotement s'annonce encore : pas de son à
/// chaque phrase d'une même conversation.
const WHISPER_PAUSE: Duration = Duration::from_secs(5);
/// Ce que la voix attend derrière ce son, en trames (220 ms).
const WHISPER_HOLD: usize = 11;

/// Une touche pour chuchoter est tenue, mais il n'y a personne au bout : le
/// micro se tait.
pub const NOBODY: ClientId = ClientId::MAX;
/// À partir d'ici, des numéros que cette application donne aux personnes qu'on ne
/// voit pas sur le serveur (voir [`Whisper::away`]).
const AWAY: ClientId = 0xF000_0000;

/// Chuchotement en cours. Le serveur doit savoir à qui il va avant que la voix
/// parte : sinon ses premiers mots iraient à la personne d'avant.
#[derive(Default)]
pub struct Whisper {
    /// À qui la touche tenue en ce moment chuchote (0 = aucune touche).
    want: AtomicU32,
    /// Dernière personne donnée au serveur, et celle qu'il a confirmée.
    asked: AtomicU32,
    ready: AtomicU32,
    /// Demandes encore sans réponse.
    pending: AtomicU32,
    /// Dernière personne qui m'a chuchoté.
    last_in: AtomicU32,
    /// Identités des personnes qu'on ne voit pas ici : absentes, ou dans un canal
    /// privé. Leur rang, après [`AWAY`], leur sert de numéro.
    away: Mutex<Vec<String>>,
}

impl Whisper {
    /// Numéro de quelqu'un qu'on ne voit pas. Le serveur ne dit pas s'il est là.
    pub fn away(&self, identity: &str) -> ClientId {
        let Ok(mut all) = self.away.lock() else {
            return NOBODY;
        };
        let rank = all.iter().position(|i| i == identity).unwrap_or_else(|| {
            all.push(identity.into());
            all.len() - 1
        });
        AWAY + rank as ClientId
    }

    /// L'identité derrière un numéro donné par [`Self::away`].
    pub fn away_identity(&self, id: ClientId) -> Option<String> {
        let rank = id.checked_sub(AWAY)? as usize;
        self.away.lock().ok()?.get(rank).cloned()
    }

    pub fn want(&self, target: ClientId) {
        self.want.store(target, Ordering::Relaxed);
    }

    /// Dernière personne qui m'a chuchoté (0 = personne).
    pub fn last_in(&self) -> ClientId {
        self.last_in.load(Ordering::Relaxed)
    }

    /// Personne visée par la touche tenue.
    pub fn target(&self) -> Option<ClientId> {
        Some(self.want.load(Ordering::Relaxed)).filter(|&t| t != 0)
    }

    /// Note une demande au serveur. Faux si elle est inutile.
    pub(crate) fn ask(&self, target: ClientId) -> bool {
        // Quelqu'un qu'on ne voit pas a pu arriver depuis : on redemande.
        if self.asked.swap(target, Ordering::Relaxed) == target && target < AWAY {
            return false;
        }
        self.pending.fetch_add(1, Ordering::Relaxed);
        true
    }

    pub(crate) fn answered(&self, target: ClientId) {
        self.ready.store(target, Ordering::Relaxed);
        // Seul le fil de la connexion en retire : pas de course ici.
        if self.pending.load(Ordering::Relaxed) > 0 {
            self.pending.fetch_sub(1, Ordering::Relaxed);
        }
        // Refusée (la personne vient de partir) : la prochaine fois, on
        // redemande.
        if self.pending.load(Ordering::Relaxed) == 0 {
            self.asked.store(target, Ordering::Relaxed);
        }
    }

    pub(crate) fn reset(&self) {
        for v in [
            &self.want,
            &self.asked,
            &self.ready,
            &self.pending,
            &self.last_in,
        ] {
            v.store(0, Ordering::Relaxed);
        }
    }

    /// `None` : pas de chuchotement. `Some(false)` : la touche est tenue mais le
    /// serveur n'est pas prêt, rien ne doit partir.
    fn state(&self) -> Option<bool> {
        let want = self.target()?;
        if want == NOBODY {
            return Some(false);
        }
        Some(
            self.pending.load(Ordering::Relaxed) == 0 && self.ready.load(Ordering::Relaxed) == want,
        )
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

/// Des bruitages déjà calculés, par jeu et par enchaînement.
type Effects = HashMap<(Kind, Vec<&'static str>), Arc<[f32]>>;

/// L'enregistrement du jeu en cours. Sans `Tape` : il se décode.
type Reel = Option<(Kind, Option<Arc<Tape>>)>;

/// Un fond qui tourne en boucle.
struct Bed {
    name: &'static str,
    pos: usize,
    /// Sa force en ce moment, et celle vers laquelle il va.
    level: f32,
    goal: f32,
}

/// Un son en cours, où il en est, et son volume s'il a le sien. Sinon, il suit celui
/// des notifications. Vrai si c'est une phrase : elles se disent l'une après l'autre.
type Playing = (Arc<[f32]>, usize, Option<f32>, bool);

/// Une phrase arrive pendant que la voix parle : elle attend son tour, à la place de
/// celle qui attendait déjà. Faux si la voix est justement en train de la dire.
fn takes_turn<T>(line: &mut Vec<T>, phrase: impl Fn(&T) -> Option<bool>) -> bool {
    let mut current = None;
    line.retain(|p| match phrase(p) {
        Some(same) if current.is_none() => {
            current = Some(same);
            true
        }
        Some(_) => false,
        None => true,
    });
    current != Some(true)
}

/// Ce que je ne veux plus recevoir de quelqu'un.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Blocks {
    pub pokes: bool,
    pub whispers: bool,
    /// Les objets qu'il lance pendant les jeux.
    pub tosses: bool,
}

impl Blocks {
    pub fn any(self) -> bool {
        self != Self::default()
    }
}

/// Par quel partage que je regarde j'entends quelqu'un.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Through {
    pub sharer: ClientId,
    /// Je l'entends aussi sans ce partage, parce que je suis dans son canal ou que
    /// je l'écoute. Le volume du partage n'est alors le sien que son coupé.
    pub near: bool,
}

/// Réglages partagés entre l'interface et les threads audio.
/// Où en est la sortie d'une session.
#[derive(Default)]
enum OutputState {
    #[default]
    Closed,
    /// Ouverture demandée à Windows, qui n'a pas encore répondu.
    Opening(Instant),
    Open(Arc<Link>),
}

pub struct Controls {
    pub muted: AtomicBool,
    pub deafened: AtomicBool,
    /// Le micro était déjà coupé quand j'ai coupé le son : il le reste quand
    /// le son revient.
    muted_before: AtomicBool,
    /// Le serveur date d'avant le protocole 22 : micro coupé, mes spectateurs
    /// ne m'y entendent pas.
    pub no_on_air: AtomicBool,
    /// Je partage mon écran et mes spectateurs m'entendent même micro coupé.
    pub on_air: AtomicBool,
    /// Je viens de parler micro coupé : l'interface me le signale, puis l'efface.
    pub unheard: AtomicBool,
    /// Ma voix part en ce moment à mes seuls spectateurs.
    pub to_viewers: AtomicBool,
    mode: AtomicU8,
    /// La voix est désactivée dans mon canal : seuls les chuchotements partent.
    pub silenced: AtomicBool,
    /// Le règlement du serveur n'est pas encore accepté : rien ne part, pas
    /// même un chuchotement, et on n'entend personne.
    pub held: AtomicBool,
    /// Touche « appuyer pour parler » enfoncée.
    pub ptt_down: AtomicBool,
    /// À qui je chuchote, et si le serveur est prêt.
    pub whisper: Whisper,
    /// Je chuchote en ce moment.
    pub whispering: AtomicBool,
    /// Qui me chuchote, et quand pour la dernière fois.
    pub whispers_in: Mutex<HashMap<ClientId, Instant>>,
    /// Ce que je bloque de chacun.
    blocked: Mutex<HashMap<ClientId, Blocks>>,
    /// Niveau du micro en dBFS (pour l'indicateur des réglages).
    pub input_level_db: AtomicI32,
    /// Niveau de ce qu'on envoie à la sortie, en dBFS, et où elle en est : pour le rapport.
    output_level_db: AtomicI32,
    output: Mutex<OutputState>,
    /// Volume par utilisateur (1.0 par défaut, 0.0 = muet localement).
    pub user_volume: Mutex<HashMap<ClientId, f32>>,
    /// Volume à rendre à ceux que j'ai coupés d'un clic.
    pub muted_volume: Mutex<HashMap<ClientId, f32>>,
    /// Volume du son de chaque partage d'écran regardé (1.0 par défaut).
    pub share_volume: Mutex<HashMap<ClientId, f32>>,
    /// Volume à rendre aux partages que j'ai coupés d'un clic.
    pub muted_share: Mutex<HashMap<ClientId, f32>>,
    /// Partages qu'on entend : les autres se taisent, même regardés.
    pub heard_shares: Mutex<HashSet<ClientId>>,
    /// Partages d'écran dont on reçoit du son en ce moment.
    pub share_sound: Mutex<HashSet<ClientId>>,
    pub vad_db: AtomicI32,
    volume_bits: AtomicU32,
    /// Amener toutes les voix au même volume.
    pub even_voices: AtomicBool,
    /// Personnes qui parlent là où a lieu un partage que je regarde.
    pub through_share: Mutex<HashMap<ClientId, Through>>,
    /// Volume de toutes les voix d'un coup (sans les partages d'écran).
    voice_volume_bits: AtomicU32,
    pub transmitting: AtomicBool,
    /// Appelé quand un voyant change (qui parle, si on m'entend) : l'interface
    /// n'a pas à se redessiner sans cesse pour le vérifier.
    wake: Mutex<Option<Wake>>,
    pub speaking: Mutex<HashSet<ClientId>>,
    /// Force de chaque voix, de 0 à 1, pour animer les flammes.
    pub levels: Mutex<HashMap<ClientId, f32>>,
    pub tx_packets: AtomicU64,
    pub rx_packets: AtomicU64,
    pub lost_frames: AtomicU64,
    pub stop: AtomicBool,
    /// Sons de notification en cours de lecture (échantillons, position).
    sfx: Mutex<Vec<Playing>>,
    /// Phrases dites hors d'un serveur : celle en cours, puis celle qui attend.
    sfx_apart: Arc<Mutex<Vec<Arc<[f32]>>>>,
    sfx_bank: crate::sounds::SoundBank,
    /// Les bruitages des jeux : voulus ou non, et ceux déjà calculés.
    /// Volume des bruitages des jeux, à part de celui des sons. À zéro, coupés.
    effects_volume_bits: AtomicU32,
    effects: Mutex<Effects>,
    reel: Arc<Mutex<Reel>>,
    beds: Mutex<Vec<Bed>>,
    /// Voix qui dit les notifications, s'il y en a une.
    sfx_voice: Mutex<Option<crate::announcer::Announcer>>,
    /// Voix, son ou rien, pour chaque notification, dans l'ordre des phrases.
    sfx_ways: Mutex<[Notice; Sound::PLACES]>,
    sfx_volume_bits: AtomicU32,
    /// Une sortie de serveur est ouverte, ou va l'être : les sons s'y mêlent.
    /// Sinon chacun ouvre la sienne, sur `sfx_device`.
    sfx_mixed: AtomicBool,
    sfx_device: Mutex<Option<String>>,
    /// Dernière fois qu'on a entendu les sons qui demandent une pause.
    sfx_last: Mutex<HashMap<Sound, Instant>>,
    /// Les arrivées et les départs s'entendent même pendant un partage ou un jeu.
    presence_kept: AtomicBool,
    /// Quand se taire (voir `QUIET_*`).
    quiet: AtomicU8,
    /// On rattrape ce qui s'est passé pendant un appel : rien n'est à annoncer.
    pub catching_up: AtomicBool,
    /// Je partage mon écran.
    pub live: AtomicBool,
    /// Traitements de ma voix, et ce qui ouvre mon micro.
    pub treatment: Treatment,
    /// Je règle mon micro : personne ne m'entend.
    pub testing: AtomicBool,
    /// Volume de mon micro, réglé par le calibrage.
    mic_gain_bits: AtomicU32,
    /// Derniers instants des partages regardés.
    pub clips: crate::clip::Tapes,
}

/// Force d'une voix, de 0 (murmure) à 1 (cri), pour une trame.
fn loudness(samples: &[f32]) -> f32 {
    let sum: f32 = samples.iter().map(|v| v * v).sum();
    level_of(10.0 * (sum / samples.len().max(1) as f32).max(1e-9).log10())
}

/// La même échelle, à partir d'un niveau en décibels.
pub fn level_of(db: f32) -> f32 {
    ((db + 46.0) / 36.0).clamp(0.0, 1.0)
}

const QUIET_DEAF: u8 = 1;
const QUIET_LIVE: u8 = 2;
const QUIET_FULL: u8 = 4;

impl Controls {
    pub fn new(mode: TransmitMode, vad_db: i32, volume: f32) -> Arc<Self> {
        Arc::new(Self {
            muted: AtomicBool::new(false),
            deafened: AtomicBool::new(false),
            muted_before: AtomicBool::new(false),
            no_on_air: AtomicBool::new(false),
            on_air: AtomicBool::new(false),
            to_viewers: AtomicBool::new(false),
            catching_up: AtomicBool::new(false),
            mode: AtomicU8::new(mode.to_u8()),
            ptt_down: AtomicBool::new(false),
            whisper: Whisper::default(),
            whispering: AtomicBool::new(false),
            silenced: AtomicBool::new(false),
            held: AtomicBool::new(false),
            whispers_in: Mutex::new(HashMap::new()),
            blocked: Mutex::default(),
            input_level_db: AtomicI32::new(-90),
            output_level_db: AtomicI32::new(-100),
            output: Mutex::default(),
            user_volume: Mutex::new(HashMap::new()),
            muted_volume: Mutex::default(),
            share_volume: Mutex::new(HashMap::new()),
            muted_share: Mutex::default(),
            heard_shares: Mutex::default(),
            share_sound: Mutex::new(HashSet::new()),
            vad_db: AtomicI32::new(vad_db),
            volume_bits: AtomicU32::new(volume.to_bits()),
            even_voices: AtomicBool::new(true),
            through_share: Mutex::default(),
            voice_volume_bits: AtomicU32::new(1f32.to_bits()),
            transmitting: AtomicBool::new(false),
            unheard: AtomicBool::new(false),
            wake: Mutex::new(None),
            speaking: Mutex::new(HashSet::new()),
            levels: Mutex::default(),
            tx_packets: AtomicU64::new(0),
            rx_packets: AtomicU64::new(0),
            lost_frames: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            sfx: Mutex::new(Vec::new()),
            sfx_apart: Arc::default(),
            sfx_bank: crate::sounds::SoundBank::default(),
            effects_volume_bits: AtomicU32::new(1.0_f32.to_bits()),
            effects: Mutex::default(),
            reel: Arc::default(),
            beds: Mutex::default(),
            sfx_voice: Mutex::new(None),
            sfx_ways: Mutex::new([Notice::default(); Sound::PLACES]),
            sfx_volume_bits: AtomicU32::new(1f32.to_bits()),
            sfx_mixed: AtomicBool::new(false),
            sfx_device: Mutex::default(),
            sfx_last: Mutex::default(),
            presence_kept: AtomicBool::new(true),
            quiet: AtomicU8::new(0),
            live: AtomicBool::new(false),
            treatment: Treatment::default(),
            testing: AtomicBool::new(false),
            mic_gain_bits: AtomicU32::new(1f32.to_bits()),
            clips: Default::default(),
        })
    }
    pub fn on_change(&self, wake: Wake) {
        if let Ok(mut w) = self.wake.lock() {
            *w = Some(wake);
        }
    }
    fn changed(&self) {
        let wake = self.wake.lock().ok().and_then(|w| w.clone());
        if let Some(wake) = wake {
            wake();
        }
    }
    pub fn mode(&self) -> TransmitMode {
        TransmitMode::from_u8(self.mode.load(Ordering::Relaxed))
    }
    pub fn set_mode(&self, m: TransmitMode) {
        self.mode.store(m.to_u8(), Ordering::Relaxed);
    }
    /// Coupe ou réactive le micro. Le réactiver rend aussi le son.
    pub fn toggle_muted(&self) {
        let now = !self.muted.load(Ordering::Relaxed);
        self.play(if now { Sound::Mute } else { Sound::Unmute });
        self.muted.store(now, Ordering::Relaxed);
        if !now {
            self.deafened.store(false, Ordering::Relaxed);
        }
    }

    /// Coupe le son et le micro, ou rend le son et remet le micro comme il était.
    pub fn toggle_deafened(&self) {
        let now = !self.deafened.load(Ordering::Relaxed);
        tracing::info!("son {}", if now { "coupé" } else { "rendu" });
        self.play(if now { Sound::Deafen } else { Sound::Undeafen });
        self.set_cut(self.mic_cut(), now);
    }

    fn set_output(&self, state: OutputState) {
        if let Ok(mut output) = self.output.lock() {
            *output = state;
        }
    }

    /// Ce qui arrive au son que j'entends, pour un rapport.
    pub fn output_report(&self) -> String {
        let state = match self.output.lock().as_deref() {
            Ok(OutputState::Opening(since)) => {
                format!("en ouverture depuis {} ms", since.elapsed().as_millis())
            }
            Ok(OutputState::Open(link)) => {
                format!(
                    "ouverte, dernier bloc il y a {} ms",
                    link.idle().as_millis()
                )
            }
            _ => "fermée".into(),
        };
        format!(
            "{state}, niveau {} dB, volume {:.0} %, voix {:.0} %, son {}",
            self.output_level_db.load(Ordering::Relaxed),
            self.volume() * 100.0,
            self.voice_volume() * 100.0,
            if self.deafened.load(Ordering::Relaxed) {
                "coupé"
            } else {
                "actif"
            }
        )
    }

    /// Le micro est-il coupé pour lui-même, et pas seulement avec le son ?
    pub fn mic_cut(&self) -> bool {
        if self.deafened.load(Ordering::Relaxed) {
            self.muted_before.load(Ordering::Relaxed)
        } else {
            self.muted.load(Ordering::Relaxed)
        }
    }

    /// `mic` : le micro est coupé pour lui-même. Le son coupé le coupe aussi.
    pub fn set_cut(&self, mic: bool, sound: bool) {
        self.muted_before.store(mic, Ordering::Relaxed);
        self.muted.store(mic || sound, Ordering::Relaxed);
        self.deafened.store(sound, Ordering::Relaxed);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }
    /// Volume des sons de notification (0 = désactivés).
    pub fn set_sfx_volume(&self, v: f32) {
        self.sfx_volume_bits
            .store(v.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }
    /// Comment chaque notification se fait entendre.
    pub fn set_sfx_ways(&self, way: impl Fn(Sound) -> Notice) {
        if let Ok(mut ways) = self.sfx_ways.lock() {
            for sound in Sound::ALL {
                ways[sound.phrase()] = way(sound);
            }
        }
    }
    pub fn sfx_way(&self, sound: Sound) -> Notice {
        let ways = self.sfx_ways.lock().ok();
        ways.map_or(Notice::default(), |w| w[sound.phrase()])
    }
    /// Dans quel ensemble prendre le son de chacune (voir `zogmate_server::chimes`).
    pub fn set_sfx_sets(&self, set: impl Fn(Sound) -> &'static zogmate_server::chimes::Set) {
        self.sfx_bank.choose(set);
    }
    /// Charge la voix qui dit les notifications réglées sur « Voix ».
    /// `voice` : son identifiant (voir `zogmate_server::voices`).
    pub fn set_sfx_voice(&self, on: bool, voice: &str, english: bool) {
        let Ok(mut now) = self.sfx_voice.lock() else {
            return;
        };
        if !on {
            *now = None;
        } else if !now.as_ref().is_some_and(|a| a.is(voice, english)) {
            *now = crate::announcer::Announcer::load(voice, english);
        }
    }
    /// Choisit quand les sons se taisent : son coupé, pendant un partage
    /// d'écran, pendant qu'une autre application est en plein écran.
    /// `presence` : entendre quand même les arrivées et les départs pendant un
    /// partage ou un plein écran.
    pub fn set_quiet(&self, deaf: bool, live: bool, full: bool, presence: bool) {
        self.presence_kept.store(presence, Ordering::Relaxed);
        let bits = (u8::from(deaf) * QUIET_DEAF)
            | (u8::from(live) * QUIET_LIVE)
            | (u8::from(full) * QUIET_FULL);
        self.quiet.store(bits, Ordering::Relaxed);
    }
    /// Est-ce un moment où l'on ne veut entendre aucune notification ?
    pub fn hushed(&self) -> bool {
        let quiet = self.quiet.load(Ordering::Relaxed);
        quiet & QUIET_DEAF != 0 && self.deafened.load(Ordering::Relaxed)
            || quiet & QUIET_LIVE != 0 && self.live.load(Ordering::Relaxed)
            || quiet & QUIET_FULL != 0 && crate::front::busy()
    }
    /// Ce son doit-il se taire en ce moment ?
    fn silent(&self, sound: Sound) -> bool {
        if self.catching_up.load(Ordering::Relaxed) || self.sfx_way(sound) == Notice::Off {
            return true;
        }
        if sound.is_my_own() {
            return false;
        }
        // Un chuchotement s'entend même en jeu : le son qui l'annonce aussi.
        let kept = sound.is_presence() && self.presence_kept.load(Ordering::Relaxed);
        if kept || sound == Sound::Whisper {
            let deaf = self.quiet.load(Ordering::Relaxed) & QUIET_DEAF != 0;
            return deaf && self.deafened.load(Ordering::Relaxed);
        }
        self.hushed()
    }
    /// Vrai si ce son vient déjà d'être joué et demande une pause.
    fn too_soon(&self, sound: Sound) -> bool {
        let pause = sound.pause();
        if pause.is_zero() {
            return false;
        }
        let Ok(mut last) = self.sfx_last.lock() else {
            return false;
        };
        if last.get(&sound).is_some_and(|t| t.elapsed() < pause) {
            return true;
        }
        last.insert(sound, Instant::now());
        false
    }
    /// Joue un son de notification.
    pub fn play(&self, sound: crate::sounds::Sound) {
        if sound.comes_with_arrival() && self.arriving() {
            return;
        }
        if !self.silent(sound) && !self.too_soon(sound) {
            let (data, spoken) = self.voiced(sound);
            self.play_at(data, None, spoken);
        }
    }
    /// Le son de mon arrivée sur le serveur attend encore, ou s'entend en ce moment.
    fn arriving(&self) -> bool {
        let mine = [Sound::Connected, Sound::Back].map(|s| self.voiced(s).0);
        self.sfx.lock().is_ok_and(|q| {
            q.iter()
                .any(|p| mine.iter().any(|data| Arc::ptr_eq(data, &p.0)))
        })
    }
    /// Un poke : le bruit de son animation, sauf si la voix l'annonce.
    pub fn play_poke(&self, style: u8) {
        if self.silent(Sound::Poke) {
            return;
        }
        match self.voiced(Sound::Poke) {
            (phrase, true) => self.play_at(phrase, None, true),
            _ => self.sample_poke(style),
        }
    }
    /// Fait écouter le bruit d'une animation de poke.
    pub fn sample_poke(&self, style: u8) {
        self.play_at(self.sfx_bank.poke(style), None, false);
    }
    /// Annonce un chuchotement. Faux si on ne l'entendra pas : rien à attendre.
    fn announce_whisper(&self) -> bool {
        let volume = f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed));
        if volume <= 0.0 || self.silent(Sound::Whisper) {
            return false;
        }
        self.play(Sound::Whisper);
        true
    }
    /// Fait écouter une notification telle qu'elle est réglée, même à un moment
    /// où elles se taisent. Désactivée, on entend son son.
    pub fn preview(&self, sound: crate::sounds::Sound) {
        // Sur un serveur, un essai n'attend pas que la voix ait fini.
        if let Ok(mut q) = self.sfx.lock() {
            q.retain(|p| !p.3);
        }
        let (data, spoken) = self.voiced(sound);
        self.play_at(data, None, spoken);
    }
    /// Fait écouter le son d'une notification, même quand la voix la dit.
    pub fn sample(&self, sound: Sound) {
        self.play_at(self.sfx_bank.get(sound), None, false);
    }
    fn play_at(&self, data: Arc<[f32]>, own: Option<f32>, spoken: bool) {
        let notices = || f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed));
        let volume = own.unwrap_or_else(notices);
        if volume <= 0.0 {
            return;
        }
        if !self.sfx_mixed.load(Ordering::Relaxed) {
            return self.play_alone(data, volume, spoken);
        }
        if let Ok(mut q) = self.sfx.lock()
            && (!spoken || takes_turn(&mut q, |p| p.3.then(|| Arc::ptr_eq(&p.0, &data))))
            && q.len() < 24
        {
            q.push((data, 0, own, spoken));
        }
    }
    /// Joue sur une sortie à part. Les phrases s'y suivent aussi.
    fn play_alone(&self, data: Arc<[f32]>, volume: f32, spoken: bool) {
        let device = self.sfx_device();
        if !spoken {
            return play_standalone(device, data, volume);
        }
        let Ok(mut line) = self.sfx_apart.lock() else {
            return;
        };
        let talking = !line.is_empty();
        if !takes_turn(&mut line, |p| Some(Arc::ptr_eq(p, &data))) {
            return;
        }
        line.push(data);
        if talking {
            return;
        }
        drop(line);
        let line = self.sfx_apart.clone();
        std::thread::spawn(move || {
            let first = || line.lock().ok()?.first().cloned();
            while let Some(phrase) = first() {
                standalone(&device, &phrase, volume);
                if let Ok(mut l) = line.lock() {
                    l.remove(0);
                }
            }
        });
    }
    /// Volume des bruitages des jeux, de 0 (coupés) à 1.
    pub fn set_effects(&self, volume: f32) {
        let bits = volume.clamp(0.0, 1.0).to_bits();
        self.effects_volume_bits.store(bits, Ordering::Relaxed);
    }
    fn effects_volume(&self) -> f32 {
        f32::from_bits(self.effects_volume_bits.load(Ordering::Relaxed))
    }
    /// Les bruitages des jeux sont-ils coupés ?
    pub fn effects_muted(&self) -> bool {
        self.effects_volume() <= 0.0
    }
    /// Entend-on les bruitages des jeux en ce moment ? Seul les coupe le volume
    /// du jeu : ni le son coupé ni les réglages des notifications n'y peuvent rien.
    pub fn effects_heard(&self) -> bool {
        !self.effects_muted() && !self.catching_up.load(Ordering::Relaxed)
    }
    /// Des bruitages de ce jeu, par leurs noms dans `styles.json` ou dans son
    /// enregistrement, l'un après l'autre.
    pub fn play_effects(&self, kind: Kind, names: &[&'static str]) {
        self.play_effects_at(kind, names, 1.0);
    }
    /// Les mêmes, plus ou moins fort : de loin, ou à peine.
    pub fn play_effects_at(&self, kind: Kind, names: &[&'static str], level: f32) {
        if names.is_empty() || !self.effects_heard() {
            return;
        }
        let style = crate::styles::of(kind);
        // Les objets lancés ont les mêmes bruitages partout, hors enregistrement.
        let tossed = names.iter().all(|n| crate::styles::TOSSED.contains(n));
        let tape = self.tape(kind).filter(|_| !tossed);
        if style.is_recorded() && !tossed && tape.is_none() {
            return self.prepare_effects(kind);
        }
        let key = (kind, names.to_vec());
        let data = self.effects.lock().ok().map(|mut all| {
            // Les enchaînements varient peu, mais une soirée est longue.
            if all.len() > 80 {
                all.clear();
            }
            let made = || match &tape {
                Some(t) => t.chain(names).into(),
                None => style.chain(names).into(),
            };
            all.entry(key).or_insert_with(made).clone()
        });
        if let Some(data) = data {
            let volume = EFFECTS_FULL * self.effects_volume() * level;
            self.play_at(data, Some(volume), false);
        }
    }
    fn tape(&self, kind: Kind) -> Option<Arc<Tape>> {
        let reel = self.reel.lock().ok()?;
        let (of, tape) = reel.as_ref()?;
        tape.clone().filter(|_| *of == kind)
    }
    /// Décode l'enregistrement de ce jeu, s'il en a un, sans faire attendre l'écran.
    pub fn prepare_effects(&self, kind: Kind) {
        let Ok(mut reel) = self.reel.lock() else {
            return;
        };
        let known = reel.as_ref().is_some_and(|(of, _)| *of == kind);
        if known || !crate::styles::of(kind).is_recorded() {
            return;
        }
        *reel = Some((kind, None));
        let reel = self.reel.clone();
        std::thread::spawn(move || {
            let tape = Tape::load(kind).map(Arc::new);
            if tape.is_none() {
                tracing::warn!("sons illisibles : {kind:?}");
            }
            // La partie a pu finir entre-temps.
            if let Ok(mut r) = reel.lock()
                && r.as_ref().is_some_and(|(of, _)| *of == kind)
            {
                *r = Some((kind, tape));
            }
        });
    }
    /// Les fonds qu'on entend maintenant, et leur force. Les autres s'effacent.
    pub fn set_beds(&self, wanted: &[(&'static str, f32)]) {
        let Ok(mut beds) = self.beds.lock() else {
            return;
        };
        for b in beds.iter_mut() {
            let goal = wanted.iter().find(|(name, _)| *name == b.name);
            b.goal = goal.map_or(0.0, |(_, level)| *level);
        }
        for (name, goal) in wanted {
            if *goal > 0.0 && !beds.iter().any(|b| b.name == *name) {
                beds.push(Bed {
                    name,
                    pos: 0,
                    level: 0.0,
                    goal: *goal,
                });
            }
        }
    }
    fn mix_beds(&self, mix: &mut [f32]) {
        let Ok(mut beds) = self.beds.lock() else {
            return;
        };
        if beds.is_empty() {
            return;
        }
        let tape = (self.reel.lock().ok()).and_then(|r| r.as_ref()?.1.clone());
        let Some(tape) = tape else { return };
        let full = match self.effects_heard() {
            true => EFFECTS_FULL * self.effects_volume(),
            false => 0.0,
        };
        let count = mix.len() / 2;
        // Un tiers de seconde pour apparaître ou s'effacer.
        let k = 1.0 - (-(count as f32) / (SAMPLE_RATE as f32 / 3.0)).exp();
        for b in beds.iter_mut() {
            let Some(data) = tape.bed(b.name) else {
                continue;
            };
            let step = (b.goal * full - b.level) * k / count.max(1) as f32;
            for sides in mix.chunks_mut(2) {
                b.level += step;
                let s = data[b.pos % data.len()] * b.level;
                b.pos = (b.pos + 1) % data.len();
                sides.iter_mut().for_each(|m| *m += s);
            }
        }
        beds.retain(|b| b.goal > 0.0 || b.level > 1e-4);
    }
    /// Plus de partie : ses bruitages rendent leur mémoire.
    pub fn forget_effects(&self) {
        if let Ok(mut all) = self.effects.lock() {
            *all = HashMap::new();
        }
        if let Ok(mut beds) = self.beds.lock() {
            beds.clear();
        }
        if let Ok(mut reel) = self.reel.lock() {
            *reel = None;
        }
    }
    /// Joue un son alors que la sortie du serveur est fermée ou va l'être.
    pub fn play_apart(&self, sound: crate::sounds::Sound) {
        let volume = f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed));
        if volume > 0.0 && !self.silent(sound) {
            // La sortie du serveur se ferme : ce qu'elle disait s'arrête là.
            if let Ok(mut q) = self.sfx.lock() {
                q.retain(|p| !p.3);
            }
            let (data, spoken) = self.voiced(sound);
            self.play_alone(data, volume, spoken);
        }
    }
    /// La sortie choisie, pour les sons joués hors d'un serveur.
    pub fn set_sfx_device(&self, device: Option<String>) {
        if let Ok(mut d) = self.sfx_device.lock() {
            *d = device;
        }
    }
    fn sfx_device(&self) -> Option<String> {
        self.sfx_device.lock().ok().and_then(|d| d.clone())
    }
    /// Une sortie de serveur s'ouvre ou se ferme. Rien ne doit rester en
    /// attente pour la suivante.
    pub(crate) fn mix_sounds(&self, on: bool) {
        self.sfx_mixed.store(on, Ordering::Relaxed);
        if !on && let Ok(mut q) = self.sfx.lock() {
            q.clear();
        }
    }

    /// Sa phrase ou son son, selon le réglage.
    pub fn ringtone(&self, sound: Sound) -> Arc<[f32]> {
        self.voiced(sound).0
    }
    /// L'évènement dit à voix haute (vrai), si on l'a choisi et que la voix l'a.
    /// Sinon, son son (faux).
    fn voiced(&self, sound: Sound) -> (Arc<[f32]>, bool) {
        let voice = self.sfx_voice.lock().ok();
        let phrase = voice
            .filter(|_| self.sfx_way(sound) == Notice::Voice)
            .and_then(|v| v.as_ref()?.phrase(sound));
        match phrase {
            Some(phrase) => (phrase, true),
            None => (self.sfx_bank.get(sound), false),
        }
    }

    /// Retient ce que je bloque de quelqu'un.
    pub fn set_blocked(&self, id: ClientId, what: Blocks) {
        if let Ok(mut all) = self.blocked.lock() {
            if what.any() {
                all.insert(id, what);
            } else {
                all.remove(&id);
            }
        }
    }

    /// Qui me chuchote en ce moment. Un dernier paquet perdu ne laisse pas
    /// quelqu'un chuchoter sans fin.
    pub fn whisperers(&self) -> HashSet<ClientId> {
        let fresh = |t: &Instant| t.elapsed() < Duration::from_millis(600);
        self.whispers_in.lock().map_or_else(
            |_| HashSet::new(),
            |w| {
                let now = w.iter().filter(|(_, t)| fresh(t));
                now.map(|(id, _)| *id).collect()
            },
        )
    }

    /// Ceux qui se chuchotent, moi compris : à qui je parle, et qui me parle.
    pub fn aside(&self, me: ClientId) -> HashSet<ClientId> {
        let mut all = self.whisperers();
        if self.whispering.load(Ordering::Relaxed) {
            all.extend(self.whisper.target().filter(|&id| id != NOBODY));
        }
        if !all.is_empty() {
            all.insert(me);
        }
        all
    }

    /// Ce que je bloque de cette personne.
    pub fn blocked(&self, id: ClientId) -> Blocks {
        let all = self.blocked.lock();
        all.map_or(Blocks::default(), |b| {
            b.get(&id).copied().unwrap_or_default()
        })
    }

    /// Ajoute les sons en cours à une trame de sortie (stéréo).
    fn mix_sfx(&self, mix: &mut [f32]) {
        self.mix_beds(mix);
        let vol = f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed));
        let Ok(mut q) = self.sfx.lock() else { return };
        let mut talking = false;
        for (data, pos, own, spoken) in q.iter_mut() {
            // La phrase suivante attend la fin de celle-ci.
            if *spoken && std::mem::replace(&mut talking, true) {
                continue;
            }
            let vol = own.unwrap_or(vol);
            for (sides, s) in mix.chunks_mut(2).zip(&data[*pos..]) {
                sides.iter_mut().for_each(|m| *m += s * vol);
            }
            *pos = (*pos + mix.len() / 2).min(data.len());
        }
        q.retain(|(data, pos, ..)| *pos < data.len());
    }
    /// Volume que j'ai choisi pour cette personne.
    pub fn user_volume(&self, id: ClientId) -> f32 {
        let volumes = self.user_volume.lock();
        volumes.map_or(1.0, |v| v.get(&id).copied().unwrap_or(1.0))
    }
    pub fn set_user_volume(&self, id: ClientId, volume: f32) {
        if let Ok(mut v) = self.user_volume.lock() {
            v.insert(id, volume);
        }
        // Réglé à la main : il n'y a plus rien à rendre.
        if let Ok(mut m) = self.muted_volume.lock() {
            m.remove(&id);
        }
    }
    /// Volume que cette personne retrouvera, si je l'ai coupée d'un clic.
    pub fn muted_volume(&self, id: ClientId) -> Option<f32> {
        self.muted_volume.lock().ok()?.get(&id).copied()
    }
    /// Coupe cette personne pour moi seul, ou lui rend le volume qu'elle avait.
    pub fn toggle_user_mute(&self, id: ClientId) {
        let now = self.user_volume(id);
        if now > 0.0 {
            self.set_user_volume(id, 0.0);
            if let Ok(mut m) = self.muted_volume.lock() {
                m.insert(id, now);
            }
        } else {
            self.set_user_volume(id, self.muted_volume(id).unwrap_or(1.0));
        }
    }
    /// Volume que j'ai choisi pour le partage de cette personne.
    pub fn share_volume(&self, id: ClientId) -> f32 {
        let volumes = self.share_volume.lock();
        volumes.map_or(1.0, |v| v.get(&id).copied().unwrap_or(1.0))
    }
    pub fn set_share_volume(&self, id: ClientId, volume: f32) {
        if let Ok(mut v) = self.share_volume.lock() {
            v.insert(id, volume);
        }
        // Réglé à la main : il n'y a plus rien à rendre.
        if let Ok(mut m) = self.muted_share.lock() {
            m.remove(&id);
        }
    }
    /// Volume que ce partage retrouvera, si je l'ai coupé d'un clic.
    pub fn muted_share(&self, id: ClientId) -> Option<f32> {
        self.muted_share.lock().ok()?.get(&id).copied()
    }
    /// Coupe ce partage pour moi seul, ou lui rend le volume qu'il avait.
    pub fn toggle_share_mute(&self, id: ClientId) {
        let now = self.share_volume(id);
        if now > 0.0 {
            self.set_share_volume(id, 0.0);
            if let Ok(mut m) = self.muted_share.lock() {
                m.insert(id, now);
            }
        } else {
            self.set_share_volume(id, self.muted_share(id).unwrap_or(1.0));
        }
    }
    pub fn voice_volume(&self) -> f32 {
        f32::from_bits(self.voice_volume_bits.load(Ordering::Relaxed))
    }
    pub fn set_voice_volume(&self, v: f32) {
        self.voice_volume_bits
            .store(v.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }
    /// Volume de mon micro, en décibels.
    pub fn set_mic_gain(&self, db: f32) {
        let gain = 10f32.powf(db.clamp(-20.0, 30.0) / 20.0);
        self.mic_gain_bits.store(gain.to_bits(), Ordering::Relaxed);
    }
    pub(crate) fn mic_gain(&self) -> f32 {
        f32::from_bits(self.mic_gain_bits.load(Ordering::Relaxed))
    }
    pub fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }
}

#[derive(Clone)]
pub struct AudioOptions {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Remplace le micro par un son de test (utile sans matériel audio).
    pub test_tone: bool,
    /// Pas de sortie audio : les trames sont décodées puis jetées.
    pub null_output: bool,
    pub bitrate: i32,
}

/// Tout ce qui doit rester vivant pendant la session audio.
pub struct AudioSession {
    threads: Vec<std::thread::JoinHandle<()>>,
    controls: Arc<Controls>,
    speakers: Speakers,
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        self.controls.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        self.controls.set_output(OutputState::Closed);
    }
}

impl AudioSession {
    /// Poignée (Send) pour injecter les paquets voix reçus du réseau.
    pub fn receiver(&self) -> VoiceRx {
        VoiceRx {
            speakers: self.speakers.clone(),
            controls: self.controls.clone(),
        }
    }
}

#[derive(Clone)]
pub struct VoiceRx {
    speakers: Speakers,
    controls: Arc<Controls>,
}

impl VoiceRx {
    /// Traite un datagramme voix reçu du serveur.
    pub fn on_datagram(&self, data: &[u8]) {
        let Some(pkt) = VoiceDown::decode(data) else {
            return;
        };
        self.controls.rx_packets.fetch_add(1, Ordering::Relaxed);
        if pkt.flags & VOICE_FLAG_WHISPER != 0 && self.controls.blocked(pkt.sender).whispers {
            return;
        }
        if pkt.flags & VOICE_FLAG_WHISPER != 0
            && let Ok(mut w) = self.controls.whispers_in.lock()
        {
            if pkt.flags & VOICE_FLAG_END != 0 {
                w.remove(&pkt.sender);
            } else {
                w.insert(pkt.sender, Instant::now());
                let last = &self.controls.whisper.last_in;
                last.store(pkt.sender, Ordering::Relaxed);
            }
        }
        let mut speakers = self.speakers.lock().unwrap();
        let key = (pkt.sender, pkt.flags & VOICE_FLAG_SHARE != 0);
        let sp = speakers
            .entry(key)
            .or_insert_with(|| Speaker::new(if key.1 { 2 } else { 1 }));
        sp.last_seen = Instant::now();
        if pkt.flags & VOICE_FLAG_WHISPER != 0 {
            let before = sp.whispered.replace(Instant::now());
            // La fin d'un chuchotement dont le début s'est perdu n'annonce rien.
            if pkt.flags & VOICE_FLAG_END == 0
                && before.is_none_or(|t| t.elapsed() > WHISPER_PAUSE)
                && self.controls.announce_whisper()
            {
                sp.jitter.hold(WHISPER_HOLD);
            }
        }
        sp.jitter
            .push(pkt.seq, pkt.opus, pkt.flags & VOICE_FLAG_END != 0);
    }
}

pub struct Speaker {
    jitter: JitterBuffer,
    decoder: Option<Decoder>,
    last_seen: Instant,
    /// Dernier chuchotement reçu.
    whispered: Option<Instant>,
    level: dsp::Leveler,
    whistle: dsp::Whistle,
    /// 1 pour une voix, 2 pour le son d'un partage.
    channels: usize,
    /// Dernier échantillon joué de chaque côté, pour finir en douceur.
    last: [f32; 2],
    /// Une prise de parole est en cours de lecture.
    live: bool,
    /// Volume de la trame d'avant : on glisse vers le nouveau au lieu d'y sauter,
    /// sinon tirer un curseur fait grésiller. `None` après un silence.
    gain: Option<f32>,
}

impl Speaker {
    fn new(channels: usize) -> Self {
        let decoder = if channels == 2 {
            Decoder::stereo()
        } else {
            Decoder::new()
        };
        Self {
            jitter: JitterBuffer::default(),
            decoder: decoder.ok(),
            channels,
            last_seen: Instant::now(),
            whispered: None,
            level: dsp::Leveler::default(),
            whistle: match channels {
                2 => dsp::Whistle::share(),
                _ => dsp::Whistle::voice(),
            },
            last: [0.0; 2],
            live: false,
            gain: None,
        }
    }

    /// Ce qu'il dit n'est que pour moi, ou vient de l'être : des paquets
    /// attendent encore d'être joués.
    fn whispers(&self) -> bool {
        self.whispered
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
    }

    /// Trame suivante de ce locuteur. Renvoie vrai s'il parle ; `out` est
    /// alors à mixer, comme au moment où il vient de se taire (`None` : rien
    /// à jouer). Il y faut une trame par canal, entrelacés.
    fn render(&mut self, out: &mut [f32], controls: &Controls) -> Option<bool> {
        let channels = self.channels;
        let decoder = self.decoder.as_mut()?;
        let next = self.jitter.pop();
        if next == Next::Silent {
            if !self.live {
                return None;
            }
            self.live = false;
            dsp::tail(out, &self.last[..channels]);
            self.last = [0.0; 2];
            return Some(false);
        }
        let starting = !std::mem::replace(&mut self.live, true);
        if starting {
            decoder.reset();
        }
        let mut pcm = [0i16; FRAME_SAMPLES * 2];
        let pcm = &mut pcm[..FRAME_SAMPLES * channels];
        let mut decode = |packet: Option<&[u8]>, fec, out: &mut [f32]| {
            // Paquet illisible : silence plutôt que la trame précédente.
            if decoder.decode(packet, fec, pcm).is_err() {
                pcm.fill(0);
            }
            for (o, p) in out.iter_mut().zip(pcm.iter()) {
                *o = *p as f32 / 32768.0;
            }
        };
        match next {
            Next::Silent => return None,
            Next::Frame(data) => decode(Some(&data), false, out),
            Next::Merge(first, second) => {
                let mut end = [0f32; FRAME_SAMPLES * 2];
                let end = &mut end[..FRAME_SAMPLES * channels];
                decode(Some(&first), false, out);
                decode(Some(&second), false, end);
                dsp::crossfade(out, end);
            }
            Next::Lost { next } => {
                controls.lost_frames.fetch_add(1, Ordering::Relaxed);
                decode(next.as_deref(), next.is_some(), out)
            }
        }
        if starting {
            dsp::fade_in(out, channels);
        }
        self.last[..channels].copy_from_slice(&out[out.len() - channels..]);
        Some(true)
    }
}

/// Noms des périphériques d'entrée et de sortie (pour les réglages).
pub fn device_names() -> (Vec<String>, Vec<String>) {
    let host = cpal::default_host();
    let name = |d: cpal::Device| d.description().map(|d| d.name().to_string()).ok();
    let inputs = host
        .input_devices()
        .map(|it| it.filter_map(name).collect())
        .unwrap_or_default();
    let outputs = host
        .output_devices()
        .map(|it| it.filter_map(name).collect())
        .unwrap_or_default();
    (inputs, outputs)
}

fn find_device(input: bool, wanted: &Option<String>) -> Result<cpal::Device> {
    let host = cpal::default_host();
    match wanted {
        None => if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        }
        .ok_or_else(|| {
            anyhow!(
                "aucun périphérique {} par défaut",
                if input { "d'entrée" } else { "de sortie" }
            )
        }),
        Some(w) => {
            let devices = if input {
                host.input_devices()?
            } else {
                host.output_devices()?
            };
            let (names, mut devices): (Vec<_>, Vec<_>) = devices
                .filter_map(|d| Some((d.description().ok()?.name().to_string(), d)))
                .unzip();
            pick(&names, w)
                .map(|i| devices.swap_remove(i))
                .ok_or_else(|| anyhow!("périphérique « {w} » introuvable"))
        }
    }
}

/// L'appareil demandé : son nom exact, sinon un nom qui le contient, sinon le
/// même rebranché sur une autre prise, que Windows numérote (« 2- Casque »).
fn pick(names: &[String], wanted: &str) -> Option<usize> {
    let plain = |name: &str| {
        let part = |p: &str| {
            let rest = p.trim_start_matches(|c: char| c.is_ascii_digit());
            let cut = rest.strip_prefix("- ").filter(|_| rest.len() < p.len());
            cut.unwrap_or(p).to_string()
        };
        name.split('(').map(part).collect::<Vec<_>>().join("(")
    };
    let wanted = wanted.to_lowercase();
    let names: Vec<_> = names.iter().map(|n| n.to_lowercase()).collect();
    let same = plain(&wanted);
    (names.iter().position(|n| *n == wanted))
        .or_else(|| names.iter().position(|n| n.contains(&wanted)))
        .or_else(|| names.iter().position(|n| plain(n) == same))
}

/// Lance l'audio d'une session. Un appareil absent ou débranché ne l'arrête
/// pas : il est repris dès qu'il revient. `tell` apprend ce qui manque.
pub fn start(
    opts: AudioOptions,
    controls: Arc<Controls>,
    conn: quinn::Connection,
    tell: impl Fn(String) + Clone + Send + 'static,
) -> Result<AudioSession> {
    // Les réglages sont réutilisés d'une connexion à l'autre.
    controls.stop.store(false, Ordering::Relaxed);
    controls.transmitting.store(false, Ordering::Relaxed);
    let encoder = Encoder::new(opts.bitrate)?;
    let speakers: Speakers = Arc::default();
    let (mic, out): (Slot<Source>, Slot<Sink>) = Default::default();
    let mut session = AudioSession {
        threads: Vec::new(),
        controls: controls.clone(),
        speakers: speakers.clone(),
    };
    let mut spawn = |name: &str, run: Box<dyn FnOnce() + Send>| -> Result<()> {
        let thread = std::thread::Builder::new().name(name.into());
        session.threads.push(thread.spawn(run)?);
        Ok(())
    };

    // ---- Appareils ---- Chaque flux cpal reste sur le thread qui le surveille.
    let (tried, first) = std::sync::mpsc::channel::<()>();
    if opts.test_tone {
        swap(&mic, Source::tone());
    } else {
        let (slot, wanted, tried) = (mic.clone(), opts.input_device, tried.clone());
        let (c, tell) = (controls.clone(), tell.clone());
        let open = move || {
            let (stream, source, link) = open_mic(&wanted)?;
            swap(&slot, source);
            Ok((stream, link))
        };
        let slot = mic.clone();
        spawn(
            "zog-micro",
            Box::new(move || {
                tend(
                    || !c.stop.load(Ordering::Relaxed),
                    || {
                        let opened = open();
                        let _ = tried.send(());
                        opened
                    },
                    || swap(&slot, Source::silence()),
                    tell,
                )
            }),
        )?;
    }
    if !opts.null_output {
        let (slot, wanted, tried) = (out.clone(), opts.output_device, tried.clone());
        let c = controls.clone();
        let state = controls.clone();
        let open = move || {
            state.set_output(OutputState::Opening(Instant::now()));
            let opened = open_sink(&wanted);
            state.set_output(match &opened {
                Ok((_, _, link)) => OutputState::Open(link.clone()),
                Err(_) => OutputState::Closed,
            });
            let (stream, sink, link) = opened?;
            swap(&slot, sink);
            Ok((stream, link))
        };
        let slot = out.clone();
        spawn(
            "zog-sortie",
            Box::new(move || {
                tend(
                    || !c.stop.load(Ordering::Relaxed),
                    || {
                        let opened = open();
                        let _ = tried.send(());
                        opened
                    },
                    || swap(&slot, Sink::null()),
                    tell,
                )
            }),
        )?;
    }
    drop(tried);
    // Les premiers sons ne doivent pas partir avant l'ouverture de la sortie.
    for _ in 0..usize::from(!opts.test_tone) + usize::from(!opts.null_output) {
        let _ = first.recv_timeout(Duration::from_secs(5));
    }

    // ---- Traitement ----
    {
        let controls = controls.clone();
        let voice = !opts.test_tone;
        spawn(
            "zog-capture",
            Box::new(move || capture_thread(mic, voice, (encoder, opts.bitrate), controls, conn)),
        )?;
    }
    spawn(
        "zog-mixer",
        Box::new(move || mixer_thread(out, speakers, controls)),
    )?;
    Ok(session)
}

// ---------------------------------------------------------------------------
// Périphériques cpal
// ---------------------------------------------------------------------------

/// Ouvre le micro et le met en marche.
fn open_mic(device: &Option<String>) -> Result<(cpal::Stream, Source, Arc<Link>)> {
    let (stream, cons, rate, link) = open_input(&find_device(true, device)?)?;
    stream.play().context("démarrage du micro")?;
    let source = Source::Mic {
        cons,
        link: link.clone(),
        resampler: Resampler::new(rate, SAMPLE_RATE),
        pending: Vec::with_capacity(FRAME_SAMPLES * 4),
    };
    Ok((stream, source, link))
}

/// Ouvre la sortie de la session et la met en marche.
fn open_sink(device: &Option<String>) -> Result<(cpal::Stream, Sink, Arc<Link>)> {
    let (stream, prod, rate, needs) = open_output(&find_device(false, device)?)?;
    stream.play().context("démarrage de la sortie")?;
    let link = needs.link.clone();
    let sink = Sink::Device {
        opened: Instant::now(),
        prod,
        sides: Box::new([
            Resampler::new(SAMPLE_RATE, rate),
            Resampler::new(SAMPLE_RATE, rate),
        ]),
        rate: rate as usize,
        needs,
        scratch: Default::default(),
    };
    Ok((stream, sink, link))
}

fn open_input(device: &cpal::Device) -> Result<(cpal::Stream, Cons, u32, Arc<Link>)> {
    let supported = device
        .default_input_config()
        .context("configuration du micro")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    // 500 ms de marge à la fréquence du périphérique.
    let (prod, cons) = HeapRb::<f32>::new(rate as usize / 2).split();
    let link = Arc::new(Link::mic());
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, config, prod, link.clone()),
        SampleFormat::I16 => build_input::<i16>(device, config, prod, link.clone()),
        SampleFormat::I32 => build_input::<i32>(device, config, prod, link.clone()),
        SampleFormat::U16 => build_input::<u16>(device, config, prod, link.clone()),
        SampleFormat::U8 => build_input::<u8>(device, config, prod, link.clone()),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    Ok((stream, cons, rate, link))
}

fn build_input<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut prod: Prod,
    link: Arc<Link>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let watch = link.clone();
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mut sound = false;
            // Mixage en mono, sans allocation.
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| f32::from_sample_(*s)).sum();
                sound |= sum != 0.0;
                let _ = prod.try_push(sum / channels as f32);
            }
            link.captured(sound);
            link.ring();
        },
        move |e| watch.error("erreur micro", &e),
        None,
    )?;
    Ok(stream)
}

/// Volume des bruitages des jeux quand leur curseur est au bout : celui des
/// notifications, sans réglage.
const EFFECTS_FULL: f32 = 0.8;

/// Joue un son sans être connecté à un serveur (appel entrant, par exemple) :
/// ouvre brièvement la sortie audio, puis la referme.
pub fn play_standalone(device: Option<String>, data: Arc<[f32]>, volume: f32) {
    std::thread::spawn(move || standalone(&device, &data, volume));
}

/// Le même, qui ne rend la main qu'à la fin.
fn standalone(device: &Option<String>, data: &[f32], volume: f32) {
    let run = || -> Result<()> {
        use cpal::traits::StreamTrait;
        let device = find_device(false, device)?;
        let (stream, mut prod, rate, needs) = open_output(&device)?;
        stream.play()?;
        if data.is_empty() {
            return Ok(());
        }
        let step = SAMPLE_RATE as f64 / rate as f64;
        let total = (data.len() as f64 / step) as usize;
        let mut i = 0;
        while i < total && !needs.link.lost() {
            while i < total {
                let s = data[((i as f64 * step) as usize).min(data.len() - 1)];
                if !prod.push(&[s * volume.clamp(0.0, 1.5) * LEVEL], 1) {
                    break;
                }
                i += 1;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // Laisse le tampon se vider avant de fermer la sortie.
        std::thread::sleep(Duration::from_millis(600));
        Ok(())
    };
    if let Err(e) = run() {
        tracing::debug!("son hors connexion : {e:#}");
    }
}

/// Ce que la carte son réclame, mesuré pendant la lecture.
#[derive(Default)]
struct OutputNeeds {
    link: Arc<Link>,
    /// Plus gros bloc demandé d'un coup, en échantillons.
    block: AtomicUsize,
    /// Fois où il n'y avait plus rien à lui donner.
    underruns: AtomicU32,
}

/// File d'attente vers la carte son, en stéréo entrelacée. La gauche et la
/// droite n'y entrent et n'en sortent qu'ensemble.
struct OutputQueue(Prod);

impl OutputQueue {
    /// Instants (gauche et droite) en attente.
    fn waiting(&self) -> usize {
        self.0.occupied_len() / 2
    }

    fn vacant(&self) -> usize {
        self.0.vacant_len() / 2
    }

    /// Ajoute un son de `channels` canaux entrelacés (1 ou 2). Faux si la place a
    /// manqué : la fin est perdue.
    fn push(&mut self, samples: &[f32], channels: usize) -> bool {
        for s in samples.chunks_exact(channels) {
            if self.vacant() == 0 {
                return false;
            }
            self.0.push_slice(&[s[0], s[channels - 1]]);
        }
        true
    }
}

type Output = (cpal::Stream, OutputQueue, u32, Arc<OutputNeeds>);

fn open_output(device: &cpal::Device) -> Result<Output> {
    let supported = device
        .default_output_config()
        .context("configuration de la sortie")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    let (prod, cons) = HeapRb::<f32>::new(rate as usize).split();
    let needs = Arc::new(OutputNeeds::default());
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, config, cons, needs.clone()),
        SampleFormat::I16 => build_output::<i16>(device, config, cons, needs.clone()),
        SampleFormat::I32 => build_output::<i32>(device, config, cons, needs.clone()),
        SampleFormat::U16 => build_output::<u16>(device, config, cons, needs.clone()),
        SampleFormat::U8 => build_output::<u8>(device, config, cons, needs.clone()),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    Ok((stream, OutputQueue(prod), rate, needs))
}

/// Ce que joue le haut-parleur `i` d'une carte son qui en a `channels` : ceux de
/// gauche la gauche, ceux de droite la droite, le centre et le caisson les deux.
fn side(sides: [f32; 2], i: usize, channels: usize) -> f32 {
    if channels == 1 || i == 2 && channels != 4 || i == 3 && channels > 4 {
        (sides[0] + sides[1]) / 2.0
    } else {
        sides[i % 2]
    }
}

fn build_output<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut cons: Cons,
    needs: Arc<OutputNeeds>,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    // 5 ms pour s'éteindre ou revenir quand les données manquent, au lieu d'un
    // saut brutal qui claque.
    let fade = 200.0 / config.sample_rate as f32;
    let (mut last, mut gain) = ([0f32; 2], 0f32);
    let mut dry = true;
    let watch = needs.link.clone();
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            needs.link.beat();
            needs
                .block
                .fetch_max(data.len() / channels, Ordering::Relaxed);
            for frame in data.chunks_mut(channels) {
                let mut sides = [0f32; 2];
                match cons.occupied_len() >= 2 && cons.pop_slice(&mut sides) == 2 {
                    true => {
                        last = sides;
                        gain = (gain + fade).min(1.0);
                        dry = false;
                    }
                    false => {
                        gain = (gain - fade).max(0.0);
                        if !dry {
                            dry = true;
                            needs.underruns.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
                for (i, out) in frame.iter_mut().enumerate() {
                    *out = T::from_sample_(side(last, i, channels) * gain);
                }
            }
            needs.link.ring();
        },
        move |e| watch.error("erreur haut-parleurs", &e),
        None,
    )?;
    Ok(stream)
}

// ---------------------------------------------------------------------------
// Thread de capture
// ---------------------------------------------------------------------------

enum Source {
    Mic {
        cons: Cons,
        link: Arc<Link>,
        resampler: Resampler,
        pending: Vec<f32>,
    },
    Tone {
        phase: f32,
        next: Instant,
    },
    /// Micro débranché : du silence, pour finir proprement la phrase en cours.
    Silence {
        next: Instant,
    },
}

/// Le plus long sommeil d'un fil du son : il doit voir à temps qu'on change d'appareil ou
/// que tout s'arrête.
const NAP: Duration = Duration::from_millis(20);

/// Dort jusqu'à l'heure de la trame suivante.
fn doze(next: Instant) {
    let left = next.saturating_duration_since(Instant::now());
    std::thread::sleep(left.clamp(Duration::from_millis(1), NAP));
}

/// Vrai une fois par trame, à l'heure. Après un retard, on ne rattrape rien.
fn due(next: &mut Instant) -> bool {
    let now = Instant::now();
    if now < *next {
        return false;
    }
    *next += Duration::from_millis(zogmate_proto::FRAME_MS as u64);
    if now > *next + Duration::from_millis(200) {
        *next = now;
    }
    true
}

impl Source {
    fn tone() -> Self {
        let next = Instant::now();
        Source::Tone { phase: 0.0, next }
    }

    fn silence() -> Self {
        let next = Instant::now();
        Source::Silence { next }
    }

    /// Dort jusqu'à ce qu'il y ait peut-être du nouveau.
    fn wait(&self) {
        match self {
            Source::Mic { link, .. } => link.wait(NAP),
            Source::Tone { next, .. } | Source::Silence { next } => doze(*next),
        }
    }

    /// Remplit `frame` (48 kHz, échelle ±1.0). Renvoie `false` si rien n'est prêt.
    fn next_frame(&mut self, frame: &mut [f32; FRAME_SAMPLES]) -> bool {
        match self {
            Source::Mic {
                cons,
                resampler,
                pending,
                ..
            } => {
                let mut tmp = [0f32; 512];
                loop {
                    let n = cons.pop_slice(&mut tmp);
                    if n == 0 {
                        break;
                    }
                    resampler.process(&tmp[..n], pending);
                }
                if pending.len() < FRAME_SAMPLES {
                    return false;
                }
                frame.copy_from_slice(&pending[..FRAME_SAMPLES]);
                pending.drain(..FRAME_SAMPLES);
                // Si on a pris du retard (machine surchargée), on jette l'excédent.
                if pending.len() > FRAME_SAMPLES * 10 {
                    pending.clear();
                }
                true
            }
            Source::Tone { phase, next } => {
                if !due(next) {
                    return false;
                }
                // Bip de 440 Hz modulé, pour un signal « vivant ».
                for s in frame.iter_mut() {
                    *phase = (*phase + 440.0 / SAMPLE_RATE as f32).fract();
                    *s = (*phase * std::f32::consts::TAU).sin() * 0.25;
                }
                true
            }
            Source::Silence { next } => {
                frame.fill(0.0);
                due(next)
            }
        }
    }
}

pub(crate) fn rms_db(frame: &[f32]) -> f32 {
    let mean = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
    10.0 * mean.max(1e-10).log10()
}

/// Le micro, hors de toute connexion (calibrage).
pub(crate) struct Microphone {
    _stream: cpal::Stream,
    source: Source,
    link: Arc<Link>,
}

impl Microphone {
    pub(crate) fn open(device: &Option<String>) -> Result<Self> {
        let (stream, source, link) = open_mic(device)?;
        Ok(Self {
            _stream: stream,
            source,
            link,
        })
    }

    /// Débranché : il faut le rouvrir.
    pub(crate) fn lost(&self) -> bool {
        self.link.lost()
    }

    pub(crate) fn next_frame(&mut self, frame: &mut [f32; FRAME_SAMPLES]) -> bool {
        self.source.next_frame(frame)
    }
}

fn capture_thread(
    slot: Slot<Source>,
    // Le son de test n'est pas une voix : il passe tel quel, au volume.
    voice: bool,
    // L'encodeur, et le débit choisi dans les réglages.
    (mut encoder, bitrate): (Encoder, i32),
    controls: Arc<Controls>,
    conn: quinn::Connection,
) {
    raise_priority();
    let mut limiter = Limiter::default();
    let mut source = Source::silence();
    let mut chain = voice.then(Chain::default);
    let mut opener = Opener::default();
    let mut lead = Lead::default();
    let mut last_gain = controls.mic_gain();
    let mut frame = [0f32; FRAME_SAMPLES];
    let mut pcm = [0i16; FRAME_SAMPLES];
    let mut packet = [0u8; MAX_OPUS_PACKET];
    let mut seq: u16 = 0;
    let mut was_sending = false;
    let mut was_whisper = false;
    let mut was_streamed = false;
    // Touche de chuchotement relâchée au milieu d'un mot : la fin ne doit pas
    // partir au canal. On attend un court silence, deux secondes au plus.
    const SETTLE_FRAMES: u32 = 100;
    const PAUSE_FRAMES: u32 = 10;
    let (mut was_held, mut settle, mut pause) = (false, 0u32, 0u32);
    // Trames d'affilée dites micro coupé, et le dernier rappel. Il en faut assez
    // pour ne pas répondre à une toux.
    const VAIN_FRAMES: u32 = 25;
    const CALL_AGAIN: Duration = Duration::from_secs(60);
    let (mut vain, mut called) = (0u32, None::<Instant>);
    let mut tuned = None;

    while !controls.stop.load(Ordering::Relaxed) {
        if let Some(new) = slot.lock().ok().and_then(|mut s| s.take()) {
            source = new;
            // Ce que la chaîne a appris de l'ancien micro ne vaut plus.
            chain = voice.then(Chain::default);
        }
        if !source.next_frame(&mut frame) {
            source.wait();
            continue;
        }

        let testing = controls.testing.load(Ordering::Relaxed);
        let heard = match &mut chain {
            _ if testing => Heard {
                level: -100.0,
                voice: 0.0,
            },
            Some(chain) => chain.process(&mut frame, &controls.treatment),
            None => Heard {
                level: rms_db(&frame),
                voice: 1.0,
            },
        };
        let (level, threshold) = (heard.level, controls.vad_db.load(Ordering::Relaxed) as f32);
        // Le seuil se compare au micro nu : changer son volume ne change pas ce
        // qui l'ouvre.
        let gain = controls.mic_gain();
        dsp::ramp(&mut frame, last_gain, gain);
        last_gain = gain;

        controls
            .input_level_db
            .store(level as i32, Ordering::Relaxed);
        let wants = match controls.mode() {
            TransmitMode::Continuous => true,
            TransmitMode::PushToTalk => controls.ptt_down.load(Ordering::Relaxed),
            TransmitMode::Vad => opener.hears(controls.treatment.gate(), threshold, heard),
        };
        // Chuchoter passe avant le reste : tant que la touche est tenue, la
        // voix ne va qu'à la personne choisie.
        let state = controls.whisper.state();
        let mut whisper = state == Some(true);
        let aloud = controls.mode() == TransmitMode::PushToTalk;
        if was_held && state.is_none() && !aloud {
            (settle, pause) = (SETTLE_FRAMES, 0);
        }
        was_held = state.is_some();
        if settle > 0 {
            let loud = level > threshold;
            pause = if loud { 0 } else { pause + 1 };
            settle = if pause >= PAUSE_FRAMES { 0 } else { settle - 1 };
            opener.close();
        }
        let blocked = testing
            || controls.held.load(Ordering::Relaxed)
            || state == Some(false)
            || (settle > 0 || controls.silenced.load(Ordering::Relaxed)) && !whisper;
        // Micro coupé pendant un partage : la voix ne va plus qu'aux spectateurs.
        let muted = controls.muted.load(Ordering::Relaxed);
        let mut streamed = muted && state.is_none() && controls.on_air.load(Ordering::Relaxed);
        let shut = muted && !streamed;
        let mut send = (wants || whisper) && !blocked && !shut;
        // Je parle micro coupé : le bouton m'appelle, une fois par minute au plus.
        vain = if wants && shut && !blocked && !whisper {
            vain + 1
        } else {
            0
        };
        if vain == VAIN_FRAMES && called.is_none_or(|t: Instant| t.elapsed() > CALL_AGAIN) {
            called = Some(Instant::now());
            controls.unheard.store(true, Ordering::Relaxed);
            controls.changed();
        }
        if was_sending && send && (whisper, streamed) != (was_whisper, was_streamed) {
            // On change de destinataire : cette trame termine d'abord la
            // prise de parole précédente, la suivante ouvre la nouvelle.
            send = false;
        }
        if was_sending && !send {
            (whisper, streamed) = (was_whisper, was_streamed);
        }
        (was_whisper, was_streamed) = (whisper, streamed);
        controls
            .to_viewers
            .store(send && streamed, Ordering::Relaxed);
        controls
            .whispering
            .store(send && whisper, Ordering::Relaxed);

        let tune = crate::saver::voice(bitrate);
        if tuned != Some(tune) {
            tuned = Some(tune);
            if let Err(e) = encoder.tune(tune.0, tune.1) {
                tracing::warn!("{e}");
            }
        }
        let mut emit = |frame: &mut [f32; FRAME_SAMPLES], last: bool| {
            limiter.process(frame);
            for (p, f) in pcm.iter_mut().zip(frame.iter()) {
                *p = (f.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            match encoder.encode(&pcm, &mut packet) {
                Ok(n) => {
                    let flags = if last { VOICE_FLAG_END } else { 0 }
                        | if whisper { VOICE_FLAG_WHISPER } else { 0 }
                        | if streamed { VOICE_FLAG_STREAM } else { 0 };
                    let dgram = VoiceUp {
                        seq,
                        flags,
                        opus: &packet[..n],
                    }
                    .encode();
                    seq = seq.wrapping_add(1);
                    let size = dgram.len();
                    if conn.send_datagram(dgram).is_ok() {
                        crate::traffic::sent(crate::traffic::Use::Sound, size);
                        controls.tx_packets.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Err(e) => tracing::warn!("{e}"),
            }
        };
        if send && !was_sending {
            // La voix a commencé un peu avant d'être reconnue.
            let mut first = true;
            for mut early in lead.take() {
                if std::mem::take(&mut first) {
                    dsp::fade_in(&mut early, 1);
                }
                emit(&mut early, false);
            }
            if first {
                dsp::fade_in(&mut frame, 1);
            }
        }
        if send || was_sending {
            // Début et fin en douceur : relâcher la touche ou couper le micro au
            // milieu d'un mot ferait sinon claquer le son chez les autres.
            if !send {
                dsp::fade_out(&mut frame);
            }
            emit(&mut frame, !send);
            if !send {
                encoder.reset();
            }
        } else if controls.mode() == TransmitMode::Vad && !whisper && !blocked && !shut {
            lead.keep(&frame);
        }
        // Rien de ce qui précède une coupure ou un chuchotement ne doit partir.
        if send || blocked || whisper || shut {
            lead.clear();
        }
        was_sending = send;
        if controls.transmitting.swap(send, Ordering::Relaxed) != send {
            controls.changed();
        }
    }
}

// ---------------------------------------------------------------------------
// Thread de mixage
// ---------------------------------------------------------------------------

/// Temps pendant lequel une sortie qui vient de s'ouvrir garde plus d'avance.
const SETTLING: Duration = Duration::from_secs(3);

enum Sink {
    Device {
        opened: Instant,
        prod: OutputQueue,
        sides: Box<[Resampler; 2]>,
        rate: usize,
        needs: Arc<OutputNeeds>,
        scratch: [Vec<f32>; 2],
    },
    Null {
        next: Instant,
    },
}

impl Sink {
    /// Pas de sortie : les voix défilent sans s'entendre, pour ne pas revenir
    /// en retard.
    fn null() -> Self {
        let next = Instant::now();
        Sink::Null { next }
    }

    /// Échantillons à garder d'avance : 40 ms, davantage si la carte son
    /// demande de gros blocs (Bluetooth) ou s'est déjà trouvée à court.
    /// `open` : depuis quand elle est ouverte. Au début, Zogmate finit souvent de se
    /// lancer et occupe la machine : on prend plus d'avance, sinon le premier son
    /// sort haché.
    fn target(rate: usize, needs: &OutputNeeds, open: Duration) -> usize {
        let block = needs.block.load(Ordering::Relaxed);
        let shortages = needs.underruns.load(Ordering::Relaxed).min(8) as usize;
        let wanted = (rate * 40 / 1000).max(block + rate * 25 / 1000) + shortages * rate / 100;
        let least = if open < SETTLING {
            rate * 150 / 1000
        } else {
            0
        };
        wanted.max(least).min(rate * 300 / 1000)
    }
}

/// Le son passe avant le reste : un jeu qui occupe tout le processeur ne doit
/// pas le hacher. Ces threads ne travaillent qu'une fraction de milliseconde.
fn raise_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
}

/// Son d'un partage à 100 % : un jeu ou une vidéo occupe tout l'espace
/// sonore, et couvrirait les voix s'il était joué tel quel.
const SHARE_LEVEL: f32 = 0.5;

/// Tout ce qu'on entend à 100 %, voix, partages et notifications : 6 dB sous le
/// mélange. Plus haut, Zogmate couvre le jeu ou la musique d'à côté ; 200 % rend
/// le volume d'avant.
pub(crate) const LEVEL: f32 = 0.5;

/// Table de mixage. Les voix et les partages ont chacun leur limiteur : une
/// explosion dans un jeu partagé ne fait pas baisser ceux qui parlent.
#[derive(Default)]
struct Desk {
    voices: Limiter,
    shares: Limiter,
    out: Limiter,
}

impl Desk {
    /// Réunit les voix (mono, au centre) et les partages (stéréo) dans `shares`.
    fn blend(&mut self, voices: &mut [f32], shares: &mut [f32]) {
        self.voices.hold(voices, 0.9);
        self.shares.hold_stereo(shares, 0.35);
        for (v, sides) in voices.iter().zip(shares.chunks_mut(2)) {
            sides.iter_mut().for_each(|s| *s += v);
        }
    }
}

/// Volume d'un partage : rien tant qu'on ne l'a pas choisi.
fn share_gain(id: &ClientId, heard: &HashSet<ClientId>, volumes: &HashMap<ClientId, f32>) -> f32 {
    match heard.contains(id) {
        true => volumes.get(id).copied().unwrap_or(1.0),
        false => 0.0,
    }
}

/// Ce que mon son coupé et les partages que je regarde laissent d'une voix.
/// `of_share` donne le volume d'un partage. Son coupé, il ne reste que les voix
/// d'un partage que je regarde, à son volume : ni les autres, ni les chuchotements.
fn voice_gain(
    through: Option<&Through>,
    deaf: bool,
    whispers: bool,
    of_share: impl Fn(&ClientId) -> f32,
) -> f32 {
    match through {
        _ if deaf && whispers => 0.0,
        Some(t) if deaf || !t.near => of_share(&t.sharer),
        None if deaf => 0.0,
        _ => 1.0,
    }
}

fn mixer_thread(slot: Slot<Sink>, speakers: Speakers, controls: Arc<Controls>) {
    let mut sink = Sink::null();
    let mut voices_bus = [0f32; FRAME_SAMPLES];
    // Une voix, ou un partage en stéréo.
    let mut one = [0f32; FRAME_SAMPLES * 2];
    // Les partages, puis tout le mélange.
    let mut mix = [0f32; FRAME_SAMPLES * 2];
    let mut mono = [0f32; FRAME_SAMPLES];
    let mut desk = Desk::default();
    let mut duck = 1f32;
    let mut last_gain = controls.volume();
    raise_priority();
    let mut active = HashSet::new();
    let mut sounding = HashSet::new();
    let mut levels: HashMap<ClientId, f32> = HashMap::new();

    while !controls.stop.load(Ordering::Relaxed) {
        if let Some(new) = slot.lock().ok().and_then(|mut s| s.take()) {
            sink = new;
        }
        // On produit une trame quand la sortie en a besoin : c'est l'horloge
        // de la carte son qui cadence tout, sans dérive.
        let ready = match &mut sink {
            Sink::Device {
                prod,
                rate,
                needs,
                opened,
                ..
            } => prod.waiting() < Sink::target(*rate, needs, opened.elapsed()),
            Sink::Null { next } => due(next),
        };
        if !ready {
            match &sink {
                Sink::Device { needs, .. } => needs.link.wait(NAP),
                Sink::Null { next } => doze(*next),
            }
            continue;
        }

        voices_bus.fill(0.0);
        mix.fill(0.0);
        active.clear();
        sounding.clear();
        levels.clear();
        let mut ears = controls.clips.ears();
        {
            let volumes = controls
                .user_volume
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let voices = controls.voice_volume();
            let share_volumes = controls
                .share_volume
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let heard = controls
                .heard_shares
                .lock()
                .map(|h| h.clone())
                .unwrap_or_default();
            let through = controls
                .through_share
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let hushed = controls.clips.hushed();
            let even = controls.even_voices.load(Ordering::Relaxed);
            let deaf = controls.deafened.load(Ordering::Relaxed);
            let mut sp = speakers.lock().unwrap();
            // Gardé longtemps : on n'a pas à réapprendre le volume de quelqu'un
            // après chaque silence.
            sp.retain(|_, s| s.last_seen.elapsed() < Duration::from_secs(1800));
            for ((id, share), s) in sp.iter_mut() {
                let one = &mut one[..FRAME_SAMPLES * s.channels];
                let Some(talking) = s.render(one, &controls) else {
                    s.gain = None;
                    continue;
                };
                // Protège les oreilles, même si l'autre a une version qui
                // laisse passer un larsen.
                if let Some(hz) = s.whistle.process(one, s.channels) {
                    let from = if *share { "un partage" } else { "une voix" };
                    tracing::info!("sifflement de {hz:.0} Hz coupé dans {from}");
                }
                let of_share = |id: &ClientId| share_gain(id, &heard, &share_volumes);
                let (bus, vol) = if *share {
                    let on = if hushed == Some(*id) { 0.0 } else { 1.0 };
                    (&mut mix[..], of_share(id) * SHARE_LEVEL * on)
                } else {
                    // Avant de mettre les voix au même niveau : un cri doit se voir.
                    if talking {
                        levels.insert(*id, loudness(one));
                    }
                    s.level.process(one, even);
                    let own = volumes.get(id).copied().unwrap_or(1.0);
                    let around = voice_gain(through.get(id), deaf, s.whispers(), of_share);
                    (&mut voices_bus[..], own * around * voices)
                };
                // Un clip garde le partage et la voix de celui qui partage, quels
                // que soient mes volumes, mais pas ce qu'il me chuchote.
                if let Some(ear) = ears.iter_mut().find(|e| e.sharer == *id)
                    && !s.whispers()
                {
                    ear.add(one, if *share { SHARE_LEVEL } else { 1.0 });
                }
                if talking {
                    if *share { &mut sounding } else { &mut active }.insert(*id);
                }
                dsp::ramp(one, s.gain.replace(vol).unwrap_or(vol), vol);
                for (m, v) in bus.iter_mut().zip(one.iter()) {
                    *m += v;
                }
            }
        }
        controls.clips.hear(ears);
        if let Ok(mut s) = controls.speaking.lock()
            && *s != active
        {
            s.clone_from(&active);
            drop(s);
            controls.changed();
        }
        if let Ok(mut l) = controls.levels.lock() {
            l.clone_from(&levels);
        }
        if let Ok(mut s) = controls.share_sound.lock()
            && *s != sounding
        {
            s.clone_from(&sounding);
            drop(s);
            controls.changed();
        }

        // Devant le règlement, on n'entend rien du tout, pas même un partage.
        let held = controls.held.load(Ordering::Relaxed);
        let gain = if held { 0.0 } else { controls.volume() * duck };
        desk.blend(&mut voices_bus, &mut mix);
        // Pendant que je parle, ce que j'entends baisse si je l'ai demandé.
        let low = match controls.treatment.duck_db.load(Ordering::Relaxed) {
            db if controls.transmitting.load(Ordering::Relaxed) => 10f32.powf(-(db as f32) / 20.0),
            _ => 1.0,
        };
        duck += (low - duck) * 0.3;
        dsp::ramp(&mut mix, last_gain, gain);
        last_gain = gain;
        // Les notifications restent audibles même son coupé, comme sur Discord.
        controls.mix_sfx(&mut mix);
        mix.iter_mut().for_each(|s| *s *= LEVEL);
        desk.out.hold_stereo(&mut mix, Limiter::CEILING);
        for (m, sides) in mono.iter_mut().zip(mix.chunks(2)) {
            *m = (sides[0] + sides[1]) / 2.0;
        }
        controls.treatment.heard(&mono);
        controls
            .output_level_db
            .store(rms_db(&mono) as i32, Ordering::Relaxed);

        if let Sink::Device {
            prod,
            sides,
            scratch,
            ..
        } = &mut sink
        {
            for (i, (resampler, out)) in sides.iter_mut().zip(scratch.iter_mut()).enumerate() {
                for (m, sides) in mono.iter_mut().zip(mix.chunks(2)) {
                    *m = sides[i];
                }
                out.clear();
                resampler.process(&mono, out);
            }
            for (l, r) in scratch[0].iter().zip(&scratch[1]) {
                prod.push(&[*l, *r], 2);
            }
        }
    }
}

/// Sortie audio indépendante (lecteur vidéo) : flux, file d'échantillons
/// mono et fréquence de la carte son.
pub struct PlayerOutput {
    _stream: cpal::Stream,
    prod: OutputQueue,
    pub rate: u32,
    device: Option<String>,
    link: Arc<Link>,
    /// Dernier essai de réouverture.
    tried: Instant,
}

impl PlayerOutput {
    pub fn open(device: &Option<String>) -> Result<Self> {
        let (stream, prod, rate, needs) = open_output(&find_device(false, device)?)?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            prod,
            rate,
            device: device.clone(),
            link: needs.link.clone(),
            tried: Instant::now(),
        })
    }

    /// Le casque a été débranché, ou n'est plus la sortie par défaut.
    pub fn lost(&self) -> bool {
        self.link.lost()
    }

    /// Rouvre une sortie perdue, une fois par seconde au plus. `rate` peut
    /// changer.
    pub fn revive(&mut self) {
        if self.lost() && self.tried.elapsed() > Duration::from_secs(1) {
            match Self::open(&self.device) {
                Ok(new) => discard(std::mem::replace(self, new)),
                Err(_) => self.tried = Instant::now(),
            }
        }
    }

    /// Place libre dans la file, en échantillons.
    pub fn vacant(&self) -> usize {
        self.prod.vacant()
    }

    pub fn push(&mut self, samples: &[f32]) {
        self.prod.push(samples, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Rend la voix d'un locuteur dont chaque paquet arrive avec un retard
    /// variable, et compte les sauts du signal.
    fn play_with_jitter(delay_ms: impl Fn(u32) -> u32) -> (u64, usize) {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut encoder = Encoder::new(48_000).unwrap();
        let mut speaker = Speaker::new(1);
        let mut arrivals: Vec<(u32, u16, Vec<u8>)> = Vec::new();
        for n in 0..500u32 {
            let mut pcm = [0i16; FRAME_SAMPLES];
            for (i, s) in pcm.iter_mut().enumerate() {
                let t = (n as usize * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                *s = ((t * 200.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            }
            let mut packet = [0u8; MAX_OPUS_PACKET];
            let len = encoder.encode(&pcm, &mut packet).unwrap();
            arrivals.push((n * 20 + delay_ms(n), n as u16, packet[..len].to_vec()));
        }
        let mut sound = Vec::new();
        let mut frame = [0f32; FRAME_SAMPLES];
        for tick in 0..520 {
            let now = tick * 20 + 7;
            for (_, seq, data) in arrivals.iter().filter(|a| a.0 <= now && a.0 + 20 > now) {
                speaker.jitter.push(*seq, data, false);
            }
            match speaker.render(&mut frame, &controls) {
                Some(_) => sound.extend_from_slice(&frame),
                None => sound.extend_from_slice(&[0.0; FRAME_SAMPLES]),
            }
        }
        // Un sinus de 200 Hz à ce niveau ne varie jamais de plus de 0,0065
        // d'un échantillon à l'autre.
        let jumps = sound
            .windows(2)
            .filter(|w| (w[1] - w[0]).abs() > 0.03)
            .count();
        (controls.lost_frames.load(Ordering::Relaxed), jumps)
    }

    #[test]
    fn a_headset_is_found_again_on_another_port() {
        let names = |n: &[&str]| n.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let two = names(&["Casque (HyperX 2)", "Casque (HyperX)"]);
        assert_eq!(pick(&two, "Casque (HyperX)"), Some(1));
        assert_eq!(pick(&two, "hyperx 2"), Some(0));
        let moved = names(&["Écran (NVIDIA)", "Casque (2- HyperX)"]);
        assert_eq!(pick(&moved, "Casque (HyperX)"), Some(1));
        assert_eq!(pick(&moved, "Casque (3- HyperX)"), Some(1));
        assert_eq!(pick(&moved, "Casque (Autre)"), None);
    }

    #[test]
    fn steady_network_is_perfect() {
        // Les seules trames masquées sont celles qui suivent la fin.
        assert_eq!(play_with_jitter(|_| 30), (5, 0));
    }

    #[test]
    fn irregular_network_does_not_crackle() {
        // Wi-Fi chargé : de 0 à 60 ms de retard, sans ordre particulier.
        let (hidden, jumps) = play_with_jitter(|n| (n.wrapping_mul(2_654_435_761) >> 16) % 60);
        assert!(hidden < 15, "{hidden} trames masquées");
        assert_eq!(jumps, 0);
        // La connexion ralentit de 45 ms au milieu et y reste.
        let (hidden, jumps) = play_with_jitter(|n| if n < 200 { 10 } else { 55 });
        assert!(hidden < 12, "{hidden} trames masquées");
        assert_eq!(jumps, 0);
    }

    /// Parole de synthèse : syllabes de volume inégal, puis un silence.
    fn talk(n: usize, pitch: f32, db: f32) -> [f32; FRAME_SAMPLES] {
        let mut frame = [0f32; FRAME_SAMPLES];
        let word = [1.0, 0.7, 0.35, 0.9, 0.5, 0.0][n / 9 % 6];
        for (i, s) in frame.iter_mut().enumerate() {
            let t = (n * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
            let turn = t * pitch * std::f32::consts::TAU;
            let voice = turn.sin() + 0.6 * (turn * 2.0).sin() + 0.4 * (turn * 3.0).sin();
            *s = voice * word * 1.6 * 10f32.powf(db / 20.0);
        }
        frame
    }

    #[test]
    fn everyone_ends_up_at_the_same_volume() {
        // Micro lointain, normal, trop fort et saturé.
        let mut levels = Vec::new();
        for db in [-37.0, -24.0, -12.0, -8.0] {
            let mut level = dsp::Leveler::default();
            let mut heard = Vec::new();
            let mut gains: Vec<f32> = Vec::new();
            for n in 0..1500 {
                let mut frame = talk(n, 140.0, db);
                let before = rms_db(&frame);
                level.process(&mut frame, true);
                if n > 500 && before > db - 3.0 {
                    heard.push(rms_db(&frame));
                    gains.push(rms_db(&frame) - before);
                }
            }
            levels.push(heard.iter().sum::<f32>() / heard.len() as f32);
            // Une fois trouvé, le volume ne bouge plus d'un mot à l'autre.
            let most = gains.iter().copied().fold(f32::MIN, f32::max);
            let least = gains.iter().copied().fold(f32::MAX, f32::min);
            assert!(most - least < 1.5, "{db} dB : de {least} à {most}");
        }
        let most = levels.iter().copied().fold(f32::MIN, f32::max);
        let least = levels.iter().copied().fold(f32::MAX, f32::min);
        assert!(most - least < 2.0, "{levels:?}");
    }

    #[test]
    fn silence_does_not_raise_the_noise() {
        let mut level = dsp::Leveler::default();
        for n in 0..1000 {
            level.process(&mut talk(n, 140.0, -26.0), true);
        }
        let hiss = || {
            let mut f = [0f32; FRAME_SAMPLES];
            f.iter_mut()
                .enumerate()
                .for_each(|(i, s)| *s = if i % 2 == 0 { 0.001 } else { -0.001 });
            f
        };
        for _ in 0..1500 {
            level.process(&mut hiss(), true);
        }
        let mut frame = hiss();
        level.process(&mut frame, true);
        assert!((rms_db(&frame) + 60.0).abs() < 3.0, "{}", rms_db(&frame));
    }

    /// Un stream réglé à 25 % puis coupé revient à 25 %, pas à 100 %.
    #[test]
    fn a_muted_share_gets_its_volume_back() {
        let c = Controls::new(TransmitMode::Continuous, -45, 1.0);
        c.set_share_volume(7, 0.25);
        c.toggle_share_mute(7);
        assert_eq!((c.share_volume(7), c.muted_share(7)), (0.0, Some(0.25)));
        c.toggle_share_mute(7);
        assert_eq!((c.share_volume(7), c.muted_share(7)), (0.25, None));
        // Remonté au curseur pendant la coupure : c'est ce réglage qui compte.
        c.toggle_share_mute(7);
        c.set_share_volume(7, 0.6);
        c.toggle_share_mute(7);
        c.toggle_share_mute(7);
        assert_eq!(c.share_volume(7), 0.6);
        // La voix de la même personne n'est pas touchée.
        assert_eq!((c.user_volume(7), c.muted_volume(7)), (1.0, None));
    }

    #[test]
    fn only_the_chosen_share_is_heard() {
        let volumes = HashMap::from([(1, 0.5), (2, 1.5)]);
        let gains = |heard: &[ClientId]| {
            let heard = heard.iter().copied().collect();
            [1, 2, 3].map(|id| share_gain(&id, &heard, &volumes))
        };
        assert_eq!(gains(&[2]), [0.0, 1.5, 0.0]);
        assert_eq!(gains(&[]), [0.0; 3]);
        assert_eq!(gains(&[1, 2, 3]), [0.5, 1.5, 1.0]);
    }

    #[test]
    fn a_loud_share_does_not_duck_the_voices() {
        let mut desk = Desk::default();
        let mut level = dsp::Leveler::default();
        for n in 0..500 {
            let mut voice = talk(n, 140.0, -20.0);
            level.process(&mut voice, true);
            let alone = voice;
            let mut game = [0f32; FRAME_SAMPLES * 2];
            for (i, s) in game.iter_mut().enumerate() {
                *s = if (n / 25) % 2 == 0 && i / 80 % 2 == 0 {
                    SHARE_LEVEL
                } else {
                    0.0
                };
            }
            desk.blend(&mut voice, &mut game);
            for ((sides, v), a) in game.chunks(2).zip(&voice).zip(&alone) {
                assert!((v - a).abs() < 1e-4);
                assert!(sides.iter().all(|s| s.abs() < 0.95));
            }
        }
    }

    /// Son coupé, il ne reste que les voix du partage qu'on regarde, à son volume.
    #[test]
    fn a_cut_sound_keeps_the_voices_of_the_watched_share() {
        let gain = |through: Option<(ClientId, bool)>, deaf, whispers| {
            let through = through.map(|(sharer, near)| Through { sharer, near });
            voice_gain(through.as_ref(), deaf, whispers, |id| {
                if *id == 7 { 0.25 } else { 0.0 }
            })
        };
        let (near, far) = (Some((7, true)), Some((7, false)));
        // Son ouvert : mon canal garde son volume.
        assert_eq!(
            [None, near, far].map(|t| gain(t, false, false)),
            [1.0, 1.0, 0.25]
        );
        // Son coupé : tout passe par le partage.
        assert_eq!(
            [None, near, far].map(|t| gain(t, true, false)),
            [0.0, 0.25, 0.25]
        );
        // D'un partage à l'écran qu'on n'écoute pas, rien.
        assert_eq!(gain(Some((8, true)), true, false), 0.0);
        // Un chuchotement n'est pas le son du stream.
        assert_eq!([None, near, far].map(|t| gain(t, true, true)), [0.0; 3]);
    }

    /// Couper le son coupe le micro, et le rendre remet le micro comme il était.
    #[test]
    fn the_report_says_where_the_sound_stops() {
        let c = Controls::new(TransmitMode::Vad, -40, 1.0);
        assert!(c.output_report().starts_with("fermée"));
        c.set_output(OutputState::Opening(Instant::now()));
        assert!(c.output_report().starts_with("en ouverture"));
        c.set_output(OutputState::Open(Arc::default()));
        assert!(c.output_report().starts_with("ouverte"));
        assert!(c.output_report().ends_with("son actif"));
        c.toggle_deafened();
        assert!(c.output_report().ends_with("son coupé"));
    }

    #[test]
    fn cutting_the_sound_cuts_the_mic() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        let now = || {
            let read = |b: &AtomicBool| b.load(Ordering::Relaxed);
            (read(&c.muted), read(&c.deafened))
        };
        c.toggle_deafened();
        assert_eq!(now(), (true, true));
        c.toggle_deafened();
        assert_eq!(now(), (false, false));
        // Déjà coupé : il ne se rouvre pas avec le son.
        c.toggle_muted();
        c.toggle_deafened();
        assert!(c.mic_cut());
        c.toggle_deafened();
        assert_eq!(now(), (true, false));
        // Réactiver le micro rend aussi le son.
        c.toggle_deafened();
        c.toggle_muted();
        assert_eq!(now(), (false, false));
        // Repris après un redémarrage.
        c.set_cut(false, true);
        assert_eq!(now(), (true, true));
        c.toggle_deafened();
        assert_eq!(now(), (false, false));
    }

    #[test]
    fn arrivals_are_heard_in_a_game_but_messages_wait() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        let (deaf, live) = (&c.deafened, &c.live);
        c.set_quiet(true, true, true, true);
        live.store(true, Ordering::Relaxed);
        assert!(!c.silent(Sound::Join) && !c.silent(Sound::Leave));
        assert!(!c.silent(Sound::Lost) && c.silent(Sound::Message));
        c.set_quiet(true, true, true, false);
        assert!(c.silent(Sound::Join) && !c.silent(Sound::Mute));
        // Son coupé : les arrivées se taisent aussi, pas ce qui parle de moi.
        c.set_quiet(true, false, false, true);
        assert!(!c.silent(Sound::Leave));
        deaf.store(true, Ordering::Relaxed);
        assert!(c.silent(Sound::Leave) && !c.silent(Sound::Kicked));
    }

    /// Chaque notification suit son réglage : sa phrase, son son, ou rien.
    #[test]
    fn each_notice_is_heard_the_chosen_way() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        c.set_sfx_sets(|_| zogmate_server::chimes::chosen(""));
        c.set_sfx_voice(true, "", false);
        let heard = |sound| {
            c.sfx.lock().unwrap().clear();
            c.play(sound);
            c.sfx.lock().unwrap().first().map(|(data, ..)| data.clone())
        };
        for sound in Sound::ALL {
            let voice = c.sfx_voice.lock().unwrap().as_ref().unwrap().phrase(sound);
            for way in [Notice::Off, Notice::Sound] {
                c.sfx_last.lock().unwrap().clear();
                c.set_sfx_ways(|s| if s == sound { way } else { Notice::Voice });
                let expected = (way == Notice::Sound).then(|| c.sfx_bank.get(sound));
                assert_eq!(heard(sound), expected, "{sound:?} {way:?}");
            }
            c.set_sfx_ways(|_| Notice::Voice);
            assert_eq!(
                Some(c.ringtone(sound)),
                voice.or(Some(c.sfx_bank.get(sound)))
            );
        }
        c.sfx_last.lock().unwrap().clear();
        c.set_sfx_ways(|s| {
            if s == Sound::Join {
                Notice::Voice
            } else {
                Notice::Sound
            }
        });
        let join = c.ringtone(Sound::Join);
        assert_ne!(join, c.sfx_bank.get(Sound::Join));
        assert_eq!(heard(Sound::Join), Some(join));
        assert_eq!(heard(Sound::Leave), Some(c.sfx_bank.get(Sound::Leave)));
    }

    /// Le son vient avant la voix, une fois par conversation, et se coupe.
    #[test]
    fn a_whisper_is_announced_before_the_voice() {
        let controls = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        controls.mix_sounds(true);
        // En jeu et pendant un partage aussi : on entend bien la voix.
        controls.set_quiet(true, true, true, false);
        controls.live.store(true, Ordering::Relaxed);
        let rx = VoiceRx {
            speakers: Speakers::default(),
            controls: controls.clone(),
        };
        let say = |sender: ClientId, seq, flags| {
            let opus = &[0u8; 4][..];
            let up = VoiceUp { seq, flags, opus }.encode();
            rx.on_datagram(&[&sender.to_le_bytes()[..], &up].concat());
        };
        let cues = || controls.sfx.lock().unwrap().len();
        let next = |id| {
            let mut all = rx.speakers.lock().unwrap();
            all.get_mut(&(id, false)).unwrap().jitter.pop()
        };
        // Une voix ordinaire ne s'annonce pas et n'attend pas.
        say(1, 0, 0);
        say(1, 1, 0);
        assert_eq!(cues(), 0);
        assert_ne!(next(1), crate::jitter::Next::Silent);
        for seq in 0..5 {
            say(2, seq, VOICE_FLAG_WHISPER);
        }
        assert_eq!(cues(), 1);
        for _ in 0..WHISPER_HOLD {
            assert_eq!(next(2), crate::jitter::Next::Silent);
        }
        assert_ne!(next(2), crate::jitter::Next::Silent);
        assert_eq!(controls.aside(9), HashSet::from([2, 9]));
        // La phrase suivante de la même conversation.
        say(2, 5, VOICE_FLAG_WHISPER | VOICE_FLAG_END);
        say(2, 6, VOICE_FLAG_WHISPER);
        assert_eq!(cues(), 1);
        // Coupé : la voix part tout de suite.
        controls.set_sfx_ways(|_| Notice::Off);
        say(3, 0, VOICE_FLAG_WHISPER);
        say(3, 1, VOICE_FLAG_WHISPER);
        assert_eq!(cues(), 1);
        assert_ne!(next(3), crate::jitter::Next::Silent);
    }

    #[test]
    fn game_effects_follow_their_volume_and_nothing_else() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        // Combien de bruitages attendent, et ce qui en sort.
        let play = || {
            c.play_effects(Kind::Poker, &["suit"]);
            let count = c.sfx.lock().unwrap().len();
            let mut out = vec![0.0; 9600];
            c.mix_sfx(&mut out);
            c.sfx.lock().unwrap().clear();
            (count, out.iter().fold(0.0_f32, |m, v| m.max(v.abs())))
        };
        let (count, full) = play();
        assert!(count == 1 && full > 0.01);
        c.set_effects(0.5);
        assert!((play().1 - full / 2.0).abs() < 1e-4);
        c.set_effects(1.0);
        // Notifications coupées, à zéro, et partage en cours : le jeu s'entend pareil.
        c.set_sfx_ways(|_| Notice::Off);
        c.set_sfx_volume(0.0);
        c.set_quiet(true, true, true, true);
        c.live.store(true, Ordering::Relaxed);
        assert!(c.hushed());
        assert_eq!(play(), (1, full));
        // Mon son coupé ne fait taire que les voix : le jeu a son volume.
        c.deafened.store(true, Ordering::Relaxed);
        assert_eq!(play(), (1, full));
        c.deafened.store(false, Ordering::Relaxed);
        c.set_effects(0.0);
        assert!(c.effects_muted());
        assert_eq!(play().0, 0);
    }

    /// Un fond monte, tourne sans s'arrêter, puis s'efface quand on n'en veut plus.
    #[test]
    fn beds_rise_loop_and_fade() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        c.prepare_effects(Kind::Refuge);
        while c.tape(Kind::Refuge).is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        // La force moyenne de cette demi-seconde.
        let hear = || {
            let mut power = 0.0;
            for _ in 0..50 {
                let mut out = vec![0.0; 960];
                c.mix_sfx(&mut out);
                power += out.iter().map(|v| v * v).sum::<f32>() / 48_000.0;
            }
            power.sqrt()
        };
        assert_eq!(hear(), 0.0);
        c.set_beds(&[("feu", 1.0)]);
        hear();
        for n in 0..24 {
            assert!(hear() > 0.005, "silence au bout de {n} demi-secondes");
        }
        // Son coupé, le fond reste ; le volume du jeu, lui, le coupe.
        c.deafened.store(true, Ordering::Relaxed);
        (0..8).for_each(|_| _ = hear());
        assert!(hear() > 0.005);
        c.set_effects(0.0);
        (0..8).for_each(|_| _ = hear());
        assert!(hear() < 0.001);
        c.set_effects(1.0);
        c.deafened.store(false, Ordering::Relaxed);
        c.set_beds(&[]);
        (0..8).for_each(|_| _ = hear());
        assert!(c.beds.lock().unwrap().is_empty());
        // De loin, un bruitage est plus faible.
        let peak = |level| {
            c.play_effects_at(Kind::Refuge, &["pas_bois1"], level);
            let mut out = vec![0.0; 19_200];
            c.mix_sfx(&mut out);
            c.sfx.lock().unwrap().clear();
            out.iter().fold(0.0_f32, |m, v| m.max(v.abs()))
        };
        let near = peak(1.0);
        assert!(near > 0.05 && (peak(0.5) - near / 2.0).abs() < 1e-4);
        c.forget_effects();
        assert!(c.tape(Kind::Refuge).is_none());
    }

    #[test]
    fn a_crowd_makes_one_sound_and_nothing_waits_for_the_next_server() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        // Prêts d'avance, comme au lancement de l'application.
        c.set_sfx_sets(|_| zogmate_server::chimes::chosen(""));
        for _ in 0..5 {
            c.play(Sound::Join);
        }
        c.play(Sound::Leave);
        c.play(Sound::Message);
        c.play(Sound::Message);
        assert_eq!(c.sfx.lock().unwrap().len(), 4);
        c.mix_sounds(false);
        assert!(c.sfx.lock().unwrap().is_empty());
    }

    /// Des actions très rapides : la voix ne se double jamais d'un bip ni d'elle-même,
    /// et finit sur la dernière.
    #[test]
    fn quick_actions_keep_to_the_voice() {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        c.set_sfx_sets(|_| zogmate_server::chimes::chosen(""));
        c.set_sfx_voice(true, "", false);
        c.set_sfx_ways(|_| Notice::Voice);
        let phrase = |s| c.ringtone(s);
        let line = || -> Vec<_> {
            let q = c.sfx.lock().unwrap();
            q.iter().map(|(data, ..)| data.clone()).collect()
        };
        for _ in 0..5 {
            c.play(Sound::Mute);
            c.play(Sound::Unmute);
        }
        let (mute, unmute) = (phrase(Sound::Mute), phrase(Sound::Unmute));
        assert_eq!(line(), [mute.clone(), unmute.clone()]);
        // Ce qui sort : la première phrase, puis la seconde, sans se recouvrir.
        let mut out = Vec::new();
        while !line().is_empty() {
            let mut mix = [0f32; FRAME_SAMPLES * 2];
            c.mix_sfx(&mut mix);
            out.extend(mix.chunks(2).map(|s| s[0]));
        }
        let second = mute.len().div_ceil(FRAME_SAMPLES) * FRAME_SAMPLES;
        assert_eq!(out[..mute.len()], mute[..]);
        assert!(out[mute.len()..second].iter().all(|s| *s == 0.0));
        assert_eq!(out[second..second + unmute.len()], unmute[..]);
        // Revenu à ce que la voix est en train de dire : rien à ajouter.
        c.play(Sound::Mute);
        c.play(Sound::Unmute);
        c.play(Sound::Mute);
        assert_eq!(line(), std::slice::from_ref(&mute));
        // Un son choisi s'entend toujours tout de suite, et un essai n'attend pas.
        c.set_sfx_ways(|s| {
            if s == Sound::Poke {
                Notice::Sound
            } else {
                Notice::Voice
            }
        });
        c.play(Sound::Poke);
        assert_eq!(line(), [mute, phrase(Sound::Poke)]);
        c.preview(Sound::Unmute);
        assert_eq!(line(), [phrase(Sound::Poke), unmute]);
    }

    /// Fait sonner `list` d'un coup et rend ce qui sort.
    fn heard_together(list: &[Sound]) -> Vec<f32> {
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        c.set_sfx_sets(|_| zogmate_server::chimes::chosen(""));
        list.iter().for_each(|s| c.play(*s));
        let mut out = Vec::new();
        while !c.sfx.lock().unwrap().is_empty() {
            let mut mix = [0f32; FRAME_SAMPLES * 2];
            c.mix_sfx(&mut mix);
            out.extend(mix.chunks(2).map(|s| s[0]));
        }
        out
    }

    /// De retour tout seul après une mise à jour : on arrive, on est remis dans son
    /// canal et les autres reviennent au même instant. Un seul son, pas un vacarme.
    #[test]
    fn coming_back_makes_one_sound() {
        use Sound::*;
        for first in [Connected, Back] {
            let all = heard_together(&[first, Moved, Join, Leave, GameNew]);
            assert!(
                !all.is_empty() && all == heard_together(&[first]),
                "{first:?}"
            );
        }
        // Ce qui m'attend s'entend quand même, et le reste une fois l'arrivée finie.
        assert_ne!(heard_together(&[Back, Private]), heard_together(&[Back]));
        assert_ne!(heard_together(&[Moved, Join]), heard_together(&[Moved]));
        let c = Controls::new(TransmitMode::from_u8(0), -45, 1.0);
        c.mix_sounds(true);
        c.set_sfx_sets(|_| zogmate_server::chimes::chosen(""));
        c.play(Back);
        c.mix_sfx(&mut vec![0.0; SAMPLE_RATE as usize * 4]);
        c.play(Moved);
        assert_eq!(c.sfx.lock().unwrap().len(), 1);
    }

    /// L'application qui démarre occupe la machine : la sortie prend de l'avance,
    /// puis revient au délai court.
    #[test]
    fn a_fresh_output_keeps_more_ahead() {
        let needs = OutputNeeds::default();
        assert_eq!(Sink::target(48_000, &needs, Duration::ZERO), 7_200);
        assert_eq!(Sink::target(48_000, &needs, SETTLING), 1_920);
        // Une carte son qui demande davantage est toujours servie.
        needs.block.store(12_000, Ordering::Relaxed);
        assert_eq!(Sink::target(48_000, &needs, Duration::ZERO), 13_200);
    }
}

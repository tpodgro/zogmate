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

use crate::jitter::{JitterBuffer, Next};
use crate::opus::{Decoder, Encoder};
use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_proto::{
    ClientId, FRAME_SAMPLES, MAX_OPUS_PACKET, SAMPLE_RATE, VOICE_FLAG_END, VOICE_FLAG_SHARE,
    VOICE_FLAG_WHISPER, VoiceDown, VoiceUp,
};

/// Clé d'un flux audio reçu : l'émetteur, et s'il s'agit du son de son
/// partage d'écran (vrai) ou de sa voix (faux).
type Speakers = Arc<Mutex<HashMap<(ClientId, bool), Speaker>>>;

type Prod = <HeapRb<f32> as Split>::Prod;
type Cons = <HeapRb<f32> as Split>::Cons;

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

/// Réglages partagés entre l'interface et les threads audio.
pub struct Controls {
    pub muted: AtomicBool,
    pub deafened: AtomicBool,
    mode: AtomicU8,
    /// Touche « appuyer pour parler » enfoncée.
    pub ptt_down: AtomicBool,
    /// Touche « chuchoter » enfoncée.
    pub whisper_down: AtomicBool,
    /// Un destinataire de chuchotement est choisi (et le serveur sait chuchoter).
    pub whisper_armed: AtomicBool,
    /// Je chuchote en ce moment.
    pub whispering: AtomicBool,
    /// Qui me chuchote, et quand pour la dernière fois.
    pub whispers_in: Mutex<HashMap<ClientId, Instant>>,
    /// Niveau du micro en dBFS (pour l'indicateur des réglages).
    pub input_level_db: AtomicI32,
    /// Volume par utilisateur (1.0 par défaut, 0.0 = muet localement).
    pub user_volume: Mutex<HashMap<ClientId, f32>>,
    /// Volume du son de chaque partage d'écran regardé (1.0 par défaut).
    pub share_volume: Mutex<HashMap<ClientId, f32>>,
    /// Partages d'écran dont on reçoit du son en ce moment.
    pub share_sound: Mutex<HashSet<ClientId>>,
    pub vad_db: AtomicI32,
    volume_bits: AtomicU32,
    pub transmitting: AtomicBool,
    pub speaking: Mutex<HashSet<ClientId>>,
    pub tx_packets: AtomicU64,
    pub rx_packets: AtomicU64,
    pub lost_frames: AtomicU64,
    pub stop: AtomicBool,
    /// Sons de notification en cours de lecture (échantillons, position).
    sfx: Mutex<Vec<(Arc<[f32]>, usize)>>,
    sfx_bank: crate::sounds::SoundBank,
    sfx_volume_bits: AtomicU32,
}

impl Controls {
    pub fn new(mode: TransmitMode, vad_db: i32, volume: f32) -> Arc<Self> {
        Arc::new(Self {
            muted: AtomicBool::new(false),
            deafened: AtomicBool::new(false),
            mode: AtomicU8::new(mode.to_u8()),
            ptt_down: AtomicBool::new(false),
            whisper_down: AtomicBool::new(false),
            whisper_armed: AtomicBool::new(false),
            whispering: AtomicBool::new(false),
            whispers_in: Mutex::new(HashMap::new()),
            input_level_db: AtomicI32::new(-90),
            user_volume: Mutex::new(HashMap::new()),
            share_volume: Mutex::new(HashMap::new()),
            share_sound: Mutex::new(HashSet::new()),
            vad_db: AtomicI32::new(vad_db),
            volume_bits: AtomicU32::new(volume.to_bits()),
            transmitting: AtomicBool::new(false),
            speaking: Mutex::new(HashSet::new()),
            tx_packets: AtomicU64::new(0),
            rx_packets: AtomicU64::new(0),
            lost_frames: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            sfx: Mutex::new(Vec::new()),
            sfx_bank: crate::sounds::SoundBank::default(),
            sfx_volume_bits: AtomicU32::new(1f32.to_bits()),
        })
    }
    pub fn mode(&self) -> TransmitMode {
        TransmitMode::from_u8(self.mode.load(Ordering::Relaxed))
    }
    pub fn set_mode(&self, m: TransmitMode) {
        self.mode.store(m.to_u8(), Ordering::Relaxed);
    }
    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }
    /// Volume des sons de notification (0 = désactivés).
    pub fn set_sfx_volume(&self, v: f32) {
        self.sfx_volume_bits
            .store(v.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
    }
    /// Joue un son de notification (audible une fois connecté à un serveur).
    pub fn play(&self, sound: crate::sounds::Sound) {
        if f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed)) <= 0.0 {
            return;
        }
        if let Ok(mut q) = self.sfx.lock()
            && q.len() < 8
        {
            q.push((self.sfx_bank.get(sound), 0));
        }
    }
    /// Ajoute les sons en cours à une trame de sortie.
    fn mix_sfx(&self, mix: &mut [f32]) {
        let vol = f32::from_bits(self.sfx_volume_bits.load(Ordering::Relaxed));
        let Ok(mut q) = self.sfx.lock() else { return };
        for (data, pos) in q.iter_mut() {
            for (m, s) in mix.iter_mut().zip(&data[*pos..]) {
                *m += s * vol;
            }
            *pos = (*pos + mix.len()).min(data.len());
        }
        q.retain(|(data, pos)| *pos < data.len());
    }
    pub fn set_volume(&self, v: f32) {
        self.volume_bits
            .store(v.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }
}

pub struct AudioOptions {
    pub input_device: Option<String>,
    pub output_device: Option<String>,
    /// Remplace le micro par un son de test (utile sans matériel audio).
    pub test_tone: bool,
    /// Pas de sortie audio : les trames sont décodées puis jetées.
    pub null_output: bool,
    pub denoise: bool,
    pub bitrate: i32,
}

/// Tout ce qui doit rester vivant pendant la session audio.
pub struct AudioSession {
    _streams: Vec<cpal::Stream>,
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
        if pkt.flags & VOICE_FLAG_WHISPER != 0
            && let Ok(mut w) = self.controls.whispers_in.lock()
        {
            if pkt.flags & VOICE_FLAG_END != 0 {
                w.remove(&pkt.sender);
            } else {
                w.insert(pkt.sender, Instant::now());
            }
        }
        let mut speakers = self.speakers.lock().unwrap();
        let key = (pkt.sender, pkt.flags & VOICE_FLAG_SHARE != 0);
        let sp = speakers.entry(key).or_insert_with(Speaker::new);
        sp.last_seen = Instant::now();
        sp.jitter
            .push(pkt.seq, pkt.opus, pkt.flags & VOICE_FLAG_END != 0);
    }
}

pub struct Speaker {
    jitter: JitterBuffer,
    decoder: Option<Decoder>,
    last_seen: Instant,
}

impl Speaker {
    fn new() -> Self {
        Self {
            jitter: JitterBuffer::default(),
            decoder: Decoder::new().ok(),
            last_seen: Instant::now(),
        }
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
            let w = w.to_lowercase();
            let mut devices = if input {
                host.input_devices()?
            } else {
                host.output_devices()?
            };
            devices
                .find(|d| {
                    d.description()
                        .map(|desc| desc.name().to_lowercase().contains(&w))
                        .unwrap_or(false)
                })
                .ok_or_else(|| anyhow!("périphérique « {w} » introuvable (voir --list-devices)"))
        }
    }
}

pub fn start(
    opts: AudioOptions,
    controls: Arc<Controls>,
    conn: quinn::Connection,
) -> Result<AudioSession> {
    // Les réglages sont réutilisés d'une connexion à l'autre.
    controls.stop.store(false, Ordering::Relaxed);
    controls.transmitting.store(false, Ordering::Relaxed);
    let mut streams = Vec::new();
    let mut threads = Vec::new();
    let speakers: Speakers = Arc::default();

    // ---- Capture ----
    let source = if opts.test_tone {
        Source::Tone {
            phase: 0.0,
            next: Instant::now(),
        }
    } else {
        let device = find_device(true, &opts.input_device)?;
        let (stream, cons, rate) = open_input(&device)?;
        streams.push(stream);
        Source::Mic {
            cons,
            resampler: Resampler::new(rate, SAMPLE_RATE),
            pending: Vec::with_capacity(FRAME_SAMPLES * 4),
        }
    };
    let encoder = Encoder::new(opts.bitrate)?;
    {
        let controls = controls.clone();
        let denoise = opts.denoise;
        threads.push(
            std::thread::Builder::new()
                .name("zog-capture".into())
                .spawn(move || capture_thread(source, encoder, denoise, controls, conn))?,
        );
    }

    // ---- Lecture ----
    let sink = if opts.null_output {
        Sink::Null {
            next: Instant::now(),
        }
    } else {
        let device = find_device(false, &opts.output_device)?;
        let (stream, prod, rate) = open_output(&device)?;
        streams.push(stream);
        Sink::Device {
            prod,
            resampler: Resampler::new(SAMPLE_RATE, rate),
            target: (rate as usize * 40) / 1000,
            scratch: Vec::with_capacity(FRAME_SAMPLES * 4),
        }
    };
    {
        let controls = controls.clone();
        let speakers = speakers.clone();
        threads.push(
            std::thread::Builder::new()
                .name("zog-mixer".into())
                .spawn(move || mixer_thread(sink, speakers, controls))?,
        );
    }

    for s in &streams {
        s.play().context("démarrage du flux audio")?;
    }
    Ok(AudioSession {
        _streams: streams,
        threads,
        controls,
        speakers,
    })
}

// ---------------------------------------------------------------------------
// Périphériques cpal
// ---------------------------------------------------------------------------

fn open_input(device: &cpal::Device) -> Result<(cpal::Stream, Cons, u32)> {
    let supported = device
        .default_input_config()
        .context("configuration du micro")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    // 500 ms de marge à la fréquence du périphérique.
    let (prod, cons) = HeapRb::<f32>::new(rate as usize / 2).split();
    let stream = match format {
        SampleFormat::F32 => build_input::<f32>(device, config, prod),
        SampleFormat::I16 => build_input::<i16>(device, config, prod),
        SampleFormat::I32 => build_input::<i32>(device, config, prod),
        SampleFormat::U16 => build_input::<u16>(device, config, prod),
        SampleFormat::U8 => build_input::<u8>(device, config, prod),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    Ok((stream, cons, rate))
}

fn build_input<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut prod: Prod,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels as usize;
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            // Mixage en mono, sans allocation.
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| f32::from_sample_(*s)).sum();
                let _ = prod.try_push(sum / channels as f32);
            }
        },
        |e| tracing::warn!("erreur micro : {e}"),
        None,
    )?;
    Ok(stream)
}

/// Joue un son sans être connecté à un serveur (appel entrant, par exemple) :
/// ouvre brièvement la sortie audio, puis la referme.
pub fn play_standalone(device: Option<String>, sound: crate::sounds::Sound, volume: f32) {
    std::thread::spawn(move || {
        let run = || -> Result<()> {
            use cpal::traits::StreamTrait;
            let device = find_device(false, &device)?;
            let (stream, mut prod, rate) = open_output(&device)?;
            stream.play()?;
            let data = sound.render();
            if data.is_empty() {
                return Ok(());
            }
            let step = SAMPLE_RATE as f64 / rate as f64;
            let total = (data.len() as f64 / step) as usize;
            let mut i = 0;
            while i < total {
                while i < total {
                    let s = data[((i as f64 * step) as usize).min(data.len() - 1)];
                    if prod.try_push(s * volume.clamp(0.0, 1.5)).is_err() {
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
    });
}

fn open_output(device: &cpal::Device) -> Result<(cpal::Stream, Prod, u32)> {
    let supported = device
        .default_output_config()
        .context("configuration de la sortie")?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    let (prod, cons) = HeapRb::<f32>::new(rate as usize / 2).split();
    let stream = match format {
        SampleFormat::F32 => build_output::<f32>(device, config, cons),
        SampleFormat::I16 => build_output::<i16>(device, config, cons),
        SampleFormat::I32 => build_output::<i32>(device, config, cons),
        SampleFormat::U16 => build_output::<u16>(device, config, cons),
        SampleFormat::U8 => build_output::<u8>(device, config, cons),
        other => Err(anyhow!("format d'échantillon non géré : {other}")),
    }?;
    Ok((stream, prod, rate))
}

fn build_output<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut cons: Cons,
) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let stream = device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            for frame in data.chunks_mut(channels) {
                let s = T::from_sample_(cons.try_pop().unwrap_or(0.0));
                frame.fill(s);
            }
        },
        |e| tracing::warn!("erreur haut-parleurs : {e}"),
        None,
    )?;
    Ok(stream)
}

// ---------------------------------------------------------------------------
// Rééchantillonnage linéaire (léger, suffisant pour la voix ; inactif quand le
// périphérique tourne déjà à 48 kHz, ce qui est le cas le plus courant).
// ---------------------------------------------------------------------------

pub struct Resampler {
    step: f64,
    pos: f64,
    last: f32,
    passthrough: bool,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        Self {
            step: from as f64 / to as f64,
            pos: 0.0,
            last: 0.0,
            passthrough: from == to,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        if input.is_empty() {
            return;
        }
        // Indice -1 = dernier échantillon du bloc précédent.
        let at = |i: isize| if i < 0 { self.last } else { input[i as usize] };
        let len = input.len() as f64;
        while self.pos.floor() + 1.0 < len {
            let i = self.pos.floor() as isize;
            let frac = (self.pos - i as f64) as f32;
            out.push(at(i) + (at(i + 1) - at(i)) * frac);
            self.pos += self.step;
        }
        self.pos -= len;
        self.last = input[input.len() - 1];
    }
}

// ---------------------------------------------------------------------------
// Thread de capture
// ---------------------------------------------------------------------------

enum Source {
    Mic {
        cons: Cons,
        resampler: Resampler,
        pending: Vec<f32>,
    },
    Tone {
        phase: f32,
        next: Instant,
    },
}

impl Source {
    /// Remplit `frame` (48 kHz, échelle ±1.0). Renvoie `false` si rien n'est prêt.
    fn next_frame(&mut self, frame: &mut [f32; FRAME_SAMPLES]) -> bool {
        match self {
            Source::Mic {
                cons,
                resampler,
                pending,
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
                let now = Instant::now();
                if now < *next {
                    return false;
                }
                *next += Duration::from_millis(zogmate_proto::FRAME_MS as u64);
                if now > *next + Duration::from_millis(200) {
                    *next = now;
                }
                // Bip de 440 Hz modulé, pour un signal « vivant ».
                for s in frame.iter_mut() {
                    *phase = (*phase + 440.0 / SAMPLE_RATE as f32).fract();
                    *s = (*phase * std::f32::consts::TAU).sin() * 0.25;
                }
                true
            }
        }
    }
}

fn rms_db(frame: &[f32]) -> f32 {
    let mean = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
    10.0 * mean.max(1e-10).log10()
}

fn capture_thread(
    mut source: Source,
    mut encoder: Encoder,
    denoise: bool,
    controls: Arc<Controls>,
    conn: quinn::Connection,
) {
    let mut denoiser = denoise.then(nnnoiseless::DenoiseState::new);
    let mut frame = [0f32; FRAME_SAMPLES];
    let mut scaled = [0f32; FRAME_SAMPLES];
    let mut clean = [0f32; FRAME_SAMPLES];
    let mut pcm = [0i16; FRAME_SAMPLES];
    let mut packet = [0u8; MAX_OPUS_PACKET];
    let mut seq: u16 = 0;
    let mut hangover = 0u32;
    let mut was_sending = false;
    let mut was_whisper = false;
    const HANGOVER_FRAMES: u32 = 15; // 300 ms après la dernière syllabe

    while !controls.stop.load(Ordering::Relaxed) {
        if !source.next_frame(&mut frame) {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }

        // Débruitage RNNoise (travaille sur des trames de 480 en échelle i16).
        if let Some(dn) = denoiser.as_mut() {
            for (d, s) in scaled.iter_mut().zip(frame.iter()) {
                *d = s * 32767.0;
            }
            let half = nnnoiseless::DenoiseState::FRAME_SIZE;
            for k in 0..FRAME_SAMPLES / half {
                let r = k * half..(k + 1) * half;
                dn.process_frame(&mut clean[r.clone()], &scaled[r]);
            }
            for (f, c) in frame.iter_mut().zip(clean.iter()) {
                *f = c / 32767.0;
            }
        }

        let level = rms_db(&frame);
        controls
            .input_level_db
            .store(level as i32, Ordering::Relaxed);
        let wants = match controls.mode() {
            TransmitMode::Continuous => true,
            TransmitMode::PushToTalk => controls.ptt_down.load(Ordering::Relaxed),
            TransmitMode::Vad => {
                if level > controls.vad_db.load(Ordering::Relaxed) as f32 {
                    hangover = HANGOVER_FRAMES;
                    true
                } else if hangover > 0 {
                    hangover -= 1;
                    true
                } else {
                    false
                }
            }
        };
        // Chuchoter passe avant le reste : tant que la touche est tenue, la
        // voix ne va qu'à la personne choisie.
        let mut whisper = controls.whisper_down.load(Ordering::Relaxed)
            && controls.whisper_armed.load(Ordering::Relaxed);
        let mut send = (wants || whisper) && !controls.muted.load(Ordering::Relaxed);
        if was_sending && send && whisper != was_whisper {
            // On change de destinataire : cette trame termine d'abord la
            // prise de parole précédente, la suivante ouvre la nouvelle.
            send = false;
            whisper = was_whisper;
        }
        was_whisper = whisper;
        controls
            .whispering
            .store(send && whisper, Ordering::Relaxed);

        if send || was_sending {
            for (p, f) in pcm.iter_mut().zip(frame.iter()) {
                *p = (f.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            match encoder.encode(&pcm, &mut packet) {
                Ok(n) => {
                    let flags = if send { 0 } else { VOICE_FLAG_END }
                        | if whisper { VOICE_FLAG_WHISPER } else { 0 };
                    let dgram = VoiceUp {
                        seq,
                        flags,
                        opus: &packet[..n],
                    }
                    .encode();
                    seq = seq.wrapping_add(1);
                    if conn.send_datagram(dgram).is_ok() {
                        controls.tx_packets.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Err(e) => tracing::warn!("{e}"),
            }
            if !send {
                encoder.reset();
            }
        }
        was_sending = send;
        controls.transmitting.store(send, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Thread de mixage
// ---------------------------------------------------------------------------

enum Sink {
    Device {
        prod: Prod,
        resampler: Resampler,
        target: usize,
        scratch: Vec<f32>,
    },
    Null {
        next: Instant,
    },
}

fn mixer_thread(mut sink: Sink, speakers: Speakers, controls: Arc<Controls>) {
    let mut mix = [0f32; FRAME_SAMPLES];
    let mut pcm = [0i16; FRAME_SAMPLES];
    let mut active = HashSet::new();
    let mut sounding = HashSet::new();

    while !controls.stop.load(Ordering::Relaxed) {
        // On produit une trame quand la sortie en a besoin : c'est l'horloge
        // de la carte son qui cadence tout, sans dérive.
        let ready = match &mut sink {
            Sink::Device { prod, target, .. } => prod.occupied_len() < *target,
            Sink::Null { next } => {
                let now = Instant::now();
                if now >= *next {
                    *next += Duration::from_millis(zogmate_proto::FRAME_MS as u64);
                    true
                } else {
                    false
                }
            }
        };
        if !ready {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }

        mix.fill(0.0);
        active.clear();
        sounding.clear();
        {
            let volumes = controls
                .user_volume
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let share_volumes = controls
                .share_volume
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default();
            let mut sp = speakers.lock().unwrap();
            sp.retain(|_, s| s.last_seen.elapsed() < Duration::from_secs(30));
            for ((id, share), s) in sp.iter_mut() {
                let Some(dec) = s.decoder.as_mut() else {
                    continue;
                };
                let res = match s.jitter.pop() {
                    Next::Silent => continue,
                    Next::Frame(data) => dec.decode(Some(&data), false, &mut pcm),
                    Next::Lost { next } => {
                        controls.lost_frames.fetch_add(1, Ordering::Relaxed);
                        dec.decode(next.as_deref(), next.is_some(), &mut pcm)
                    }
                };
                if res.is_ok() {
                    let vol = if *share {
                        sounding.insert(*id);
                        share_volumes.get(id).copied().unwrap_or(1.0)
                    } else {
                        active.insert(*id);
                        volumes.get(id).copied().unwrap_or(1.0)
                    };
                    for (m, p) in mix.iter_mut().zip(pcm.iter()) {
                        *m += *p as f32 / 32768.0 * vol;
                    }
                }
            }
        }
        if let Ok(mut s) = controls.speaking.lock()
            && *s != active
        {
            s.clone_from(&active);
        }
        if let Ok(mut s) = controls.share_sound.lock()
            && *s != sounding
        {
            s.clone_from(&sounding);
        }

        let gain = if controls.deafened.load(Ordering::Relaxed) {
            0.0
        } else {
            controls.volume()
        };
        for m in mix.iter_mut() {
            *m *= gain;
        }
        // Les notifications restent audibles même son coupé, comme sur Discord.
        controls.mix_sfx(&mut mix);
        for m in mix.iter_mut() {
            // Écrêtage doux pour que plusieurs voix superposées ne saturent pas.
            *m = m.tanh();
        }

        if let Sink::Device {
            prod,
            resampler,
            scratch,
            ..
        } = &mut sink
        {
            scratch.clear();
            resampler.process(&mix, scratch);
            prod.push_slice(scratch);
        }
    }
}

/// Sortie audio indépendante (lecteur vidéo) : flux, file d'échantillons
/// mono et fréquence de la carte son.
pub struct PlayerOutput {
    _stream: cpal::Stream,
    prod: Prod,
    pub rate: u32,
}

impl PlayerOutput {
    pub fn open(device: &Option<String>) -> Result<Self> {
        use cpal::traits::StreamTrait;
        let device = find_device(false, device)?;
        let (stream, prod, rate) = open_output(&device)?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            prod,
            rate,
        })
    }

    /// Place libre dans la file, en échantillons.
    pub fn vacant(&self) -> usize {
        use ringbuf::traits::Observer;
        self.prod.vacant_len()
    }

    pub fn push(&mut self, samples: &[f32]) {
        use ringbuf::traits::Producer;
        self.prod.push_slice(samples);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampler_ratio() {
        let mut r = Resampler::new(44_100, 48_000);
        let mut out = Vec::new();
        let input = vec![0.5f32; 441];
        for _ in 0..100 {
            r.process(&input, &mut out);
        }
        // 44 100 échantillons -> ~48 000
        assert!((out.len() as i64 - 48_000).abs() <= 2, "{}", out.len());
        assert!(out.iter().skip(1).all(|&s| (s - 0.5).abs() < 1e-6));
    }

    #[test]
    fn resampler_passthrough() {
        let mut r = Resampler::new(48_000, 48_000);
        let mut out = Vec::new();
        r.process(&[1.0, 2.0], &mut out);
        assert_eq!(out, vec![1.0, 2.0]);
    }
}

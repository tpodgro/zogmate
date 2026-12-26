//! Lecteur vidéo intégré : fichiers MP4/MOV en H.264 avec son AAC, soit la
//! très grande majorité des vidéos de téléphones, d'enregistreurs d'écran et
//! de clips. Tout est décodé dans l'application (OpenH264 pour l'image,
//! Symphonia pour le son) : aucun codec à installer. Les autres formats sont
//! refusés à l'ouverture, pour que l'interface les confie au lecteur du système.

use crate::audio::PlayerOutput;
use crate::clip::{Cut, Reel};
use anyhow::{Context, Result, anyhow, bail};
use openh264::OpenH264API;
use openh264::decoder::{Decoder, DecoderConfig, Flush};
use openh264::formats::YUVSource;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use symphonia::core::audio::{Channels, SampleBuffer};
use symphonia::core::codecs::{CODEC_TYPE_AAC, CodecParameters, Decoder as _, DecoderOptions};
use symphonia::core::formats::{FormatReader, Packet, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::probe::Hint;
use symphonia::core::units::{Time, TimeBase};
use symphonia::default::codecs::AacDecoder;

type Reader = mp4::Mp4Reader<BufReader<File>>;

/// Une image prête à afficher.
pub struct Frame {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
    /// Change à chaque nouvelle image.
    pub serial: u64,
}

#[derive(Clone, Default)]
pub struct Status {
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub ended: bool,
}

#[derive(Default)]
struct State {
    frame: Option<Arc<Frame>>,
    status: Status,
    seek: Option<f64>,
    stop: bool,
    volume: f32,
    /// Partie jouée en boucle, pour un extrait dont on choisit un clip.
    range: (f64, f64),
}

pub struct Player {
    state: Arc<Mutex<State>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

struct Track {
    id: u32,
    timescale: f64,
    count: u32,
}

struct Video {
    track: Track,
    /// SPS et PPS, déjà au format Annex B.
    header: Vec<u8>,
    /// Taille du préfixe de longueur des unités NAL.
    nal_len: usize,
    /// Images clés (numéros d'échantillons), vide si toutes le sont.
    sync: Vec<u32>,
}

/// Fichier son en cours de lecture.
struct Song {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn symphonia::core::codecs::Decoder>,
    track: u32,
    base: TimeBase,
}

fn seconds(base: TimeBase, ts: u64) -> f64 {
    let t = base.calc_time(ts);
    t.seconds as f64 + t.frac
}

struct Audio {
    track: Track,
    decoder: AacDecoder,
}

impl Player {
    /// Ouvre une vidéo et affiche sa première image, en pause. Échoue tout
    /// de suite si le format n'est pas lisible ici.
    pub fn open(
        path: &Path,
        device: Option<String>,
        volume: f32,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let file = File::open(path)?;
        let size = file.metadata()?.len();
        let reader = mp4::Mp4Reader::read_header(BufReader::new(file), size)
            .map_err(|_| anyhow!("ce n'est pas une vidéo MP4"))?;
        let video = find_video(&reader)?;
        let audio = find_audio(&reader);
        let duration = reader.duration().as_secs_f64();
        new_decoder().map_err(|e| anyhow!("décodeur vidéo indisponible : {e}"))?;

        let state = Arc::new(Mutex::new(State {
            status: Status {
                duration,
                ..Status::default()
            },
            volume,
            ..State::default()
        }));
        let shared = state.clone();
        let thread = std::thread::Builder::new()
            .name("video".into())
            .spawn(move || run(reader, video, audio, device, shared, wake))?;
        Ok(Self {
            state,
            thread: Some(thread),
        })
    }

    /// Ouvre un fichier son (MP3, WAV, OGG, FLAC, M4A), en pause.
    pub fn open_audio(
        path: &Path,
        device: Option<String>,
        volume: f32,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let format = symphonia::default::get_probe()
            .format(&hint, source, &Default::default(), &Default::default())
            .map_err(|_| anyhow!("ce fichier n'est pas un son lisible ici"))?
            .format;
        let track = format.default_track().context("aucune piste son")?;
        let params = &track.codec_params;
        let decoder = symphonia::default::get_codecs()
            .make(params, &DecoderOptions::default())
            .map_err(|_| anyhow!("ce format de son n'est pas lisible ici"))?;
        let base = params
            .time_base
            .or(params.sample_rate.map(|r| TimeBase::new(1, r)))
            .context("durée inconnue")?;
        let duration = params.n_frames.map_or(0.0, |n| seconds(base, n));
        let song = Song {
            track: track.id,
            base,
            format,
            decoder,
        };
        let state = Arc::new(Mutex::new(State {
            status: Status {
                duration,
                ..Status::default()
            },
            volume,
            ..State::default()
        }));
        let shared = state.clone();
        let thread = std::thread::Builder::new()
            .name("son".into())
            .spawn(move || run_audio(song, device, shared, wake))?;
        Ok(Self {
            state,
            thread: Some(thread),
        })
    }

    /// Relit un extrait encore en mémoire, en pause.
    pub fn open_cut(
        cut: Arc<Cut>,
        device: Option<String>,
        volume: f32,
        wake: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let duration = cut.seconds();
        let state = Arc::new(Mutex::new(State {
            status: Status {
                duration,
                ..Status::default()
            },
            volume,
            range: (0.0, duration),
            ..State::default()
        }));
        let shared = state.clone();
        let thread = std::thread::Builder::new()
            .name("extrait".into())
            .spawn(move || run_cut(cut, device, shared, wake))?;
        Ok(Self {
            state,
            thread: Some(thread),
        })
    }

    /// La partie d'un extrait à jouer en boucle.
    pub fn set_range(&self, from: f64, to: f64) {
        self.with(|s| s.range = (from, to));
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn status(&self) -> Status {
        self.with(|s| s.status.clone())
    }

    /// Dernière image décodée.
    pub fn frame(&self) -> Option<Arc<Frame>> {
        self.with(|s| s.frame.clone())
    }

    pub fn set_playing(&self, playing: bool) {
        self.with(|s| {
            if playing && s.status.ended {
                s.seek = Some(0.0);
            }
            s.status.playing = playing;
        });
    }

    pub fn seek(&self, seconds: f64) {
        self.with(|s| s.seek = Some(seconds));
    }

    pub fn set_volume(&self, volume: f32) {
        self.with(|s| s.volume = volume);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.with(|s| s.stop = true);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Décodeur qui garde les images en attente de réordonnancement (images B)
/// au lieu de les vider après chaque paquet.
fn new_decoder() -> Result<Decoder, openh264::Error> {
    let config = DecoderConfig::new().flush_after_decode(Flush::NoFlush);
    Decoder::with_api_config(OpenH264API::from_source(), config)
}

fn find_video(reader: &Reader) -> Result<Video> {
    let mut other = false;
    for t in reader.tracks().values() {
        if !matches!(t.track_type(), Ok(mp4::TrackType::Video)) {
            continue;
        }
        if !matches!(t.media_type(), Ok(mp4::MediaType::H264)) {
            other = true;
            continue;
        }
        let stbl = &t.trak.mdia.minf.stbl;
        let avc1 = stbl.stsd.avc1.as_ref().context("piste vidéo incomplète")?;
        let mut header = Vec::new();
        for set in [t.sequence_parameter_set()?, t.picture_parameter_set()?] {
            header.extend_from_slice(&[0, 0, 0, 1]);
            header.extend_from_slice(set);
        }
        return Ok(Video {
            track: Track {
                id: t.track_id(),
                timescale: t.timescale().max(1) as f64,
                count: t.sample_count(),
            },
            header,
            nal_len: (avc1.avcc.length_size_minus_one & 3) as usize + 1,
            sync: stbl
                .stss
                .as_ref()
                .map(|s| s.entries.clone())
                .unwrap_or_default(),
        });
    }
    if other {
        bail!("format vidéo non pris en charge par le lecteur intégré (H.264 uniquement)");
    }
    bail!("aucune piste vidéo")
}

/// Piste son AAC, si elle existe et se décode ici (sinon lecture muette).
fn find_audio(reader: &Reader) -> Option<Audio> {
    reader.tracks().values().find_map(|t| {
        if !matches!(t.media_type(), Ok(mp4::MediaType::AAC)) {
            return None;
        }
        let (profile, freq, chans) = (
            t.audio_profile().ok()? as u8,
            t.sample_freq_index().ok()?,
            t.channel_config().ok()? as u8,
        );
        let index = freq as u8;
        // AudioSpecificConfig : type d'objet (5 bits), fréquence (4), canaux (4).
        let config = [(profile << 3) | (index >> 1), (index << 7) | (chans << 3)];
        let mut params = CodecParameters::new();
        params
            .for_codec(CODEC_TYPE_AAC)
            .with_sample_rate(freq.freq())
            .with_channels(if chans == 1 {
                Channels::FRONT_LEFT
            } else {
                Channels::FRONT_LEFT | Channels::FRONT_RIGHT
            })
            .with_extra_data(Box::new(config));
        let decoder = AacDecoder::try_new(&params, &DecoderOptions::default()).ok()?;
        Some(Audio {
            track: Track {
                id: t.track_id(),
                timescale: t.timescale().max(1) as f64,
                count: t.sample_count(),
            },
            decoder,
        })
    })
}

/// Dernier échantillon de la piste qui commence à `seconds` ou avant.
fn sample_at(reader: &mut Reader, track: &Track, seconds: f64) -> u32 {
    let target = (seconds * track.timescale) as u64;
    let (mut lo, mut hi) = (1u32, track.count.max(1));
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        match reader.read_sample(track.id, mid) {
            Ok(Some(s)) if s.start_time <= target => lo = mid,
            _ => hi = mid - 1,
        }
    }
    lo
}

/// Rééchantillonnage linéaire vers la carte son, en mono.
#[derive(Default)]
struct Resampler {
    phase: f64,
    last: f32,
}

impl Resampler {
    fn feed(
        &mut self,
        input: &[f32],
        channels: usize,
        from: u32,
        to: u32,
        gain: f32,
        out: &mut Vec<f32>,
    ) {
        let step = from as f64 / to.max(1) as f64;
        let channels = channels.max(1);
        let mono = |i: usize| -> f32 {
            let frame = &input[i * channels..(i + 1) * channels];
            frame.iter().sum::<f32>() / channels as f32
        };
        let frames = input.len() / channels;
        // `phase` est la position dans l'entrée ; -1 désigne `last`.
        while self.phase < frames as f64 - 1.0 {
            let i = self.phase.floor();
            let frac = (self.phase - i) as f32;
            let a = if i < 0.0 { self.last } else { mono(i as usize) };
            let b = mono((i + 1.0) as usize);
            out.push((a + (b - a) * frac) * gain);
            self.phase += step;
        }
        if frames > 0 {
            self.last = mono(frames - 1);
            self.phase -= frames as f64;
        }
    }
}

fn run(
    mut reader: Reader,
    video: Video,
    mut audio: Option<Audio>,
    device: Option<String>,
    state: Arc<Mutex<State>>,
    wake: impl Fn(),
) {
    let Ok(mut decoder) = new_decoder() else {
        return;
    };
    let mut output = audio
        .as_ref()
        .and_then(|_| PlayerOutput::open(&device).ok());
    let mut resampler = Resampler::default();
    let duration = state.lock().map(|s| s.status.duration).unwrap_or(0.0);

    let (mut v_next, mut a_next) = (1u32, 1u32);
    let mut ready: VecDeque<(f64, Frame)> = VecDeque::new();
    // Les images sortent du décodeur dans l'ordre d'affichage : chacune
    // prend le plus petit horodatage encore en attente.
    let mut stamps: BinaryHeap<Reverse<i64>> = BinaryHeap::new();
    let mut skip_until = 0.0f64;
    let mut clock_base = 0.0f64;
    let mut clock_at: Option<Instant> = None;
    // Montrer la prochaine image sans attendre l'horloge (ouverture, saut).
    let mut force_show = true;
    let mut flushed = false;
    let mut serial = 0u64;
    let mut annexb: Vec<u8> = Vec::new();
    let mut pcm: Vec<f32> = Vec::new();

    loop {
        if let Some(out) = &mut output {
            out.revive();
        }
        let (playing, volume) = {
            let Ok(mut s) = state.lock() else { return };
            if s.stop {
                return;
            }
            if let Some(t) = s.seek.take() {
                let t = t.clamp(0.0, (duration - 0.05).max(0.0));
                let at = sample_at(&mut reader, &video.track, t);
                v_next = match video.sync.partition_point(|&k| k <= at) {
                    0 if !video.sync.is_empty() => 1,
                    n if !video.sync.is_empty() => video.sync[n - 1],
                    _ => at,
                };
                if let Some(a) = &audio {
                    a_next = sample_at(&mut reader, &a.track, t);
                }
                if let Ok(d) = new_decoder() {
                    decoder = d;
                }
                ready.clear();
                stamps.clear();
                resampler = Resampler::default();
                skip_until = t;
                clock_base = t;
                clock_at = None;
                force_show = true;
                flushed = false;
                s.status.ended = false;
                s.status.position = t;
            }
            (s.status.playing, s.volume)
        };
        match (playing, clock_at) {
            (true, None) => clock_at = Some(Instant::now()),
            (false, Some(at)) => {
                clock_base += at.elapsed().as_secs_f64();
                clock_at = None;
            }
            _ => {}
        }
        let clock = clock_base + clock_at.map_or(0.0, |at| at.elapsed().as_secs_f64());
        if !playing && !force_show {
            std::thread::sleep(Duration::from_millis(25));
            continue;
        }

        // Son : on garde un quart de seconde d'avance dans la file.
        if playing && let (Some(a), Some(out)) = (&mut audio, &mut output) {
            while a_next <= a.track.count {
                let Ok(Some(sample)) = reader.read_sample(a.track.id, a_next) else {
                    a_next += 1;
                    continue;
                };
                let at = sample.start_time as f64 / a.track.timescale;
                if at > clock + 0.25 || out.vacant() < out.rate as usize / 8 {
                    break;
                }
                a_next += 1;
                if at < clock - 0.3 {
                    continue;
                }
                let packet = Packet::new_from_slice(
                    0,
                    sample.start_time,
                    sample.duration as u64,
                    &sample.bytes,
                );
                if let Ok(decoded) = a.decoder.decode(&packet) {
                    let spec = *decoded.spec();
                    let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
                    buf.copy_interleaved_ref(decoded);
                    pcm.clear();
                    resampler.feed(
                        buf.samples(),
                        spec.channels.count(),
                        spec.rate,
                        out.rate,
                        volume,
                        &mut pcm,
                    );
                    out.push(&pcm);
                }
            }
        }

        // Image : on décode une image d'avance.
        if ready.is_empty() {
            if v_next <= video.track.count {
                let sample = reader.read_sample(video.track.id, v_next).ok().flatten();
                v_next += 1;
                let Some(sample) = sample else { continue };
                annexb.clear();
                if sample.is_sync {
                    annexb.extend_from_slice(&video.header);
                }
                let mut data = &sample.bytes[..];
                while data.len() > video.nal_len {
                    let len = data[..video.nal_len]
                        .iter()
                        .fold(0usize, |n, &b| (n << 8) | b as usize);
                    let end = (video.nal_len + len).min(data.len());
                    annexb.extend_from_slice(&[0, 0, 0, 1]);
                    annexb.extend_from_slice(&data[video.nal_len..end]);
                    data = &data[end..];
                }
                stamps.push(Reverse(
                    sample.start_time as i64 + sample.rendering_offset as i64,
                ));
                if let Ok(Some(yuv)) = decoder.decode(&annexb) {
                    let at = stamps
                        .pop()
                        .map_or(0.0, |Reverse(t)| t as f64 / video.track.timescale);
                    // Images d'avant le point demandé, ou en retard : on ne
                    // perd pas de temps à les convertir.
                    let late = !force_show && at < clock - 0.15;
                    if at + 1e-6 >= skip_until && !late {
                        serial += 1;
                        ready.push_back((at, to_frame(&yuv, serial)));
                    }
                }
            } else if !flushed {
                flushed = true;
                if let Ok(rest) = decoder.flush_remaining() {
                    for yuv in rest {
                        let at = stamps
                            .pop()
                            .map_or(0.0, |Reverse(t)| t as f64 / video.track.timescale);
                        serial += 1;
                        ready.push_back((at, to_frame(&yuv, serial)));
                    }
                }
            } else if force_show || clock >= duration {
                // Fin de la vidéo.
                force_show = false;
                clock_base = duration;
                clock_at = None;
                if let Ok(mut s) = state.lock() {
                    s.status.playing = false;
                    s.status.ended = true;
                    s.status.position = duration;
                }
                wake();
                continue;
            } else {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        match ready.front() {
            Some(&(at, _)) if force_show || at <= clock => {
                let (at, frame) = ready.pop_front().expect("image présente");
                if force_show {
                    // L'horloge repart de l'image montrée.
                    clock_base = at;
                    if clock_at.is_some() {
                        clock_at = Some(Instant::now());
                    }
                    force_show = false;
                }
                if let Ok(mut s) = state.lock() {
                    s.frame = Some(Arc::new(frame));
                    s.status.position = at;
                }
                wake();
            }
            Some(&(at, _)) => {
                std::thread::sleep(Duration::from_secs_f64((at - clock).clamp(0.001, 0.01)));
            }
            None => {}
        }
    }
}

fn run_cut(cut: Arc<Cut>, device: Option<String>, state: Arc<Mutex<State>>, wake: impl Fn()) {
    const RATE: usize = 48_000;
    const CHUNK: usize = RATE / 50;
    let sound = cut.mix();
    let mut output = (!sound.is_empty())
        .then(|| PlayerOutput::open(&device).ok())
        .flatten();
    let mut resampler = Resampler::default();
    let mut pcm: Vec<f32> = Vec::new();
    let mut reel = Reel::new(cut);
    let mut heard = 0usize;
    let mut base = 0.0f64;
    let mut since: Option<Instant> = None;
    // Les images jusqu'au moment demandé ne sont pas toutes décodées.
    let mut behind = true;
    let mut fresh = false;
    let mut serial = 0u64;
    let mut told = Instant::now();
    loop {
        if let Some(out) = &mut output {
            out.revive();
        }
        let (playing, volume, range) = {
            let Ok(mut s) = state.lock() else { return };
            if s.stop {
                return;
            }
            let clock = base + since.map_or(0.0, |at| at.elapsed().as_secs_f64());
            let over = s.status.playing && since.is_some() && clock >= s.range.1;
            let to = s.seek.take().or(over.then_some(s.range.0));
            if let Some(t) = to {
                base = t.clamp(0.0, s.status.duration);
                since = None;
                heard = (base * RATE as f64) as usize;
                resampler = Resampler::default();
                behind = true;
                s.status.position = base;
            }
            (s.status.playing, s.volume, s.range)
        };
        // L'horloge attend l'image demandée.
        match (playing && !behind, since) {
            (true, None) => since = Some(Instant::now()),
            (false, Some(at)) => {
                base += at.elapsed().as_secs_f64();
                heard = (base * RATE as f64) as usize;
                since = None;
            }
            _ => {}
        }
        let clock = base + since.map_or(0.0, |at| at.elapsed().as_secs_f64());

        if since.is_some()
            && let Some(out) = &mut output
        {
            let end = (range.1 * RATE as f64) as usize;
            let ahead = ((clock + 0.25) * RATE as f64) as usize;
            // En retard, on reprend à l'heure plutôt que de tout rejouer.
            heard = heard.max((((clock - 0.1).max(0.0)) * RATE as f64) as usize);
            while heard < ahead.min(end) && out.vacant() >= out.rate as usize / 8 {
                let to = (heard + CHUNK).min(sound.len() / 2);
                if to <= heard {
                    break;
                }
                pcm.clear();
                let part = &sound[heard * 2..to * 2];
                resampler.feed(part, 2, RATE as u32, out.rate, volume, &mut pcm);
                out.push(&pcm);
                heard = to;
            }
        }

        // Quelques images à la fois : on répond vite à un nouveau saut, et la
        // recherche se voit à l'écran.
        let start = Instant::now();
        behind = loop {
            if !reel.step(clock) {
                break false;
            }
            fresh = true;
            if start.elapsed() > Duration::from_millis(60) {
                break true;
            }
        };
        let picture = if fresh { reel.picture() } else { None };
        let changed = picture.is_some();
        fresh = false;
        if let Ok(mut s) = state.lock() {
            if let Some(([width, height], rgba)) = picture {
                serial += 1;
                s.frame = Some(Arc::new(Frame {
                    rgba,
                    width,
                    height,
                    serial,
                }));
            }
            if s.seek.is_none() {
                s.status.position = clock;
            }
        }
        if changed || (since.is_some() && told.elapsed() > Duration::from_millis(30)) {
            told = Instant::now();
            wake();
        }
        if !behind {
            let nap = if playing { 5 } else { 15 };
            std::thread::sleep(Duration::from_millis(nap));
        }
    }
}

fn run_audio(mut song: Song, device: Option<String>, state: Arc<Mutex<State>>, wake: impl Fn()) {
    let mut output = PlayerOutput::open(&device).ok();
    let mut resampler = Resampler::default();
    let mut pcm: Vec<f32> = Vec::new();
    let mut base = 0.0f64;
    let mut since: Option<Instant> = None;
    let mut pending: Option<Packet> = None;
    // Fin du dernier morceau décodé, et de tout le fichier une fois atteinte.
    let mut end = 0.0f64;
    let mut over = false;
    let mut told = Instant::now();
    loop {
        if let Some(out) = &mut output {
            out.revive();
        }
        let (playing, volume) = {
            let Ok(mut s) = state.lock() else { return };
            if s.stop {
                return;
            }
            if let Some(t) = s.seek.take() {
                let last = (s.status.duration - 0.05).max(0.0);
                let t = t.clamp(0.0, last);
                let to = SeekTo::Time {
                    time: Time::from(t),
                    track_id: Some(song.track),
                };
                let at = song.format.seek(SeekMode::Accurate, to);
                song.decoder.reset();
                resampler = Resampler::default();
                pending = None;
                base = at.map_or(t, |a| seconds(song.base, a.actual_ts));
                since = None;
                end = base;
                over = false;
                s.status.ended = false;
                s.status.position = base;
            }
            (s.status.playing, s.volume)
        };
        match (playing, since) {
            (true, None) => since = Some(Instant::now()),
            (false, Some(at)) => {
                base += at.elapsed().as_secs_f64();
                since = None;
            }
            _ => {}
        }
        if !playing {
            std::thread::sleep(Duration::from_millis(25));
            continue;
        }
        let clock = base + since.map_or(0.0, |at| at.elapsed().as_secs_f64());
        // Un quart de seconde d'avance dans la file de la carte son.
        while !over {
            let packet = match pending.take() {
                Some(p) => p,
                None => match song.format.next_packet() {
                    Ok(p) if p.track_id() == song.track => p,
                    Ok(_) => continue,
                    Err(_) => {
                        over = true;
                        break;
                    }
                },
            };
            let at = seconds(song.base, packet.ts());
            let full = output
                .as_ref()
                .is_some_and(|o| o.vacant() < o.rate as usize / 4);
            if at > clock + 0.25 || full {
                pending = Some(packet);
                break;
            }
            end = seconds(song.base, packet.ts() + packet.dur());
            let Ok(decoded) = song.decoder.decode(&packet) else {
                continue;
            };
            let Some(out) = &mut output else { continue };
            let spec = *decoded.spec();
            let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            buf.copy_interleaved_ref(decoded);
            pcm.clear();
            resampler.feed(
                buf.samples(),
                spec.channels.count(),
                spec.rate,
                out.rate,
                volume,
                &mut pcm,
            );
            out.push(&pcm);
        }
        let ended = over && clock >= end;
        if let Ok(mut s) = state.lock() {
            s.status.duration = s.status.duration.max(end);
            s.status.position = if ended { s.status.duration } else { clock };
            if ended {
                s.status.playing = false;
                s.status.ended = true;
                base = end;
                since = None;
            }
        }
        if ended || told.elapsed() > Duration::from_millis(200) {
            told = Instant::now();
            wake();
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn to_frame(yuv: &openh264::decoder::DecodedYUV<'_>, serial: u64) -> Frame {
    let (width, height) = yuv.dimensions();
    let mut rgba = vec![0u8; width * height * 4];
    yuv.write_rgba8(&mut rgba);
    Frame {
        rgba,
        width,
        height,
        serial,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < Duration::from_secs(15),
                "délai dépassé : {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn plays_an_mp4() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/essai.mp4");
        let player = Player::open(&path, None, 1.0, || {}).expect("ouverture");
        // Première image affichée sans lancer la lecture.
        wait("première image", || player.frame().is_some());
        let first = player.frame().unwrap();
        assert_eq!((first.width, first.height), (320, 180));
        assert!(first.rgba.iter().any(|&b| b > 40), "image noire");
        let status = player.status();
        assert!(
            !status.playing && (status.duration - 2.0).abs() < 0.2,
            "durée {}",
            status.duration
        );

        // Lecture jusqu'au bout, à vitesse réelle.
        let start = Instant::now();
        player.set_playing(true);
        wait("fin de la vidéo", || player.status().ended);
        let took = start.elapsed().as_secs_f64();
        assert!((1.5..4.0).contains(&took), "lecture en {took:.2} s");
        let shown = player.frame().unwrap().serial;
        assert!(shown >= 40, "images décodées : {shown}");

        // Saut au milieu, en pause : l'image demandée s'affiche.
        let before = player.frame().unwrap().serial;
        player.seek(1.0);
        wait("image après le saut", || {
            player.frame().unwrap().serial != before
        });
        let status = player.status();
        assert!(
            (status.position - 1.0).abs() < 0.1,
            "position {}",
            status.position
        );
        assert!(!status.ended);
    }

    #[test]
    fn plays_a_sound_file() {
        let path = std::env::temp_dir().join(format!("zogmate-son-{}.wav", std::process::id()));
        let samples: Vec<i16> = (0..48_000).map(|i| ((i % 100) * 50) as i16).collect();
        // WAV mono, 32 kHz, 16 bits.
        const RATE: u32 = 32_000;
        let data = samples.len() as u32 * 2;
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        for v in [16, 1 | 1 << 16, RATE, RATE * 2, 2 | 16 << 16] {
            wav.extend(v.to_le_bytes());
        }
        wav.extend(b"data");
        wav.extend(data.to_le_bytes());
        wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        std::fs::write(&path, wav).unwrap();
        let length = samples.len() as f64 / RATE as f64;
        let player = Player::open_audio(&path, None, 1.0, || {}).expect("ouverture");
        let status = player.status();
        assert!(!status.playing && (status.duration - length).abs() < 0.05);
        player.seek(length - 0.5);
        let start = Instant::now();
        player.set_playing(true);
        wait("fin du son", || player.status().ended);
        let took = start.elapsed().as_secs_f64();
        assert!((0.3..2.0).contains(&took), "lecture en {took:.2} s");
        // Relancé après la fin, il repart du début.
        player.set_playing(true);
        wait("reprise", || {
            !player.status().ended && player.status().position < 0.5
        });
        drop(player);
        let _ = std::fs::remove_file(path);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(Player::open_audio(&path, None, 1.0, || {}).is_err());
    }

    #[test]
    fn refuses_other_files() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        assert!(Player::open(&path, None, 1.0, || {}).is_err());
    }
}

#[cfg(test)]
mod audio_tests {
    use super::*;

    #[test]
    fn decodes_the_sound_track() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/essai.mp4");
        let file = File::open(&path).unwrap();
        let size = file.metadata().unwrap().len();
        let mut reader = mp4::Mp4Reader::read_header(BufReader::new(file), size).unwrap();
        let mut audio = find_audio(&reader).expect("piste son");
        let (mut resampler, mut out) = (Resampler::default(), Vec::new());
        let mut frames = 0usize;
        for id in 1..=audio.track.count {
            let sample = reader.read_sample(audio.track.id, id).unwrap().unwrap();
            let packet =
                Packet::new_from_slice(0, sample.start_time, sample.duration as u64, &sample.bytes);
            let decoded = audio.decoder.decode(&packet).expect("décodage AAC");
            let spec = *decoded.spec();
            frames += decoded.frames();
            let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
            buf.copy_interleaved_ref(decoded);
            resampler.feed(
                buf.samples(),
                spec.channels.count(),
                spec.rate,
                48_000,
                1.0,
                &mut out,
            );
        }
        // Deux secondes de sinus à 44,1 kHz, ramenées à 48 kHz.
        assert!((80_000..96_000).contains(&frames), "{frames} échantillons");
        let expected = frames as f64 * 48_000.0 / 44_100.0;
        assert!(
            (out.len() as f64 - expected).abs() < 50.0,
            "{} pour {expected}",
            out.len()
        );
        let rms = (out.iter().map(|s| s * s).sum::<f32>() / out.len() as f32).sqrt();
        assert!(rms > 0.02, "son trop faible : {rms}");
    }
}

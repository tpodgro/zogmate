//! Réglage du micro, en direct : on s'entend, on voit quand le micro s'ouvre,
//! et Zogmate propose un volume et un seuil d'après la voix.

use crate::audio::{Controls, LEVEL, Microphone, PlayerOutput, rms_db};
use crate::dsp::{self, Limiter, Resampler};
use crate::voice::{Chain, Heard, Lead, Opener};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_proto::{FRAME_SAMPLES, SAMPLE_RATE};

/// Niveau d'une voix bien réglée, en décibels, mesuré sur ses voyelles.
pub const TARGET_DB: f32 = -22.0;
/// Écart qui ne s'entend presque pas : on n'y touche pas, et on ne corrige que
/// ce qui le dépasse.
const EASE_DB: f32 = 5.0;
/// Correction la plus forte que le calibrage s'autorise, dans les deux sens. Un
/// écart plus grand vient du micro ou de Windows, pas de la voix.
const MOST_DB: f32 = 12.0;
/// Volumes de micro possibles à la main, en décibels.
pub const GAINS: std::ops::RangeInclusive<f32> = -15.0..=30.0;
/// Bruit de la pièce qu'on retient : les 10 dernières secondes sans voix.
const NOISE_FRAMES: usize = 500;
/// Voix qu'il faut avant de proposer un réglage (4 s de voyelles, soit une
/// dizaine de secondes de lecture), et ce qu'on en retient ensuite : plus on
/// parle, plus la proposition est juste.
const VOICE_FRAMES: usize = 200;
const VOICE_KEPT: usize = 1000;
/// Ce qu'on peut réécouter : les 8 dernières secondes.
const SOUND_FRAMES: usize = 400;

/// Ce que donne un calibrage réussi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub gain_db: f32,
    /// Seuil de déclenchement, mesuré comme la voix : avant ce volume.
    pub vad_db: i32,
    /// Le bruit de la pièce est presque aussi fort que la voix.
    pub noisy: bool,
}

/// Ce que le micro donne en ce moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Volume, avant celui donné au micro : c'est lui qu'on compare au seuil.
    pub level: f32,
    /// Une voix est reconnue.
    pub voice: bool,
    /// Les autres m'entendraient.
    pub open: bool,
    /// Part de voix déjà entendue pour proposer un réglage, de 0 à 1.
    pub part: f32,
    /// Volume moyen de ma voix, avant celui donné au micro.
    pub speech: Option<f32>,
    pub tuning: Option<Tuning>,
}

/// Moyenne en puissance de niveaux en décibels.
fn mean_db(levels: impl Iterator<Item = f32>) -> Option<f32> {
    let (mut sum, mut n) = (0f64, 0u32);
    for l in levels {
        sum += 10f64.powf(l as f64 / 10.0);
        n += 1;
    }
    (n > 0).then(|| 10.0 * (sum / n as f64).log10() as f32)
}

/// Niveau du bruit de la pièce : presque toutes les trames sont en dessous. Un
/// claquement isolé ne compte pas.
fn floor_db(noise: &[f32]) -> f32 {
    let mut sorted = noise.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.get(sorted.len() * 8 / 10).copied().unwrap_or(-90.0)
}

/// En dessous, une trame n'est sûrement pas de la voix.
fn voiced_above(floor: f32) -> f32 {
    (floor + 8.0).clamp(-65.0, -25.0)
}

/// Reconnaît une voix à sa hauteur : une voyelle se répète de 80 à 400 fois par
/// seconde, à n'importe quel volume. Un souffle, un clavier ou un ventilateur
/// ne se répètent pas ainsi.
struct Ear {
    /// Les 40 dernières millisecondes, à 8 kHz.
    past: [f32; Ear::LEN],
}

impl Default for Ear {
    fn default() -> Self {
        Self {
            past: [0.0; Ear::LEN],
        }
    }
}

impl Ear {
    const DOWN: usize = 6;
    const STEP: usize = FRAME_SAMPLES / Self::DOWN;
    const LEN: usize = 2 * Self::STEP;
    const LAGS: std::ops::RangeInclusive<usize> = 20..=100;

    fn hears_voice(&mut self, frame: &[f32]) -> bool {
        self.past.copy_within(Self::STEP.., 0);
        let new = frame.chunks(Self::DOWN);
        for (p, part) in self.past[Self::STEP..].iter_mut().zip(new) {
            *p = part.iter().sum::<f32>() / part.len() as f32;
        }
        let mean = self.past.iter().sum::<f32>() / Self::LEN as f32;
        let x: Vec<f32> = self.past.iter().map(|s| s - mean).collect();
        Self::LAGS.into_iter().any(|lag| {
            let (mut both, mut a, mut b) = (0f32, 1e-9f32, 1e-9f32);
            for (l, r) in x.iter().zip(&x[lag..]) {
                both += l * r;
                a += l * l;
                b += r * r;
            }
            both > 0.7 * (a * b).sqrt()
        })
    }
}

/// Volume d'une voix, d'après le niveau des trames où on la reconnaît.
fn speech_db(voice: &[f32]) -> Option<f32> {
    let rough = mean_db(voice.iter().copied())?;
    // Deuxième passage : les fins de mots n'abaissent pas la moyenne.
    mean_db(voice.iter().copied().filter(|l| *l > rough - 10.0))
}

fn tune(floor: f32, voice: &[f32]) -> Option<Tuning> {
    let voice = speech_db(voice)?;
    let off = TARGET_DB - voice;
    let gain = off - off.clamp(-EASE_DB, EASE_DB);
    let gain_db = (gain.clamp(-MOST_DB, MOST_DB) * 2.0).round() / 2.0;
    // Une fin de phrase douce doit encore passer, le bruit de la pièce non.
    let vad_db = (voice - 22.0).max(floor + 8.0).min(voice - 10.0);
    Some(Tuning {
        gain_db,
        vad_db: vad_db.clamp(-65.0, -20.0).round() as i32,
        noisy: voice - floor < 12.0,
    })
}

fn push(list: &mut VecDeque<f32>, value: f32, most: usize) {
    if list.len() == most {
        list.pop_front();
    }
    list.push_back(value);
}

struct Take {
    noise: VecDeque<f32>,
    /// Niveau des trames où l'on reconnaît une voix.
    voice: VecDeque<f32>,
    ear: Ear,
    now: Heard,
    open: bool,
    /// Ce que les autres auraient entendu.
    sound: VecDeque<[f32; FRAME_SAMPLES]>,
    error: Option<String>,
}

impl Default for Take {
    fn default() -> Self {
        Self {
            noise: VecDeque::new(),
            voice: VecDeque::new(),
            ear: Ear::default(),
            now: Heard {
                level: -90.0,
                voice: 0.0,
            },
            open: false,
            sound: VecDeque::new(),
            error: None,
        }
    }
}

impl Take {
    fn floor(&self) -> f32 {
        floor_db(&self.noise.iter().copied().collect::<Vec<_>>())
    }

    /// `frame` : le micro traité, avant son volume.
    fn learn(&mut self, frame: &[f32], heard: Heard) {
        self.now = heard;
        let voice = self.ear.hears_voice(frame);
        if !voice && heard.voice < 0.3 {
            push(&mut self.noise, heard.level, NOISE_FRAMES);
        } else if voice && heard.voice > 0.5 && heard.level > voiced_above(self.floor()) {
            push(&mut self.voice, heard.level, VOICE_KEPT);
        }
    }

    fn keep(&mut self, frame: [f32; FRAME_SAMPLES]) {
        if self.sound.len() == SOUND_FRAMES {
            self.sound.pop_front();
        }
        self.sound.push_back(frame);
    }

    fn tuning(&self) -> Option<Tuning> {
        let voice: Vec<f32> = self.voice.iter().copied().collect();
        (voice.len() >= VOICE_FRAMES)
            .then(|| tune(self.floor(), &voice))
            .flatten()
    }
}

/// Le micro ouvert le temps du réglage. Il se ferme avec cet objet, et
/// personne ne m'entend en attendant.
pub struct Calibration {
    take: Arc<Mutex<Take>>,
    stop: Arc<AtomicBool>,
    live: Arc<AtomicBool>,
    controls: Arc<Controls>,
    replay: Option<Arc<AtomicBool>>,
}

impl Drop for Calibration {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.controls.testing.store(false, Ordering::Relaxed);
        self.hush();
    }
}

/// Retour de sa voix : le plus court possible, sans trou.
struct Monitor {
    out: PlayerOutput,
    resampler: Resampler,
    ready: Vec<f32>,
    room: usize,
}

impl Monitor {
    fn open(output: &Option<String>) -> anyhow::Result<Self> {
        let out = PlayerOutput::open(output)?;
        Ok(Self {
            resampler: Resampler::new(SAMPLE_RATE, out.rate),
            room: out.vacant(),
            out,
            ready: Vec::new(),
        })
    }

    fn play(&mut self, frame: &[f32]) {
        self.ready.clear();
        self.resampler.process(frame, &mut self.ready);
        self.ready.iter_mut().for_each(|s| *s *= LEVEL);
        let late = self.room - self.out.vacant();
        if late == 0 {
            // Un peu d'avance, sinon chaque irrégularité s'entend.
            self.out.push(&vec![0.0; self.out.rate as usize / 50]);
        }
        if late < self.out.rate as usize / 8 {
            self.out.push(&self.ready);
        }
    }
}

impl Calibration {
    pub fn open(
        device: Option<String>,
        output: Option<String>,
        controls: Arc<Controls>,
        wake: impl Fn() + Send + 'static,
    ) -> Self {
        let take: Arc<Mutex<Take>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let live = Arc::new(AtomicBool::new(false));
        controls.testing.store(true, Ordering::Relaxed);
        let (shared, stopped) = (take.clone(), stop.clone());
        let (aloud, set) = (live.clone(), controls.clone());
        let thread = std::thread::Builder::new().name("zog-calibrage".into());
        let started = thread.spawn(move || {
            let fail = |e: anyhow::Error| {
                if let Ok(mut t) = shared.lock() {
                    t.error = Some(format!("{e:#}"));
                }
                wake();
            };
            let mut mic = match input(&device) {
                Ok(m) => m,
                Err(e) => return fail(e),
            };
            let (mut chain, mut opener, mut limiter) =
                (Chain::default(), Opener::default(), Limiter::default());
            let mut lead = Lead::default();
            let mut monitor: Option<Monitor> = None;
            let mut was_open = false;
            let mut gain = set.mic_gain();
            let mut frame = [0f32; FRAME_SAMPLES];
            while !stopped.load(Ordering::Relaxed) {
                if !mic.next_frame(&mut frame) {
                    if mic.lost() {
                        // Débranché : on attend qu'il revienne.
                        match input(&device) {
                            Ok(m) => crate::link::discard(std::mem::replace(&mut mic, m)),
                            Err(_) => std::thread::sleep(Duration::from_millis(500)),
                        }
                    }
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }
                let heard = match &mic {
                    Input::Mic(_) => chain.process(&mut frame, &set.treatment),
                    Input::Fake { .. } => Heard {
                        level: rms_db(&frame),
                        voice: if rms_db(&frame) > -50.0 { 1.0 } else { 0.0 },
                    },
                };
                let threshold = set.vad_db.load(Ordering::Relaxed) as f32;
                let open = opener.hears(set.treatment.gate(), threshold, heard);
                let clean = frame;
                let from = std::mem::replace(&mut gain, set.mic_gain());
                dsp::ramp(&mut frame, from, gain);
                // Même début et même fin que ce qu'entendent les autres.
                if open && !was_open {
                    dsp::fade_in(&mut frame, 1);
                } else if !open && was_open {
                    dsp::fade_out(&mut frame);
                } else if !open {
                    lead.keep(&frame);
                    frame.fill(0.0);
                }
                limiter.process(&mut frame);
                if let Ok(mut t) = shared.lock() {
                    t.learn(&clean, heard);
                    if open && !was_open {
                        for (early, slot) in lead.take().zip(last_three(&mut t.sound)) {
                            *slot = early;
                        }
                    }
                    t.open = open;
                    t.keep(frame);
                }
                was_open = open;
                if !aloud.load(Ordering::Relaxed) {
                    monitor = None;
                } else {
                    if monitor.as_ref().is_none_or(|m| m.out.lost()) {
                        match Monitor::open(&output) {
                            Ok(m) => monitor = Some(m),
                            Err(e) => {
                                aloud.store(false, Ordering::Relaxed);
                                tracing::warn!("retour de la voix : {e:#}");
                            }
                        }
                    }
                    if let Some(m) = &mut monitor {
                        m.play(&frame);
                    }
                }
                wake();
            }
        });
        if let Err(e) = started
            && let Ok(mut t) = take.lock()
        {
            t.error = Some(e.to_string());
        }
        Self {
            take,
            stop,
            live,
            controls,
            replay: None,
        }
    }

    pub fn reading(&self) -> Reading {
        let t = self.take.lock().unwrap_or_else(|e| e.into_inner());
        let speech = (t.voice.len() >= VOICE_FRAMES / 4)
            .then(|| speech_db(&t.voice.iter().copied().collect::<Vec<_>>()))
            .flatten();
        Reading {
            level: t.now.level,
            voice: t.now.voice > 0.5,
            open: t.open,
            part: (t.voice.len() as f32 / VOICE_FRAMES as f32).min(1.0),
            speech,
            tuning: t.tuning(),
        }
    }

    pub fn error(&self) -> Option<String> {
        self.take.lock().ok()?.error.clone()
    }

    /// Retour de ma voix en direct.
    pub fn live(&self) -> bool {
        self.live.load(Ordering::Relaxed)
    }

    pub fn set_live(&mut self, on: bool) {
        self.hush();
        self.live.store(on, Ordering::Relaxed);
    }

    pub fn playing(&self) -> bool {
        self.replay
            .as_ref()
            .is_some_and(|r| !r.load(Ordering::Relaxed))
    }

    pub fn hush(&mut self) {
        if let Some(r) = self.replay.take() {
            r.store(true, Ordering::Relaxed);
        }
    }

    /// Fait entendre les dernières secondes comme les autres les auraient
    /// entendues.
    pub fn play(&mut self, output: Option<String>, wake: impl Fn() + Send + 'static) {
        self.set_live(false);
        let Ok(sound) = self.take.lock().map(|t| {
            let quiet = |f: &&[f32; FRAME_SAMPLES]| f.iter().all(|s| *s == 0.0);
            let said = t.sound.iter().skip_while(quiet);
            said.flatten().copied().collect::<Vec<f32>>()
        }) else {
            return;
        };
        let over = Arc::new(AtomicBool::new(false));
        self.replay = Some(over.clone());
        let thread = std::thread::Builder::new().name("zog-reecoute".into());
        let _ = thread.spawn(move || {
            if let Ok(mut out) = PlayerOutput::open(&output) {
                let mut ready = Vec::new();
                Resampler::new(SAMPLE_RATE, out.rate).process(&sound, &mut ready);
                ready.iter_mut().for_each(|s| *s *= LEVEL);
                let end = Instant::now()
                    + Duration::from_secs_f32(ready.len() as f32 / out.rate as f32 + 0.3);
                let mut at = 0;
                while Instant::now() < end && !over.load(Ordering::Relaxed) {
                    let n = out.vacant().min(ready.len() - at);
                    out.push(&ready[at..at + n]);
                    at += n;
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
            over.store(true, Ordering::Relaxed);
            wake();
        });
    }
}

/// Les trois dernières trames, s'il y en a autant : le début du mot y reprend
/// sa place, comme à l'envoi.
fn last_three(
    sound: &mut VecDeque<[f32; FRAME_SAMPLES]>,
) -> impl Iterator<Item = &mut [f32; FRAME_SAMPLES]> {
    let from = sound.len().saturating_sub(3);
    sound.iter_mut().skip(from)
}

enum Input {
    Mic(Box<Microphone>),
    /// Voix imitée, pour essayer l'écran sans matériel.
    Fake {
        next: Instant,
        phase: f32,
        at: u32,
    },
}

fn input(device: &Option<String>) -> anyhow::Result<Input> {
    if std::env::var_os("ZOGMATE_TEST_TONE").is_some() {
        return Ok(Input::Fake {
            next: Instant::now(),
            phase: 0.0,
            at: 0,
        });
    }
    Microphone::open(device).map(|m| Input::Mic(Box::new(m)))
}

impl Input {
    fn lost(&self) -> bool {
        matches!(self, Input::Mic(m) if m.lost())
    }

    fn next_frame(&mut self, frame: &mut [f32; FRAME_SAMPLES]) -> bool {
        match self {
            Input::Mic(m) => m.next_frame(frame),
            Input::Fake { next, phase, at } => {
                if Instant::now() < *next {
                    return false;
                }
                *next += Duration::from_millis(zogmate_proto::FRAME_MS as u64);
                // Deux secondes de voix, une de silence.
                *at += 1;
                let speaks = *at % 150 > 50;
                for s in frame.iter_mut() {
                    *phase = (*phase + 220.0 / SAMPLE_RATE as f32).fract();
                    let voice = (*phase * std::f32::consts::TAU).sin();
                    *s = voice * if speaks { 0.03 } else { 0.0005 };
                }
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un son voisé, comme une voyelle : 130 Hz et ses harmoniques.
    fn vowel(at: usize) -> f32 {
        let t = at as f32 / SAMPLE_RATE as f32;
        (1..=8)
            .map(|h| (t * 130.0 * h as f32 * std::f32::consts::TAU).sin() / h as f32)
            .sum()
    }

    fn hiss(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *seed as f32 / u32::MAX as f32 - 0.5
    }

    fn at_level(mut frame: Vec<f32>, db: f32) -> Vec<f32> {
        let gain = 10f32.powf((db - rms_db(&frame)) / 20.0);
        frame.iter_mut().for_each(|s| *s *= gain);
        frame
    }

    /// Une personne qui parle à `voice` dB dans une pièce à `noise` dB, avec
    /// des pauses et des fins de mots plus faibles, après `wait` trames
    /// d'hésitation où elle souffle dans le micro.
    fn speak(voice: f32, noise: f32, wait: usize) -> Option<Tuning> {
        let mut take = Take::default();
        let mut seed = 7;
        for n in 0..1500usize {
            let said = n.checked_sub(wait).map(|n| n % 20);
            let tone = |db| {
                let at = n * FRAME_SAMPLES;
                at_level((at..at + FRAME_SAMPLES).map(vowel).collect(), db)
            };
            let mut blow = |db| at_level((0..FRAME_SAMPLES).map(|_| hiss(&mut seed)).collect(), db);
            let (frame, sure) = match said {
                None => (blow(noise + 15.0), 0.2),
                Some(0..=6) => (blow(noise), 0.0),
                Some(7..=9) => (tone(voice - 15.0), 0.9),
                _ => (tone(voice), 0.9),
            };
            let level = rms_db(&frame);
            take.learn(&frame, Heard { level, voice: sure });
        }
        take.tuning()
    }

    fn done(voice: f32, noise: f32, wait: usize) -> Tuning {
        speak(voice, noise, wait).expect("pas de résultat")
    }

    #[test]
    fn a_good_level_is_left_alone() {
        for voice in [-26.0, -22.0, -18.0] {
            assert_eq!(done(voice, -60.0, 0).gain_db, 0.0, "{voice} dB");
        }
    }

    #[test]
    fn a_correction_is_never_large() {
        for (voice, gain) in [(-32.0, 5.0), (-13.0, -4.0), (-50.0, 12.0), (-3.0, -12.0)] {
            let t = done(voice, -80.0, 0);
            assert!((t.gain_db - gain).abs() <= 0.5, "{voice} dB : {t:?}");
        }
    }

    #[test]
    fn breath_and_hesitation_do_not_count() {
        // Dix secondes à souffler avant de lire : même volume.
        let (after, before) = (done(-24.0, -60.0, 500), done(-24.0, -60.0, 0));
        assert_eq!(after.gain_db, before.gain_db);
        // Souffler sans parler ne règle rien.
        assert_eq!(speak(-24.0, -60.0, 1500), None);
    }

    #[test]
    fn the_threshold_sits_between_noise_and_voice() {
        for (voice, noise) in [(-45.0, -80.0), (-33.0, -50.0), (-20.0, -90.0)] {
            let vad = done(voice, noise, 0).vad_db as f32;
            assert!(vad > noise && vad <= voice - 9.0, "{voice} {noise} : {vad}");
        }
    }

    #[test]
    fn a_noisy_room_is_reported() {
        assert!(done(-30.0, -40.0, 0).noisy);
        assert!(!done(-30.0, -60.0, 0).noisy);
    }
}

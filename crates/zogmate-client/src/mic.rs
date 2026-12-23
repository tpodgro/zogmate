//! Calibrage du micro : on écoute la pièce, puis la voix, et on en déduit le
//! volume à donner au micro pour que tout le monde s'entende au même niveau.

use crate::audio::{Denoiser, Microphone, PlayerOutput, rms_db};
use crate::dsp::{Limiter, Resampler};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_proto::{FRAME_SAMPLES, SAMPLE_RATE};

/// Niveau moyen d'une voix chez tout le monde, en décibels.
pub const TARGET_DB: f32 = -20.0;
/// Volumes de micro possibles, en décibels.
pub const GAINS: std::ops::RangeInclusive<f32> = -15.0..=30.0;
const NOISE_FRAMES: usize = 100; // 2 s
const VOICE_FRAMES: usize = 250; // 5 s de voix, sans compter les silences
const MAX_FRAMES: usize = 1500; // 30 s

/// Ce que donne un calibrage réussi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub gain_db: f32,
    /// Seuil de déclenchement qui va avec ce volume.
    pub vad_db: i32,
    /// Le bruit de la pièce est presque aussi fort que la voix.
    pub noisy: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Step {
    /// Le niveau s'affiche, rien n'est mesuré.
    #[default]
    Ready,
    Silence,
    Speech,
    Done(Tuning),
    /// Trente secondes sans assez de voix.
    TooQuiet,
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

/// À partir de quel niveau une trame est de la voix.
fn voiced_above(floor: f32) -> f32 {
    (floor + 8.0).clamp(-62.0, -25.0)
}

fn tune(floor: f32, speech: &[f32]) -> Option<Tuning> {
    let above = voiced_above(floor);
    let rough = mean_db(speech.iter().copied().filter(|l| *l > above))?;
    // Deuxième passage : les fins de mots n'abaissent pas la moyenne.
    let voice = mean_db(speech.iter().copied().filter(|l| *l > rough - 10.0))?;
    let gain = (TARGET_DB - voice).clamp(*GAINS.start(), *GAINS.end());
    let gain_db = (gain * 2.0).round() / 2.0;
    // Entre le bruit et la voix, plus près du bruit : une fin de phrase douce
    // doit encore passer.
    let (low, high) = (floor + gain_db, voice + gain_db);
    let vad_db = (low + (high - low) * 0.45).clamp(-55.0, high - 10.0);
    Some(Tuning {
        gain_db,
        vad_db: vad_db.round() as i32,
        noisy: voice - floor < 12.0,
    })
}

#[derive(Default)]
struct Take {
    step: Step,
    noise: Vec<f32>,
    speech: Vec<f32>,
    voiced: usize,
    level: f32,
    /// Ce qui a été dit, pour se réécouter.
    sound: Vec<f32>,
    error: Option<String>,
}

impl Take {
    fn frame(&mut self, frame: &[f32]) {
        self.level = rms_db(frame);
        match self.step {
            Step::Silence => {
                self.noise.push(self.level);
                if self.noise.len() >= NOISE_FRAMES {
                    self.step = Step::Speech;
                }
            }
            Step::Speech => {
                let floor = floor_db(&self.noise);
                self.speech.push(self.level);
                self.sound.extend_from_slice(frame);
                self.voiced += usize::from(self.level > voiced_above(floor));
                if self.voiced >= VOICE_FRAMES {
                    self.step = tune(floor, &self.speech).map_or(Step::TooQuiet, Step::Done);
                } else if self.speech.len() >= MAX_FRAMES {
                    self.step = Step::TooQuiet;
                }
            }
            _ => {}
        }
    }
}

/// Le micro ouvert le temps du calibrage. Il se ferme avec cet objet.
pub struct Calibration {
    take: Arc<Mutex<Take>>,
    stop: Arc<AtomicBool>,
    replay: Option<Arc<AtomicBool>>,
}

impl Drop for Calibration {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.hush();
    }
}

impl Calibration {
    pub fn open(device: Option<String>, denoise: bool, wake: impl Fn() + Send + 'static) -> Self {
        let take: Arc<Mutex<Take>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopped) = (take.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("zog-calibrage".into());
        let started = thread.spawn(move || {
            let mut mic = match input(&device) {
                Ok(m) => m,
                Err(e) => {
                    if let Ok(mut t) = shared.lock() {
                        t.error = Some(format!("{e:#}"));
                    }
                    wake();
                    return;
                }
            };
            let mut denoiser = denoise.then(Denoiser::default);
            let mut frame = [0f32; FRAME_SAMPLES];
            while !stopped.load(Ordering::Relaxed) {
                if !mic.next_frame(&mut frame, &shared) {
                    std::thread::sleep(Duration::from_millis(4));
                    continue;
                }
                if let Some(d) = denoiser.as_mut() {
                    d.process(&mut frame);
                }
                if let Ok(mut t) = shared.lock() {
                    t.frame(&frame);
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
            replay: None,
        }
    }

    pub fn start(&mut self) {
        self.hush();
        if let Ok(mut t) = self.take.lock() {
            *t = Take {
                step: Step::Silence,
                error: t.error.take(),
                ..Default::default()
            };
        }
    }

    /// L'étape en cours, et son avancement de 0 à 1.
    pub fn step(&self) -> (Step, f32) {
        let Ok(t) = self.take.lock() else {
            return (Step::Ready, 0.0);
        };
        let part = match t.step {
            Step::Silence => t.noise.len() as f32 / NOISE_FRAMES as f32,
            Step::Speech => t.voiced as f32 / VOICE_FRAMES as f32,
            _ => 1.0,
        };
        (t.step, part)
    }

    /// Vrai si on attend la voix depuis plusieurs secondes sans rien entendre.
    pub fn waiting(&self) -> bool {
        self.take
            .lock()
            .is_ok_and(|t| t.speech.len() > 250 && t.voiced * 5 < t.speech.len())
    }

    pub fn level(&self) -> f32 {
        self.take.lock().map_or(-90.0, |t| t.level)
    }

    pub fn error(&self) -> Option<String> {
        self.take.lock().ok()?.error.clone()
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

    /// Fait entendre ma voix comme les autres l'entendront.
    pub fn play(&mut self, output: Option<String>, gain_db: f32, wake: impl Fn() + Send + 'static) {
        self.hush();
        let Ok(mut sound) = self.take.lock().map(|t| t.sound.clone()) else {
            return;
        };
        let over = Arc::new(AtomicBool::new(false));
        self.replay = Some(over.clone());
        let thread = std::thread::Builder::new().name("zog-reecoute".into());
        let _ = thread.spawn(move || {
            let gain = 10f32.powf(gain_db / 20.0);
            sound.iter_mut().for_each(|s| *s *= gain);
            Limiter::default().process(&mut sound);
            if let Ok(mut out) = PlayerOutput::open(&output) {
                let mut ready = Vec::new();
                Resampler::new(SAMPLE_RATE, out.rate).process(&sound, &mut ready);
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

enum Input {
    Mic(Box<Microphone>),
    /// Voix imitée, pour essayer l'écran sans matériel.
    Fake {
        next: Instant,
        phase: f32,
    },
}

fn input(device: &Option<String>) -> anyhow::Result<Input> {
    if std::env::var_os("ZOGMATE_TEST_TONE").is_some() {
        return Ok(Input::Fake {
            next: Instant::now(),
            phase: 0.0,
        });
    }
    Microphone::open(device).map(|m| Input::Mic(Box::new(m)))
}

impl Input {
    fn next_frame(&mut self, frame: &mut [f32; FRAME_SAMPLES], take: &Mutex<Take>) -> bool {
        match self {
            Input::Mic(m) => m.next_frame(frame),
            Input::Fake { next, phase } => {
                if Instant::now() < *next {
                    return false;
                }
                *next += Duration::from_millis(zogmate_proto::FRAME_MS as u64);
                let speaks = take.lock().is_ok_and(|t| t.step != Step::Silence);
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

    /// Une personne qui parle à `voice` dB dans une pièce à `noise` dB, avec
    /// des pauses et des fins de mots plus faibles.
    fn speak(voice: f32, noise: f32) -> Tuning {
        let mut take = Take {
            step: Step::Silence,
            ..Default::default()
        };
        let amp = |db: f32| 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2;
        for n in 0..MAX_FRAMES + NOISE_FRAMES {
            let level = match (n < NOISE_FRAMES, n % 20) {
                (true, _) | (_, 0..=6) => noise,
                (_, 7..=9) => voice - 15.0,
                _ => voice,
            };
            let frame: Vec<f32> = (0..FRAME_SAMPLES)
                .map(|i| (i as f32 * 0.05).sin() * amp(level))
                .collect();
            take.frame(&frame);
            if let Step::Done(t) = take.step {
                return t;
            }
        }
        panic!("pas de résultat : {:?}", take.step);
    }

    #[test]
    fn every_voice_ends_at_the_same_level() {
        for (voice, noise) in [
            (-45.0, -80.0),
            (-33.0, -60.0),
            (-20.0, -90.0),
            (-9.0, -50.0),
        ] {
            let t = speak(voice, noise);
            let heard = voice + t.gain_db;
            assert!((heard - TARGET_DB).abs() < 1.5, "{voice} dB : {heard} dB");
            // Le bruit ne déclenche pas le micro, la voix oui, même en baissant.
            assert!((t.vad_db as f32) > noise + t.gain_db, "{t:?}");
            assert!((t.vad_db as f32) <= heard - 9.0, "{t:?}");
            assert!(!t.noisy);
        }
    }

    #[test]
    fn a_noisy_room_is_reported() {
        assert!(speak(-30.0, -40.0).noisy);
    }

    #[test]
    fn silence_gives_no_result() {
        let mut take = Take {
            step: Step::Silence,
            ..Default::default()
        };
        for _ in 0..NOISE_FRAMES + MAX_FRAMES {
            take.frame(&[0.0001; FRAME_SAMPLES]);
        }
        assert_eq!(take.step, Step::TooQuiet);
    }
}

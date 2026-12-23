//! Calibrage du micro : on écoute la pièce, puis la voix, et on en déduit le
//! volume à donner au micro pour que tout le monde s'entende au même niveau.

use crate::audio::{Denoiser, Microphone, PlayerOutput, rms_db};
use crate::dsp::{Limiter, Resampler};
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
const NOISE_FRAMES: usize = 100; // 2 s
const VOICE_FRAMES: usize = 150; // 3 s de voyelles, soit une lecture de 6 à 8 s
const MAX_FRAMES: usize = 1500; // 30 s

/// Ce que donne un calibrage réussi.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    pub gain_db: f32,
    /// Seuil de déclenchement, mesuré comme la voix : avant ce volume.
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

/// `voice` : le niveau des trames où l'on reconnaît une voix.
fn tune(floor: f32, voice: &[f32]) -> Option<Tuning> {
    let rough = mean_db(voice.iter().copied())?;
    // Deuxième passage : les fins de mots n'abaissent pas la moyenne.
    let voice = mean_db(voice.iter().copied().filter(|l| *l > rough - 10.0))?;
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

#[derive(Default)]
struct Take {
    step: Step,
    noise: Vec<f32>,
    /// Trames entendues depuis « lisez à voix haute ».
    heard: usize,
    /// Niveau de celles où l'on reconnaît une voix.
    voice: Vec<f32>,
    ear: Ear,
    level: f32,
    /// Ce qui a été dit, pour se réécouter.
    sound: Vec<f32>,
    error: Option<String>,
}

impl Take {
    fn frame(&mut self, frame: &[f32]) {
        self.level = rms_db(frame);
        let voice = self.ear.hears_voice(frame);
        match self.step {
            Step::Silence => {
                self.noise.push(self.level);
                if self.noise.len() >= NOISE_FRAMES {
                    self.step = Step::Speech;
                }
            }
            Step::Speech => {
                let floor = floor_db(&self.noise);
                self.heard += 1;
                self.sound.extend_from_slice(frame);
                if voice && self.level > voiced_above(floor) {
                    self.voice.push(self.level);
                }
                if self.voice.len() >= VOICE_FRAMES {
                    self.step = tune(floor, &self.voice).map_or(Step::TooQuiet, Step::Done);
                } else if self.heard >= MAX_FRAMES {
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
            Step::Speech => t.voice.len() as f32 / VOICE_FRAMES as f32,
            _ => 1.0,
        };
        (t.step, part)
    }

    /// Vrai si on attend la voix depuis plusieurs secondes sans rien entendre.
    pub fn waiting(&self) -> bool {
        self.take
            .lock()
            .is_ok_and(|t| t.heard > 300 && t.voice.len() * 8 < t.heard)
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
    fn speak(voice: f32, noise: f32, wait: usize) -> Step {
        let mut take = Take {
            step: Step::Silence,
            ..Default::default()
        };
        let mut seed = 7;
        for n in 0..MAX_FRAMES + NOISE_FRAMES {
            let said = n.checked_sub(NOISE_FRAMES + wait).map(|n| n % 20);
            let tone = |db| {
                let at = n * FRAME_SAMPLES;
                at_level((at..at + FRAME_SAMPLES).map(vowel).collect(), db)
            };
            let mut blow = |db| at_level((0..FRAME_SAMPLES).map(|_| hiss(&mut seed)).collect(), db);
            take.frame(&match said {
                None if n >= NOISE_FRAMES => blow(noise + 15.0),
                None | Some(0..=6) => blow(noise),
                Some(7..=9) => tone(voice - 15.0),
                _ => tone(voice),
            });
            if matches!(take.step, Step::Done(_)) {
                break;
            }
        }
        take.step
    }

    fn done(voice: f32, noise: f32, wait: usize) -> Tuning {
        match speak(voice, noise, wait) {
            Step::Done(t) => t,
            other => panic!("pas de résultat : {other:?}"),
        }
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
        // Dix secondes à souffler avant de lire : même résultat.
        assert_eq!(done(-24.0, -60.0, 500), done(-24.0, -60.0, 0));
        // Souffler sans parler ne règle rien.
        assert_eq!(speak(-24.0, -60.0, MAX_FRAMES), Step::TooQuiet);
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

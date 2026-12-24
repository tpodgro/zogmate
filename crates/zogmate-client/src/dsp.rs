//! Petits traitements du son : changement de fréquence, limiteur, fondus.
//! Leur but commun : ne jamais produire de saut dans le signal, qui s'entend
//! comme un claquement ou un grésillement.

use std::f64::consts::PI;

/// Demi-largeur du filtre, en échantillons (à la plus basse des fréquences).
const HALF: usize = 16;
/// Positions précalculées du filtre entre deux échantillons.
const PHASES: usize = 256;

/// Rééchantillonnage par sinus cardinal fenêtré. Une simple interpolation
/// linéaire ajoute des sifflements métalliques, très audibles avec un micro
/// Bluetooth (16 kHz). Inactif quand le périphérique est déjà à 48 kHz.
pub struct Resampler {
    step: f64,
    /// Position du prochain échantillon de sortie dans `history`.
    pos: f64,
    history: Vec<f32>,
    /// `PHASES + 1` filtres de `2 * half` coefficients.
    table: Vec<f32>,
    half: usize,
    passthrough: bool,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let step = from as f64 / to as f64;
        let cutoff = (1.0 / step).min(1.0) * 0.94;
        let half = (HALF as f64 * step.max(1.0)).ceil() as usize;
        let mut table = Vec::new();
        if from != to {
            table.reserve((PHASES + 1) * half * 2);
            for phase in 0..=PHASES {
                let frac = phase as f64 / PHASES as f64;
                let start = table.len();
                for k in 0..half * 2 {
                    let x = k as f64 - (half as f64 - 1.0) - frac;
                    let sinc = if x.abs() < 1e-9 {
                        cutoff
                    } else {
                        (PI * x * cutoff).sin() / (PI * x)
                    };
                    let w = x / half as f64;
                    // Fenêtre de Blackman.
                    let window = if w.abs() < 1.0 {
                        0.42 + 0.5 * (PI * w).cos() + 0.08 * (2.0 * PI * w).cos()
                    } else {
                        0.0
                    };
                    table.push((sinc * window) as f32);
                }
                // Gain exactement unitaire, quelle que soit la position.
                let sum: f32 = table[start..].iter().sum();
                table[start..].iter_mut().for_each(|c| *c /= sum);
            }
        }
        Self {
            step,
            pos: half as f64 - 1.0,
            history: vec![0.0; half * 2 - 2],
            table,
            half,
            passthrough: from == to,
        }
    }

    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        if self.passthrough {
            out.extend_from_slice(input);
            return;
        }
        self.history.extend_from_slice(input);
        let taps = self.half * 2;
        loop {
            let i = self.pos.floor() as usize;
            let first = i + 1 - self.half;
            let Some(window) = self.history.get(first..first + taps) else {
                break;
            };
            let phase = (self.pos - i as f64) * PHASES as f64;
            let row = phase as usize;
            let mix = (phase - row as f64) as f32;
            let a = &self.table[row * taps..(row + 1) * taps];
            let b = &self.table[(row + 1) * taps..(row + 2) * taps];
            let mut sum = 0.0;
            for ((s, a), b) in window.iter().zip(a).zip(b) {
                sum += s * (a + (b - a) * mix);
            }
            out.push(sum);
            self.pos += self.step;
        }
        let used = (self.pos.floor() as usize + 1 - self.half).min(self.history.len());
        self.history.drain(..used);
        self.pos -= used as f64;
    }
}

/// Limiteur : baisse le volume juste ce qu'il faut quand le son dépasse le
/// maximum, puis le remonte doucement, au lieu d'écraser les crêtes.
pub struct Limiter {
    gain: f32,
}

impl Default for Limiter {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl Limiter {
    pub const CEILING: f32 = 0.95;

    pub fn process(&mut self, frame: &mut [f32]) {
        self.hold(frame, Self::CEILING);
    }

    /// Même chose avec un autre maximum.
    pub fn hold(&mut self, frame: &mut [f32], ceiling: f32) {
        self.hold_all(frame.as_chunks_mut::<1>().0, ceiling);
    }

    /// Même chose en stéréo entrelacée : les deux côtés baissent ensemble, sinon
    /// le son se déplacerait.
    pub fn hold_stereo(&mut self, frame: &mut [f32], ceiling: f32) {
        self.hold_all(frame.as_chunks_mut::<2>().0, ceiling);
    }

    fn hold_all<const N: usize>(&mut self, frame: &mut [[f32; N]], ceiling: f32) {
        for sides in frame {
            // Retour au volume normal en un dixième de seconde environ.
            self.gain += (1.0 - self.gain) * 0.0002;
            let level = sides.iter().fold(0f32, |l, s| l.max(s.abs()));
            if level * self.gain > ceiling {
                self.gain = ceiling / level;
            }
            sides.iter_mut().for_each(|s| *s *= self.gain);
        }
    }
}

/// Amène peu à peu chaque voix au même volume : l'un parle près de son micro,
/// l'autre en est loin. La correction suit la moyenne de plusieurs secondes de
/// parole, pas chaque mot : une phrase dite plus fort reste plus forte, et les
/// silences ne font pas remonter le bruit. `ZogPlay` (`worklet.js`) fait pareil.
pub struct Leveler {
    /// Niveau moyen de la parole de cette personne, en dBFS.
    speech: f32,
    /// Trames de parole déjà entendues.
    heard: f32,
    gain_db: f32,
    peaks: Limiter,
}

impl Default for Leveler {
    fn default() -> Self {
        Self {
            speech: Self::TARGET,
            heard: 15.0,
            gain_db: 0.0,
            peaks: Limiter::default(),
        }
    }
}

impl Leveler {
    /// Niveau visé, en dBFS : celui d'une voix posée sous le son d'un jeu.
    const TARGET: f32 = -26.0;
    const MOST: f32 = 12.0;
    const LEAST: f32 = -20.0;
    /// En dessous, ce n'est pas de la parole.
    const FLOOR: f32 = -52.0;
    /// Mémoire : 6 secondes de parole.
    const MEMORY: f32 = 300.0;
    /// Changement maximal par trame, en décibels.
    const STEP: f32 = 0.3;
    /// Un éclat de voix ne dépasse pas ce niveau.
    const CEILING: f32 = 0.45;

    pub fn process(&mut self, frame: &mut [f32], even: bool) {
        let mean = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
        let level = 10.0 * mean.max(1e-10).log10();
        if level > Self::FLOOR {
            // Les fins de mots et les souffles comptent à peine : seule la
            // parole pleine dit à quel volume quelqu'un parle.
            let weight = if level > self.speech - 12.0 { 1.0 } else { 0.1 };
            self.heard = (self.heard + weight).min(Self::MEMORY);
            self.speech += (level - self.speech) * weight / self.heard;
        }
        let goal = if even {
            (Self::TARGET - self.speech).clamp(Self::LEAST, Self::MOST)
        } else {
            0.0
        };
        let from = self.gain_db;
        self.gain_db += (goal - from).clamp(-Self::STEP, Self::STEP);
        let linear = |db: f32| 10f32.powf(db / 20.0);
        ramp(frame, linear(from), linear(self.gain_db));
        if even {
            self.peaks.hold(frame, Self::CEILING);
        }
    }
}

/// Applique un volume en passant progressivement du précédent au nouveau.
pub fn ramp(frame: &mut [f32], from: f32, to: f32) {
    let step = (to - from) / frame.len() as f32;
    let mut gain = from;
    for s in frame {
        gain += step;
        *s *= gain;
    }
}

/// Durée d'un fondu : 5 ms à 48 kHz.
const FADE: usize = 240;

/// Fait entrer le son en douceur au début d'une trame de `channels` canaux
/// entrelacés.
pub fn fade_in(frame: &mut [f32], channels: usize) {
    let n = (FADE * channels).min(frame.len());
    ramp(&mut frame[..n], 0.0, 1.0);
}

/// Éteint le son à la fin d'une trame.
pub fn fade_out(frame: &mut [f32]) {
    let start = frame.len().saturating_sub(FADE);
    ramp(&mut frame[start..], 1.0, 0.0);
}

/// Prolonge le dernier échantillon joué de chaque canal jusqu'au silence.
pub fn tail(frame: &mut [f32], last: &[f32]) {
    frame.fill(0.0);
    let n = (FADE * last.len()).min(frame.len());
    for sides in frame[..n].chunks_mut(last.len()) {
        sides.copy_from_slice(&last[..sides.len()]);
    }
    ramp(&mut frame[..n], 1.0, 0.0);
}

/// Fond deux trames en une.
pub fn crossfade(first: &mut [f32], second: &[f32]) {
    let n = first.len() as f32;
    for (i, (a, b)) in first.iter_mut().zip(second).enumerate() {
        let t = i as f32 / n;
        *a = *a * (1.0 - t) + b * t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| ((i as f64 * freq / rate as f64) * 2.0 * PI).sin() as f32 * 0.5)
            .collect()
    }

    /// Puissance de `x` à la fréquence donnée.
    fn power(x: &[f32], freq: f64, rate: u32) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (i, s) in x.iter().enumerate() {
            let a = i as f64 * freq / rate as f64 * 2.0 * PI;
            re += *s as f64 * a.cos();
            im += *s as f64 * a.sin();
        }
        (re * re + im * im) / (x.len() as f64).powi(2) * 4.0
    }

    #[test]
    fn resampler_length_and_level() {
        for (from, to) in [(44_100, 48_000), (48_000, 44_100), (96_000, 48_000)] {
            let mut r = Resampler::new(from, to);
            let mut out = Vec::new();
            // Blocs de taille irrégulière, comme en livrent les pilotes.
            let mut left = from as usize;
            while left > 0 {
                let n = (400 + left % 7).min(left);
                r.process(&vec![0.5; n], &mut out);
                left -= n;
            }
            let gap = (out.len() as i64 - to as i64).abs();
            assert!(gap < 100, "{from} vers {to} : {gap}");
            assert!(out[100..].iter().all(|s| (s - 0.5).abs() < 1e-3));
        }
    }

    #[test]
    fn bluetooth_microphone_has_no_metallic_image() {
        // 3 kHz capté à 16 kHz : l'interpolation linéaire en crée une copie à
        // 13 kHz, à environ 1/20e du niveau d'origine.
        let mut out = Vec::new();
        Resampler::new(16_000, 48_000).process(&sine(3_000.0, 16_000, 16_000), &mut out);
        let out = &out[4_800..43_200];
        let ratio = power(out, 13_000.0, 48_000) / power(out, 3_000.0, 48_000);
        assert!(ratio < 1e-6, "{ratio}");
        assert!((power(out, 3_000.0, 48_000).sqrt() - 0.5).abs() < 0.02);
    }

    #[test]
    fn resampler_passthrough() {
        let mut out = Vec::new();
        Resampler::new(48_000, 48_000).process(&[1.0, 2.0], &mut out);
        assert_eq!(out, vec![1.0, 2.0]);
    }

    #[test]
    fn limiter_leaves_normal_voices_untouched() {
        let mut quiet = sine(200.0, 48_000, 4_800);
        let before = quiet.clone();
        let mut limiter = Limiter::default();
        limiter.process(&mut quiet);
        assert_eq!(quiet, before);
        let mut loud: Vec<f32> = before.iter().map(|s| s * 6.0).collect();
        limiter.process(&mut loud);
        assert!(loud.iter().all(|s| s.abs() <= 0.951));
    }

    #[test]
    fn fades_leave_no_step() {
        let mut frame = vec![0.0; 960];
        tail(&mut frame, &[0.8]);
        assert!((frame[0] - 0.8).abs() < 0.01);
        assert!(frame.windows(2).all(|w| (w[0] - w[1]).abs() < 0.01));
        assert_eq!(frame[959], 0.0);
    }
}

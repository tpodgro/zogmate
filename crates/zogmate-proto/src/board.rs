//! Soundboard : sons fournis, synthétisés à la demande (aucun fichier à
//! embarquer ni droits à demander), et format des sons ajoutés par un serveur.

use std::f32::consts::TAU;

/// Échantillonnage de tous les sons du soundboard (mono, 16 bits).
pub const BOARD_RATE: u32 = 32_000;
/// Durée maximale d'un son ajouté.
pub const MAX_SOUND_SECS: u32 = 10;
/// Taille maximale du fichier d'un son ajouté (WAV, en-tête compris).
pub const MAX_SOUND_BYTES: u64 = (BOARD_RATE * 2 * MAX_SOUND_SECS) as u64 + 44;
/// Nombre maximal de sons ajoutés par serveur.
pub const MAX_SOUNDS: usize = 60;

/// Sons fournis : nom et émoji. Le rang sert de numéro sur le réseau : on
/// n'ajoute qu'à la fin.
pub const BUILTIN: [(&str, &str); 14] = [
    ("Corne de brume", "📯"),
    ("Applaudissements", "👏"),
    ("Roulement de tambour", "🥁"),
    ("Ba dum tss", "🤡"),
    ("Trombone triste", "🎺"),
    ("Criquets", "🦗"),
    ("Boing", "🐸"),
    ("Laser", "🔫"),
    ("Fanfare", "🎉"),
    ("Canard", "🦆"),
    ("Mauvaise réponse", "❌"),
    ("Bonne réponse", "✅"),
    ("Suspense", "😱"),
    ("Coussin péteur", "💨"),
];

/// Bruit blanc reproductible.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// Filtre passe-bas ou passe-bande à deux pôles.
#[derive(Default)]
struct Filter {
    low: f32,
    band: f32,
}

impl Filter {
    fn step(&mut self, x: f32, freq: f32, damping: f32) -> (f32, f32) {
        let f = 2.0 * (std::f32::consts::PI * freq / BOARD_RATE as f32).sin();
        self.low += f * self.band;
        let high = x - self.low - damping * self.band;
        self.band += f * high;
        (self.low, self.band)
    }
}

struct Track(Vec<f32>);

impl Track {
    fn new(secs: f32) -> Self {
        Self(vec![0.0; (secs * BOARD_RATE as f32) as usize])
    }

    /// Ajoute à partir de `start` une voix de `len` secondes : `f` reçoit le
    /// temps écoulé.
    fn add(&mut self, start: f32, len: f32, mut f: impl FnMut(f32) -> f32) {
        let rate = BOARD_RATE as f32;
        let from = (start * rate) as usize;
        let n = (len * rate) as usize;
        for (i, out) in self.0.iter_mut().skip(from).take(n).enumerate() {
            let t = i as f32 / rate;
            // Bords adoucis : jamais de clic.
            let edge = (t / 0.003).min((len - t) / 0.01).clamp(0.0, 1.0);
            *out += f(t) * edge;
        }
    }

    /// Note de cuivre : dents de scie désaccordées, adoucies par un filtre.
    fn brass(&mut self, start: f32, len: f32, freq: impl Fn(f32) -> f32, gain: f32) {
        let mut phases = [0f32; 3];
        let mut filter = Filter::default();
        self.add(start, len, |t| {
            let f = freq(t);
            let mut s = 0.0;
            for (p, detune) in phases.iter_mut().zip([0.994, 1.0, 1.007]) {
                *p = (*p + f * detune / BOARD_RATE as f32).fract();
                s += *p * 2.0 - 1.0;
            }
            let open = (t / 0.06).min(1.0);
            let env = (t / 0.03).min(1.0) * ((len - t) / 0.08).clamp(0.0, 1.0);
            filter.step(s / 3.0, 500.0 + 2600.0 * open, 0.9).0 * env * gain
        });
    }

    /// Coup de tambour : fréquence qui chute, et un peu de peau.
    fn drum(&mut self, start: f32, freq: f32, gain: f32) {
        let mut phase = 0f32;
        self.add(start, 0.35, |t| {
            phase += freq * (1.0 + 1.6 * (-t * 38.0).exp()) / BOARD_RATE as f32;
            (phase * TAU).sin() * (-t * 13.0).exp() * gain
        });
    }

    /// Cymbale.
    fn cymbal(&mut self, start: f32, len: f32, gain: f32) {
        let mut noise = Noise(0x1234_5678);
        let mut filter = Filter::default();
        self.add(start, len, |t| {
            let n = noise.next();
            let (low, _) = filter.step(n, 4200.0, 0.8);
            (n - low) * (-t * 4.5 / len.max(0.1)).exp() * gain
        });
    }

    fn bell(&mut self, start: f32, freq: f32, len: f32, gain: f32) {
        self.add(start, len, |t| {
            let env = (-t * 5.0 / len).exp();
            ((TAU * freq * t).sin()
                + 0.35 * (TAU * freq * 2.01 * t).sin()
                + 0.12 * (TAU * freq * 3.9 * t).sin())
                * env
                * gain
        });
    }

    /// Même niveau pour tous, en 16 bits.
    fn finish(self) -> Vec<i16> {
        let peak = self.0.iter().fold(0f32, |m, v| m.max(v.abs())).max(1e-3);
        self.0
            .iter()
            .map(|v| (v / peak * 0.5 * 32767.0) as i16)
            .collect()
    }
}

/// Calcule un son fourni. `None` : numéro inconnu (serveur plus récent).
pub fn render(index: u8) -> Option<Vec<i16>> {
    let mut noise = Noise(0x9e37_79b9 ^ ((index as u32 + 1) * 7919));
    let t = match index {
        0 => {
            let mut t = Track::new(1.75);
            for (start, len) in [(0.0, 0.16), (0.2, 0.16), (0.4, 0.16), (0.62, 1.05)] {
                for f in [466.0, 587.0] {
                    t.brass(
                        start,
                        len,
                        move |x| f * (1.0 - 0.05 * (-x * 40.0).exp()),
                        1.0,
                    );
                }
            }
            t
        }
        1 => {
            let mut t = Track::new(3.0);
            for i in 0..260 {
                let start = i as f32 / 260.0 * 2.75 + noise.next().abs() * 0.06;
                let swell = (start / 0.5).min(1.0) * ((2.95 - start) / 1.1).clamp(0.05, 1.0);
                let tone = 1100.0 + noise.next() * 450.0;
                let gain = swell * (0.55 + noise.next() * 0.35);
                let mut hands = Noise(i * 2_654_435 + 77);
                let mut filter = Filter::default();
                t.add(start, 0.035, |x| {
                    filter.step(hands.next(), tone, 0.5).1 * (-x * 130.0).exp() * gain
                });
            }
            t
        }
        2 => {
            let mut t = Track::new(2.9);
            let mut start = 0.0;
            while start < 2.0 {
                let gain = 0.18 + 0.5 * start / 2.0;
                let mut filter = Filter::default();
                t.add(start, 0.06, |x| {
                    filter.step(noise.next(), 1900.0, 0.7).1 * (-x * 60.0).exp() * gain
                });
                t.drum(start, 185.0, gain * 0.35);
                start += 0.042;
            }
            t.drum(2.05, 80.0, 1.0);
            t.cymbal(2.05, 0.8, 0.7);
            t
        }
        3 => {
            let mut t = Track::new(1.5);
            t.drum(0.0, 175.0, 0.9);
            t.drum(0.19, 125.0, 1.0);
            t.drum(0.44, 70.0, 0.9);
            t.cymbal(0.44, 1.0, 0.75);
            t
        }
        4 => {
            let mut t = Track::new(2.7);
            for (i, f) in [311.1, 293.7, 277.2].into_iter().enumerate() {
                t.brass(i as f32 * 0.42, 0.38, move |_| f, 1.0);
            }
            t.brass(
                1.26,
                1.35,
                |x| (261.6 - x * 14.0) * (1.0 + 0.028 * (TAU * 5.5 * x).sin()),
                1.0,
            );
            t
        }
        5 => {
            let mut t = Track::new(3.0);
            for c in 0..4 {
                for p in 0..3 {
                    let start = 0.1 + c as f32 * 0.72 + p as f32 * 0.075;
                    t.add(start, 0.055, |x| {
                        (TAU * 4350.0 * x).sin() * (0.6 + 0.4 * (TAU * 70.0 * x).sin()) * 0.5
                    });
                }
            }
            t
        }
        6 => {
            let mut t = Track::new(1.1);
            let mut phase = 0f32;
            t.add(0.0, 1.05, |x| {
                let wobble = 1.0 + 0.45 * (TAU * 13.0 * x).sin() * (-x * 2.6).exp();
                phase += 190.0 * (1.0 + 0.9 * x) * wobble / BOARD_RATE as f32;
                let s = (phase * TAU).sin() + 0.4 * (phase * TAU * 2.0).sin();
                s * (-x * 3.4).exp()
            });
            t
        }
        7 => {
            let mut t = Track::new(0.95);
            for i in 0..3 {
                let mut phase = 0f32;
                t.add(i as f32 * 0.24, 0.24, |x| {
                    phase += (220.0 + 2900.0 * (-x * 15.0).exp()) / BOARD_RATE as f32;
                    let square = (phase * TAU).sin().clamp(-0.45, 0.45);
                    square * (-x * 9.0).exp()
                });
            }
            t
        }
        8 => {
            let mut t = Track::new(1.9);
            for f in [392.0, 523.3, 659.3] {
                t.brass(0.0, 0.13, move |_| f, 0.6);
                t.brass(0.17, 0.13, move |_| f, 0.6);
            }
            for f in [523.3, 659.3, 784.0, 1046.5] {
                t.brass(
                    0.36,
                    1.35,
                    move |x| f * (1.0 + 0.006 * (TAU * 6.0 * x).sin()),
                    0.6,
                );
            }
            t.cymbal(0.36, 1.4, 0.35);
            t
        }
        9 => {
            let mut t = Track::new(0.95);
            for i in 0..3 {
                let mut phase = 0f32;
                let (mut a, mut b) = (Filter::default(), Filter::default());
                t.add(i as f32 * 0.3, 0.21, |x| {
                    let f = 235.0 - 260.0 * x;
                    phase = (phase + f / BOARD_RATE as f32).fract();
                    let pulse = if phase < 0.18 { 1.0 } else { -0.2 };
                    // Deux résonances, comme dans un bec.
                    let voice = a.step(pulse, 1150.0, 0.18).1 + 0.7 * b.step(pulse, 2500.0, 0.2).1;
                    voice * (x / 0.02).min(1.0) * ((0.21 - x) / 0.07).clamp(0.0, 1.0)
                });
            }
            t
        }
        10 => {
            let mut t = Track::new(0.95);
            let (mut a, mut b) = (0f32, 0f32);
            let mut filter = Filter::default();
            t.add(0.0, 0.9, |_| {
                a = (a + 116.5 / BOARD_RATE as f32).fract();
                b = (b + 123.5 / BOARD_RATE as f32).fract();
                filter.step(a + b - 1.0, 1700.0, 0.8).0
            });
            t
        }
        11 => {
            let mut t = Track::new(1.1);
            t.bell(0.0, 1318.5, 0.5, 0.8);
            t.bell(0.14, 1760.0, 0.9, 1.0);
            t
        }
        12 => {
            let mut t = Track::new(3.0);
            for (start, len, notes) in [
                (0.0, 0.3, [146.8, 220.0, 293.7]),
                (0.42, 0.3, [138.6, 207.7, 277.2]),
                (0.86, 2.0, [103.8, 146.8, 207.7]),
            ] {
                for f in notes {
                    let depth = if len > 1.0 { 0.012 } else { 0.0 };
                    t.brass(
                        start,
                        len,
                        move |x| f * (1.0 + depth * (TAU * 6.5 * x).sin()),
                        0.8,
                    );
                }
                t.drum(start, 58.0, 0.9);
            }
            t
        }
        13 => {
            let mut t = Track::new(1.15);
            let mut phase = 0f32;
            let mut drift = 0f32;
            let mut filter = Filter::default();
            t.add(0.0, 1.1, |x| {
                drift = drift * 0.9985 + noise.next() * 0.02;
                let f = (92.0 - 34.0 * x + 22.0 * (TAU * 3.1 * x).sin()) * (1.0 + drift);
                phase = (phase + f / BOARD_RATE as f32).fract();
                let flap = if phase < 0.38 { 1.0 } else { -0.6 };
                filter.step(flap + 0.15 * noise.next(), 620.0, 0.45).0 * (1.0 - 0.5 * x)
            });
            t
        }
        _ => return None,
    };
    Some(t.finish())
}

/// Fichier WAV d'un son (mono, 16 bits, `BOARD_RATE`).
pub fn to_wav(samples: &[i16]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&BOARD_RATE.to_le_bytes());
    out.extend_from_slice(&(BOARD_RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

/// Relit un fichier produit par [`to_wav`], et rien d'autre : les clients
/// convertissent avant l'envoi, personne n'a donc à décoder un format
/// compliqué venu d'un inconnu.
pub fn from_wav(bytes: &[u8]) -> Option<Vec<i16>> {
    if bytes.len() as u64 > MAX_SOUND_BYTES || bytes.len() < 46 {
        return None;
    }
    let (head, data) = bytes.split_at(44);
    let samples: Vec<i16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| i16::from_le_bytes(*b))
        .collect();
    (data.len() % 2 == 0 && to_wav(&samples)[..44] == *head).then_some(samples)
}

/// Ramène un son quelconque (mono, à `rate`) au format du soundboard : durée
/// limitée, fin adoucie, volume égalisé pour ne surprendre personne.
pub fn normalize(samples: &[f32], rate: u32) -> Vec<i16> {
    if samples.is_empty() || rate == 0 {
        return Vec::new();
    }
    let step = rate as f64 / BOARD_RATE as f64;
    let len = ((samples.len() as f64 / step) as usize).min((BOARD_RATE * MAX_SOUND_SECS) as usize);
    let mut out: Vec<f32> = (0..len)
        .map(|i| {
            let from = i as f64 * step;
            if step > 1.0 {
                // Moyenne des échantillons couverts : évite le repliement.
                let a = from as usize;
                let b = ((from + step).ceil() as usize).clamp(a + 1, samples.len().max(a + 1));
                let part = &samples[a.min(samples.len() - 1)..b.min(samples.len())];
                part.iter().sum::<f32>() / part.len().max(1) as f32
            } else {
                let a = (from as usize).min(samples.len() - 1);
                let b = (a + 1).min(samples.len() - 1);
                let k = (from - a as f64) as f32;
                samples[a] * (1.0 - k) + samples[b] * k
            }
        })
        .collect();
    let fade = (BOARD_RATE as usize / 50).min(out.len());
    let n = out.len();
    for (i, v) in out[n - fade..].iter_mut().enumerate() {
        *v *= 1.0 - i as f32 / fade as f32;
    }
    let peak = out.iter().fold(0f32, |m, v| m.max(v.abs()));
    let gain = if peak > 1e-4 { 0.6 / peak } else { 0.0 };
    out.iter()
        .map(|v| (v * gain).clamp(-1.0, 1.0) * 32767.0)
        .map(|v| v as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_sound_plays_and_ends_quietly() {
        for i in 0..BUILTIN.len() as u8 {
            let s = render(i).unwrap();
            let secs = s.len() as f32 / BOARD_RATE as f32;
            assert!((0.5..3.5).contains(&secs), "{i} : {secs} s");
            let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!((15_000..17_500).contains(&peak), "{i} : crête {peak}");
            let power: f64 = s.iter().map(|v| (*v as f64 / 32768.0).powi(2)).sum();
            assert!((power / s.len() as f64).sqrt() > 0.02, "{i} trop faible");
            assert!(s[s.len() - 1].abs() < 400, "{i} claque à la fin");
        }
        assert!(render(BUILTIN.len() as u8).is_none());
    }

    #[test]
    fn wav_round_trip_and_nothing_else() {
        let s = render(6).unwrap();
        let wav = to_wav(&s);
        assert_eq!(from_wav(&wav).unwrap(), s);
        assert!(from_wav(&wav[..wav.len() - 2]).is_none());
        assert!(from_wav(b"RIFF").is_none());
        assert!(from_wav(&vec![0; MAX_SOUND_BYTES as usize + 2]).is_none());
    }

    #[test]
    fn long_or_loud_sounds_are_tamed() {
        let long = vec![1.7f32; 44_100 * 30];
        let s = normalize(&long, 44_100);
        assert_eq!(s.len() as u32, BOARD_RATE * MAX_SOUND_SECS);
        assert!(s.iter().all(|v| v.unsigned_abs() < 20_000));
        assert!(to_wav(&s).len() as u64 <= MAX_SOUND_BYTES);
        assert_eq!(normalize(&[0.1; 800], 8_000).len(), 3_200);
        assert!(normalize(&[], 48_000).is_empty());
    }
}

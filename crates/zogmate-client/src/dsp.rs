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
    /// Un éclat de voix ne dépasse pas ce niveau. Assez haut pour ne pas raboter
    /// chaque syllabe un peu forte, ce qui s'entend comme une saturation.
    const CEILING: f32 = 0.8;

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

/// Coupe les sifflements : larsen, alarme, bip électronique. Un son fort, fait
/// d'une seule note qui ne bouge pas, n'est jamais de la parole : même un cri
/// tremble et porte des harmoniques.
pub struct Whistle {
    /// Cosinus d'un tour complet, en `SIZE` pas.
    wave: [f32; Self::SIZE],
    /// Dernière note reconnue, en Hz.
    note: f32,
    /// Trames de suite où elle tient, et où elle manque.
    held: u32,
    gone: u32,
    /// Part de l'énergie que doit avoir la note, et trames avant de couper.
    purity: f32,
    patience: u32,
    cutting: bool,
}

impl Whistle {
    /// Une trame de 20 ms ramenée à 16 kHz : 50 Hz entre deux raies.
    const SIZE: usize = 320;
    const STEP: f32 = 50.0;
    /// De 400 Hz à 7 kHz. Plus bas, une voix qui fredonne y ressemble trop.
    const BINS: std::ops::Range<usize> = 8..141;
    /// En dessous, en dBFS, un sifflement ne gêne personne.
    const LEAST: f32 = -45.0;
    /// Baisse d'un sifflement : -40 dB.
    const LOW: f32 = 0.01;
    /// Trames sans sifflement avant de rouvrir.
    const RELEASE: u32 = 5;

    /// Pour une voix : coupe après 0,2 s.
    pub fn voice() -> Self {
        Self::new(0.75, 10)
    }

    /// Pour le son d'un partage : une note de musique peut durer, seul un son
    /// presque pur est coupé, après 0,5 s.
    pub fn share() -> Self {
        Self::new(0.9, 25)
    }

    fn new(purity: f32, patience: u32) -> Self {
        let turn = std::f32::consts::TAU / Self::SIZE as f32;
        Self {
            wave: std::array::from_fn(|i| (i as f32 * turn).cos()),
            note: 0.0,
            held: 0,
            gone: 0,
            purity,
            patience,
            cutting: false,
        }
    }

    /// Traite une trame de 20 ms, de `channels` canaux entrelacés. Rend la note
    /// au moment où un sifflement commence à être coupé.
    pub fn process(&mut self, frame: &mut [f32], channels: usize) -> Option<f32> {
        let was = self.cutting;
        match self.note_of(frame, channels) {
            Some(note) => {
                let same = (note - self.note).abs() < 15.0 + note * 0.01;
                self.held = if same { self.held + 1 } else { 1 };
                self.note = note;
                self.gone = 0;
                self.cutting |= self.held >= self.patience;
            }
            None => {
                self.held = 0;
                self.gone += 1;
                self.cutting &= self.gone < Self::RELEASE;
            }
        }
        let gain = |cut| if cut { Self::LOW } else { 1.0 };
        if was || self.cutting {
            let (from, to) = (gain(was), gain(self.cutting));
            let count = (frame.len() / channels) as f32;
            for (i, sides) in frame.chunks_mut(channels).enumerate() {
                let now = from + (to - from) * (i + 1) as f32 / count;
                sides.iter_mut().for_each(|s| *s *= now);
            }
        }
        (self.cutting && !was).then_some(self.note)
    }

    /// Fréquence de la note qui porte presque toute l'énergie de la trame.
    fn note_of(&self, frame: &[f32], channels: usize) -> Option<f32> {
        let group = frame.len() / Self::SIZE;
        debug_assert_eq!(group, 3 * channels);
        let mut x = [0f32; Self::SIZE];
        for (x, part) in x.iter_mut().zip(frame.chunks(group)) {
            *x = part.iter().sum::<f32>() / group as f32;
        }
        let mean = x.iter().map(|s| s * s).sum::<f32>() / Self::SIZE as f32;
        if 10.0 * mean.max(1e-10).log10() < Self::LEAST {
            return None;
        }
        // Fenêtre de Hann : une note tient dans trois raies.
        for (s, w) in x.iter_mut().zip(&self.wave) {
            *s *= 0.5 - 0.5 * w;
        }
        let whole = x.iter().map(|s| s * s).sum::<f32>() * Self::SIZE as f32 / 2.0;
        let power = self.powers(&x);
        let top = (Self::BINS.start + 1..Self::BINS.end - 1)
            .max_by(|a, b| power[*a].total_cmp(&power[*b]))?;
        let around = &power[top - 1..=top + 1];
        let sum: f32 = around.iter().sum();
        let shift = (around[2] - around[0]) / sum.max(1e-12);
        (sum > self.purity * whole).then_some((top as f32 + shift) * Self::STEP)
    }
}

impl Whistle {
    /// Puissance de chaque raie de `BINS`. Le calcul se fait en deux temps : la trame est
    /// prise un échantillon sur `STRIDE`, et ces petites transformées, qui se répètent d'une
    /// raie à l'autre, ne sont faites qu'une fois. Cinq fois moins d'opérations.
    fn powers(&self, x: &[f32; Self::SIZE]) -> [f32; Self::BINS.end] {
        const STRIDE: usize = 20;
        const SHORT: usize = Whistle::SIZE / STRIDE;
        // Le sinus est le cosinus, un quart de tour plus tôt.
        let turn = |at: usize| {
            let at = at % Self::SIZE;
            (
                self.wave[at],
                self.wave[(at + Self::SIZE * 3 / 4) % Self::SIZE],
            )
        };
        let mut parts = [[(0f32, 0f32); STRIDE]; SHORT];
        // Le son n'a pas de partie imaginaire : la moitié des raies donne l'autre.
        for k in 0..=SHORT / 2 {
            let turns: [_; SHORT] = std::array::from_fn(|n| turn(k * n * STRIDE));
            for from in 0..STRIDE {
                let (mut re, mut im) = (0f32, 0f32);
                for (n, (cos, sin)) in turns.iter().enumerate() {
                    let s = x[from + n * STRIDE];
                    re += s * cos;
                    im += s * sin;
                }
                parts[k][from] = (re, im);
                parts[(SHORT - k) % SHORT][from] = (re, if k == 0 { im } else { -im });
            }
        }
        let mut power = [0f32; Self::BINS.end];
        for bin in Self::BINS {
            let (mut re, mut im) = (0f32, 0f32);
            for (from, (a, b)) in parts[bin % SHORT].iter().enumerate() {
                let (cos, sin) = turn(bin * from);
                re += a * cos - b * sin;
                im += a * sin + b * cos;
            }
            power[bin] = re * re + im * im;
        }
        power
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

    /// Le calcul rapide des raies donne ce que donne leur définition.
    #[test]
    fn quick_powers_are_the_real_ones() {
        let whistle = Whistle::voice();
        let mut seed = 7u32;
        let x: [f32; Whistle::SIZE] = std::array::from_fn(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = seed as f32 / u32::MAX as f32 - 0.5;
            noise * 0.2 + (i as f32 * 0.7).sin() * 0.5
        });
        let quick = whistle.powers(&x);
        for bin in Whistle::BINS {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, s) in x.iter().enumerate() {
                let a = (i * bin) as f64 / Whistle::SIZE as f64 * 2.0 * PI;
                re += *s as f64 * a.cos();
                im += *s as f64 * a.sin();
            }
            let real = re * re + im * im;
            assert!(
                (quick[bin] as f64 - real).abs() < 1e-3 * real + 1e-4,
                "{bin}"
            );
        }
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

    /// Trames de 20 ms coupées parmi celles de `sound`, et la plus longue suite
    /// de trames fortes qui passent.
    fn cut(mut guard: Whistle, sound: &[f32], channels: usize) -> (usize, usize) {
        let (mut cut, mut run, mut longest) = (0, 0, 0);
        for frame in sound.chunks_exact(960 * channels) {
            let mut frame = frame.to_vec();
            guard.process(&mut frame, channels);
            cut += guard.cutting as usize;
            let loud = frame.iter().any(|s| s.abs() > 0.05);
            run = if loud { run + 1 } else { 0 };
            longest = longest.max(run);
        }
        (cut, longest)
    }

    #[test]
    fn a_whistle_is_cut_quickly() {
        for freq in [440.0, 815.0, 1_000.0, 2_730.0, 3_500.0, 6_000.0] {
            let tone = sine(freq, 48_000, 48_000 * 2);
            // Larsen qui sature : presque un carré.
            let harsh: Vec<f32> = tone.iter().map(|s| (s * 4.0).clamp(-0.5, 0.5)).collect();
            for sound in [&tone, &harsh] {
                let (_, longest) = cut(Whistle::voice(), sound, 1);
                assert!(longest <= 10, "{freq} Hz : {longest} trames");
            }
            let both: Vec<f32> = tone.iter().flat_map(|s| [*s, *s * 0.5]).collect();
            let (_, longest) = cut(Whistle::share(), &both, 2);
            assert!(longest <= 25, "{freq} Hz : {longest} trames");
        }
    }

    #[test]
    fn the_sound_comes_back_after_a_whistle() {
        let mut guard = Whistle::voice();
        for frame in sine(1_000.0, 48_000, 48_000).chunks_mut(960) {
            guard.process(frame, 1);
        }
        assert!(guard.cutting);
        let mut last = vec![0.0; 960];
        for n in 0..10 {
            last = melody(n * 960, 960, 1);
            guard.process(&mut last, 1);
        }
        assert_eq!(last, melody(9 * 960, 960, 1));
    }

    /// Accords tenus d'une seconde, avec des harmoniques.
    fn melody(from: usize, count: usize, channels: usize) -> Vec<f32> {
        (from..from + count)
            .flat_map(|i| {
                let t = i as f64 / 48_000.0;
                let root = [440.0, 523.25, 659.25, 880.0][i / 48_000 % 4];
                let voice =
                    |f: f64| (1..5).map(move |h| (t * f * h as f64 * 2.0 * PI).sin() / h as f64);
                let sum: f64 = voice(root).chain(voice(root * 1.5)).sum();
                std::iter::repeat_n((sum * 0.1) as f32, channels)
            })
            .collect()
    }

    #[test]
    fn music_is_not_a_whistle() {
        let song = melody(0, 48_000 * 4, 2);
        assert_eq!(cut(Whistle::share(), &song, 2).0, 0);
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

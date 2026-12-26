//! Timbre de la voix : graves, aigus, et une clarté qui s'adapte au micro.

use crate::voice::Treatment;
use std::f32::consts::{FRAC_1_SQRT_2, TAU};
use std::sync::atomic::Ordering;
use zogmate_proto::SAMPLE_RATE;

/// Filtre du second ordre (formules de R. Bristow-Johnson).
#[derive(Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn set(&mut self, b: [f32; 3], a: [f32; 3]) {
        self.b = b.map(|v| v / a[0]);
        self.a = [a[1] / a[0], a[2] / a[0]];
    }

    fn angle(hz: f32) -> (f32, f32) {
        let (sin, cos) = (TAU * hz / SAMPLE_RATE as f32).sin_cos();
        (cos, sin * FRAC_1_SQRT_2)
    }

    fn high_pass(hz: f32) -> Self {
        let (cos, alpha) = Self::angle(hz);
        let mut f = Self::default();
        let edge = (1.0 + cos) / 2.0;
        f.set(
            [edge, -2.0 * edge, edge],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
        f
    }

    fn low_pass(hz: f32) -> Self {
        let (cos, alpha) = Self::angle(hz);
        let mut f = Self::default();
        let edge = (1.0 - cos) / 2.0;
        f.set(
            [edge, 2.0 * edge, edge],
            [1.0 + alpha, -2.0 * cos, 1.0 - alpha],
        );
        f
    }

    /// Plateau : `db` de plus au-dessus de `hz`, ou en dessous si `low`. Garde
    /// l'état du filtre : le réglage peut bouger pendant qu'on parle.
    fn shelf(&mut self, hz: f32, db: f32, low: bool) {
        let (cos, alpha) = Self::angle(hz);
        let cos = if low { -cos } else { cos };
        let flip = if low { -1.0 } else { 1.0 };
        let a = 10f32.powf(db / 40.0);
        let (up, down, side) = (a + 1.0, a - 1.0, 2.0 * a.sqrt() * alpha);
        self.set(
            [
                a * (up + down * cos + side),
                flip * -2.0 * a * (down + up * cos),
                a * (up + down * cos - side),
            ],
            [
                up - down * cos + side,
                flip * 2.0 * (down - up * cos),
                up - down * cos - side,
            ],
        );
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }
}

/// Retire ce qui est sous la voix : souffle, chocs sur le bureau, ronflement.
pub struct LowCut(Biquad);

impl Default for LowCut {
    fn default() -> Self {
        Self(Biquad::high_pass(75.0))
    }
}

impl LowCut {
    pub fn process(&mut self, frame: &mut [f32]) {
        frame.iter_mut().for_each(|s| *s = self.0.run(*s));
    }
}

/// Une bande de fréquences, et son énergie moyenne pendant que je parle.
struct Band {
    from: Biquad,
    to: Biquad,
    mean: f32,
}

impl Band {
    fn new(from: f32, to: f32) -> Self {
        Self {
            from: Biquad::high_pass(from),
            to: Biquad::low_pass(to),
            mean: 0.0,
        }
    }

    fn energy(&mut self, frame: &[f32]) -> f32 {
        let sum: f32 = frame
            .iter()
            .map(|s| self.to.run(self.from.run(*s)).powi(2))
            .sum();
        sum / frame.len() as f32
    }
}

pub struct Tone {
    /// Le corps de la voix, et ce qui la rend intelligible.
    body: Band,
    edge: Band,
    heard: f32,
    /// Aigus rendus à un micro sourd, en décibels.
    lift: f32,
    bass: Biquad,
    treble: Biquad,
    /// Décibels des deux filtres.
    now: [f32; 2],
}

impl Default for Tone {
    fn default() -> Self {
        Self {
            body: Band::new(200.0, 1_000.0),
            edge: Band::new(2_000.0, 6_000.0),
            heard: 0.0,
            lift: 0.0,
            bass: Biquad::default(),
            treble: Biquad::default(),
            now: [0.0; 2],
        }
    }
}

impl Tone {
    /// Écart habituel entre `edge` et `body`, en décibels, pour un micro clair :
    /// de -9 à -16 selon les voix. Au-dessus, on ne touche à rien.
    const CLEAR: f32 = -13.0;
    const MOST: f32 = 8.0;
    /// Mémoire : 6 secondes de parole, et ce qu'il en faut avant d'agir.
    const MEMORY: f32 = 300.0;
    const ENOUGH: f32 = 100.0;
    /// Changement maximal par trame, en décibels.
    const STEP: f32 = 0.05;

    /// Une trame de 20 ms. `voice` : est-ce sûrement de la parole ?
    pub fn process(&mut self, frame: &mut [f32], voice: bool, set: &Treatment) {
        let (body, edge) = (self.body.energy(frame), self.edge.energy(frame));
        if voice {
            self.heard = (self.heard + 1.0).min(Self::MEMORY);
            self.body.mean += (body - self.body.mean) / self.heard;
            self.edge.mean += (edge - self.edge.mean) / self.heard;
        }
        let mut goal = 0.0;
        if set.clarity.load(Ordering::Relaxed) && self.heard > Self::ENOUGH {
            let gap = 10.0 * (self.edge.mean.max(1e-12) / self.body.mean.max(1e-12)).log10();
            goal = (Self::CLEAR - gap).clamp(0.0, Self::MOST);
        }
        self.lift += (goal - self.lift).clamp(-Self::STEP, Self::STEP);
        let bass = f32::from(set.bass.load(Ordering::Relaxed));
        let treble = f32::from(set.treble.load(Ordering::Relaxed)) + self.lift;
        // Rien à changer : le son passe tel quel.
        let wanted = [bass, treble];
        if wanted == [0.0; 2] && self.now == [0.0; 2] {
            return;
        }
        if wanted != self.now {
            self.bass.shelf(220.0, bass, true);
            self.treble.shelf(2_200.0, treble, false);
            self.now = wanted;
        }
        for s in frame {
            *s = self.treble.run(self.bass.run(*s));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::FRAME_SAMPLES;

    /// Gain en décibels d'un filtre à cette fréquence.
    fn gain(mut filter: impl FnMut(&mut [f32]), hz: f32) -> f32 {
        let mut x: Vec<f32> = (0..SAMPLE_RATE)
            .map(|i| (i as f32 * hz / SAMPLE_RATE as f32 % 1.0 * TAU).sin() * 0.1)
            .collect();
        filter(&mut x);
        let end = &x[SAMPLE_RATE as usize / 2..];
        let mean = end.iter().map(|s| s * s).sum::<f32>() / end.len() as f32;
        10.0 * (mean / 0.005).log10()
    }

    #[test]
    fn the_low_cut_spares_the_voice() {
        let at = |hz| gain(|x| LowCut::default().process(x), hz);
        assert!(at(25.0) < -15.0, "{}", at(25.0));
        assert!(at(120.0) > -1.5 && at(300.0) > -0.2);
    }

    #[test]
    fn bass_and_treble_move_their_own_side() {
        let set = Treatment::default();
        set.clarity.store(false, Ordering::Relaxed);
        set.bass.store(6, Ordering::Relaxed);
        set.treble.store(-6, Ordering::Relaxed);
        let at = |hz| {
            let mut tone = Tone::default();
            gain(
                |x| {
                    for frame in x.chunks_mut(FRAME_SAMPLES) {
                        tone.process(frame, true, &set);
                    }
                },
                hz,
            )
        };
        assert!((at(60.0) - 6.0).abs() < 0.5, "{}", at(60.0));
        assert!((at(12_000.0) + 6.0).abs() < 0.5, "{}", at(12_000.0));
        assert!(at(700.0).abs() < 1.0, "{}", at(700.0));
    }

    /// Voix de synthèse : 150 Hz et ses harmoniques, qui baissent de `slope`
    /// décibels par octave.
    fn lift(slope: f32) -> f32 {
        let set = Treatment::default();
        let mut tone = Tone::default();
        for n in 0..600 {
            let mut frame: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                let t = (n * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                (1..40)
                    .map(|h| {
                        let level = 10f32.powf(-slope * (h as f32).log2() / 20.0);
                        (t * 150.0 * h as f32 % 1.0 * TAU).sin() * level * 0.05
                    })
                    .sum()
            });
            tone.process(&mut frame, true, &set);
        }
        tone.lift
    }

    #[test]
    fn only_a_dull_microphone_is_helped() {
        assert_eq!(lift(6.0), 0.0);
        let dull = lift(15.0);
        assert!(dull > 4.0 && dull <= Tone::MOST, "{dull}");
    }
}

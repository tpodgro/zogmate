//! Du micro à l'envoi : écho, bruit de fond, frappe au clavier, puis la
//! décision d'ouvrir le micro. La même chaîne sert en ligne et au calibrage :
//! ce qu'on y entend de soi est ce que les autres entendent.

use crate::audio::rms_db;
use crate::dsp;
use crate::tone::{LowCut, Tone};
use aec3::nodes::audio::AudioFormat;
use aec3::pipelines::linear::{self, LinearPipeline};
use nnnoiseless::DenoiseState;
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, Ordering};
use zogmate_proto::{FRAME_SAMPLES, SAMPLE_RATE};

/// 10 ms : la longueur que traitent RNNoise et l'annulation d'écho.
const TEN_MS: usize = DenoiseState::FRAME_SIZE;

/// Ce qui ouvre le micro quand on parle sans touche.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gate {
    /// Il faut du volume et que ce soit une voix.
    #[default]
    Hybrid,
    /// Tout ce qui dépasse le seuil.
    Volume,
    /// Toute voix, à n'importe quel volume.
    Voice,
}

/// Réglages des traitements, partagés avec les threads audio : un changement
/// s'entend tout de suite.
pub struct Treatment {
    /// Force de la suppression du bruit, de 0 à 100.
    pub denoise: AtomicU8,
    /// Laisser passer davantage de ma voix d'origine quand la pièce est calme.
    pub ease: AtomicBool,
    /// Couper ce qui est plus grave que la voix.
    pub low_cut: AtomicBool,
    /// Rendre des aigus à un micro sourd.
    pub clarity: AtomicBool,
    /// Graves et aigus choisis à la main, en décibels.
    pub bass: AtomicI8,
    pub treble: AtomicI8,
    pub typing: AtomicBool,
    pub echo: AtomicBool,
    gate: AtomicU8,
    /// Baisse de ce que j'entends pendant que je parle, en décibels.
    pub duck_db: AtomicU8,
    /// Ce qui sort des haut-parleurs, pour le retirer du micro.
    far: Mutex<Option<Far>>,
}

type Far = <HeapRb<f32> as Split>::Prod;

impl Default for Treatment {
    fn default() -> Self {
        Self {
            denoise: AtomicU8::new(100),
            ease: AtomicBool::new(true),
            low_cut: AtomicBool::new(true),
            clarity: AtomicBool::new(true),
            bass: AtomicI8::new(0),
            treble: AtomicI8::new(0),
            typing: AtomicBool::new(true),
            echo: AtomicBool::new(true),
            gate: AtomicU8::new(Gate::Hybrid as u8),
            duck_db: AtomicU8::new(0),
            far: Mutex::new(None),
        }
    }
}

impl Treatment {
    pub fn gate(&self) -> Gate {
        match self.gate.load(Ordering::Relaxed) {
            x if x == Gate::Volume as u8 => Gate::Volume,
            x if x == Gate::Voice as u8 => Gate::Voice,
            _ => Gate::Hybrid,
        }
    }

    pub fn set_gate(&self, gate: Gate) {
        self.gate.store(gate as u8, Ordering::Relaxed);
    }

    /// Reçoit ce qui part vers les haut-parleurs.
    pub(crate) fn heard(&self, frame: &[f32]) {
        if let Ok(mut far) = self.far.lock()
            && let Some(into) = far.as_mut()
        {
            into.push_slice(frame);
        }
    }

    /// Ouvre la file de ce que jouent les haut-parleurs.
    fn tap(&self) -> Option<<HeapRb<f32> as Split>::Cons> {
        let (into, from) = HeapRb::new(SAMPLE_RATE as usize).split();
        *self.far.lock().ok()? = Some(into);
        Some(from)
    }

    fn untap(&self) {
        if let Ok(mut far) = self.far.lock() {
            *far = None;
        }
    }
}

/// Une trame de micro traitée.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// Volume, en dBFS.
    pub level: f32,
    /// Probabilité que ce soit une voix, de 0 à 1.
    pub voice: f32,
}

/// Est-ce que le micro entend les haut-parleurs ? Au casque, non : l'annulation
/// d'écho n'a rien à retirer, mais elle hache quand même ma voix dès que
/// quelqu'un parle en même temps que moi. On compare donc ce que jouent les
/// haut-parleurs et ce que capte le micro, chaque seconde.
struct Leak {
    /// La dernière seconde du micro, et celle des haut-parleurs avec le plus
    /// long retard possible en plus, à 4 kHz.
    near: VecDeque<f32>,
    far: VecDeque<f32>,
    /// Échantillons de micro depuis la dernière comparaison.
    fresh: usize,
    /// Retard trouvé la dernière fois.
    lag: usize,
    /// Secondes de suite où les haut-parleurs jouent sans que le micro les
    /// entende, et ce qu'il en faut pour conclure qu'il n'y a pas d'écho.
    clear: u32,
    needed: u32,
    /// Trames depuis le dernier son joué.
    silent: u32,
}

impl Default for Leak {
    fn default() -> Self {
        Self {
            near: VecDeque::from(vec![0.0; Self::SPAN]),
            far: VecDeque::from(vec![0.0; Self::SPAN + Self::LAGS]),
            fresh: 0,
            lag: usize::MAX,
            clear: 0,
            needed: 3,
            silent: u32::MAX,
        }
    }
}

impl Leak {
    const DOWN: usize = 12;
    const SPAN: usize = SAMPLE_RATE as usize / Self::DOWN;
    /// Retard le plus long : une demi-seconde.
    const LAGS: usize = Self::SPAN / 2;
    /// Ressemblance qui suffit à elle seule, et celle qui suffit quand le retard
    /// est le même que la seconde d'avant.
    const SURE: f32 = 0.35;
    const LIKELY: f32 = 0.15;
    /// En dessous, en dBFS, personne n'entend l'écho.
    const FAINT: f32 = -60.0;
    /// Une fois l'écho entendu, on ne s'en croit débarrassé qu'après 20 s.
    const LONG: u32 = 20;
    /// Les haut-parleurs se sont tus depuis une seconde : plus rien ne résonne.
    const STILL: u32 = 50;

    fn add(to: &mut VecDeque<f32>, sound: &[f32]) {
        for part in sound.as_chunks::<{ Self::DOWN }>().0 {
            to.pop_front();
            to.push_back(part.iter().sum::<f32>() / Self::DOWN as f32);
        }
    }

    fn played(&mut self, sound: &[f32]) {
        Self::add(&mut self.far, sound);
        if rms_db(sound) > -65.0 {
            self.silent = 0;
        }
    }

    fn captured(&mut self, sound: &[f32]) {
        Self::add(&mut self.near, sound);
        self.silent = self.silent.saturating_add(1);
        self.fresh += sound.len() / Self::DOWN;
        if self.fresh >= Self::SPAN {
            self.fresh = 0;
            self.compare();
        }
    }

    /// Les haut-parleurs se taisent depuis assez longtemps.
    fn quiet(&self) -> bool {
        self.silent >= Self::STILL
    }

    /// Faut-il retirer l'écho ? Oui tant qu'on ne sait pas.
    fn present(&self) -> bool {
        self.clear < self.needed && !self.quiet()
    }

    fn compare(&mut self) {
        if rms_db(&self.far.make_contiguous()[Self::LAGS..]) < -50.0 {
            return;
        }
        let sharp = |x: &[f32]| x.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>();
        let level = rms_db(self.near.make_contiguous());
        let near = sharp(self.near.make_contiguous());
        let far = sharp(self.far.make_contiguous());
        let mine = near.iter().map(|s| s * s).sum::<f32>().max(1e-9);
        let (mut best, mut lag) = (0f32, 0);
        for l in 0..Self::LAGS {
            let start = Self::LAGS - l;
            let (mut both, mut theirs) = ([0f32; 8], [0f32; 8]);
            let heard = far[start..start + near.len()].as_chunks::<8>().0;
            for (n, f) in near.as_chunks::<8>().0.iter().zip(heard) {
                for i in 0..8 {
                    both[i] += n[i] * f[i];
                    theirs[i] += f[i] * f[i];
                }
            }
            let theirs = theirs.iter().sum::<f32>().max(1e-9);
            let alike = both.iter().sum::<f32>().abs() / (mine * theirs).sqrt();
            if alike > best {
                (best, lag) = (alike, l);
            }
        }
        let same = lag.abs_diff(self.lag) <= 8;
        self.lag = lag;
        let echo = best > Self::SURE || best > Self::LIKELY && same;
        if echo && level + 20.0 * best.log10() > Self::FAINT {
            (self.clear, self.needed) = (0, Self::LONG);
        } else {
            self.clear = (self.clear + 1).min(self.needed);
        }
    }
}

/// Annulation d'écho.
struct Echo {
    line: LinearPipeline,
    leak: Leak,
    /// Part du son sans écho dans ce qui sort : 0 au casque, et tant que rien ne
    /// joue.
    part: f32,
    /// Le micro d'origine, retardé autant que `line` retarde le sien : passer de
    /// l'un à l'autre au milieu d'un mot ne s'entend pas.
    dry: VecDeque<f32>,
    far: <HeapRb<f32> as Split>::Cons,
    /// Rien ne joue : `line` se repose, et ce que le micro vient de capter attend ici, pour
    /// qu'elle reprenne comme si elle ne s'était jamais arrêtée.
    resting: bool,
    recent: VecDeque<f32>,
    /// Sans repos, pour comparer.
    #[cfg(test)]
    restless: bool,
}

impl Echo {
    /// Retard de `line`, en échantillons (19 ms).
    const DELAY: usize = 910;
    /// Ce qu'elle réécoute avant de reprendre : 200 ms, bien plus que son retard.
    const RECENT: usize = TEN_MS * 20;

    fn new(treatment: &Treatment) -> Option<Self> {
        let format = AudioFormat::ten_ms(SAMPLE_RATE, 1);
        let line = linear::builder(format, format)
            .initial_delay_ms(80)
            .enable_noise_suppression(false)
            .enable_gain_controller2(false)
            .build()
            .map_err(|e| tracing::warn!("annulation d'écho : {e}"))
            .ok()?;
        Some(Self {
            line,
            leak: Leak::default(),
            part: 0.0,
            dry: VecDeque::from(vec![0.0; Self::DELAY]),
            far: treatment.tap()?,
            resting: false,
            recent: VecDeque::new(),
            #[cfg(test)]
            restless: false,
        })
    }

    fn process(&mut self, frame: &mut [f32; FRAME_SAMPLES]) {
        let mut far = [0f32; TEN_MS];
        // Retard accumulé pendant que le micro ne donnait rien.
        let late = self.far.occupied_len().saturating_sub(TEN_MS * 20);
        self.far.skip(late);
        while self.far.occupied_len() >= TEN_MS {
            self.far.pop_slice(&mut far);
            self.leak.played(&far);
            if self.resting && self.leak.quiet() {
                continue;
            }
            self.wake();
            let _ = self.line.handle_render_frame(&far);
        }
        self.leak.captured(frame);
        let goal = if self.leak.present() { 1.0 } else { 0.0 };
        for part in frame.as_chunks_mut::<TEN_MS>().0 {
            let mut clean = [0f32; TEN_MS];
            // Calculé même au casque : il est prêt si les haut-parleurs reviennent.
            let done = if self.resting {
                self.recent.extend(part.iter());
                let old = self.recent.len().saturating_sub(Self::RECENT);
                self.recent.drain(..old);
                false
            } else {
                matches!(self.line.process_capture_frame(part, &mut clean), Ok(true))
            };
            let goal = if done { goal } else { 0.0 };
            let from = std::mem::replace(&mut self.part, goal);
            self.dry.extend(part.iter());
            let dry = self.dry.drain(..TEN_MS);
            for (i, ((out, dry), clean)) in part.iter_mut().zip(dry).zip(&clean).enumerate() {
                let now = from + (goal - from) * i as f32 / TEN_MS as f32;
                *out = dry + (clean - dry) * now;
            }
        }
        // Plus rien ne joue, et cette trame est déjà sortie sans elle. Pas avant la fin : elle
        // doit avoir reçu autant du micro que des haut-parleurs.
        self.resting |= self.leak.quiet() && self.part == 0.0;
        #[cfg(test)]
        if self.restless {
            self.resting = false;
        }
    }
}

impl Echo {
    /// Le son revient : elle réécoute les derniers instants, sans rien qui jouait.
    fn wake(&mut self) {
        if !std::mem::take(&mut self.resting) {
            return;
        }
        let recent = std::mem::take(&mut self.recent);
        let (recent, _) = recent.as_slices();
        for part in recent.as_chunks::<TEN_MS>().0 {
            let _ = self.line.handle_render_frame(&[0.0; TEN_MS]);
            let _ = self.line.process_capture_frame(part, &mut [0.0; TEN_MS]);
        }
    }
}

/// Frappe au clavier : un choc bref et aigu, sans voix.
struct Typing {
    /// Niveau habituel des aigus.
    calm: f32,
    last: f32,
    /// Dizaines de millisecondes à atténuer encore.
    hold: u8,
    /// Dizaines de millisecondes d'aigus de suite, et depuis la dernière voix.
    run: u32,
    since: u32,
    gain: f32,
}

impl Default for Typing {
    fn default() -> Self {
        Self {
            calm: 0.001,
            last: 0.0,
            hold: 0,
            run: 0,
            since: u32::MAX,
            gain: 1.0,
        }
    }
}

impl Typing {
    /// Baisse d'une frappe : -20 dB.
    const LOW: f32 = 0.1;
    /// Un « s » ou un « ch » est aigu lui aussi et ne ressemble pas à une voix,
    /// mais il dure plus qu'un choc, ou suit une voyelle de près.
    const KEY: u32 = 3;
    const WORD: u32 = 15;

    /// `raw` est en avance de 10 ms sur `out` : la baisse commence avant le choc.
    fn process(&mut self, raw: &[f32], out: &mut [f32], voice: f32) {
        let mut sum = 0f32;
        for s in raw {
            sum += (s - self.last).powi(2);
            self.last = *s;
        }
        let sharp = (sum / raw.len() as f32).sqrt();
        // Une touche ressemble parfois un peu à une voix : il faut en être sûr.
        self.since = match voice {
            0.8.. => 0,
            _ => self.since.saturating_add(1),
        };
        let shrill = sharp > 4.0 * self.calm && sharp > 0.001;
        self.run = if shrill { self.run + 1 } else { 0 };
        if self.since < Self::WORD || self.run > Self::KEY {
            self.hold = 0;
        } else if shrill && voice < 0.6 {
            self.hold = 6;
        } else {
            self.hold = self.hold.saturating_sub(1);
        }
        let speed = if sharp < self.calm { 0.2 } else { 0.02 };
        self.calm += (sharp - self.calm) * speed;
        let goal = if self.hold > 0 && voice < 0.75 {
            Self::LOW
        } else {
            1.0
        };
        dsp::ramp(out, self.gain, goal);
        self.gain = goal;
    }
}

/// Un cri aigu : RNNoise le prend pour du bruit, l'efface et ferme le micro.
/// Il est pourtant fort, et sa vibration se répète, ce que ne fait pas un choc.
struct Shout {
    /// Les 40 dernières millisecondes, à 8 kHz.
    past: [f32; Self::SPAN],
    /// Trames de suite qui y ressemblent, et trames à laisser encore passer.
    sure: u8,
    left: u8,
}

impl Default for Shout {
    fn default() -> Self {
        Self {
            past: [0.0; Self::SPAN],
            sure: 0,
            left: 0,
        }
    }
}

impl Shout {
    const SPAN: usize = 320;
    /// En dessous, on ne crie pas.
    const LEAST: f32 = -30.0;

    /// Vrai pendant un cri, puis encore un instant : une voix se casse.
    fn hears(&mut self, frame: &[f32; FRAME_SAMPLES]) -> bool {
        let new = FRAME_SAMPLES / 6;
        self.past.copy_within(new.., 0);
        let slot = &mut self.past[Self::SPAN - new..];
        for (out, six) in slot.iter_mut().zip(frame.as_chunks::<6>().0) {
            *out = six.iter().sum::<f32>() / 6.0;
        }
        let yes = rms_db(frame) > Self::LEAST && self.repeats();
        self.sure = if yes { self.sure.saturating_add(1) } else { 0 };
        self.left = match self.sure {
            2.. => 6,
            _ => self.left.saturating_sub(1),
        };
        self.left > 0
    }

    /// Une voix se répète de 55 à 400 fois par seconde, ou un multiple.
    fn repeats(&self) -> bool {
        let mean = self.past.iter().sum::<f32>() / Self::SPAN as f32;
        let x = self.past.map(|v| v - mean);
        (20..=145).any(|lag| {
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

/// Ce qu'on laisse du son d'origine pendant que je parle. Dans une pièce calme,
/// la suppression du bruit ôte des bouts de voix pour rien ; dans le bruit, il la
/// faut entière. Entre les phrases, elle l'est toujours.
struct Ease {
    /// Bruit de la pièce et volume de ma voix, en dBFS.
    floor: f32,
    speech: f32,
    /// Dizaines de millisecondes depuis la dernière syllabe.
    since: u32,
}

impl Default for Ease {
    fn default() -> Self {
        Self {
            floor: -50.0,
            speech: -26.0,
            since: u32::MAX,
        }
    }
}

impl Ease {
    /// Part d'origine au mieux.
    const MOST: f32 = 0.5;
    /// Écart entre la voix et le bruit, en décibels : rien en dessous du
    /// premier, tout au-dessus du second.
    const NOISY: f32 = 28.0;
    const QUIET: f32 = 42.0;
    /// Une consonne sourde (« s », « ch ») suit une voyelle de près.
    const WORD: u32 = 15;

    /// 10 ms de micro brut, et la probabilité que ce soit une voix. Rend la part
    /// d'origine à garder.
    fn kept(&mut self, raw: &[f32], voice: f32) -> f32 {
        let level = rms_db(raw).max(-80.0);
        if voice > 0.6 {
            self.since = 0;
            // Les syllabes pleines disent à quel volume je parle, pas les fins
            // de mots.
            let speed = if level > self.speech { 0.05 } else { 0.003 };
            self.speech += (level - self.speech) * speed;
        } else {
            self.since = self.since.saturating_add(1);
        }
        // Le bruit se lit dans les silences : descente rapide, remontée lente.
        self.floor += if level < self.floor {
            (level - self.floor) * 0.2
        } else {
            0.01
        };
        if self.since >= Self::WORD {
            return 0.0;
        }
        let gap = self.speech - self.floor;
        Self::MOST * ((gap - Self::NOISY) / (Self::QUIET - Self::NOISY)).clamp(0.0, 1.0)
    }
}

/// Tous les traitements, dans l'ordre.
pub struct Chain {
    low_cut: LowCut,
    tone: Tone,
    ease: Ease,
    /// Part du son d'origine laissée à la fin des dernières 10 ms.
    kept: f32,
    noise: Box<DenoiseState<'static>>,
    /// Les 10 dernières millisecondes brutes : RNNoise rend le son avec ce
    /// retard, il faut le même pour mélanger les deux.
    dry: [f32; TEN_MS],
    typing: Typing,
    shout: Shout,
    whistle: dsp::Whistle,
    echo: Option<Echo>,
}

impl Default for Chain {
    fn default() -> Self {
        Self {
            low_cut: LowCut::default(),
            tone: Tone::default(),
            ease: Ease::default(),
            kept: 0.0,
            noise: DenoiseState::new(),
            dry: [0.0; TEN_MS],
            typing: Typing::default(),
            shout: Shout::default(),
            whistle: dsp::Whistle::voice(),
            echo: None,
        }
    }
}

impl Chain {
    pub fn process(&mut self, frame: &mut [f32; FRAME_SAMPLES], set: &Treatment) -> Heard {
        if set.echo.load(Ordering::Relaxed) {
            // Un autre micro a pris la file (calibrage) : on la reprend.
            let lost = |e: &Echo| !e.far.write_is_held();
            if self.echo.as_ref().is_none_or(lost) {
                self.echo = Echo::new(set);
            }
            if let Some(echo) = &mut self.echo {
                echo.process(frame);
            }
        } else if self.echo.take().is_some() {
            set.untap();
        }
        if set.low_cut.load(Ordering::Relaxed) {
            self.low_cut.process(frame);
        }
        // Avant les autres traitements : un larsen ou une alarme se répète comme
        // un cri, et passerait pour une voix.
        if let Some(hz) = self.whistle.process(frame, 1) {
            tracing::info!("sifflement de {hz:.0} Hz coupé dans le micro");
        }
        let wet = set.denoise.load(Ordering::Relaxed).min(100) as f32 / 100.0;
        let typing = set.typing.load(Ordering::Relaxed);
        let shout = self.shout.hears(frame);
        let mut voice = if shout { 1f32 } else { 0.0 };
        for part in frame.as_chunks_mut::<TEN_MS>().0 {
            let raw = *part;
            let scaled = raw.map(|s| s * 32767.0);
            let mut clean = [0f32; TEN_MS];
            // Calculé même sans suppression : c'est lui qui reconnaît la voix.
            let sure = self.noise.process_frame(&mut clean, &scaled);
            // D'un cri, on garde l'essentiel du son d'origine.
            let mut to = if shout { 0.7 } else { 0.0 };
            let eased = self.ease.kept(&raw, sure.max(voice));
            if set.ease.load(Ordering::Relaxed) {
                to = eased.max(to);
            }
            let from = std::mem::replace(&mut self.kept, to);
            for (i, ((out, dry), clean)) in part.iter_mut().zip(&self.dry).zip(&clean).enumerate() {
                let kept = from + (to - from) * i as f32 / TEN_MS as f32;
                *out = dry + (clean / 32767.0 - dry) * wet * (1.0 - kept);
            }
            self.dry = raw;
            if typing {
                self.typing.process(&raw, part, sure.max(voice));
            }
            voice = voice.max(sure);
        }
        // Le seuil se compare au micro sans son timbre : le régler ne change pas
        // ce qui l'ouvre.
        let level = rms_db(frame);
        self.tone.process(frame, voice > 0.8, set);
        Heard { level, voice }
    }
}

/// Ouvre et ferme le micro.
#[derive(Default)]
pub struct Opener {
    open: bool,
    /// Trames de suite qui méritent d'ouvrir.
    sure: u8,
    /// Trames avant de fermer.
    left: u32,
}

impl Opener {
    /// 300 ms après la dernière syllabe.
    const HANG: u32 = 15;

    pub fn hears(&mut self, gate: Gate, threshold: f32, heard: Heard) -> bool {
        // Une fois ouvert, on est plus tolérant : une fin de phrase baisse.
        let (volume, voice) = if self.open {
            (heard.level > threshold - 6.0, heard.voice > 0.35)
        } else {
            (heard.level > threshold, heard.voice > 0.6)
        };
        let (yes, needed) = match gate {
            Gate::Volume => (heard.level > threshold, 1),
            // Deux trames de suite : un choc isolé ressemble parfois à une voix.
            Gate::Hybrid => (volume && voice, 2),
            Gate::Voice => (heard.level > -62.0 && voice, 2),
        };
        self.sure = if yes { self.sure.saturating_add(1) } else { 0 };
        if yes && (self.open || self.sure >= needed) {
            self.open = true;
            self.left = Self::HANG;
        } else if self.left > 0 {
            self.left -= 1;
        } else {
            self.open = false;
        }
        self.open
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }
}

/// Les dernières trames avant l'ouverture : le début du mot part avec le reste.
#[derive(Default)]
pub struct Lead {
    kept: VecDeque<[f32; FRAME_SAMPLES]>,
}

impl Lead {
    const FRAMES: usize = 3;

    pub fn keep(&mut self, frame: &[f32; FRAME_SAMPLES]) {
        if self.kept.len() == Self::FRAMES {
            self.kept.pop_front();
        }
        self.kept.push_back(*frame);
    }

    pub fn take(&mut self) -> impl Iterator<Item = [f32; FRAME_SAMPLES]> + '_ {
        self.kept.drain(..)
    }

    pub fn clear(&mut self) {
        self.kept.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(level: f32, voice: f32) -> Heard {
        Heard { level, voice }
    }

    #[test]
    fn hybrid_needs_both_volume_and_a_voice() {
        let run = |gate, frames: &[Heard]| {
            let mut o = Opener::default();
            frames.iter().any(|h| o.hears(gate, -40.0, *h))
        };
        let (keys, far, talk) = (
            [heard(-20.0, 0.2); 30],
            [heard(-50.0, 0.9); 30],
            [heard(-25.0, 0.9); 30],
        );
        for (gate, wanted) in [
            (Gate::Hybrid, [false, false, true]),
            (Gate::Volume, [true, false, true]),
            (Gate::Voice, [false, true, true]),
        ] {
            let got = [run(gate, &keys), run(gate, &far), run(gate, &talk)];
            assert_eq!(got, wanted, "{gate:?}");
        }
        // Un choc isolé qui ressemble à une voix n'ouvre pas.
        assert!(!run(
            Gate::Hybrid,
            &[heard(-60.0, 0.0), heard(-15.0, 0.95), heard(-60.0, 0.1)]
        ));
    }

    #[test]
    fn a_word_that_fades_is_not_cut() {
        let mut o = Opener::default();
        for _ in 0..5 {
            o.hears(Gate::Hybrid, -40.0, heard(-25.0, 0.9));
        }
        // Sous le seuil, mais encore de la voix.
        assert!((0..50).all(|_| o.hears(Gate::Hybrid, -40.0, heard(-44.0, 0.6))));
        let silent = heard(-70.0, 0.0);
        let still = (0..50).filter(|_| o.hears(Gate::Hybrid, -40.0, silent));
        assert_eq!(still.count(), Opener::HANG as usize);
    }

    /// Son grave et régulier d'une voix : 150 Hz et ses harmoniques, par
    /// syllabes.
    fn speech(at: usize) -> f32 {
        let t = at as f32 / SAMPLE_RATE as f32;
        let word = (t * 3.0 * std::f32::consts::PI).sin().max(0.0);
        let turn = t * 150.0 * std::f32::consts::TAU;
        (1..=12)
            .map(|h| (turn * h as f32).sin() / h as f32)
            .sum::<f32>()
            * word
            * 0.1
    }

    fn quiet_set() -> Treatment {
        let set = Treatment::default();
        set.denoise.store(0, Ordering::Relaxed);
        set.typing.store(false, Ordering::Relaxed);
        set.echo.store(false, Ordering::Relaxed);
        set.low_cut.store(false, Ordering::Relaxed);
        set.clarity.store(false, Ordering::Relaxed);
        set
    }

    #[test]
    fn everything_off_changes_nothing_but_ten_milliseconds() {
        let (set, mut chain) = (quiet_set(), Chain::default());
        let mut out = Vec::new();
        for n in 0..20 {
            let mut f: [f32; FRAME_SAMPLES] =
                std::array::from_fn(|i| speech(n * FRAME_SAMPLES + i));
            chain.process(&mut f, &set);
            out.extend_from_slice(&f);
        }
        for (i, s) in out[TEN_MS..].iter().enumerate() {
            assert!((s - speech(i)).abs() < 1e-6);
        }
    }

    /// Une pause des haut-parleurs repose l'annulation d'écho : à la reprise, elle
    /// l'enlève aussi bien, et aussi vite, que si elle n'avait jamais cessé.
    #[test]
    fn a_rest_does_not_let_the_echo_through() {
        let run = |restless: bool| {
            let set = quiet_set();
            let mut echo = Echo::new(&set).unwrap();
            echo.restless = restless;
            let mut seed = 1u32;
            let mut noise = || {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                seed as f32 / u32::MAX as f32 - 0.5
            };
            let mut low = 0f32;
            let mut far = Vec::new();
            let (mut out, mut heard, mut rested) = (Vec::new(), Vec::new(), 0);
            for n in 0..1100 {
                let at = n * FRAME_SAMPLES;
                // 6 s de son, 6 s de silence où je parle, puis du son.
                let plays = n % 600 < 300 || n >= 900;
                let played: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                    low += (noise() - low) * 0.2;
                    let burst = if ((at + i) / 12_000).is_multiple_of(3) {
                        0.05
                    } else {
                        0.5
                    };
                    if plays { low * burst } else { 0.0 }
                });
                far.extend_from_slice(&played);
                set.heard(&played);
                let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                    let echo = (at + i).checked_sub(4_000).map_or(0.0, |i| far[i] * 0.3);
                    let me = if plays { 0.0 } else { speech(at + i) };
                    echo + me + noise() * 0.0005
                });
                heard.extend_from_slice(&f);
                echo.process(&mut f);
                rested += u32::from(echo.resting);
                out.extend_from_slice(&f);
            }
            (out, heard, rested)
        };
        let ((always, heard, none), (rest, _, rested)) = (run(true), run(false));
        assert_eq!(none, 0);
        assert!(rested > 200, "{rested}");
        // Pendant la pause, ma voix sort à l'identique.
        assert_eq!(always[400 * 960..600 * 960], rest[400 * 960..600 * 960]);
        // À la reprise, par demi-seconde.
        for from in [600usize, 625, 650, 700, 800] {
            let part = |x: &[f32]| rms_db(&x[from * 960..(from + 25) * 960]);
            let (a, b, raw) = (part(&always), part(&rest), part(&heard));
            eprintln!("{from} : micro {raw:.1}, sans repos {a:.1}, avec {b:.1} dB");
            assert!(b < a + 1.0, "{from} : {b:.1} dB au lieu de {a:.1}");
        }
        let jump = |x: &[f32]| {
            x.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let around = 598 * 960..606 * 960;
        assert!(jump(&rest[around.clone()]) < jump(&always[around]) * 1.2 + 0.002);
    }

    #[test]
    fn the_echo_of_the_speakers_is_removed_and_my_voice_kept() {
        let set = quiet_set();
        set.echo.store(true, Ordering::Relaxed);
        let mut chain = Chain::default();
        let mut seed = 1u32;
        // Ce que jouent les haut-parleurs : un bruit coloré, par bouffées.
        let mut low = 0f32;
        let far: Vec<f32> = (0..SAMPLE_RATE as usize * 8)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                low += ((seed as f32 / u32::MAX as f32 - 0.5) - low) * 0.2;
                low * if i / 12_000 % 3 == 0 { 0.05 } else { 0.5 }
            })
            .collect();
        let echo = |i: usize| i.checked_sub(4_000).map_or(0.0, |i| far[i] * 0.3);
        let (mut before, mut after, mut mine) = (0f32, 0f32, 0f32);
        // Le premier passage ouvre la file des haut-parleurs.
        chain.process(&mut [0.0; FRAME_SAMPLES], &set);
        for n in 0..400 {
            let at = n * FRAME_SAMPLES;
            // Seul l'écho pendant 6 s, puis seulement ma voix.
            let talk = n >= 300;
            let played: [f32; FRAME_SAMPLES] =
                std::array::from_fn(|i| if talk { 0.0 } else { far[at + i] });
            set.heard(&played);
            let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| match talk {
                true => speech(at + i),
                false => echo(at + i),
            });
            let level = rms_db(&f);
            chain.process(&mut f, &set);
            if (200..300).contains(&n) {
                before = before.max(level);
                after = after.max(rms_db(&f).max(-90.0) + 100.0);
            } else if n > 320 {
                mine = mine.max(rms_db(&f) + 100.0);
            }
        }
        let after = after - 100.0;
        assert!(after < -50.0, "écho restant : {after} dB");
        assert!(mine - 100.0 > -25.0, "ma voix : {} dB", mine - 100.0);
    }

    /// Bruit entre -1 et 1.
    fn hiss(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *seed as f32 / u32::MAX as f32 * 2.0 - 1.0
    }

    /// Au casque, quelqu'un parle en même temps que moi : ma voix ne doit pas
    /// être touchée, une fois qu'on sait que le micro ne l'entend pas.
    #[test]
    fn with_a_headset_my_voice_is_left_alone() {
        let set = quiet_set();
        set.echo.store(true, Ordering::Relaxed);
        let (mut chain, mut seed) = (Chain::default(), 1u32);
        chain.process(&mut [0.0; FRAME_SAMPLES], &set);
        for n in 0..400 {
            // Une autre voix, par bouffées.
            let force = if n / 12 % 3 == 0 { 0.01 } else { 0.2 };
            set.heard(&std::array::from_fn::<_, FRAME_SAMPLES, _>(|_| {
                hiss(&mut seed) * force
            }));
            let at = n * FRAME_SAMPLES;
            let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| speech(at + i));
            chain.process(&mut f, &set);
            if n > 210 {
                for (i, s) in f.iter().enumerate() {
                    let mine = speech(at + i - Echo::DELAY - TEN_MS);
                    assert!((s - mine).abs() < 1e-4, "trame {n}");
                }
            }
        }
    }

    /// Un « s » est aigu comme une touche, mais il fait partie du mot.
    #[test]
    fn an_s_is_not_a_key() {
        let mut seed = 5u32;
        let mut level = |typing: &mut Typing, count: usize, voice: f32, force: f32| {
            let mut gain = 0.0;
            for _ in 0..count {
                let raw: [f32; TEN_MS] = std::array::from_fn(|_| hiss(&mut seed) * force);
                let mut out = [1f32; TEN_MS];
                typing.process(&raw, &mut out, voice);
                gain = out[TEN_MS - 1];
            }
            gain
        };
        // Juste après une voyelle.
        let mut typing = Typing::default();
        level(&mut typing, 50, 0.9, 0.001);
        assert_eq!(level(&mut typing, 1, 0.1, 0.1), 1.0);
        // En début de phrase : il est rendu dès qu'il dure.
        let mut typing = Typing::default();
        level(&mut typing, 50, 0.0, 0.001);
        assert!(level(&mut typing, 1, 0.1, 0.1) < 0.2);
        assert_eq!(level(&mut typing, 4, 0.1, 0.1), 1.0);
    }

    #[test]
    fn typing_is_softened() {
        let run = |on| {
            let set = quiet_set();
            set.typing.store(on, Ordering::Relaxed);
            let (mut chain, mut seed, mut loud) = (Chain::default(), 3u32, 0f32);
            for n in 0..200 {
                let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                    seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    let hiss = seed as f32 / u32::MAX as f32 - 0.5;
                    // Une touche toutes les 200 ms, 5 ms de choc.
                    let hit = n % 10 == 5 && (300..540).contains(&i);
                    hiss * if hit { 0.3 } else { 0.0005 }
                });
                chain.process(&mut f, &set);
                loud = loud.max(f.iter().fold(0f32, |m, s| m.max(s.abs())));
            }
            loud
        };
        let (without, with) = (run(false), run(true));
        assert!(with < without * 0.25, "{with} au lieu de {without}");
    }

    /// Un cri : aigu, tenu, un peu rauque, qui sature parfois le micro.
    fn scream(at: usize, pitch: f32, force: f32) -> f32 {
        let t = at as f32 / SAMPLE_RATE as f32;
        let turn =
            t * pitch * std::f32::consts::TAU + 6.0 * (t * 5.5 * std::f32::consts::TAU).sin();
        let rough = 1.0 + 0.25 * (t * 70.0 * std::f32::consts::TAU).sin();
        let v: f32 = (1..=14)
            .map(|h| {
                (turn * h as f32).sin() * (-((h as f32 * pitch - 1400.0) / 1300.0).powi(2)).exp()
            })
            .sum();
        (v * rough * force).clamp(-1.0, 1.0)
    }

    #[test]
    fn a_scream_is_not_taken_for_noise() {
        for (pitch, force) in [
            (300.0, 0.3),
            (600.0, 0.3),
            (850.0, 0.3),
            (600.0, 1.5),
            (850.0, 1.5),
        ] {
            let set = Treatment::default();
            set.echo.store(false, Ordering::Relaxed);
            let (mut chain, mut opener) = (Chain::default(), Opener::default());
            for n in 0..150 {
                let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                    let at = n * FRAME_SAMPLES + i;
                    if n < 50 {
                        speech(at)
                    } else {
                        scream(at, pitch, force)
                    }
                });
                let raw = rms_db(&f);
                let heard = chain.process(&mut f, &set);
                let open = opener.hears(Gate::Hybrid, -45.0, heard);
                if n >= 56 {
                    assert!(open, "{pitch} Hz, {force} : fermé à la trame {n}");
                    assert!(heard.level > raw - 7.0, "{pitch} Hz, {force} : effacé");
                }
            }
        }
    }

    /// Un larsen ou une alarme : personne ne doit l'entendre longtemps.
    #[test]
    fn a_whistle_does_not_stay_on_air() {
        for hz in [440.0f32, 800.0, 1000.0, 1500.0, 2500.0, 3500.0] {
            let set = Treatment::default();
            set.echo.store(false, Ordering::Relaxed);
            let (mut chain, mut opener) = (Chain::default(), Opener::default());
            for n in 0..150 {
                let mut f: [f32; FRAME_SAMPLES] = std::array::from_fn(|i| {
                    let at = n * FRAME_SAMPLES + i;
                    let turn = (at as f32 * hz / SAMPLE_RATE as f32).fract();
                    match n {
                        0..50 => speech(at),
                        _ => (turn * std::f32::consts::TAU).sin() * 0.3,
                    }
                });
                let heard = chain.process(&mut f, &set);
                let open = opener.hears(Gate::Hybrid, -45.0, heard);
                assert!(n < 62 || rms_db(&f) < -45.0, "{hz} Hz, trame {n}");
                assert!(n < 80 || !open, "{hz} Hz : ouvert à la trame {n}");
            }
        }
    }

    #[test]
    fn a_loud_noise_is_not_a_scream() {
        let (set, mut chain) = (Treatment::default(), Chain::default());
        set.echo.store(false, Ordering::Relaxed);
        let mut seed = 1u32;
        for n in 0..200 {
            let mut f = [0f32; FRAME_SAMPLES];
            for s in &mut f {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                *s = (seed >> 16) as f32 / 65_536.0 - 0.5;
            }
            chain.process(&mut f, &set);
            assert!(chain.shout.left == 0, "bruit pris pour un cri, trame {n}");
        }
    }

    /// Mesure : ce que ma voix demande au processeur, sur dix secondes.
    #[test]
    #[ignore]
    fn speed() {
        let set = Treatment::default();
        set.denoise.store(100, Ordering::Relaxed);
        for echo in [false, true] {
            set.echo.store(echo, Ordering::Relaxed);
            let mut chain = Chain::default();
            let mut coder = crate::opus::Encoder::new(64_000).unwrap();
            let mut out = [0; zogmate_proto::MAX_OPUS_PACKET];
            let start = std::time::Instant::now();
            for n in 0..500 {
                let mut frame = std::array::from_fn(|i| speech(n * FRAME_SAMPLES + i));
                chain.process(&mut frame, &set);
                let pcm = frame.map(|s| (s * 32767.0) as i16);
                coder.encode(&pcm, &mut out).unwrap();
            }
            let part = start.elapsed().as_secs_f64() * 10.0;
            println!("écho {echo} : {part:.1} % d'un cœur");
        }
    }
}

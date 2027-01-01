//! Clips : les derniers instants d'un partage regardé, gardés dans une vidéo.
//!
//! Tant qu'on regarde un partage, ses images sont gardées telles qu'elles sont
//! arrivées, avec le son du partage et la voix de celui qui partage, dans des
//! fichiers qui s'effacent seuls (voir `shelf.rs`). Un clip
//! les recopie dans un fichier MP4 (H.264 et AAC) sans les encoder à nouveau, sauf
//! quand il commence entre deux images complètes, que le partage est en JPEG, que sa
//! taille change ou que la webcam est à part.

use crate::dsp::Limiter;
use crate::h264;
use crate::screen::{self, ScreenView};
use crate::shelf::{Kept, Shelf};
use anyhow::{Context, Result, anyhow, bail};
use bytes::Bytes;
use fast_image_resize as fir;
use filmcraft_aac::{Encoder, EncoderConfig};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use zogmate_proto::{ClientId, FRAME_SAMPLES, decode_screen_frame, screen_frame_h264};

/// Ce qu'on peut reprendre d'un partage : le clip se choisit là-dedans.
pub const WHOLE: Duration = Duration::from_secs(90);
/// Un clip qui commence à moins de cela d'une image complète part d'elle : il est
/// alors copié sans rien encoder.
const SNAP: Duration = Duration::from_millis(150);
/// Place prise au plus par un partage regardé.
const MAX_BYTES: usize = 200 << 20;
/// Pareil pour ce que le disque a refusé, qui reste en mémoire.
const MAX_HELD: usize = 64 << 20;
/// Au-delà sans image complète, on ne garde plus rien jusqu'à la prochaine : le
/// serveur, trop ancien, n'en demande pas.
const MAX_RUN: usize = 96 << 20;
/// Unités de temps par seconde dans le fichier.
const CLOCK: u64 = 90_000;
const RATE: u32 = 48_000;
const SOUND_BITRATE: u32 = 128_000;
/// Encodé à nouveau, un clip ne dépasse pas le 1080p : plus grand, il pèserait bien
/// plus pour peu.
const LONGEST: usize = 1920;
/// Écart à partir duquel le son est recalé sur l'horloge.
const DRIFT: i64 = RATE as i64 / 5;

/// Le son attend en mémoire, et part sur le disque par secondes entières : le fil du
/// son, lui, n'attend jamais le disque.
const BLOCK: usize = 50;

#[derive(Clone)]
struct Shot {
    at: Instant,
    raw: Kept,
    key: bool,
}

/// Les derniers instants d'un partage.
#[derive(Default)]
pub struct Tape {
    /// Commence toujours par une image complète.
    shots: VecDeque<Shot>,
    bytes: usize,
    /// Ce qui, là-dedans, est en mémoire.
    held: usize,
    /// Une trame stéréo de 20 ms à chaque fois.
    sound: VecDeque<(Instant, Kept)>,
    /// Combien, à la fin, attendent encore en mémoire.
    fresh: usize,
    /// Trop d'images depuis la dernière complète.
    lost: bool,
}

impl Tape {
    fn see(&mut self, at: Instant, raw: Kept, key: bool) {
        if key {
            self.lost = false;
        } else if self.shots.is_empty() {
            return;
        }
        self.bytes += raw.len();
        self.held += raw.held();
        self.shots.push_back(Shot { at, raw, key });
        // Avant la dernière image complète qui précède le début, rien ne sert.
        let start = at.checked_sub(WHOLE);
        while let Some(next) = self.next_key()
            && (self.bytes > MAX_BYTES
                || self.held > MAX_HELD
                || start.is_some_and(|s| self.shots[next].at <= s))
        {
            for old in self.shots.drain(..next) {
                self.bytes -= old.raw.len();
                self.held -= old.raw.held();
            }
        }
        if (self.bytes > MAX_RUN || self.held > MAX_HELD) && self.next_key().is_none() {
            self.shots.clear();
            (self.bytes, self.held) = (0, 0);
            self.lost = true;
        }
    }

    /// Deuxième image complète de la mémoire.
    fn next_key(&self) -> Option<usize> {
        let mut keys = self.shots.iter().skip(1);
        keys.position(|s| s.key).map(|i| i + 1)
    }

    fn hear(&mut self, at: Instant, frame: &[i16]) {
        let bytes: Vec<u8> = frame.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.sound.push_back((at, Bytes::from(bytes).into()));
        self.fresh += 1;
        while self.sound.front().is_some_and(|(t, _)| at - *t > WHOLE) {
            self.sound.pop_front();
        }
        self.fresh = self.fresh.min(self.sound.len());
    }

    /// Le son à ranger, s'il y en a assez.
    fn loose(&self) -> Option<Vec<(Instant, Kept)>> {
        let from = self.sound.len() - self.fresh;
        (self.fresh >= BLOCK).then(|| self.sound.range(from..).cloned().collect())
    }

    /// Ce son est rangé. Entre-temps, il a pu en arriver, ou en partir du début.
    fn stored(&mut self, block: Vec<(Instant, Kept)>) {
        let mut block = block.into_iter().peekable();
        let from = self.sound.len() - self.fresh;
        for (at, kept) in self.sound.range_mut(from..) {
            while block.next_if(|(t, _)| t < at).is_some() {}
            let Some((_, new)) = block.next_if(|(t, _)| t == at) else {
                break;
            };
            *kept = new;
            self.fresh -= 1;
        }
    }

    /// Tout ce qui est gardé.
    fn cut(&self, now: Instant) -> Result<Cut> {
        if self.lost {
            bail!("ce serveur est trop ancien pour faire des clips");
        }
        let Some(oldest) = self.shots.front() else {
            bail!("ce partage vient de commencer, réessaie dans un instant");
        };
        let start = now
            .checked_sub(WHOLE)
            .map_or(oldest.at, |t| t.max(oldest.at));
        let all = Cut {
            start,
            end: now,
            shots: self.shots.iter().cloned().collect(),
            sound: self.sound.iter().cloned().collect(),
        };
        Ok(all.trim(0.0, all.seconds()))
    }
}

/// Un partage regardé : ce qu'on en garde, et où. Le disque a son propre verrou, que
/// le fil du son ne prend jamais.
#[derive(Default)]
pub(crate) struct Watched {
    tape: Mutex<Tape>,
    shelf: Mutex<Shelf>,
}

impl Watched {
    /// Garde une image. Écrit sur le disque : à appeler hors du fil du réseau.
    pub fn see(&self, raw: Bytes, key: bool) {
        self.see_at(Instant::now(), raw, key);
    }

    fn see_at(&self, at: Instant, raw: Bytes, key: bool) {
        let mut shelf = lock(&self.shelf);
        let raw = shelf.put(raw);
        let loose = {
            let mut tape = lock(&self.tape);
            tape.see(at, raw, key);
            tape.loose()
        };
        if let Some(mut block) = loose {
            for (_, kept) in &mut block {
                if let Kept::Memory(bytes) = kept {
                    *kept = shelf.put(std::mem::take(bytes));
                }
            }
            lock(&self.tape).stored(block);
        }
    }
}

/// Les partages regardés en ce moment.
#[derive(Default)]
pub struct Tapes {
    tapes: Mutex<HashMap<ClientId, Arc<Watched>>>,
    /// Partage dont on choisit un clip : son direct se tait pendant ce temps.
    hushed: Mutex<Option<ClientId>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Tapes {
    /// Tait le son de ce partage dans mes oreilles, sans rien changer à ce que gardent
    /// les clips.
    pub fn hush(&self, sharer: Option<ClientId>) {
        *lock(&self.hushed) = sharer;
    }

    pub(crate) fn hushed(&self) -> Option<ClientId> {
        *lock(&self.hushed)
    }

    /// Garde ce partage jusqu'à ce qu'on lâche ce qui est rendu.
    pub(crate) fn start(&self, sharer: ClientId) -> Taping<'_> {
        let tape: Arc<Watched> = Arc::default();
        lock(&self.tapes).insert(sharer, tape.clone());
        Taping {
            tapes: self,
            sharer,
            tape,
        }
    }

    /// On ne regarde plus ce partage : tout est rendu aussitôt, sans attendre que le
    /// serveur ferme son flux.
    pub(crate) fn forget(&self, sharer: ClientId) {
        let tape = lock(&self.tapes).remove(&sharer);
        if let Some(tape) = tape {
            *lock(&tape.tape) = Tape::default();
        }
    }

    /// De quoi réunir une trame de son pour chaque partage regardé.
    pub(crate) fn ears(&self) -> Vec<Ear> {
        let tapes = lock(&self.tapes);
        let ears = tapes.iter().map(|(id, tape)| Ear {
            sharer: *id,
            tape: tape.clone(),
            mix: [0.0; FRAME_SAMPLES * 2],
        });
        ears.collect()
    }

    pub(crate) fn hear(&self, ears: Vec<Ear>) {
        let now = Instant::now();
        for ear in ears {
            let frame = ear.mix.map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16);
            lock(&ear.tape.tape).hear(now, &frame);
        }
    }

    /// Les derniers instants d'un partage, où choisir avec [`Cut::trim`].
    pub fn cut(&self, sharer: ClientId) -> Result<Cut> {
        let tape = lock(&self.tapes).get(&sharer).cloned();
        let tape = tape.context("ce partage est terminé")?;
        lock(&tape.tape).cut(Instant::now())
    }
}

/// Tant qu'on tient cette valeur, un partage est gardé. La lâcher l'oublie, même si
/// c'est la connexion qui coupe : sans partage, aucun clip ne reste.
pub(crate) struct Taping<'a> {
    tapes: &'a Tapes,
    sharer: ClientId,
    pub tape: Arc<Watched>,
}

impl Taping<'_> {
    /// Regarde-t-on ce partage à nouveau, par un flux plus récent ?
    pub(crate) fn replaced(&self) -> bool {
        let tapes = lock(&self.tapes.tapes);
        (tapes.get(&self.sharer)).is_some_and(|t| !Arc::ptr_eq(t, &self.tape))
    }
}

impl Drop for Taping<'_> {
    fn drop(&mut self) {
        let mut tapes = lock(&self.tapes.tapes);
        // Sauf si on le regarde à nouveau depuis.
        if (tapes.get(&self.sharer)).is_some_and(|t| Arc::ptr_eq(t, &self.tape)) {
            tapes.remove(&self.sharer);
        }
    }
}

/// Une trame de son en préparation pour un partage.
pub(crate) struct Ear {
    pub sharer: ClientId,
    tape: Arc<Watched>,
    mix: [f32; FRAME_SAMPLES * 2],
}

impl Ear {
    /// Ajoute une trame, mono ou stéréo.
    pub fn add(&mut self, frame: &[f32], volume: f32) {
        let channels = (frame.len() / FRAME_SAMPLES).clamp(1, 2);
        for (sides, from) in self.mix.chunks_mut(2).zip(frame.chunks(channels)) {
            sides[0] += from[0] * volume;
            sides[1] += from[channels - 1] * volume;
        }
    }
}

/// Un extrait, pas encore enregistré.
pub struct Cut {
    start: Instant,
    end: Instant,
    shots: Vec<Shot>,
    sound: Vec<(Instant, Kept)>,
}

/// Une image du fichier : son moment, ses octets, et si elle est complète.
type Sample = (u64, Vec<u8>, bool);

/// La piste vidéo d'un clip.
struct Picture {
    size: (u16, u16),
    sps: Vec<u8>,
    pps: Vec<u8>,
    samples: Vec<Sample>,
}

impl Cut {
    pub fn seconds(&self) -> f64 {
        self.end.saturating_duration_since(self.start).as_secs_f64()
    }

    /// Une partie de l'extrait, entre deux moments en secondes.
    pub fn trim(&self, from: f64, to: f64) -> Cut {
        let at = |s: f64| self.start + Duration::from_secs_f64(s.clamp(0.0, self.seconds()));
        let (mut start, end) = (at(from), at(to.max(from)));
        let near = |s: &&Shot| {
            let off = s.at.max(start) - s.at.min(start);
            s.key && s.at >= self.start && s.at < end && off <= SNAP
        };
        if let Some(key) = self.shots.iter().find(near) {
            start = key.at;
        }
        let first = self.shots.iter().rposition(|s| s.key && s.at <= start);
        let shots = self.shots[first.unwrap_or(0)..].iter();
        Cut {
            start,
            end,
            shots: shots.take_while(|s| s.at < end).cloned().collect(),
            sound: self.sound.clone(),
        }
    }

    /// Enregistre l'extrait. Peut prendre quelques secondes : à appeler hors de
    /// l'interface.
    pub fn save(&self, path: &Path) -> Result<()> {
        let picture = match self.copy()? {
            Some(picture) if self.light(&picture) => picture,
            _ => self.redraw()?,
        };
        let sound = self.sound()?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).context("création du dossier des clips")?;
        }
        let part = path.with_extension("part");
        let written = write(&part, self.ticks(self.end), &picture, &sound)
            .and_then(|()| Ok(std::fs::rename(&part, path)?));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        written.context("écriture du clip")
    }

    /// Images par seconde, en moyenne.
    fn fps(&self) -> u32 {
        let shots = self.shots.iter().filter(|s| s.at >= self.start).count();
        (shots as f64 / self.seconds().max(0.1)).round() as u32
    }

    /// Vrai si ces images, telles quelles, ne pèsent pas plus qu'encodées à nouveau.
    /// Un direct est encodé vite, donc lourd : 30 secondes de jeu font 30 Mo.
    fn light(&self, picture: &Picture) -> bool {
        let (w, h) = Canvas::room([picture.size.0 as usize, picture.size.1 as usize]);
        let bits: usize = picture.samples.iter().map(|(_, s, _)| s.len() * 8).sum();
        let most = h264::saved_bitrate(w, h, self.fps()) as f64 * self.seconds();
        bits as f64 <= most
    }

    fn ticks(&self, at: Instant) -> u64 {
        let since = at.saturating_duration_since(self.start);
        (since.as_micros() as u64) * CLOCK / 1_000_000
    }

    /// Les images telles quelles. `None` : elles ne tiennent pas ensemble dans un
    /// fichier, il faut les redessiner.
    fn copy(&self) -> Result<Option<Picture>> {
        let mut picture: Option<Picture> = None;
        for shot in &self.shots {
            if shot.at < self.start {
                return Ok(None);
            }
            let raw = shot.raw.read()?;
            if !screen_frame_h264(&raw) {
                return Ok(None);
            }
            let (frame, pane) = decode_screen_frame(&raw)?;
            let [rect] = &frame.rects[..] else {
                bail!("image H.264 incomplète");
            };
            let (sets, sample) = pack(&rect.jpeg);
            let size = (frame.width, frame.height);
            let clip = match &mut picture {
                Some(clip) => clip,
                None => {
                    let Some((sps, pps)) = sets.clone() else {
                        return Ok(None);
                    };
                    picture.insert(Picture {
                        size,
                        sps,
                        pps,
                        samples: Vec::new(),
                    })
                }
            };
            let same = sets.is_none_or(|(sps, pps)| sps == clip.sps && pps == clip.pps);
            if pane.is_some() || size != clip.size || !same {
                return Ok(None);
            }
            clip.samples.push((self.ticks(shot.at), sample, shot.key));
        }
        Ok(picture)
    }

    /// Décode l'extrait et l'encode à nouveau. Ce qui suit chaque image complète se
    /// fait à part, sur plusieurs cœurs.
    fn redraw(&self) -> Result<Picture> {
        let first = self.shots.first().context("aucune image à enregistrer")?;
        let (frame, pane) = decode_screen_frame(&first.raw.read()?)?;
        let screen = pane.map_or((frame.width, frame.height), |p| p.screen);
        let size = Canvas::room([screen.0 as usize, screen.1 as usize]);
        let shots = self.shots.iter().enumerate();
        let mut starts: Vec<usize> = shots.filter(|(_, s)| s.key).map(|(i, _)| i).collect();
        // Des parties trop courtes coûteraient plus en images complètes.
        starts.dedup_by(|next, before| *next < *before + 30);
        let ends = starts.iter().skip(1).copied().chain([self.shots.len()]);
        let parts: Vec<_> = starts.iter().copied().zip(ends).collect();

        // La moitié des cœurs : la voix et le jeu passent avant.
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(&(from, to)) = parts.get(next.fetch_add(1, Ordering::Relaxed)) {
                done.push((from, self.redraw_part(from, to, size)));
            }
            done
        };
        let mut done = std::thread::scope(|scope| {
            let workers = (cores / 2).clamp(1, 6).min(parts.len());
            let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
            let joined = workers.into_iter().map(|w| w.join());
            let joined: Result<Vec<_>, _> = joined.collect();
            joined.map(|all| all.into_iter().flatten().collect::<Vec<_>>())
        })
        .map_err(|_| anyhow!("encodage interrompu"))?;
        done.sort_by_key(|(from, _)| *from);
        let mut out: Option<Picture> = None;
        for (_, part) in done {
            let Some(part) = part? else { continue };
            match &mut out {
                None => out = Some(part),
                Some(out) if (&out.sps, &out.pps) == (&part.sps, &part.pps) => {
                    out.samples.extend(part.samples);
                }
                Some(_) => bail!("réglages H.264 différents dans le même clip"),
            }
        }
        out.context("aucune image à enregistrer")
    }

    /// Refait les images `from..to`, qui commencent par une complète. `None` : aucune
    /// n'est dans le clip.
    fn redraw_part(&self, from: usize, to: usize, size: (usize, usize)) -> Result<Option<Picture>> {
        let mut reader = None;
        let mut view = ScreenView::default();
        let mut canvas = Canvas::new(size);
        let mut coder = h264::Coder::saved(size.0, size.1, self.fps())?;
        let mut plain = Plain::default();
        let mut out: Option<Picture> = None;
        for (i, shot) in self.shots[from..to].iter().enumerate() {
            // Avant le début, seule la dernière image compte.
            let next = self.shots.get(from + i + 1);
            let early = shot.at < self.start && next.is_some_and(|n| n.at <= self.start);
            let at = self.ticks(shot.at);
            let millis = at * 1000 / CLOCK;
            let raw = shot.raw.read()?;
            let ready = if early {
                None
            } else {
                plain.read(&mut reader, &raw, size)?
            };
            let encoded = match ready {
                Some(false) => continue,
                Some(true) => coder.encode_planes(plain.image(size), false, millis)?,
                None => {
                    if !show(&mut view, &mut reader, &raw, !early)? || early {
                        continue;
                    }
                    canvas.draw(&view)?;
                    coder.encode_at(&canvas.bgra, false, millis)?
                }
            };
            let Some((data, key)) = encoded else { continue };
            let (sets, sample) = pack(&data);
            if out.is_none() {
                let (sps, pps) = sets.context("en-tête H.264 absent")?;
                out = Some(Picture {
                    size: (size.0 as u16, size.1 as u16),
                    sps,
                    pps,
                    samples: Vec::new(),
                });
            }
            if let Some(out) = &mut out {
                out.samples.push((at, sample, key));
            }
        }
        Ok(out)
    }

    /// Le son en stéréo, calé sur les images. Vide s'il n'y en a pas eu.
    pub(crate) fn mix(&self) -> Vec<f32> {
        let long = self.end.saturating_duration_since(self.start);
        let frames = (long.as_micros() as u64 * RATE as u64 / 1_000_000) as usize;
        let mut mix = vec![0f32; frames * 2];
        // Les trames se suivent : leur heure d'arrivée ne sert qu'à les placer.
        let mut next: Option<i64> = None;
        for (at, frame) in &self.sound {
            let since = |d: Duration| (d.as_micros() as i64) * RATE as i64 / 1_000_000;
            let due = if *at >= self.start {
                since(*at - self.start)
            } else {
                -since(self.start - *at)
            };
            let pos = next.filter(|n| (n - due).abs() < DRIFT).unwrap_or(due);
            next = Some(pos + FRAME_SAMPLES as i64);
            // Le disque ne répond plus : un silence plutôt que pas de clip.
            let Ok(frame) = frame.read() else { continue };
            for (i, side) in frame.as_chunks::<4>().0.iter().enumerate() {
                let [l, l2, r, r2] = *side;
                let side = [i16::from_le_bytes([l, l2]), i16::from_le_bytes([r, r2])];
                let to = usize::try_from(pos + i as i64).ok();
                if let Some(to) = to.filter(|to| *to < frames) {
                    mix[to * 2] = side[0] as f32 / 32768.0;
                    mix[to * 2 + 1] = side[1] as f32 / 32768.0;
                }
            }
        }
        let peak = mix.iter().fold(0f32, |p, s| p.max(s.abs()));
        if peak < 1e-3 {
            return Vec::new();
        }
        // Un partage calme se réécoute sans monter le volume.
        let gain = (0.85 / peak).clamp(1.0, 2.0);
        mix.iter_mut().for_each(|s| *s *= gain);
        let mut limiter = Limiter::default();
        for frame in mix.chunks_mut(FRAME_SAMPLES * 2) {
            limiter.hold_stereo(frame, Limiter::CEILING);
        }
        mix
    }

    /// Le son en AAC.
    fn sound(&self) -> Result<Vec<Vec<u8>>> {
        let mix = self.mix();
        if mix.is_empty() {
            return Ok(Vec::new());
        }
        let frames = mix.len() / 2;
        let failed = |e| anyhow!("encodage du son : {e}");
        let mut encoder =
            Encoder::new(EncoderConfig::cbr(RATE, 2, SOUND_BITRATE)).map_err(failed)?;
        // L'encodeur retarde le son de quelques millisecondes : on les saute.
        let late = (encoder.priming_samples() as usize).min(frames);
        let side =
            |i: usize| -> Vec<f32> { mix[late * 2..].iter().skip(i).step_by(2).copied().collect() };
        let mut out = encoder.encode(&[&side(0), &side(1)]);
        out.extend(encoder.flush());
        out.truncate(frames.div_ceil(1024));
        Ok(out)
    }
}

/// Relit un extrait image par image, pour choisir un clip.
pub(crate) struct Reel {
    cut: Arc<Cut>,
    /// Prochaine image à décoder.
    next: usize,
    reader: Option<h264::Reader>,
    view: ScreenView,
    canvas: Option<Canvas>,
    /// Dernière image décodée pour être vue.
    shown: Instant,
}

impl Reel {
    pub fn new(cut: Arc<Cut>) -> Self {
        Self {
            cut,
            next: 0,
            reader: None,
            view: ScreenView::default(),
            canvas: None,
            shown: Instant::now(),
        }
    }

    /// Décode une image de plus vers ce moment, en secondes. Faux : on y est.
    pub fn step(&mut self, seconds: f64) -> bool {
        let shots = &self.cut.shots;
        let goal = self.cut.start + Duration::from_secs_f64(seconds.max(0.0));
        let past = shots.partition_point(|s| s.at <= goal);
        let past = past.max(1).min(shots.len());
        let key = shots[..past].iter().rposition(|s| s.key);
        let key = key.unwrap_or(0);
        // Trop loin : on repart de l'image complète d'avant.
        if self.next > past || self.next < key {
            self.next = key;
        }
        if self.next >= past {
            return false;
        }
        let shot = &shots[self.next];
        self.next += 1;
        // En route vers une image plus loin, on n'en montre que quelques-unes.
        let seen = self.next == past || self.shown.elapsed() > Duration::from_millis(120);
        if seen {
            self.shown = Instant::now();
        }
        let raw = shot.raw.read().map_err(Into::into);
        let shown = raw.and_then(|raw| show(&mut self.view, &mut self.reader, &raw, seen));
        if let Err(e) = shown {
            tracing::debug!("image d'un clip : {e:#}");
        }
        true
    }

    /// L'image en cours : taille et pixels RGBA, webcam dans le coin.
    pub fn picture(&mut self) -> Option<([usize; 2], Vec<u8>)> {
        if self.view.pane.is_none() {
            let (size, rgba) = self.view.part(false)?;
            return Some((size, rgba.into_owned()));
        }
        let canvas = match &mut self.canvas {
            Some(canvas) => canvas,
            None => {
                let (size, _) = self.view.part(false)?;
                self.canvas.insert(Canvas::new(Canvas::room(size)))
            }
        };
        canvas.draw(&self.view).ok()?;
        let mut rgba = canvas.bgra.clone();
        rgba.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p.swap(0, 2));
        Some(([canvas.w, canvas.h], rgba))
    }
}

/// Applique une image reçue. `seen` : elle sera regardée ; sinon, elle ne sert qu'à
/// décoder les suivantes. Faux : elle n'est pas encore complète.
fn show(
    view: &mut ScreenView,
    reader: &mut Option<h264::Reader>,
    raw: &[u8],
    seen: bool,
) -> Result<bool> {
    let (frame, pane) = decode_screen_frame(raw)?;
    let decoded = if !screen_frame_h264(raw) {
        *reader = None;
        Some(screen::decode(&frame, pane)?)
    } else if let (false, Some(reader), [rect]) = (seen, reader.as_mut(), &frame.rects[..]) {
        reader.skip(&rect.jpeg)?;
        None
    } else {
        screen::decode_video(reader, &frame, pane)?
    };
    let shown = decoded.is_some();
    if let Some(d) = decoded {
        view.apply(d);
    }
    Ok(shown)
}

/// Une image qui va dans la vidéo sans passer par du RGB, deux fois plus vite : pas
/// de webcam à poser, pas de bandes noires, pas de couleurs à refaire.
#[derive(Default)]
struct Plain {
    decoded: h264::Planes,
    /// La même à la taille de la vidéo, si elle n'y est pas déjà.
    scaled: h264::Planes,
    resizer: fir::Resizer,
}

impl Plain {
    /// Décode une image. Faux : elle n'est pas encore complète. `None` : il faut la
    /// dessiner.
    fn read(
        &mut self,
        reader: &mut Option<h264::Reader>,
        raw: &[u8],
        size: (usize, usize),
    ) -> Result<Option<bool>> {
        if !screen_frame_h264(raw) {
            return Ok(None);
        }
        let (frame, pane) = decode_screen_frame(raw)?;
        let [rect] = &frame.rects[..] else {
            return Ok(None);
        };
        let (w, h) = (frame.width as usize, frame.height as usize);
        let even = w.is_multiple_of(2) && h.is_multiple_of(2);
        if pane.is_some() || !even || fit(w, h, size) != size {
            return Ok(None);
        }
        let reader = match reader {
            Some(reader) => reader,
            None => reader.insert(h264::Reader::new()?),
        };
        if !reader.has_our_colors(&rect.jpeg) {
            return Ok(None);
        }
        let ready = reader.decode_planes(&rect.jpeg, &mut self.decoded)?;
        if ready && self.decoded.size() != (w, h) {
            bail!("taille d'image incohérente");
        }
        if ready && (w, h) != size {
            self.decoded
                .resize(&mut self.resizer, size, &mut self.scaled)?;
        }
        Ok(Some(ready))
    }

    /// La dernière image décodée, à la taille de la vidéo.
    fn image(&self, size: (usize, usize)) -> &h264::Planes {
        if self.decoded.size() == size {
            &self.decoded
        } else {
            &self.scaled
        }
    }
}

/// L'image d'un clip redessiné : l'écran, et la webcam dans un coin.
struct Canvas {
    w: usize,
    h: usize,
    bgra: Vec<u8>,
    resizer: fir::Resizer,
}

/// Part de la largeur prise par une webcam envoyée à part.
const CAMERA_PART: f64 = 0.22;

/// Taille d'une image `w` × `h` réduite ou agrandie pour tenir dans `room`.
fn fit(w: usize, h: usize, room: (usize, usize)) -> (usize, usize) {
    let scale = (room.0 as f64 / w as f64).min(room.1 as f64 / h as f64);
    let side = |v: usize, max: usize| ((v as f64 * scale).round() as usize).clamp(1, max);
    (side(w, room.0), side(h, room.1))
}

impl Canvas {
    /// La taille d'un clip pour un écran de cette taille.
    fn room([w, h]: [usize; 2]) -> (usize, usize) {
        let (w, h) = if w.max(h) <= LONGEST {
            (w, h)
        } else {
            fit(w, h, (LONGEST, LONGEST))
        };
        ((w & !1).max(16), (h & !1).max(16))
    }

    fn new((w, h): (usize, usize)) -> Self {
        Self {
            w,
            h,
            bgra: vec![0; w * h * 4],
            resizer: fir::Resizer::new(),
        }
    }

    fn draw(&mut self, view: &ScreenView) -> Result<()> {
        let (size, screen) = view.part(false).context("image vide")?;
        let (w, h) = fit(size[0], size[1], (self.w, self.h));
        if (w, h) != (self.w, self.h) {
            self.bgra.fill(0);
        }
        let at = ((self.w - w) / 2, (self.h - h) / 2);
        self.put(size, &screen, (w, h), at)?;
        if let Some((size, camera)) = view.part(true) {
            let room = ((self.w as f64 * CAMERA_PART) as usize, self.h / 2);
            let (w, h) = fit(size[0], size[1], (room.0.max(1), room.1));
            let gap = self.w / 60;
            let at = (
                self.w.saturating_sub(w + gap),
                self.h.saturating_sub(h + gap),
            );
            self.put(size, &camera, (w, h), at)?;
        }
        Ok(())
    }

    /// Pose une image RGBA, à cette taille et à cette place.
    fn put(
        &mut self,
        [sw, sh]: [usize; 2],
        rgba: &[u8],
        (w, h): (usize, usize),
        (x, y): (usize, usize),
    ) -> Result<()> {
        let scaled;
        let pixels = if (sw, sh) == (w, h) {
            rgba
        } else {
            let failed = |e: String| anyhow!("redimensionnement : {e}");
            let kind = fir::PixelType::U8x4;
            let from = fir::images::ImageRef::new(sw as u32, sh as u32, rgba, kind)
                .map_err(|e| failed(e.to_string()))?;
            let mut to = fir::images::Image::new(w as u32, h as u32, kind);
            let opts = fir::ResizeOptions::new()
                .resize_alg(fir::ResizeAlg::Convolution(fir::FilterType::Bilinear))
                .use_alpha(false);
            self.resizer
                .resize(&from, &mut to, &opts)
                .map_err(|e| failed(e.to_string()))?;
            scaled = to.into_vec();
            &scaled
        };
        for (row, line) in pixels.chunks_exact(w * 4).enumerate() {
            let to = ((y + row) * self.w + x) * 4;
            let to = &mut self.bgra[to..to + w * 4];
            for (d, s) in to
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(line.as_chunks::<4>().0)
            {
                *d = [s[2], s[1], s[0], 255];
            }
        }
        Ok(())
    }
}

/// Les morceaux d'une image H.264, séparés par `0 0 1` (Annexe B).
fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut from = None;
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i..i + 3] == [0, 0, 1] {
            if let Some(from) = from {
                out.push(&data[from..i]);
            }
            i += 3;
            from = Some(i);
        } else {
            i += 1;
        }
    }
    out.extend(from.map(|from| &data[from..]));
    // Un morceau ne finit jamais par un zéro : ceux-là précèdent le suivant.
    for unit in &mut out {
        while let [rest @ .., 0] = unit {
            *unit = rest;
        }
    }
    out.retain(|unit| !unit.is_empty());
    out
}

/// Réglages d'un flux H.264 : SPS et PPS.
type Setup = (Vec<u8>, Vec<u8>);

/// Les réglages du flux (SPS et PPS), s'ils sont là, et l'image comme la veut un
/// fichier MP4 : chaque morceau précédé de sa longueur.
fn pack(data: &[u8]) -> (Option<Setup>, Vec<u8>) {
    let (mut sps, mut pps) = (None, None);
    let mut out = Vec::with_capacity(data.len() + 16);
    for unit in units(data) {
        match unit[0] & 31 {
            7 => sps = Some(unit.to_vec()),
            8 => pps = Some(unit.to_vec()),
            9 => {}
            _ => {
                out.extend_from_slice(&(unit.len() as u32).to_be_bytes());
                out.extend_from_slice(unit);
            }
        }
    }
    (sps.zip(pps), out)
}

fn write(path: &Path, end: u64, picture: &Picture, sound: &[Vec<u8>]) -> Result<()> {
    let brand = |b: &[u8; 4]| mp4::FourCC { value: *b };
    let config = mp4::Mp4Config {
        major_brand: brand(b"isom"),
        minor_version: 512,
        compatible_brands: [b"isom", b"iso2", b"avc1", b"mp41"].map(brand).to_vec(),
        timescale: CLOCK as u32,
    };
    let mut file = mp4::Mp4Writer::write_start(BufWriter::new(File::create(path)?), &config)?;
    file.add_track(&mp4::TrackConfig {
        track_type: mp4::TrackType::Video,
        timescale: CLOCK as u32,
        language: "und".into(),
        media_conf: mp4::MediaConfig::AvcConfig(mp4::AvcConfig {
            width: picture.size.0,
            height: picture.size.1,
            seq_param_set: picture.sps.clone(),
            pic_param_set: picture.pps.clone(),
        }),
    })?;
    if !sound.is_empty() {
        file.add_track(&mp4::TrackConfig {
            track_type: mp4::TrackType::Audio,
            timescale: RATE,
            language: "und".into(),
            media_conf: mp4::MediaConfig::AacConfig(mp4::AacConfig {
                bitrate: SOUND_BITRATE,
                profile: mp4::AudioObjectType::AacLowComplexity,
                freq_index: mp4::SampleFreqIndex::Freq48000,
                chan_conf: mp4::ChannelConfig::Stereo,
            }),
        })?;
    }
    let mut heard = sound.iter().enumerate().peekable();
    let samples = &picture.samples;
    // Le fichier commence à zéro, et deux images n'ont jamais la même heure.
    let mut now = 0;
    for (i, (_, bytes, key)) in samples.iter().enumerate() {
        let next = samples.get(i + 1).map_or(end, |s| s.0).max(now + 1);
        // Images et sons se suivent dans le fichier comme à l'écran.
        while let Some((k, frame)) =
            heard.next_if(|(k, _)| *k as u64 * 1024 * CLOCK / RATE as u64 <= now)
        {
            file.write_sample(2, &sound_sample(k, frame))?;
        }
        let sample = mp4::Mp4Sample {
            start_time: now,
            duration: (next - now) as u32,
            rendering_offset: 0,
            is_sync: *key,
            bytes: Bytes::copy_from_slice(bytes),
        };
        file.write_sample(1, &sample)?;
        now = next;
    }
    for (k, frame) in heard {
        file.write_sample(2, &sound_sample(k, frame))?;
    }
    file.write_end()?;
    let file = file
        .into_writer()
        .into_inner()
        .map_err(|e| e.into_error())?;
    file.sync_all()?;
    Ok(())
}

fn sound_sample(k: usize, frame: &[u8]) -> mp4::Mp4Sample {
    mp4::Mp4Sample {
        start_time: k as u64 * 1024,
        duration: 1024,
        rendering_offset: 0,
        is_sync: true,
        bytes: Bytes::copy_from_slice(frame),
    }
}

/// Le dossier des clips : « Zogmate », dans les vidéos de la personne.
pub fn folder() -> PathBuf {
    let videos = videos().unwrap_or_else(|| crate::net::config_dir().join("clips"));
    videos.join("Zogmate")
}

#[cfg(windows)]
fn videos() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Videos, SHGetKnownFolderPath};
    let mut raw = std::ptr::null_mut();
    // SAFETY : Windows rend une chaîne finie par un zéro, à libérer dans tous les cas.
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Videos, 0, std::ptr::null_mut(), &mut raw) == 0;
        let path = (ok && !raw.is_null()).then(|| {
            let len = (0..).take_while(|i| *raw.add(*i) != 0).count();
            let text = std::slice::from_raw_parts(raw, len);
            PathBuf::from(std::ffi::OsString::from_wide(text))
        });
        CoTaskMemFree(raw as *const _);
        path
    }
}

#[cfg(target_os = "macos")]
fn videos() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("HOME")?).join("Movies"))
}

#[cfg(not(any(windows, target_os = "macos")))]
fn videos() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let mut ask = std::process::Command::new("xdg-user-dir");
    let told = ask.arg("VIDEOS").output().ok();
    let told = told.map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()));
    // Sans dossier choisi, il répond le dossier personnel.
    let told = told.filter(|p| p.is_absolute() && *p != home);
    Some(told.unwrap_or_else(|| home.join("Videos")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::{Encoder as Screen, Frame, ShareOptions, Source, test_pattern};
    use zogmate_proto::{CameraPane, encode_screen_frame};

    /// Une heure de départ assez loin du démarrage de la machine.
    fn clock() -> Instant {
        Instant::now() + Duration::from_secs(1000)
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Filme `frames` images de la mire à 10 par seconde, complètes toutes les
    /// `every` images, avec un son.
    fn film(tape: &Watched, t0: Instant, coder: &mut Screen, frames: u32, every: u32) -> Instant {
        for i in 0..frames {
            let at = t0 + ms(i as u64 * 100);
            let frame = test_pattern(640, 360, i);
            push(tape, coder, frame, at, i % every == 0);
            for k in 0..5 {
                let tone = std::array::from_fn::<i16, { FRAME_SAMPLES * 2 }, _>(|n| {
                    (((n / 2) as f32 * 0.0576).sin() * 8000.0) as i16
                });
                lock(&tape.tape).hear(at + ms(k * 20), &tone);
            }
        }
        t0 + ms(frames as u64 * 100)
    }

    fn push(tape: &Watched, coder: &mut Screen, frame: Frame, at: Instant, key: bool) {
        if let Some((frame, key)) = coder.encode(frame, key).unwrap() {
            let raw = encode_screen_frame(&frame, key, coder.is_video(), coder.pane()).unwrap();
            tape.see_at(at, raw, key);
        }
    }

    fn coder(video: bool) -> Screen {
        let mut coder = Screen::new(ShareOptions {
            source: Source::Pattern,
            ..Default::default()
        });
        coder.set_video(video);
        coder
    }

    /// Durée, taille, nombre d'images et de trames de son, et les images décodées.
    fn read(path: &Path) -> (f64, (u16, u16), usize, u32, Vec<Vec<u8>>) {
        let file = File::open(path).unwrap();
        let size = file.metadata().unwrap().len();
        let mut file = mp4::Mp4Reader::read_header(std::io::BufReader::new(file), size).unwrap();
        let track = &file.tracks()[&1];
        let shape = (track.width(), track.height());
        let mut head = Vec::new();
        for set in [
            track.sequence_parameter_set().unwrap(),
            track.picture_parameter_set().unwrap(),
        ] {
            head.extend([0, 0, 0, 1]);
            head.extend(set);
        }
        let sound = file.tracks().get(&2).map_or(0, |t| t.sample_count());
        let long = file.duration().as_secs_f64();
        let mut reader = h264::Reader::new().unwrap();
        let mut images = Vec::new();
        for i in 1..=file.sample_count(1).unwrap() {
            let sample = file.read_sample(1, i).unwrap().unwrap();
            let mut data = std::mem::take(&mut head);
            let mut rest = &sample.bytes[..];
            while let Some((len, after)) = rest.split_first_chunk::<4>() {
                let (unit, after) = after.split_at(u32::from_be_bytes(*len) as usize);
                data.extend([0, 0, 0, 1]);
                data.extend(unit);
                rest = after;
            }
            images.extend(reader.decode(&data).unwrap().map(|i| i.2));
        }
        // Une image réencodée ne sort qu'avec la suivante.
        images.extend(reader.last().map(|i| i.2));
        (long, shape, images.len(), sound, images)
    }

    fn out(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zogmate-clip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    #[test]
    fn a_clip_keeps_the_last_moments_as_they_came() {
        let tape = Watched::default();
        let end = film(&tape, clock(), &mut coder(true), 420, 60);
        let shots = lock(&tape.tape).shots.len();
        assert!(shots <= 420, "{shots} images");
        let all = lock(&tape.tape).cut(end).unwrap();
        assert!((all.seconds() - 42.0).abs() < 0.01, "{}", all.seconds());
        // Une image complète est juste à côté : le clip part d'elle.
        let cut = all.trim(12.1, 42.0);
        assert!(cut.copy().unwrap().is_some(), "rien à encoder");
        let path = out("copie.mp4");
        cut.save(&path).unwrap();
        let (long, shape, images, sound, _) = read(&path);
        assert!((long - 30.0).abs() < 0.1, "{long}");
        assert_eq!((shape, images), ((640, 360), 300));
        assert!((sound as i64 - 1407).abs() < 4, "{sound}");
        assert!(!path.with_extension("part").exists());
    }

    /// Où est le carré de la mire, sur une image décodée.
    fn square(rgba: &[u8]) -> usize {
        let red = |x: usize| rgba[(180 * 640 + x) * 4 + 2] as u32;
        let sums =
            (0..=(640 - 64) / 16).map(|t| (t, (0..64).map(|x| red(t * 16 + x)).sum::<u32>()));
        sums.max_by_key(|(_, sum)| *sum).unwrap().0
    }

    /// Le clip commence et finit où on l'a choisi, même loin d'une image complète, et
    /// l'aperçu montre la même chose.
    #[test]
    fn a_clip_starts_where_asked() {
        let tape = Watched::default();
        let end = film(&tape, clock(), &mut coder(true), 150, 60);
        let all = Arc::new(lock(&tape.tape).cut(end).unwrap());
        let mut reel = Reel::new(all.clone());
        let mut seen = |seconds: f64| {
            while reel.step(seconds) {}
            square(&reel.picture().unwrap().1)
        };
        let whole = [seen(3.05), seen(8.75), seen(3.05), seen(0.0), seen(14.95)];
        assert_eq!(whole[0], whole[2], "on revient en arrière");
        assert!(whole[0] != whole[1] && whole[3] != whole[4]);
        let cut = all.trim(3.0, 8.8);
        let path = out("choisi.mp4");
        cut.save(&path).unwrap();
        let (long, _, count, _, images) = read(&path);
        assert!((long - 5.8).abs() < 0.05, "{long}");
        assert_eq!(count, 58);
        assert_eq!(square(&images[0]), whole[0]);
        assert_eq!(square(&images[57]), whole[1]);
        assert!(all.trim(5.0, 2.0).seconds() < 0.01, "jamais à l'envers");
    }

    #[test]
    fn a_clip_of_jpeg_images_is_encoded() {
        let tape = Watched::default();
        let end = film(&tape, clock(), &mut coder(false), 40, 20);
        let cut = lock(&tape.tape).cut(end).unwrap();
        assert!(cut.copy().unwrap().is_none());
        let path = out("jpeg.mp4");
        cut.save(&path).unwrap();
        let (long, shape, images, _, _) = read(&path);
        assert!((long - 4.0).abs() < 0.1, "{long}");
        assert_eq!((shape, images), ((640, 360), 40));
    }

    /// Un écran immobile n'envoie rien : le clip dure quand même ce qu'il faut, et
    /// montre bien ce qui était à l'écran.
    #[test]
    fn a_still_screen_makes_a_full_clip() {
        let (tape, mut coder) = (Watched::default(), coder(true));
        let t0 = clock();
        film(&tape, t0, &mut coder, 5, 100);
        let later = t0 + Duration::from_secs(300);
        push(&tape, &mut coder, test_pattern(640, 360, 20), later, false);
        let cut = lock(&tape.tape).cut(later + ms(2000)).unwrap();
        let path = out("immobile.mp4");
        cut.save(&path).unwrap();
        let (long, _, count, _, images) = read(&path);
        assert!((long - 90.0).abs() < 0.1, "{long}");
        assert_eq!(count, 2);
        let square = |rgba: &[u8], t: usize| rgba[(180 * 640 + t * 16 + 32) * 4 + 2];
        assert!(square(&images[0], 4) > 200, "l'image d'avant d'abord");
        assert!(square(&images[1], 20) > 200, "puis la nouvelle");
        assert!(square(&images[1], 4) < 120);
    }

    /// Un direct lourd donne un clip bien plus léger, même s'il pouvait être copié.
    #[test]
    fn a_heavy_share_makes_a_light_clip() {
        let (tape, mut coder) = (Watched::default(), coder(true));
        let t0 = clock();
        let (w, h) = (640, 360);
        for i in 0..90 {
            // Du grain qui change à chaque image : le plus dur à encoder.
            let mut frame = test_pattern(w, h, i);
            let mut seed = i.wrapping_mul(2_654_435_761) | 1;
            for px in frame.bgra.as_chunks_mut::<4>().0 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let grain = (seed & 31) as u8;
                px[..3]
                    .iter_mut()
                    .for_each(|c| *c = c.saturating_add(grain));
            }
            push(&tape, &mut coder, frame, t0 + ms(i as u64 * 33), i == 0);
        }
        let cut = lock(&tape.tape).cut(t0 + ms(90 * 33)).unwrap();
        let weigh = |p: &Picture| p.samples.iter().map(|(_, s, _)| s.len()).sum::<usize>();
        let copied = cut.copy().unwrap().expect("les images tiennent ensemble");
        assert!(!cut.light(&copied));
        let path = out("lourd.mp4");
        cut.save(&path).unwrap();
        let (long, shape, count, _, _) = read(&path);
        assert!((long - 2.97).abs() < 0.05, "{long}");
        assert_eq!((shape, count), ((640, 360), 90));
        let size = std::fs::metadata(&path).unwrap().len() as usize;
        assert!(size * 3 < weigh(&copied) * 2, "{size} octets");
    }

    /// Un partage plus grand que le 1080p est réduit, sans rien déplacer ni teinter.
    #[test]
    fn a_large_share_is_scaled_down() {
        let (tape, mut coder) = (Watched::default(), coder(true));
        let t0 = clock();
        let frame = test_pattern(2560, 1440, 3);
        let wanted = frame.bgra.clone();
        push(&tape, &mut coder, frame, t0, true);
        let cut = lock(&tape.tape).cut(t0 + ms(500)).unwrap();
        let picture = cut.redraw().unwrap();
        assert_eq!(picture.size, (1920, 1080));
        let path = out("grand.mp4");
        write(&path, cut.ticks(cut.end), &picture, &[]).unwrap();
        let (_, _, _, _, images) = read(&path);
        for (x, y) in [(60, 60), (300, 540), (960, 540), (1800, 1000)] {
            let seen = &images[0][(y * 1920 + x) * 4..][..3];
            let there = &wanted[(y * 4 / 3 * 2560 + x * 4 / 3) * 4..][..3];
            let far = (0..3).map(|c| seen[c].abs_diff(there[2 - c])).max();
            assert!(far < Some(16), "({x}, {y}) : {seen:?} contre {there:?}");
        }
    }

    #[test]
    fn a_new_size_fits_in_the_same_video() {
        let (tape, mut coder) = (Watched::default(), coder(true));
        let t0 = clock();
        let end = film(&tape, t0, &mut coder, 10, 100);
        for i in 0..10 {
            let frame = test_pattern(300, 500, i);
            push(&tape, &mut coder, frame, end + ms(i as u64 * 100), i == 0);
        }
        let cut = lock(&tape.tape).cut(end + ms(1000)).unwrap();
        assert!(cut.copy().unwrap().is_none());
        let path = out("taille.mp4");
        cut.save(&path).unwrap();
        let (_, shape, count, _, images) = read(&path);
        assert_eq!((shape, count), ((640, 360), 20));
        let side = &images[19][(180 * 640 + 20) * 4..][..3];
        assert!(side.iter().all(|c| *c < 12), "bande noire : {side:?}");
    }

    #[test]
    fn a_webcam_sent_apart_lands_in_the_corner() {
        let view = ScreenView {
            width: 640,
            height: 480,
            rgba: [vec![0; 640 * 368 * 4], vec![255; 640 * 112 * 4]].concat(),
            pane: Some(CameraPane {
                screen: (640, 360),
                camera: (0, 368, 150, 112),
            }),
            ..Default::default()
        };
        let mut canvas = Canvas::new((640, 360));
        canvas.draw(&view).unwrap();
        assert_eq!((canvas.w, canvas.h), (640, 360));
        let at = |x: usize, y: usize| canvas.bgra[(y * 640 + x) * 4];
        assert_eq!((at(100, 100), at(560, 300), at(635, 355)), (0, 255, 0));
    }

    /// Un serveur d'avant les clips ne demande jamais d'autre image complète.
    #[test]
    fn memory_stays_bounded() {
        let mut tape = Tape::default();
        let t0 = clock();
        let raw = Bytes::from(vec![0; 1 << 20]);
        let at = |i: u64| t0 + ms(i * 10);
        tape.see(at(0), raw.clone().into(), true);
        for i in 1..100 {
            tape.see(at(i), raw.clone().into(), false);
        }
        assert!(tape.lost && tape.shots.is_empty() && tape.bytes == 0);
        assert!(tape.cut(at(100)).is_err());
        for i in 100..1000 {
            tape.see(at(i), raw.clone().into(), i % 50 == 0);
        }
        assert!(tape.shots[0].key && !tape.lost);
        assert_eq!(tape.bytes, tape.shots.len() << 20);
        assert!(tape.bytes <= MAX_BYTES);
    }

    /// Disque plein : le clip sera plus court, mais la mémoire ne se remplit pas.
    #[test]
    fn a_refusing_disk_does_not_fill_the_memory() {
        let mut tape = Tape::default();
        let t0 = clock();
        let raw = Bytes::from(vec![0; 1 << 20]);
        for i in 0..500 {
            tape.see(t0 + ms(i * 10), raw.clone().into(), i % 20 == 0);
            assert!(tape.held <= MAX_HELD && tape.held == tape.bytes);
        }
        assert!(tape.shots[0].key && tape.shots.len() > 20);
    }

    /// Tout part sur le disque, sauf la dernière seconde de son.
    #[test]
    fn a_watched_share_leaves_the_memory() {
        let tape = Watched::default();
        let t0 = clock();
        let raw = Bytes::from(vec![7; 10 << 10]);
        let frame = |k: u64| [k as i16; FRAME_SAMPLES * 2];
        for i in 0..3000u64 {
            let at = t0 + ms(i * 40);
            tape.see_at(at, raw.clone(), i % 100 == 0);
            for k in [i * 2, i * 2 + 1] {
                lock(&tape.tape).hear(t0 + ms(k * 20), &frame(k));
            }
        }
        let kept = lock(&tape.tape);
        let here = |k: &Kept| matches!(k, Kept::Memory(_));
        assert_eq!(kept.shots.iter().filter(|s| here(&s.raw)).count(), 0);
        let sound = kept.sound.iter().filter(|(_, k)| here(k)).count();
        assert!(sound < BLOCK + 2 && sound == kept.fresh, "{sound} trames");
        assert_eq!(kept.shots[0].raw.read().unwrap(), raw);
        // Chaque trame est restée à sa place.
        for (at, k) in &kept.sound {
            let n = ((*at - t0).as_millis() / 20) as i16;
            assert_eq!(k.read().unwrap()[..2], n.to_le_bytes());
        }
    }

    /// Quitter un partage rend tout, de quelque façon qu'on le quitte.
    #[test]
    fn nothing_is_kept_without_a_share() {
        let tapes = Tapes::default();
        let film = |taping: &Taping| {
            taping.tape.see(Bytes::from(vec![7; 1 << 20]), true);
            let tape = lock(&taping.tape.tape);
            let Kept::Disk { file, .. } = &tape.shots[0].raw else {
                panic!("resté en mémoire")
            };
            Arc::downgrade(file)
        };
        // Le flux s'arrête, ou la connexion coupe.
        let taping = tapes.start(1);
        let file = film(&taping);
        assert!(tapes.cut(1).is_ok());
        drop(taping);
        assert!(tapes.cut(1).is_err() && file.upgrade().is_none());
        // On ferme le partage alors que son flux vit encore un instant.
        let taping = tapes.start(1);
        film(&taping);
        tapes.forget(1);
        assert!(tapes.cut(1).is_err() && tapes.ears().is_empty());
        assert!(lock(&taping.tape.tape).shots.is_empty());
        // Regardé à nouveau : la fin de l'ancien flux n'efface pas le nouveau.
        assert!(!taping.replaced());
        let again = tapes.start(1);
        assert!(taping.replaced() && !again.replaced());
        let file = film(&again);
        drop(taping);
        assert!(tapes.cut(1).is_ok() && file.upgrade().is_some());
    }

    #[test]
    fn units_split_whatever_the_separator() {
        let data = [
            0, 0, 0, 1, 0x67, 9, 0, 0, 1, 0x68, 8, 0, 0, 0, 1, 0x65, 7, 7,
        ];
        assert_eq!(units(&data), [&[0x67, 9][..], &[0x68, 8], &[0x65, 7, 7]]);
        let (sets, sample) = pack(&data);
        assert_eq!(sets, Some((vec![0x67, 9], vec![0x68, 8])));
        assert_eq!(sample, [0, 0, 0, 3, 0x65, 7, 7]);
    }

    #[test]
    fn images_fit_their_room() {
        assert_eq!(fit(1280, 720, (640, 640)), (640, 360));
        assert_eq!(fit(100, 50, (400, 100)), (200, 100));
        assert_eq!(Canvas::room([1280, 721]), (1280, 720));
        assert_eq!(Canvas::room([3840, 2160]), (1920, 1080));
        assert_eq!(Canvas::room([1440, 2560]), (1080, 1920));
    }
}

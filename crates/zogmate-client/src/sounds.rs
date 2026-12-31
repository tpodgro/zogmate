//! Sons de notification, à choisir parmi plusieurs ensembles
//! (`zogmate_server::chimes`) et mélangés à la sortie voix. Seuls ceux qu'on a
//! choisis restent en mémoire.

use crate::announcer::decode;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use zogmate_proto::{SAMPLE_RATE, pokes};
use zogmate_server::chimes::{self, Set};

/// Comment une notification se fait entendre.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notice {
    Voice,
    #[default]
    Sound,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Connexion au serveur réussie.
    Connected,
    /// Je ne suis plus sur le serveur : parti, expulsé ou connexion perdue.
    Disconnected,
    /// Quelqu'un entre dans mon canal.
    Join,
    /// Quelqu'un quitte mon canal.
    Leave,
    /// J'ai changé de canal (ou on m'a déplacé).
    Moved,
    /// Nouveau message dans un canal.
    Message,
    /// Nouveau message privé.
    Private,
    /// On m'a tagué dans un message.
    Mention,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    /// Un partage d'écran démarre dans mon canal.
    ShareStart,
    /// Un partage d'écran de mon canal s'arrête.
    ShareStop,
    /// Quelqu'un de mon canal passe en direct sur Twitch.
    Live,
    /// On me demande en ami.
    Request,
    /// Ma demande d'ami est acceptée.
    Accepted,
    /// On m'offre un objet. Dans l'application seulement : le client web n'a pas
    /// de compte Sparks.
    Gift,
    /// Connexion coupée : Zogmate essaie de revenir.
    Lost,
    /// La connexion est revenue.
    Back,
    /// On m'a renvoyé du serveur.
    Kicked,
    /// Un modérateur me rend muet, ou me rend la parole.
    MicBlocked,
    MicFreed,
    /// Quelqu'un va me chuchoter : juste avant sa voix.
    Whisper,
    /// Je tiens la touche pour chuchoter, mais la personne ne m'entendra pas.
    WhisperFailed,
    /// Quelqu'un me poke : volontairement insistant.
    Poke,
    /// Appel direct entrant (répété tant que ça sonne).
    Ring,
    /// Fin d'un appel direct.
    CallEnd,
    /// Un appel a sonné sans réponse.
    Missed,
    /// Quelqu'un propose une partie dans mon canal.
    GameNew,
    /// Au poker, c'est à moi de jouer.
    GameTurn,
    /// À Gribouille, c'est à moi de dessiner.
    GameDraw,
    /// À Gribouille, quelqu'un a trouvé le mot.
    GameFound,
    /// La partie est finie.
    GameOver,
    /// Ce que j'ai demandé n'a pas marché.
    Error,
}

impl Sound {
    /// Parle de moi (micro, son, canal, connexion) : ce n'est pas une
    /// notification, on l'entend toujours.
    pub fn is_my_own(self) -> bool {
        use Sound::*;
        matches!(
            self,
            Mute | Unmute
                | Deafen
                | Undeafen
                | MicBlocked
                | MicFreed
                | Moved
                | Connected
                | Disconnected
                | Lost
                | Back
                | Kicked
                | CallEnd
                | WhisperFailed
        )
    }

    /// Quelqu'un arrive ou s'en va.
    pub fn is_presence(self) -> bool {
        use Sound::*;
        matches!(self, Join | Leave)
    }

    /// Va de soi quand j'arrive sur un serveur : je suis remis dans mon canal, les
    /// autres reviennent en même temps que moi, une partie y est en cours. Le son de
    /// mon arrivée suffit ; ensemble, ils faisaient un bruit fort et brouillé.
    pub fn comes_with_arrival(self) -> bool {
        self.is_presence() || matches!(self, Sound::Moved | Sound::GameNew)
    }

    /// La voix sait-elle le dire ? Une phrase ferait attendre qui me chuchote :
    /// là, c'est un son ou rien. Un cadeau n'a pas de phrase enregistrée.
    pub fn is_spoken(self) -> bool {
        !matches!(self, Sound::Whisper | Sound::Gift)
    }

    /// L'entend-on sans l'avoir choisi ? Le reste se voit déjà, ou peut attendre.
    pub fn by_default(self) -> bool {
        use Sound::*;
        !matches!(self, ShareStop | Live | Accepted | GameFound | GameOver)
    }

    /// Temps minimal avant de rejouer ce son. Quand un serveur redémarre, tout
    /// le monde y revient d'un coup : un seul son pour la rafale.
    pub fn pause(self) -> Duration {
        Duration::from_millis(match self {
            _ if self.is_presence() => 500,
            _ => 0,
        })
    }

    pub const ALL: [Sound; 35] = [
        Sound::Connected,
        Sound::Disconnected,
        Sound::Join,
        Sound::Leave,
        Sound::Moved,
        Sound::Message,
        Sound::Private,
        Sound::Mention,
        Sound::Mute,
        Sound::Unmute,
        Sound::Deafen,
        Sound::Undeafen,
        Sound::ShareStart,
        Sound::ShareStop,
        Sound::Live,
        Sound::Request,
        Sound::Accepted,
        Sound::Gift,
        Sound::Lost,
        Sound::Back,
        Sound::Kicked,
        Sound::MicBlocked,
        Sound::MicFreed,
        Sound::Whisper,
        Sound::WhisperFailed,
        Sound::Poke,
        Sound::Ring,
        Sound::CallEnd,
        Sound::Missed,
        Sound::GameNew,
        Sound::GameTurn,
        Sound::GameDraw,
        Sound::GameFound,
        Sound::GameOver,
        Sound::Error,
    ];

    /// Nombre de places que donne [`Sound::phrase`].
    pub const PLACES: usize = 39;

    /// Place de la phrase que dit la voix à la place du son, quand on l'a
    /// choisie (même ordre que `PHRASES` dans `tools/gen-voix.py`). Ce qui ne se
    /// dit pas ([`Sound::is_spoken`]) vient après. Les places 10 à 13 (un ami ou
    /// quelqu'un se connecte, s'en va) ne servent plus.
    pub fn phrase(self) -> usize {
        match self {
            Sound::Connected => 0,
            Sound::Disconnected => 1,
            Sound::Join => 2,
            Sound::Leave => 3,
            Sound::Moved => 4,
            Sound::Mute => 5,
            Sound::Unmute => 6,
            Sound::Deafen => 7,
            Sound::Undeafen => 8,
            Sound::ShareStart => 9,
            Sound::ShareStop => 14,
            Sound::Lost => 15,
            Sound::Back => 16,
            Sound::Request => 17,
            Sound::Accepted => 18,
            Sound::Kicked => 19,
            Sound::CallEnd => 20,
            Sound::Missed => 21,
            Sound::MicBlocked => 22,
            Sound::MicFreed => 23,
            Sound::GameNew => 24,
            Sound::GameTurn => 25,
            Sound::GameDraw => 26,
            Sound::GameFound => 27,
            Sound::GameOver => 28,
            Sound::Message => 29,
            Sound::Private => 30,
            Sound::Mention => 31,
            Sound::Poke => 32,
            Sound::Ring => 33,
            Sound::Live => 34,
            Sound::Error => 35,
            Sound::WhisperFailed => 36,
            Sound::Whisper => 37,
            Sound::Gift => 38,
        }
    }

    /// Son nom dans les réglages. Le client web a les mêmes.
    pub fn key(self) -> &'static str {
        match self {
            Sound::Connected => "connect",
            Sound::Disconnected => "disconnect",
            Sound::Join => "join",
            Sound::Leave => "leave",
            Sound::Moved => "moved",
            Sound::Message => "message",
            Sound::Private => "private",
            Sound::Mention => "mention",
            Sound::Mute => "mute",
            Sound::Unmute => "unmute",
            Sound::Deafen => "deafen",
            Sound::Undeafen => "undeafen",
            Sound::ShareStart => "share",
            Sound::ShareStop => "shareend",
            Sound::Live => "live",
            Sound::Request => "request",
            Sound::Accepted => "accepted",
            Sound::Gift => "gift",
            Sound::Lost => "lost",
            Sound::Back => "back",
            Sound::Kicked => "kicked",
            Sound::MicBlocked => "micblocked",
            Sound::MicFreed => "micfreed",
            Sound::Whisper => "whisper",
            Sound::WhisperFailed => "whisperfailed",
            Sound::Poke => "poke",
            Sound::Ring => "ring",
            Sound::CallEnd => "callend",
            Sound::Missed => "missed",
            Sound::GameNew => "gamenew",
            Sound::GameTurn => "gameturn",
            Sound::GameDraw => "gamedraw",
            Sound::GameFound => "gamefound",
            Sound::GameOver => "gameover",
            Sound::Error => "error",
        }
    }
}

/// Ce qu'entend celui qui appelle pendant que ça sonne chez l'autre : la
/// tonalité d'un téléphone. Elle dit où en est mon appel, ce n'est pas une
/// notification : elle n'a pas de réglage à elle.
pub fn ringback() -> Arc<[f32]> {
    compose(&[Layer(Timbre::Soft, 440.0, 440.0, 0, 1100, 0.7)]).into()
}

/// Mélange des matières : les bruitages des jeux (`styles.rs`), et la tonalité. `renderSound` fait de même dans le client web.
pub(crate) fn compose(layers: &[Layer]) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let total_ms = layers.iter().map(|l| l.3 + l.4).max().unwrap_or(0) + 60;
    let mut out = vec![0f32; (total_ms as f32 / 1000.0 * rate) as usize];
    for &Layer(timbre, from, to, start_ms, dur_ms, gain) in layers {
        let start = (start_ms as f32 / 1000.0 * rate) as usize;
        let len = (dur_ms as f32 / 1000.0 * rate) as usize;
        let (partials, attack_ms, fall) = timbre.shape();
        let attack = attack_ms / 1000.0 * rate;
        let (mut phase, mut seed, mut low, mut band) = (0f32, 0x2545_f491u32, 0f32, 0f32);
        // Le papier gratte : sa force change tous les trois millièmes de seconde.
        let (grain, mut rough) = ((rate * 0.003) as usize, 1f32);
        for i in 0..len.min(out.len() - start) {
            let t = i as f32 / len as f32;
            let freq = from * (to / from).powf(t);
            // L'extinction finit exactement à zéro : pas de clic au bout.
            let end = ((1.0 - t) / 0.2).min(1.0);
            let env = (i as f32 / attack).min(1.0) * (-t * fall).exp() * end;
            let s = if matches!(timbre, Timbre::Air | Timbre::Paper) {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                // Filtre passe-bande dont le centre suit `freq`.
                let f = 2.0 * (std::f32::consts::PI * freq / rate).sin();
                low += f * band;
                band += f * (noise - low - 0.35 * band);
                // Un souffle enfle puis retombe.
                if timbre == Timbre::Paper && i % grain == 0 {
                    rough = 0.25 + 0.75 * (noise * 0.5 + 0.5);
                }
                band * 1.5 * rough * (std::f32::consts::PI * t).sin()
            } else {
                phase += freq / rate;
                let turn = std::f32::consts::TAU * phase;
                // Les harmoniques hautes d'une cloche ou du bois meurent d'abord.
                let tone = |&(ratio, amp): &(f32, f32)| {
                    amp * (turn * ratio).sin() * (-t * fall * (ratio - 1.0) * 0.4).exp()
                };
                partials.iter().map(tone).sum()
            };
            out[start + i] += s * env * gain * 0.1;
        }
    }
    out
}

/// Matière d'un son.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Timbre {
    /// Rond et doux.
    Soft,
    /// Cloche : partiels inharmoniques, longue résonance.
    Bell,
    /// Bois frappé, très bref.
    Wood,
    /// Goutte : presque pure, la hauteur glisse.
    Drop,
    /// Bourdonnant, comme un appareil.
    Buzz,
    /// Souffle, sans note.
    Air,
    /// Jeton d'argile : un claquement sec, sans note claire.
    Clay,
    /// Corde pincée, grave et boisée.
    Pluck,
    /// Cuivre en sourdine, qui s'ouvre avant de tenir.
    Brass,
    /// Papier ou crayon : un souffle qui gratte.
    Paper,
}

impl Timbre {
    /// Partiels (rapport, force), montée en ms, vitesse d'extinction.
    fn shape(self) -> (&'static [(f32, f32)], f32, f32) {
        match self {
            Timbre::Soft => (&[(1.0, 1.0), (2.0, 0.2)], 12.0, 2.0),
            Timbre::Bell => (&[(1.0, 0.8), (2.76, 0.4), (5.4, 0.2)], 2.0, 4.0),
            Timbre::Wood => (&[(1.0, 1.0), (3.93, 0.5), (9.2, 0.15)], 1.5, 6.0),
            Timbre::Drop => (&[(1.0, 1.0)], 4.0, 1.5),
            Timbre::Buzz => (
                &[
                    (1.0, 0.6),
                    (3.0, 0.35),
                    (5.0, 0.22),
                    (7.0, 0.15),
                    (9.0, 0.1),
                ],
                10.0,
                1.2,
            ),
            Timbre::Air => (&[], 5.0, 0.5),
            Timbre::Clay => (
                &[(1.0, 0.8), (1.47, 0.6), (2.09, 0.5), (2.9, 0.25)],
                0.4,
                7.0,
            ),
            Timbre::Pluck => (
                &[(1.0, 1.0), (2.0, 0.5), (3.0, 0.3), (4.0, 0.2), (5.0, 0.12)],
                1.5,
                3.5,
            ),
            Timbre::Brass => (
                &[(1.0, 0.7), (2.0, 0.5), (3.0, 0.4), (4.0, 0.22), (5.0, 0.12)],
                28.0,
                0.7,
            ),
            Timbre::Paper => (&[], 2.0, 0.8),
        }
    }
}

/// Matière, fréquence de départ et d'arrivée (Hz), début et durée (ms), force.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Layer(pub Timbre, pub f32, pub f32, pub u32, pub u32, pub f32);

/// Le début et la durée de chaque son (`Sound::key`), par ensemble.
type Places = HashMap<String, HashMap<String, [f32; 2]>>;

fn places() -> &'static Places {
    static PLACES: OnceLock<Places> = OnceLock::new();
    PLACES.get_or_init(|| serde_json::from_str(chimes::PLACES).expect("place des sons"))
}

/// Les sons voulus d'un ensemble (mono, 48 kHz), avec leurs noms dans `sons.json`.
/// Quelques centièmes de seconde.
fn read<T>(set: &Set, wanted: impl Iterator<Item = (T, String)>) -> Vec<(T, Arc<[f32]>)> {
    let (Some(places), Some(tape)) = (places().get(set.id), decode(set.recording)) else {
        tracing::warn!("sons illisibles : {}", set.id);
        return Vec::new();
    };
    wanted
        .filter_map(|(sound, key)| Some((sound, cut(&tape, *places.get(&key)?)?)))
        .collect()
}

/// Le décodage peut décaler un son de quelques millièmes : on le prend un peu
/// large, puis on retire le silence devant, qui le ferait attendre.
fn cut(tape: &[f32], [at, long]: [f32; 2]) -> Option<Arc<[f32]>> {
    let place = |secs: f32| ((secs * SAMPLE_RATE as f32) as usize).min(tape.len());
    let part = &tape[place(at - 0.04)..place(at + long + 0.04)];
    let from = part.iter().position(|v| v.abs() > 0.001)?;
    Some(part[from..].into())
}

/// Les bruits des animations de poke, par numéro : toutes sauf la première.
fn read_animations() -> HashMap<u8, Arc<[f32]>> {
    let styles = (1..).zip(&pokes::STYLES[1..]);
    let wanted = styles.map(|(n, _): (u8, _)| (n, n.to_string()));
    read(&chimes::ANIMATIONS, wanted).into_iter().collect()
}

/// Les sons choisis, chacun avec son ensemble. Vide tant que [`SoundBank::choose`]
/// n'a rien préparé.
#[derive(Default)]
pub struct SoundBank {
    chosen: Mutex<HashMap<Sound, Kept>>,
    animations: OnceLock<HashMap<u8, Arc<[f32]>>>,
}

/// Un son gardé : l'ensemble d'où il vient, et ses échantillons.
type Kept = (&'static str, Arc<[f32]>);

impl SoundBank {
    /// Prépare chaque son dans l'ensemble que donne `set`. Lire un ensemble prend
    /// du temps : c'est fait ici, sans retenir ceux qui jouent, et jamais au moment
    /// de jouer, qui peut être celui de la voix.
    pub fn choose(&self, set: impl Fn(Sound) -> &'static Set) {
        self.animations.get_or_init(read_animations);
        let Ok(shelf) = self.chosen.lock() else {
            return;
        };
        let ready = |s: &Sound| shelf.get(s).is_some_and(|(id, _)| *id == set(*s).id);
        let missing: Vec<_> = Sound::ALL.into_iter().filter(|s| !ready(s)).collect();
        drop(shelf);
        for from in &chimes::SETS {
            let wanted: Vec<_> = missing
                .iter()
                .copied()
                .filter(|s| set(*s).id == from.id)
                .collect();
            if wanted.is_empty() {
                continue;
            }
            let named = wanted.iter().map(|s| (*s, s.key().to_string()));
            let mut found: HashMap<_, _> = read(from, named).into_iter().collect();
            let Ok(mut shelf) = self.chosen.lock() else {
                return;
            };
            // Un son illisible devient muet : on ne le relit pas à chaque image.
            shelf.extend(wanted.into_iter().map(|s| {
                let data = found.remove(&s).unwrap_or_default();
                (s, (from.id, data))
            }));
        }
    }

    pub fn get(&self, sound: Sound) -> Arc<[f32]> {
        let shelf = self.chosen.lock().ok();
        shelf
            .and_then(|s| Some(s.get(&sound)?.1.clone()))
            .unwrap_or_default()
    }

    /// Le son d'un poke : celui de son animation si elle en a un, sinon le son choisi.
    pub fn poke(&self, style: u8) -> Arc<[f32]> {
        let own = self.animations.get().and_then(|all| all.get(&style));
        own.cloned().unwrap_or_else(|| self.get(Sound::Poke))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_server::chimes::SETS;

    /// Chaque ensemble a tous les sons, entiers, ni trop faibles ni saturés, et
    /// qui partent tout de suite.
    #[test]
    fn every_set_has_every_sound() {
        for set in &SETS {
            let all = read(set, Sound::ALL.map(|s| (s, s.key().into())).into_iter());
            assert_eq!(all.len(), Sound::ALL.len(), "{}", set.id);
            for (s, data) in all {
                let secs = data.len() as f32 / SAMPLE_RATE as f32;
                // La sonnerie recommence toutes les 2,6 s. La voix attend un
                // chuchotement 0,22 s (`WHISPER_HOLD`), et sa fin peut déborder.
                let most = match s {
                    Sound::Ring => 2.4,
                    Sound::Whisper => 0.35,
                    _ => 1.7,
                };
                assert!((0.08..most).contains(&secs), "{} {s:?} {secs} s", set.id);
                let peak = data.iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!((0.05..0.45).contains(&peak), "{} {s:?} {peak}", set.id);
                // Pas de clic à la fin : le son s'éteint.
                assert!(data[data.len() - 1].abs() < 0.01, "{} {s:?}", set.id);
                // Rien du voisin : le silence qui les sépare n'y est pas entier.
                let quiet = data.iter().rev().take_while(|v| v.abs() < 0.0005);
                assert!(quiet.count() < SAMPLE_RATE as usize / 8, "{s:?}");
            }
        }
    }

    /// Chaque animation de poke a son bruit, qui ne dure pas plus qu'elle ou presque.
    /// La première, et un numéro inconnu, prennent le son choisi.
    #[test]
    fn every_poke_animation_has_its_sound() {
        let bank = SoundBank::default();
        bank.choose(|_| chimes::chosen(""));
        let own = bank.get(Sound::Poke);
        assert!(!own.is_empty());
        assert_eq!((bank.poke(0), bank.poke(200)), (own.clone(), own.clone()));
        for (n, (name, _, ms)) in (1..).zip(&pokes::STYLES[1..]) {
            let data = bank.poke(n);
            assert_ne!(data, own, "{name}");
            let late = data.len() as f32 / SAMPLE_RATE as f32 - f32::from(*ms) / 1000.0;
            assert!(late.abs() < 0.4, "{name} {late} s");
            let peak = data.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!((0.05..0.45).contains(&peak), "{name} {peak}");
        }
    }

    /// Un son choisi remplace le sien, et laisse les autres.
    #[test]
    fn each_sound_comes_from_its_set() {
        let bank = SoundBank::default();
        assert!(bank.get(Sound::Join).is_empty());
        bank.choose(|_| chimes::chosen(""));
        let (join, leave) = (bank.get(Sound::Join), bank.get(Sound::Leave));
        let arcade = |s| chimes::chosen(if s == Sound::Join { "arcade" } else { "" });
        bank.choose(arcade);
        assert_ne!(bank.get(Sound::Join), join);
        assert!(Arc::ptr_eq(&bank.get(Sound::Leave), &leave));
        bank.choose(|_| chimes::chosen(""));
        assert_eq!(bank.get(Sound::Join), join);
    }

    /// Dans l'ensemble de départ, deux sons ne doivent pas se confondre : on
    /// compare leur contenu en fréquences, tranche par tranche.
    #[test]
    fn sounds_do_not_look_alike() {
        let all = read(
            &SETS[0],
            Sound::ALL.map(|s| (s, s.key().into())).into_iter(),
        );
        let prints: Vec<_> = all.iter().map(|(s, data)| (*s, print(data))).collect();
        for (i, (a, x)) in prints.iter().enumerate() {
            for (b, y) in &prints[i + 1..] {
                let dot: f32 = x.iter().zip(y).map(|(p, q)| p * q).sum();
                assert!(dot < 0.9, "{a:?} et {b:?} se ressemblent ({dot:.2})");
            }
        }
    }

    /// Énergie de 24 bandes (de 100 Hz à 6 kHz) sur 12 tranches de 100 ms.
    fn print(data: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for slice in 0..12 {
            let from = (slice * 4800).min(data.len());
            let part = &data[from..(from + 4800).min(data.len())];
            for band in 0..24 {
                let freq = 100.0 * 60f32.powf(band as f32 / 23.0);
                // Fenêtre courte : la bande est assez large pour ne rien manquer.
                let mut power = 0f32;
                for chunk in part.chunks(480) {
                    let (mut re, mut im) = (0f32, 0f32);
                    for (i, s) in chunk.iter().enumerate() {
                        let a = std::f32::consts::TAU * freq * i as f32 / SAMPLE_RATE as f32;
                        re += s * a.cos();
                        im += s * a.sin();
                    }
                    power += re * re + im * im;
                }
                out.push(power.sqrt());
            }
        }
        let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        out.iter().map(|v| v / norm).collect()
    }
}

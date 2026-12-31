//! « Économie de ressources » : ce que l'utilisateur a choisi de ménager sur cet
//! ordinateur. Les réglages d'origine ne changent pas : ils sont plafonnés tant
//! que l'économie est active, et reviennent dès qu'on la coupe.
//!
//! Elle peut aussi ne s'activer que pendant qu'une application est en plein écran.

use crate::front::Fullscreen;
use crate::screen::ShareOptions;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saver {
    pub network: bool,
    pub cpu: bool,
    pub memory: bool,
}

/// Ce qu'il faut ménager en plus pendant qu'une application est en plein écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct InGame {
    pub on: bool,
    pub network: bool,
    pub cpu: bool,
    pub memory: bool,
}

impl Default for InGame {
    /// Coupé, mais tout est choisi : l'activer suffit.
    fn default() -> Self {
        Self {
            on: false,
            network: true,
            cpu: true,
            memory: true,
        }
    }
}

/// Une application est en plein écran, et l'utilisateur veut en tenir compte.
static FULL: AtomicBool = AtomicBool::new(false);
/// Ses choix, relus quand une application passe en plein écran ou en sort.
static CHOICE: Mutex<Option<(Saver, InGame)>> = Mutex::new(None);

static NETWORK: AtomicBool = AtomicBool::new(false);
static CPU: AtomicBool = AtomicBool::new(false);
static MEMORY: AtomicBool = AtomicBool::new(false);

/// Débit de la voix, en bits par seconde : une voix y reste nette.
const VOICE: i32 = 24_000;
const SHARE_SOUND: i32 = 64_000;
/// Un partage d'écran, au plus.
const SHARE_HEIGHT: u32 = 720;
const SHARE_FPS: u32 = 15;
const SHARE_QUALITY: u8 = 40;
/// Transferts de fichiers, en octets par seconde.
const UPLOAD: u64 = 40_000;
const DOWNLOAD: u64 = 200_000;

impl Saver {
    /// Ce qui est ménagé en ce moment. `full` : une application est en plein écran.
    pub fn with(self, game: InGame, full: bool) -> Self {
        let more = game.on && full;
        Self {
            network: self.network || more && game.network,
            cpu: self.cpu || more && game.cpu,
            memory: self.memory || more && game.memory,
        }
    }

    fn apply(self) {
        NETWORK.store(self.network, Relaxed);
        CPU.store(self.cpu, Relaxed);
        MEMORY.store(self.memory, Relaxed);
        zogmate_server::names::spare(self.network);
    }

    /// Le partage d'écran qui part vraiment.
    pub fn share(self, mut opts: ShareOptions) -> ShareOptions {
        if self.network {
            // Zéro : la définition de l'écran.
            opts.max_height = match opts.max_height {
                0 => SHARE_HEIGHT,
                h => h.min(SHARE_HEIGHT),
            };
            opts.fps = opts.fps.min(SHARE_FPS);
            opts.quality = opts.quality.min(SHARE_QUALITY);
        }
        opts
    }
}

fn choice() -> MutexGuard<'static, Option<(Saver, InGame)>> {
    CHOICE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Prend effet tout de suite, même en pleine discussion.
pub fn choose(saver: Saver, game: InGame) {
    let mut choice = choice();
    *choice = Some((saver, game));
    if !game.on {
        FULL.store(false, Relaxed);
    }
    saver.with(game, full()).apply();
}

/// Une application est-elle en plein écran ? Toujours faux si l'utilisateur ne veut
/// pas en tenir compte.
pub fn full() -> bool {
    FULL.load(Relaxed)
}

/// Guette le plein écran. Sur son propre fil : pendant un jeu, la fenêtre de Zogmate
/// peut être réduite et ne plus rien calculer. `wake` la réveille à chaque changement.
pub fn watch(wake: impl Fn() + Send + 'static) {
    let look = move || {
        let mut seen = Fullscreen::default();
        let mut steady = Steady::default();
        loop {
            std::thread::sleep(EVERY);
            if !choice().is_some_and(|(_, game)| game.on) {
                (seen, steady) = Default::default();
                continue;
            }
            let now = steady.step(seen.there());
            let choice = choice();
            let Some((saver, game)) = choice.filter(|(_, game)| game.on) else {
                continue;
            };
            if FULL.swap(now, Relaxed) != now {
                saver.with(game, now).apply();
                drop(choice);
                wake();
            }
        }
    };
    let thread = std::thread::Builder::new().name("zog-plein-ecran".into());
    if let Err(e) = thread.spawn(look) {
        tracing::warn!("surveillance du plein écran : {e}");
    }
}

/// Le plein écran est regardé à cet intervalle.
const EVERY: Duration = Duration::from_secs(1);

/// Un jeu qui se lance ou qui charge peut quitter le plein écran un instant : le décor
/// ne se recalcule pas à chaque fois.
#[derive(Default)]
struct Steady {
    on: bool,
    /// Combien de fois de suite on a vu le contraire.
    against: u32,
}

impl Steady {
    const ENTER: u32 = 2;
    const LEAVE: u32 = 4;

    fn step(&mut self, seen: bool) -> bool {
        self.against = if seen == self.on { 0 } else { self.against + 1 };
        if self.against >= if self.on { Self::LEAVE } else { Self::ENTER } {
            (self.on, self.against) = (seen, 0);
        }
        self.on
    }
}

pub fn network() -> bool {
    NETWORK.load(Relaxed)
}

pub fn cpu() -> bool {
    CPU.load(Relaxed)
}

pub fn memory() -> bool {
    MEMORY.load(Relaxed)
}

/// Le débit et l'effort de l'encodeur de la voix, quand le réglage est `bitrate`.
pub(crate) fn voice(bitrate: i32) -> (i32, i32) {
    let bitrate = match network() {
        true => bitrate.min(VOICE),
        false => bitrate,
    };
    (bitrate, if cpu() { 5 } else { 10 })
}

/// La même chose pour le son d'un partage d'écran.
pub(crate) fn share_sound(bitrate: i32) -> (i32, i32) {
    let bitrate = match network() {
        true => bitrate.min(SHARE_SOUND),
        false => bitrate,
    };
    (bitrate, if cpu() { 5 } else { 9 })
}

/// Retient un transfert pour qu'il laisse de la place au reste.
pub struct Brake {
    since: Instant,
    sent: u64,
    rate: u64,
}

impl Default for Brake {
    fn default() -> Self {
        Self {
            since: Instant::now(),
            sent: 0,
            rate: 0,
        }
    }
}

impl Brake {
    /// `n` octets viennent de passer : combien attendre avant les suivants pour
    /// tenir `rate` octets par seconde. Zéro : aussi vite que possible.
    pub fn wait(&mut self, n: usize, rate: u64) -> Duration {
        if rate != self.rate || rate == 0 {
            // Ce qui est passé à une autre allure ne compte plus.
            *self = Self {
                rate,
                ..Self::default()
            };
        }
        if rate == 0 {
            return Duration::ZERO;
        }
        self.sent += n as u64;
        let due = Duration::from_secs_f64(self.sent as f64 / rate as f64);
        let spent = self.since.elapsed();
        if spent > due + Duration::from_secs(1) {
            // La connexion est plus lente encore : on ne rattrape pas ce retard.
            (self.since, self.sent) = (Instant::now(), 0);
        }
        due.saturating_sub(spent)
    }

    pub(crate) async fn upload(&mut self, n: usize) {
        self.hold(n, UPLOAD).await;
    }

    pub(crate) async fn download(&mut self, n: usize) {
        self.hold(n, DOWNLOAD).await;
    }

    async fn hold(&mut self, n: usize, rate: u64) {
        let rate = if network() { rate } else { 0 };
        let wait = self.wait(n, rate);
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

/// Taille d'un morceau de fichier : petit quand il faut étaler l'envoi.
pub(crate) fn piece(whole: usize) -> usize {
    match network() {
        true => whole.min(4 * 1024),
        false => whole,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_capped_only_when_saving_the_network() {
        let opts = ShareOptions {
            max_height: 0,
            fps: 60,
            quality: 70,
            ..Default::default()
        };
        let off = Saver::default().share(opts);
        assert_eq!((off.max_height, off.fps, off.quality), (0, 60, 70));
        let saver = Saver {
            network: true,
            ..Default::default()
        };
        let on = saver.share(opts);
        assert_eq!((on.max_height, on.fps, on.quality), (720, 15, 40));
        // Un choix déjà plus sobre reste le sien.
        let small = saver.share(ShareOptions {
            max_height: 480,
            fps: 5,
            ..opts
        });
        assert_eq!((small.max_height, small.fps), (480, 5));
    }

    #[test]
    fn a_full_screen_app_adds_only_what_was_chosen() {
        let always = Saver {
            memory: true,
            ..Default::default()
        };
        let mut game = InGame {
            network: false,
            ..Default::default()
        };
        // Pas activé : le plein écran ne change rien.
        assert_eq!(always.with(game, true), always);
        game.on = true;
        assert_eq!(always.with(game, false), always);
        let now = always.with(game, true);
        assert!(!now.network && now.cpu && now.memory);
    }

    #[test]
    fn a_short_change_does_not_count() {
        let mut steady = Steady::default();
        let mut run = |seen: &[bool]| seen.iter().map(|s| steady.step(*s)).collect::<Vec<_>>();
        assert_eq!(run(&[true, false, true, true]), [false, false, false, true]);
        // Un écran de chargement, puis la fin de la partie.
        assert_eq!(run(&[false, false, true]), [true; 3]);
        assert_eq!(run(&[false; 5]), [true, true, true, false, false]);
    }

    #[test]
    fn a_brake_holds_the_pace() {
        let mut brake = Brake::default();
        assert_eq!(brake.wait(1_000_000, 0), Duration::ZERO);
        let wait = brake.wait(50_000, 100_000);
        assert!(wait > Duration::from_millis(400) && wait <= Duration::from_millis(500));
        // Relâché au milieu, il ne retient plus rien.
        assert_eq!(brake.wait(1_000_000, 0), Duration::ZERO);
    }
}

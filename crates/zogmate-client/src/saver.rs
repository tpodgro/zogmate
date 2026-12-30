//! « Économie de ressources » : ce que l'utilisateur a choisi de ménager sur cet
//! ordinateur. Les réglages d'origine ne changent pas : ils sont plafonnés tant
//! que l'économie est active, et reviennent dès qu'on la coupe.

use crate::screen::ShareOptions;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saver {
    pub network: bool,
    pub cpu: bool,
    pub memory: bool,
}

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
    /// Prend effet tout de suite, même en pleine discussion.
    pub fn apply(self) {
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
    fn a_brake_holds_the_pace() {
        let mut brake = Brake::default();
        assert_eq!(brake.wait(1_000_000, 0), Duration::ZERO);
        let wait = brake.wait(50_000, 100_000);
        assert!(wait > Duration::from_millis(400) && wait <= Duration::from_millis(500));
        // Relâché au milieu, il ne retient plus rien.
        assert_eq!(brake.wait(1_000_000, 0), Duration::ZERO);
    }
}

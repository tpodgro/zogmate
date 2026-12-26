//! Lien avec un micro ou un casque, qui peut disparaître et revenir.
//!
//! Un flux de la carte son ne survit pas au débranchement de l'appareil, ni à
//! un changement d'appareil par défaut : il faut en ouvrir un autre. [`tend`]
//! s'en charge tant que la session dure.

use anyhow::Result;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Sans nouvelles de la carte son depuis ce temps, le flux est mort : certains
/// pilotes s'arrêtent sans signaler d'erreur.
const STALLED: Duration = Duration::from_secs(3);
/// Un casque sans fil peut tarder à donner son premier son.
const STARTING: Duration = Duration::from_secs(8);
/// Le temps que le système choisisse le nouvel appareil par défaut.
const SETTLE: Duration = Duration::from_millis(200);
/// Entre deux essais quand l'appareil est absent.
const RETRY: Duration = Duration::from_secs(1);
/// Au plus, entre deux essais d'un appareil qui s'ouvre mais ne donne rien.
const RETRY_MAX: Duration = Duration::from_secs(16);
/// Coupure à partir de laquelle on prévient.
const TELL_AFTER: Duration = Duration::from_secs(2);

/// Millisecondes depuis le premier appel.
fn now() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// État d'un flux ouvert, tenu à jour par ses rappels.
pub struct Link {
    broken: AtomicBool,
    worked: AtomicBool,
    beat: AtomicU64,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            broken: AtomicBool::new(false),
            worked: AtomicBool::new(false),
            beat: AtomicU64::new(now()),
        }
    }
}

impl Link {
    /// La carte son vient de donner ou de demander du son.
    pub fn beat(&self) {
        self.worked.store(true, Ordering::Relaxed);
        self.beat.store(now(), Ordering::Relaxed);
    }

    /// Note une erreur du flux, sauf si elle ne l'empêche pas de continuer.
    pub fn error(&self, what: &str, e: &cpal::Error) {
        use cpal::ErrorKind::{DeviceChanged, RealtimeDenied, Xrun};
        if matches!(e.kind(), DeviceChanged | RealtimeDenied | Xrun) {
            tracing::debug!("{what} : {e}");
        } else if !self.broken.swap(true, Ordering::Relaxed) {
            tracing::warn!("{what} : {e}");
        }
    }

    /// Le flux ne donnera plus rien : il faut en ouvrir un autre.
    pub fn lost(&self) -> bool {
        let patience = if self.worked() { STALLED } else { STARTING };
        let silent = now().saturating_sub(self.beat.load(Ordering::Relaxed));
        self.broken.load(Ordering::Relaxed) || silent > patience.as_millis() as u64
    }

    fn worked(&self) -> bool {
        self.worked.load(Ordering::Relaxed)
    }
}

/// Ferme un flux perdu à part : certains pilotes y restent bloqués quand
/// l'appareil n'est plus là.
pub fn discard(stream: impl Send + 'static) {
    let thread = std::thread::Builder::new().name("zog-fermeture".into());
    let _ = thread.spawn(move || drop(stream));
}

/// Garde un appareil ouvert tant que `running` : `open` l'ouvre et rend ce qui
/// doit rester vivant, `gone` apprend qu'il est perdu, `tell` pourquoi il ne
/// revient pas (une fois par coupure).
pub fn tend<K: Send + 'static>(
    running: impl Fn() -> bool,
    mut open: impl FnMut() -> Result<(K, std::sync::Arc<Link>)>,
    mut gone: impl FnMut(),
    tell: impl Fn(String),
) {
    const STEP: Duration = Duration::from_millis(50);
    let mut pause = SETTLE;
    let mut told = false;
    // Au démarrage, on prévient sans attendre.
    let mut down: Option<Instant> = None;
    while running() {
        match open() {
            Ok((stream, link)) => {
                if told || down.is_some() {
                    tracing::info!("appareil audio rouvert");
                }
                while running() && !link.lost() {
                    std::thread::sleep(STEP);
                }
                if !running() {
                    return;
                }
                gone();
                discard(stream);
                if link.worked() {
                    (pause, told) = (SETTLE, false);
                    down = Some(Instant::now());
                } else {
                    pause = (pause * 2).clamp(RETRY, RETRY_MAX);
                }
            }
            Err(e) => {
                if !told && down.is_none_or(|t| t.elapsed() > TELL_AFTER) {
                    told = true;
                    tell(format!("{e:#}"));
                }
                pause = RETRY;
            }
        }
        let since = Instant::now();
        while running() && since.elapsed() < pause {
            std::thread::sleep(STEP);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;

    #[test]
    fn an_unplugged_headset_comes_back() {
        let (opened, lost) = (Cell::new(0), Cell::new(0));
        let said = RefCell::new(Vec::new());
        tend(
            || opened.get() < 5,
            || {
                opened.set(opened.get() + 1);
                match opened.get() {
                    // Branché, puis débranché aussitôt.
                    1 => {
                        let link = Link::default();
                        link.beat();
                        link.error("test", &cpal::ErrorKind::DeviceNotAvailable.into());
                        Ok(((), Arc::new(link)))
                    }
                    // Absent quelques secondes.
                    2..=4 => anyhow::bail!("absent"),
                    // Rebranché.
                    _ => Ok(((), Arc::default())),
                }
            },
            || lost.set(lost.get() + 1),
            |e| said.borrow_mut().push(e),
        );
        assert_eq!((opened.get(), lost.get()), (5, 1));
        assert_eq!(*said.borrow(), ["absent"]);
    }

    #[test]
    fn a_harmless_error_keeps_the_stream() {
        let link = Link::default();
        link.error("test", &cpal::ErrorKind::Xrun.into());
        link.error("test", &cpal::ErrorKind::RealtimeDenied.into());
        assert!(!link.lost());
        link.error("test", &cpal::ErrorKind::StreamInvalidated.into());
        assert!(link.lost());
    }

    #[test]
    fn a_silent_driver_is_lost() {
        let link = Link::default();
        link.beat();
        assert!(!link.lost());
        std::thread::sleep(STALLED + Duration::from_millis(100));
        assert!(link.lost());
    }
}

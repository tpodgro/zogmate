//! Lien avec un micro ou un casque, qui peut disparaître et revenir.
//!
//! Un flux de la carte son ne survit pas au débranchement de l'appareil, ni à
//! un changement d'appareil par défaut : il faut en ouvrir un autre. [`tend`]
//! s'en charge tant que la session dure.

use anyhow::Result;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread::Thread;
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
/// Un micro qui marche a toujours un peu de bruit : s'il ne donne que des zéros
/// depuis son ouverture, Windows l'a mal ouvert. On le rouvre après ce temps,
/// doublé à chaque essai.
#[cfg(not(test))]
const BLANK: Duration = Duration::from_secs(2);
#[cfg(test)]
const BLANK: Duration = Duration::from_millis(100);
/// Ensuite on le garde : c'est sans doute le bouton muet du casque, et le son
/// doit revenir dès qu'on le relâche.
const BLANK_TRIES: u32 = 3;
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
    /// Depuis quand un micro ne donne que des zéros ([`HEARD`] : il a donné du
    /// son, ou ce n'est pas un micro).
    blank: AtomicU64,
    /// Qui attend le prochain bloc de la carte son.
    waiter: OnceLock<Thread>,
}

const HEARD: u64 = u64::MAX;
/// Micro ouvert qui n'a encore rien donné du tout.
const WAITING: u64 = u64::MAX - 1;

impl Default for Link {
    fn default() -> Self {
        Self {
            broken: AtomicBool::new(false),
            worked: AtomicBool::new(false),
            beat: AtomicU64::new(now()),
            blank: AtomicU64::new(HEARD),
            waiter: OnceLock::new(),
        }
    }
}

impl Link {
    /// Pour un micro : on surveille aussi qu'il donne autre chose que des zéros.
    pub fn mic() -> Self {
        Self {
            blank: AtomicU64::new(WAITING),
            ..Self::default()
        }
    }

    /// Le micro vient de donner du son (`sound`), ou seulement des zéros.
    pub fn captured(&self, sound: bool) {
        self.beat();
        match self.blank.load(Ordering::Relaxed) {
            HEARD => {}
            _ if sound => self.blank.store(HEARD, Ordering::Relaxed),
            WAITING => self.blank.store(now(), Ordering::Relaxed),
            _ => {}
        }
    }

    /// Un micro qui ne donne que des zéros depuis plus de `patience`.
    fn blank(&self, patience: Duration) -> bool {
        match self.blank.load(Ordering::Relaxed) {
            HEARD | WAITING => false,
            since => now().saturating_sub(since) > patience.as_millis() as u64,
        }
    }

    /// La carte son vient de donner ou de demander du son.
    pub fn beat(&self) {
        self.worked.store(true, Ordering::Relaxed);
        self.beat.store(now(), Ordering::Relaxed);
    }

    /// Le flux est perdu, on le sait déjà.
    #[cfg(any(target_os = "android", feature = "relay"))]
    pub fn lose(&self) {
        self.broken.store(true, Ordering::Relaxed);
    }

    /// Un bloc vient d'entrer ou de sortir : réveille le fil qui l'attend. À appeler
    /// depuis la carte son : ni verrou, ni mémoire à réserver.
    pub fn ring(&self) {
        if let Some(waiter) = self.waiter.get() {
            waiter.unpark();
        }
    }

    /// Dort jusqu'au prochain bloc, et pas plus que `most`. Toujours appelé par le même
    /// fil. Un bloc arrivé juste avant ne se perd pas : il réveille aussitôt.
    pub fn wait(&self, most: Duration) {
        self.waiter.get_or_init(std::thread::current);
        std::thread::park_timeout(most);
    }

    /// Note une erreur du flux, sauf si elle ne l'empêche pas de continuer.
    #[cfg(not(any(target_os = "android", feature = "relay")))]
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

    /// Temps depuis le dernier bloc de la carte son.
    pub(crate) fn idle(&self) -> Duration {
        Duration::from_millis(now().saturating_sub(self.beat.load(Ordering::Relaxed)))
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

const STEP: Duration = Duration::from_millis(50);

/// Attend, sauf si tout s'arrête.
fn wait(running: &impl Fn() -> bool, pause: Duration) {
    let since = Instant::now();
    while running() && since.elapsed() < pause {
        std::thread::sleep(STEP);
    }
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
    let mut pause = SETTLE;
    let mut told = false;
    // Réouvertures de suite d'un micro qui ne donne que des zéros.
    let mut blanks = 0;
    let mut grants = crate::access::mic_grants();
    // Au démarrage, on prévient sans attendre.
    let mut down: Option<Instant> = None;
    while running() {
        match open() {
            Ok((stream, link)) => {
                if told || down.is_some() {
                    tracing::info!("appareil audio rouvert");
                }
                // Windows vient de rendre le micro : on repart de zéro.
                let granted = || crate::access::mic_grants() != grants;
                let blank = || {
                    let more = blanks < BLANK_TRIES || granted();
                    more && link.blank(BLANK * 2u32.pow(if granted() { 0 } else { blanks }))
                };
                while running() && !link.lost() && !blank() {
                    std::thread::sleep(STEP);
                }
                if !running() {
                    return;
                }
                gone();
                if !link.lost() {
                    tracing::warn!("le micro ne donne que des zéros : on le rouvre");
                    let now = crate::access::mic_grants();
                    blanks = if now == grants { blanks + 1 } else { 0 };
                    grants = now;
                    // Fermé pour de bon avant d'être rouvert, comme en quittant
                    // le serveur. Il répond encore : rien ne bloquera ici.
                    drop(stream);
                    pause = SETTLE;
                    down = Some(Instant::now());
                    wait(&running, pause);
                    continue;
                }
                discard(stream);
                // Une erreur du flux est déjà dans le journal, pas un arrêt sans un mot.
                if link.worked() && !link.broken.load(Ordering::Relaxed) {
                    let thread = std::thread::current();
                    let name = thread.name().unwrap_or("?");
                    tracing::warn!("{name} : l'appareil audio ne répond plus");
                }
                if !link.worked() {
                    tracing::warn!("appareil audio ouvert, mais il ne donne rien");
                }
                if link.worked() {
                    blanks = 0;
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
        wait(&running, pause);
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

    /// Ouvre un micro qui ne donne que des zéros aux `bad` premières ouvertures,
    /// et le garde `during`. Rend le nombre d'ouvertures, et vrai si jamais deux
    /// flux n'ont été ouverts ensemble.
    fn openings(bad: u32, during: Duration) -> (u32, bool) {
        /// Le flux d'une carte son, qui donne une trame toutes les 10 ms.
        struct Stream(Arc<AtomicBool>, Arc<AtomicU64>);
        impl Drop for Stream {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
                self.1.fetch_sub(1, Ordering::Relaxed);
            }
        }
        let (opened, alone) = (Cell::new(0), Cell::new(true));
        let open: Arc<AtomicU64> = Arc::default();
        let start = Instant::now();
        tend(
            || start.elapsed() < during,
            || {
                opened.set(opened.get() + 1);
                alone.set(alone.get() && open.fetch_add(1, Ordering::Relaxed) == 0);
                let (link, sound) = (Arc::new(Link::mic()), opened.get() > bad);
                let closed = Arc::new(AtomicBool::new(false));
                let (l, c) = (link.clone(), closed.clone());
                std::thread::spawn(move || {
                    while !c.load(Ordering::Relaxed) {
                        l.captured(sound);
                        std::thread::sleep(Duration::from_millis(10));
                    }
                });
                Ok((Stream(closed, open.clone()), link))
            },
            || {},
            |_| {},
        );
        (opened.get(), alone.get())
    }

    /// De retour sur un serveur, Windows rend parfois un micro qui ne donne que
    /// des zéros : il fallait quitter et revenir encore une fois.
    #[test]
    fn a_microphone_opened_mute_is_opened_again() {
        assert_eq!(openings(1, Duration::from_millis(1500)), (2, true));
    }

    /// Bouton muet du casque : on n'insiste pas, sinon le micro serait fermé au
    /// moment où on le relâche.
    #[test]
    fn a_headset_muted_by_hand_keeps_its_stream() {
        let tries = BLANK_TRIES + 1;
        assert_eq!(openings(99, Duration::from_millis(3000)), (tries, true));
        // Sauf si Windows rend le micro à Zogmate : ce flux-là était fait de
        // zéros parce qu'il était refusé.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(2000));
            crate::access::mic_granted();
        });
        let (opened, alone) = openings(99, Duration::from_millis(3000));
        assert!(opened > tries && alone, "{opened}");
    }

    /// Un micro coupé après avoir marché reste ouvert.
    #[test]
    fn a_microphone_that_worked_may_go_quiet() {
        let link = Link::mic();
        link.captured(true);
        link.captured(false);
        std::thread::sleep(BLANK * 2);
        assert!(!link.blank(BLANK));
    }
}

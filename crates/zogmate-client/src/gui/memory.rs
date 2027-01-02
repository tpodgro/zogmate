//! La mémoire que prend Zogmate, relevée de temps en temps : ce qui grossit se
//! retrouve dans le journal. Et ce qui n'a servi qu'un instant est rendu à Windows.

use super::App;
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use zogmate_client::traffic;

const EVERY: Duration = Duration::from_secs(60);
/// Une ligne dans le journal à chaque fois que la mémoire a changé d'autant, en Mo.
const STEP: u64 = 200;

/// Débit, en Mbit/s, à partir duquel on dit d'où il vient, et celui où il est retombé.
const BUSY: f64 = 5.0;
const QUIET: f64 = 2.0;

/// Le temps qu'un changement finisse de charger ses images.
const SETTLED: Duration = Duration::from_secs(12);

/// Pareil après la fin d'un stream : il ne reste qu'à le fermer.
const ENDED: Duration = Duration::from_secs(2);

/// Ce que Zogmate peut occuper au plus, en octets. Un stream en demande quelques
/// centaines de Mo : on n'y arrive que si un pilote graphique garde trop d'images.
#[cfg(windows)]
const MOST: usize = 1200 << 20;

/// Ce qui demande des images en plus, puis les laisse.
#[derive(Clone, Copy, Default, PartialEq)]
struct Place {
    /// Être sur un serveur, dans les réglages, réduit près de l'horloge.
    page: [bool; 3],
    /// Partages regardés, et le mien.
    streams: usize,
}

#[derive(Default)]
pub struct Memory {
    /// Où on en est, et depuis quand la mémoire attend d'être rendue.
    place: Option<Place>,
    since: Option<Instant>,
    wait: Duration,
    /// Le dernier relevé, en Mo.
    last: Arc<AtomicU64>,
    asked: Option<Instant>,
    noted: u64,
    /// Le gros débit du moment est déjà dans le journal.
    busy: bool,
}

impl App {
    /// À appeler à chaque image.
    pub(super) fn memory_tick(&mut self, ctx: &egui::Context) {
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true));
        let view = self.view.as_ref();
        let place = Place {
            page: [self.view.is_some(), self.settings_open, hidden],
            streams: view.map_or(0, |v| v.watching.len() + usize::from(v.sharing)),
        };
        let m = &mut self.memory;
        m.give_back(ctx, place);
        // Le dernier relevé, noté dès qu'il arrive.
        let now = m.last.load(Relaxed);
        if now.abs_diff(m.noted) >= STEP {
            m.noted = now;
            let shares = self.view.as_ref().map_or(0, |v| v.watching.len());
            tracing::info!(
                "mémoire : {now} Mo (je partage {}, partages regardés {shares}, partie en cours {}, réduite {})",
                self.view.as_ref().is_some_and(|v| v.sharing),
                self.play.at_table(),
                hidden,
            );
        }
        if m.asked.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        m.asked = Some(Instant::now());
        // Il se fait à côté : il ne retient pas l'image.
        let last = m.last.clone();
        std::thread::spawn(move || last.store(measure(), Relaxed));
        self.note_traffic();
    }

    /// Ce que les serveurs hébergés ici envoient pour les partages, en Mbit/s.
    /// `None` : aucun ne tourne.
    pub(super) fn relaying(&self) -> Option<f64> {
        let running = self.hostings.iter().filter_map(|h| h.running());
        let rates: Vec<f64> = running.map(|r| r.server.relaying() * 8e-6).collect();
        (!rates.is_empty()).then(|| rates.iter().sum())
    }

    /// Écrit dans le journal quand le débit devient gros, et d'où il vient.
    fn note_traffic(&mut self) {
        let rates = traffic::rates(EVERY.as_secs());
        let [down, up] = rates.total();
        let hosted = self.relaying().unwrap_or(0.0);
        let total = down + up + hosted;
        let m = &mut self.memory;
        if total < QUIET {
            m.busy = false;
        } else if total >= BUSY && !m.busy {
            m.busy = true;
            tracing::info!(
                "réseau : {} Mbit/s reçus, {} envoyés ({}), {} pour le serveur hébergé",
                traffic::number(down),
                traffic::number(up),
                rates.detail(),
                traffic::number(hosted),
            );
        }
    }
}

impl Memory {
    /// Démarrer, ouvrir les réglages ou préparer un lieu touche beaucoup de mémoire,
    /// et presque rien n'en sert encore après. Windows la compte pourtant à Zogmate
    /// tant qu'il ne manque pas de place : on la lui rend. Une page qui resservirait
    /// revient d'elle-même.
    fn give_back(&mut self, ctx: &egui::Context, place: Place) {
        let before = self.place.replace(place);
        if before.is_some_and(|b| place.streams < b.streams) {
            (self.since, self.wait) = (Some(Instant::now()), ENDED);
        } else if before.is_none_or(|b| place.page != b.page) {
            (self.since, self.wait) = (Some(Instant::now()), SETTLED);
        }
        let Some(since) = self.since else { return };
        let left = self.wait.saturating_sub(since.elapsed());
        if left.is_zero() {
            self.since = None;
            std::thread::spawn(trim);
        } else {
            ctx.request_repaint_after(left);
        }
    }
}

#[cfg(windows)]
fn trim() {
    use windows_sys::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::SystemServices::{
        HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION, HEAP_OPTIMIZE_RESOURCES_INFORMATION,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let all = HEAP_OPTIMIZE_RESOURCES_INFORMATION {
        Version: HEAP_OPTIMIZE_RESOURCES_CURRENT_VERSION,
        Flags: 0,
    };
    // SAFETY : ne touche qu'à notre programme, et ne perd rien. Sans tas précis,
    // Windows rend ce que tous gardaient en réserve.
    unsafe {
        HeapSetInformation(
            std::ptr::null_mut(),
            HeapOptimizeResources,
            (&raw const all).cast(),
            std::mem::size_of_val(&all),
        );
        K32EmptyWorkingSet(GetCurrentProcess());
    }
}

/// Interdit à Zogmate d'occuper plus de [`MOST`]. Au-delà, rien n'échoue : Windows
/// reprend d'abord ce qui n'a pas servi depuis longtemps.
#[cfg(windows)]
pub fn limit() {
    use windows_sys::Win32::System::Memory::{
        QUOTA_LIMITS_HARDWS_MAX_ENABLE, QUOTA_LIMITS_HARDWS_MIN_DISABLE, SetProcessWorkingSetSizeEx,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let flags = QUOTA_LIMITS_HARDWS_MIN_DISABLE | QUOTA_LIMITS_HARDWS_MAX_ENABLE;
    // SAFETY : ne touche qu'à notre programme.
    if unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), 1 << 20, MOST, flags) } == 0 {
        let e = std::io::Error::last_os_error();
        tracing::warn!("mémoire sans limite, Windows refuse : {e}");
    }
}

#[cfg(not(windows))]
pub fn limit() {}

#[cfg(not(windows))]
fn trim() {}

/// Mémoire réservée par Zogmate, en Mo.
#[cfg(windows)]
fn measure() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // SAFETY : la structure est à sa taille.
    unsafe {
        let mut out: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        out.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        K32GetProcessMemoryInfo(GetCurrentProcess(), &mut out, out.cb);
        out.PagefileUsage as u64 >> 20
    }
}

#[cfg(not(windows))]
fn measure() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix("RssAnon:"));
    let kb = line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    kb.unwrap_or(0) >> 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_given_back_once_after_each_change() {
        let ctx = egui::Context::default();
        let mut m = Memory::default();
        let at = |page: [bool; 3], streams: usize| Place { page, streams };
        let mut wait = |place: Place, late: bool| {
            if late {
                m.since = Instant::now().checked_sub(SETTLED);
            }
            m.give_back(&ctx, place);
            m.since.is_some()
        };
        let on = [true, false, false];
        assert!(wait(at([false; 3], 0), false));
        assert!(!wait(at([false; 3], 0), true));
        assert!(!wait(at([false; 3], 0), false));
        assert!(wait(at(on, 0), false));
        assert!(!wait(at(on, 0), true));
        // Un stream commence : rien à rendre. Il s'arrête : tout de suite.
        assert!(!wait(at(on, 2), false));
        assert!(wait(at(on, 1), false));
        assert_eq!(m.wait, ENDED);
    }

    /// Windows tient la limite, et rien de ce qui dépasse n'est perdu.
    #[cfg(windows)]
    #[test]
    fn the_limit_holds() {
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        limit();
        let kept: Vec<u64> = (0..(MOST as u64 + (200 << 20)) / 8).collect();
        // SAFETY : la structure est à sa taille.
        let used = unsafe {
            let mut out: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            out.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            K32GetProcessMemoryInfo(GetCurrentProcess(), &mut out, out.cb);
            out.WorkingSetSize
        };
        assert!(used <= MOST, "{} Mo", used >> 20);
        assert!(kept.iter().enumerate().all(|(i, v)| i as u64 == *v));
    }

    /// Rendre la mémoire ne perd rien de ce qu'elle contient.
    #[test]
    fn what_is_given_back_is_still_there() {
        let kept: Vec<u32> = (0..1 << 20).collect();
        trim();
        assert!(kept.iter().enumerate().all(|(i, v)| i == *v as usize));
    }

    #[test]
    fn measures_this_program() {
        // Au moins 8 Mo : lancé seul, ce test en réserve moins d'un.
        let kept = std::hint::black_box(vec![1u8; 8 << 20]);
        assert!(cfg!(target_os = "macos") || measure() >= 8);
        drop(kept);
    }
}

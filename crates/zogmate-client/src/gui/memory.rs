//! La mémoire que prend Zogmate, relevée de temps en temps : ce qui grossit se
//! retrouve dans le journal. Et ce qui n'a servi qu'un instant est rendu à Windows.

use super::App;
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
/// Une ligne dans le journal à chaque fois que la mémoire a changé d'autant, en Mo.
const STEP: u64 = 200;

/// Le temps qu'un changement finisse de charger ses images.
const SETTLED: Duration = Duration::from_secs(12);

/// Ce qui demande des images en plus, puis les laisse : être sur un serveur, dans les
/// réglages, réduit près de l'horloge.
type Place = [bool; 3];

#[derive(Default)]
pub struct Memory {
    /// Où on en est, et depuis quand la mémoire attend d'être rendue.
    place: Option<Place>,
    since: Option<Instant>,
    /// Le dernier relevé, en Mo.
    last: Arc<AtomicU64>,
    asked: Option<Instant>,
    noted: u64,
}

impl App {
    /// À appeler à chaque image.
    pub(super) fn memory_tick(&mut self, ctx: &egui::Context) {
        let hidden = ctx.input(|i| i.viewport().minimized == Some(true));
        let place = [self.view.is_some(), self.settings_open, hidden];
        let m = &mut self.memory;
        m.give_back(ctx, place);
        if m.asked.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        m.asked = Some(Instant::now());
        let now = m.last.load(Relaxed);
        // Le relevé suivant se fait à côté : il ne retient pas l'image.
        let last = m.last.clone();
        std::thread::spawn(move || last.store(measure(), Relaxed));
        if now.abs_diff(m.noted) >= STEP {
            m.noted = now;
            let shares = self.view.as_ref().map_or(0, |v| v.watching.len());
            tracing::info!(
                "mémoire : {now} Mo (partages regardés {shares}, partie en cours {}, réduite {})",
                self.play.at_table(),
                hidden,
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
        if self.place != Some(place) {
            self.place = Some(place);
            self.since = Some(Instant::now());
        }
        let Some(since) = self.since else { return };
        let left = SETTLED.saturating_sub(since.elapsed());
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
    use windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    // SAFETY : ne touche qu'à notre programme, et ne perd rien.
    unsafe { K32EmptyWorkingSet(GetCurrentProcess()) };
}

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
        let mut wait = |place: Place, late: bool| {
            if late {
                m.since = Instant::now().checked_sub(SETTLED);
            }
            m.give_back(&ctx, place);
            m.since.is_some()
        };
        assert!(wait([false; 3], false));
        assert!(!wait([false; 3], true));
        assert!(!wait([false; 3], false));
        assert!(wait([true, false, false], false));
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

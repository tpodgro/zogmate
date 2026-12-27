//! La mémoire que prend Zogmate, relevée de temps en temps : ce qui grossit se
//! retrouve dans le journal.

use super::App;
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
/// Une ligne dans le journal à chaque fois que la mémoire a changé d'autant, en Mo.
const STEP: u64 = 200;

#[derive(Default)]
pub struct Memory {
    /// Le dernier relevé, en Mo.
    last: Arc<AtomicU64>,
    asked: Option<Instant>,
    noted: u64,
}

impl App {
    /// À appeler à chaque image.
    pub(super) fn memory_tick(&mut self, ctx: &egui::Context) {
        let m = &mut self.memory;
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
                ctx.input(|i| i.viewport().minimized == Some(true)),
            );
        }
    }
}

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
    fn measures_this_program() {
        assert!(cfg!(target_os = "macos") || measure() > 0);
    }
}

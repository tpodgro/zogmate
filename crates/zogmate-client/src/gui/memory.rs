//! La mémoire que prend Zogmate, relevée de temps en temps : ce qui grossit se
//! retrouve dans le journal, et un lecteur Twitch qui enfle repart de zéro.

use super::App;
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

const EVERY: Duration = Duration::from_secs(60);
/// Une ligne dans le journal à chaque fois que la mémoire a changé d'autant, en Mo.
const STEP: u64 = 200;
/// Au-delà, en Mo, les pages de Twitch sont rouvertes. Une page qui va bien
/// reste loin en dessous.
const PAGES_MOST: u64 = 1500;
/// Rouvrir coupe le stream quelques secondes : pas plus souvent.
const PAGES_REST: Duration = Duration::from_secs(20 * 60);

/// Le dernier relevé, en Mo : Zogmate, puis les pages web qu'il a ouvertes.
#[derive(Default)]
struct Reading {
    own: AtomicU64,
    pages: AtomicU64,
}

#[derive(Default)]
pub struct Memory {
    last: Arc<Reading>,
    asked: Option<Instant>,
    noted: (u64, u64),
    reopened: Option<Instant>,
}

impl App {
    /// À appeler à chaque image.
    pub(super) fn memory_tick(&mut self, ctx: &egui::Context) {
        let m = &mut self.memory;
        if m.asked.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        m.asked = Some(Instant::now());
        let now = (m.last.own.load(Relaxed), m.last.pages.load(Relaxed));
        // Le relevé suivant se fait à côté : il ne retient pas l'image.
        let last = m.last.clone();
        std::thread::spawn(move || {
            let (own, pages) = measure();
            last.own.store(own, Relaxed);
            last.pages.store(pages, Relaxed);
        });
        if now.0.abs_diff(m.noted.0) >= STEP || now.1.abs_diff(m.noted.1) >= STEP {
            m.noted = now;
            let shares = self.view.as_ref().map_or(0, |v| v.watching.len());
            tracing::info!(
                "mémoire : {} Mo, pages web {} Mo (partages regardés {shares}, streams Twitch {}, \
                 partie en cours {}, réduite {})",
                now.0,
                now.1,
                self.twitch.watched.len(),
                self.play.at_table(),
                ctx.input(|i| i.viewport().minimized == Some(true)),
            );
        }
        let rested = self
            .memory
            .reopened
            .is_none_or(|t| t.elapsed() > PAGES_REST);
        if now.1 > PAGES_MOST && rested && self.twitch.reopen() {
            tracing::warn!("pages Twitch rouvertes : elles prenaient {} Mo", now.1);
            self.memory.reopened = Some(Instant::now());
        }
    }
}

/// Mémoire de Zogmate et de ses pages web, en Mo.
#[cfg(windows)]
fn measure() -> (u64, u64) {
    use std::mem::size_of;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// Mémoire réservée par un programme, en octets.
    unsafe fn taken(process: HANDLE) -> u64 {
        // SAFETY : la structure est à sa taille, et `process` est ouvert.
        unsafe {
            let mut out: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            out.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            K32GetProcessMemoryInfo(process, &mut out, out.cb);
            out.PagefileUsage as u64
        }
    }

    // SAFETY : chaque accès ouvert ici est refermé ici.
    unsafe {
        let own = taken(GetCurrentProcess());
        let mut all: Vec<(u32, u32, bool)> = Vec::new();
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list != INVALID_HANDLE_VALUE {
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(list, &mut entry);
            while more != 0 {
                let end = entry.szExeFile.iter().position(|c| *c == 0);
                let name = String::from_utf16_lossy(&entry.szExeFile[..end.unwrap_or(0)]);
                let web = name.eq_ignore_ascii_case("msedgewebview2.exe");
                all.push((entry.th32ProcessID, entry.th32ParentProcessID, web));
                more = Process32NextW(list, &mut entry);
            }
            CloseHandle(list);
        }
        let pages = pages_of(GetCurrentProcessId(), &all).into_iter().map(|id| {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id);
            if process.is_null() {
                return 0;
            }
            let size = taken(process);
            CloseHandle(process);
            size
        });
        let pages: u64 = pages.sum();
        (own >> 20, pages >> 20)
    }
}

/// Ailleurs, pas de page web : seulement Zogmate.
#[cfg(not(windows))]
fn measure() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix("RssAnon:"));
    let kb = line.and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
    (kb.unwrap_or(0) >> 10, 0)
}

/// Les programmes de pages web ouverts par `root`, et ceux qu'ils ont ouverts.
/// `all` : numéro, numéro du parent, et si c'est une page web.
#[cfg(any(windows, test))]
fn pages_of(root: u32, all: &[(u32, u32, bool)]) -> Vec<u32> {
    let mut found: Vec<u32> = Vec::new();
    let mut from = vec![root];
    while let Some(parent) = from.pop() {
        for (id, of, web) in all {
            if *web && *of == parent && *id != root && !found.contains(id) {
                found.push(*id);
                from.push(*id);
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_this_program() {
        assert!(cfg!(target_os = "macos") || measure().0 > 0);
    }

    #[test]
    fn counts_only_its_own_pages() {
        let all = [
            (10, 1, false),
            (11, 10, true),
            (12, 11, true),
            // Un numéro réutilisé peut faire une boucle.
            (11, 12, true),
            (13, 10, false),
            (20, 2, true),
        ];
        assert_eq!(pages_of(10, &all), [11, 12]);
    }
}

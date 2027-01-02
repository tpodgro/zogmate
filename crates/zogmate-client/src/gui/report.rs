//! « Signaler un problème » : un journal sur ce PC, et un rapport préparé à
//! partir de lui. Rien ne part tout seul : on relit le rapport, on en retire ce
//! qu'on veut, et on le transmet soi-même.

use super::form;
use super::i18n::{self, tr};
use super::settings::Settings;
use super::{App, icons};
use eframe::egui;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::Ordering;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::writer::MakeWriterExt;
use zogmate_client::traffic;

/// Le journal ne dépasse pas deux fois cette taille : au-delà, l'ancien est
/// remplacé.
const MAX_LOG: u64 = 256 * 1024;
/// Dernières lignes du journal reprises dans un rapport.
const TAIL_LINES: usize = 150;

fn log_path() -> PathBuf {
    zogmate_client::net::config_dir().join("zogmate.log")
}

fn old_log_path() -> PathBuf {
    log_path().with_extension("ancien.log")
}

/// Présent si l'application s'est arrêtée sur une erreur.
fn crash_path() -> PathBuf {
    log_path().with_extension("arret")
}

struct Journal(Mutex<Option<(File, u64)>>);

impl Journal {
    fn open(path: &Path) -> Option<(File, u64)> {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let file = File::options().append(true).create(true).open(path).ok()?;
        let size = file.metadata().map_or(0, |m| m.len());
        Some((file, size))
    }
}

struct Entry<'a>(&'a Journal);

impl Write for Entry<'_> {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        let Ok(mut log) = self.0.0.lock() else {
            return Ok(line.len());
        };
        if log.as_ref().is_some_and(|(_, size)| *size > MAX_LOG) {
            *log = None;
            let _ = std::fs::rename(log_path(), old_log_path());
            *log = Journal::open(&log_path());
        }
        if let Some((file, size)) = &mut *log {
            // Un disque plein ne doit rien empêcher d'autre.
            let _ = file.write_all(line);
            *size += line.len() as u64;
        }
        Ok(line.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Journal {
    type Writer = Entry<'a>;
    fn make_writer(&'a self) -> Self::Writer {
        Entry(self)
    }
}

/// Ouvre le journal. À appeler une fois, au tout début.
pub fn start_log() {
    let journal = Journal(Mutex::new(Journal::open(&log_path())));
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        // Sans IPv6, chaque essai vers l'adresse IPv6 d'un ami échoue, sans
        // conséquence : ces lignes noyaient le reste du rapport.
        tracing_subscriber::EnvFilter::new(
            "warn,mainline=off,quinn_udp=error,zogmate=info,zogmate_client=info",
        )
    });
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(std::io::stderr.and(journal))
        .init();
    tracing::info!("Zogmate {} démarre", env!("CARGO_PKG_VERSION"));
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // La version finale s'arrête, quel que soit le fil en cause.
        let ends = cfg!(panic = "abort") || std::thread::current().name() == Some("main");
        tracing::error!("erreur interne : {info}");
        if ends {
            mark_crash();
        }
        before(info);
    }));
}

/// Note que l'application s'arrête sur une erreur, pour le dire au prochain
/// lancement.
pub fn mark_crash() {
    let _ = std::fs::write(crash_path(), "");
}

/// La dernière fois s'est-elle mal terminée ? Ne le dit qu'une fois.
pub fn crashed() -> bool {
    std::fs::remove_file(crash_path()).is_ok()
}

/// Les dernières lignes d'un fichier.
fn tail(path: &Path, lines: usize) -> Vec<String> {
    let mut text = Vec::new();
    if let Ok(mut f) = File::open(path) {
        let size = f.metadata().map_or(0, |m| m.len());
        let _ = f.seek(SeekFrom::Start(size.saturating_sub(64 * 1024)));
        let _ = f.read_to_end(&mut text);
    }
    let text = String::from_utf8_lossy(&text);
    let all: Vec<&str> = text.lines().collect();
    let from = all.len().saturating_sub(lines);
    all[from..].iter().map(|l| l.to_string()).collect()
}

/// Retire d'un texte les adresses IP et les noms connus (`names` : ce qui est à
/// cacher, et ce qu'on écrit à la place).
fn scrub(text: &str, names: &[(String, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let part = |c: char| c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '[' | ']');
    let mut rest = text;
    while !rest.is_empty() {
        let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        let bare = word.trim_end_matches([':', '.']);
        let address = bare.parse::<std::net::SocketAddr>().is_ok()
            || bare
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok();
        if address {
            out.push_str("[adresse]");
            out.push_str(&word[bare.len()..]);
        } else {
            out.push_str(word);
        }
        let mut chars = after.chars();
        out.extend(chars.next());
        rest = chars.as_str();
    }
    for (name, mask) in names {
        // Un nom d'une ou deux lettres serait dans tous les mots.
        if name.chars().count() > 2 {
            out = out.replace(name.as_str(), mask);
        }
    }
    out
}

/// Ce que le journal ne doit pas dire : qui je suis, avec qui, et où.
fn known_names(s: &Settings) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for b in &s.servers {
        out.push((b.address.clone(), "[serveur]"));
        out.push((b.name.clone(), "[serveur]"));
    }
    for f in &s.friends {
        out.push((f.last_server.clone(), "[serveur]"));
        out.push((f.last_server_name.clone(), "[serveur]"));
        out.push((f.name.clone(), "[ami]"));
    }
    out.push((s.nickname.clone(), "[pseudo]"));
    for var in ["USERPROFILE", "HOME"] {
        if let Ok(home) = std::env::var(var) {
            out.push((home, "~"));
        }
    }
    // Les plus longs d'abord : l'un peut contenir l'autre.
    out.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    out
}

#[cfg(windows)]
fn system() -> String {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    // SAFETY : la structure est à nous et annonce sa taille.
    let v = unsafe {
        let mut v: OSVERSIONINFOW = std::mem::zeroed();
        v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
        RtlGetVersion(&mut v);
        v
    };
    let name = if v.dwBuildNumber >= 22000 { 11 } else { 10 };
    format!("Windows {name} ({})", v.dwBuildNumber)
}

#[cfg(not(windows))]
fn system() -> String {
    let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="));
    name.map_or(std::env::consts::OS, |n| n.trim_matches('"'))
        .to_string()
}

/// Ce qui dessine la fenêtre : le nom de la carte graphique, ou d'un rendu sans elle,
/// bien plus lent.
pub(super) fn card(cc: &eframe::CreationContext<'_>) -> String {
    use eframe::glow::{self, HasContext as _};
    let Some(gl) = &cc.gl else {
        return "inconnu".into();
    };
    // SAFETY : au lancement, ce contexte est celui du fil en cours.
    unsafe { gl.get_parameter_string(glow::RENDERER) }
}

impl App {
    /// Le rapport, prêt à relire. En français : c'est la langue de celui qui
    /// le lira.
    fn write_report(&self) -> String {
        let s = &self.settings;
        let c = &self.controls;
        let yes = |on: bool| if on { "oui" } else { "non" };
        let device = |d: &Option<String>| d.clone().unwrap_or_else(|| "par défaut".into());
        let count = |n: &std::sync::atomic::AtomicU64| n.load(Ordering::Relaxed);
        let colon = if i18n::lang() == i18n::Lang::Fr {
            " :"
        } else {
            ":"
        };
        let mut out = format!("{}{colon}\n\n\n", tr("Ce qui s'est passé"));
        let mut line = |label: &str, value: String| out.push_str(&format!("{label} : {value}\n"));
        line("Version", env!("CARGO_PKG_VERSION").into());
        line(
            "Installation",
            format!("{:?}", zogmate_client::update::kind()),
        );
        line("Système", system());
        let cores = std::thread::available_parallelism().map_or(0, |n| n.get());
        line(
            "Processeur",
            format!("{cores} cœurs, {}", std::env::consts::ARCH),
        );
        line("Affichage", self.card.clone());
        line("Allégé", super::weak::state().into());
        if let Some((rate, ms)) = super::pace::worst() {
            line(
                "Fenêtre, au plus",
                format!("{rate:.0} images/s, {ms:.1} ms de processeur chacune"),
            );
        }
        line("Langue", format!("{:?}", i18n::lang()));
        line("Micro", device(&s.input_device));
        line("Sortie", device(&s.output_device));
        line("Son", c.output_report());
        line(
            "Voix",
            format!(
                "{:?}, seuil {} dB, bruit {} ({}), écho {}, débit {} kbit/s",
                s.mode,
                s.vad_db,
                yes(s.denoise),
                s.denoise_level,
                yes(s.echo),
                s.bitrate / 1000
            ),
        );
        line(
            "Partage",
            format!("{} lignes, {} images/s", s.share_height, s.share_fps),
        );
        let rates = traffic::rates(10);
        let [down, up] = rates.total().map(traffic::number);
        line("Réseau", format!("{down} Mbit/s reçus, {up} envoyés"));
        let detail = rates.detail();
        if !detail.is_empty() {
            line("Dont", detail);
        }
        line(
            "J'héberge un serveur",
            match self.relaying() {
                None => "non".into(),
                Some(rate) => format!(
                    "oui, {} Mbit/s de partages envoyés aux autres",
                    traffic::number(rate)
                ),
            },
        );
        match &self.view {
            None => line("Serveur", "non connecté".into()),
            Some(v) => {
                line(
                    "Serveur",
                    format!(
                        "connecté, {} personnes, {} canaux",
                        v.clients.len(),
                        v.channels.len()
                    ),
                );
                line(
                    "Paquets de voix",
                    format!(
                        "{} envoyés, {} reçus, {} perdus",
                        count(&c.tx_packets),
                        count(&c.rx_packets),
                        count(&c.lost_frames)
                    ),
                );
                line("Je partage", yes(v.sharing).into());
                if v.sharing {
                    let cost = zogmate_client::screen::cost();
                    line(
                        "Chaque image",
                        format!(
                            "{}x{}, capture {:.1} ms ({}), encodage {:.1} ms",
                            cost.size.0,
                            cost.size.1,
                            cost.capture,
                            if cost.gpu { "carte graphique" } else { "GDI" },
                            cost.encode
                        ),
                    );
                }
                line("Je regarde", format!("{} partage(s)", v.watching.len()));
            }
        }
        let mut lines = tail(&log_path(), TAIL_LINES);
        if lines.len() < TAIL_LINES {
            let mut before = tail(&old_log_path(), TAIL_LINES - lines.len());
            before.append(&mut lines);
            lines = before;
        }
        out.push_str("\nJournal :\n");
        out.push_str(&scrub(&lines.join("\n"), &known_names(s)));
        out.push('\n');
        out
    }

    pub(super) fn ui_report(&mut self, ui: &mut egui::Ui) {
        if self.report.is_none() {
            self.report = Some(self.write_report());
        }
        form::note(
            ui,
            tr(
                "Voici un rapport préparé sur cet ordinateur. Rien n'est envoyé : relis-le, retire ce que tu veux, puis transmets-le toi-même à la personne qui t'aide.",
            ),
        );
        form::note(
            ui,
            tr(
                "Il ne contient ni message, ni adresse IP, ni mot de passe. Ton pseudo et les noms de tes amis et de tes serveurs y sont masqués.",
            ),
        );
        let mut again = false;
        let mut said = None;
        ui.horizontal(|ui| {
            let Some(text) = &self.report else { return };
            let label = icons::text(icons::COPY, tr("Copier le rapport"));
            if super::plain(ui, label).clicked() {
                ui.ctx().copy_text(text.clone());
                said = Some((
                    tr("Rapport copié : colle-le dans un message.").to_string(),
                    false,
                ));
            }
            let label = icons::text(icons::DOWNLOAD, tr("Enregistrer dans un fichier"));
            if super::plain(ui, label).clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("rapport-zogmate.txt")
                    .save_file()
            {
                said = Some(match std::fs::write(&path, text) {
                    Ok(()) => (tr("Rapport enregistré.").to_string(), false),
                    Err(e) => (tf!("Impossible d'enregistrer le rapport : {}", e), true),
                });
            }
            again = super::plain(ui, tr("Refaire")).clicked();
        });
        if let Some(text) = &mut self.report {
            egui::ScrollArea::vertical()
                .id_salt("rapport")
                .max_height((ui.available_height() - 8.0).max(200.0))
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(text)
                            .font(egui::FontId::monospace(12.0))
                            .desired_rows(16)
                            .desired_width(f32::INFINITY),
                    );
                });
        }
        if again {
            self.report = None;
        }
        if let Some((text, error)) = said {
            self.toast(text, error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_hide_addresses_and_names() {
        let names = [
            ("salon.exemple.fr".to_string(), "[serveur]"),
            ("Lucie".to_string(), "[ami]"),
            ("Al".to_string(), "[pseudo]"),
        ];
        let hide = |t: &str| scrub(t, &names);
        assert_eq!(
            hide("connexion à 192.168.1.20:9987 refusée"),
            "connexion à [adresse] refusée"
        );
        assert_eq!(hide("[2001:db8::1]:9987, fin."), "[adresse], fin.");
        assert_eq!(hide("vers 2001:db8::1."), "vers [adresse].");
        assert_eq!(hide("Lucie sur salon.exemple.fr"), "[ami] sur [serveur]");
        // Ni les heures, ni les versions, ni les mots ordinaires.
        let line = "2026-12-24T12:05:21Z WARN Alsa 0.22.0 : échec (os error 5)";
        assert_eq!(hide(line), line);
    }
}

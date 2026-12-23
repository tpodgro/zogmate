//! Mises à jour : bandeau « nouvelle version disponible », téléchargement et
//! lancement de l'installeur, réglage pour couper la vérification.

use super::i18n::{te, tr};
use super::theme::{bold, pal};
use super::{App, tinted};
use eframe::egui::{self, Color32, RichText};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_client::update::{self, Kind, Release};

/// Délai entre deux vérifications quand l'application reste ouverte.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

/// Au lancement, on n'attend pas la réponse de GitHub plus longtemps.
const START_WAIT: Duration = Duration::from_secs(3);

/// Où en est la mise à jour faite au lancement.
enum Startup {
    Pending,
    Since(Instant),
    Done,
}

enum Msg {
    Checked(Result<Option<Release>, String>),
    Downloaded(Result<std::path::PathBuf, String>),
}

#[derive(Default)]
enum State {
    /// Rien à proposer (ou pas encore vérifié).
    #[default]
    Idle,
    Available(Release),
    Downloading(Release, Arc<AtomicU64>),
    /// L'installeur est lancé : l'application se ferme.
    Installing,
    Failed(Release, String),
}

pub(super) struct UpdateUi {
    state: State,
    kind: Kind,
    rx: Option<mpsc::Receiver<Msg>>,
    last_check: Option<Instant>,
    checking: bool,
    /// « Plus tard » : le bandeau reste caché jusqu'au prochain lancement.
    later: bool,
    startup: Startup,
    /// Résultat de la dernière vérification, pour les réglages.
    note: Option<(String, bool)>,
}

impl Default for UpdateUi {
    fn default() -> Self {
        Self {
            state: State::Idle,
            kind: update::kind(),
            rx: None,
            last_check: None,
            checking: false,
            later: false,
            startup: Startup::Pending,
            note: None,
        }
    }
}

impl UpdateUi {
    fn check(&mut self, ctx: &egui::Context) {
        if self.checking || matches!(self.state, State::Downloading(..) | State::Installing) {
            return;
        }
        self.checking = true;
        self.last_check = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("zog-maj".into())
            .spawn(move || {
                let result = update::check().map_err(|e| format!("{e:#}"));
                // Aperçu du bandeau pendant le développement.
                #[cfg(debug_assertions)]
                let result = match std::env::var("ZOGMATE_FAKE_UPDATE") {
                    Ok(version) => Ok(Some(Release {
                        version,
                        page: update::RELEASES_PAGE.into(),
                        installer: None,
                        size: 0,
                        sha256: None,
                    })),
                    Err(_) => result,
                };
                let _ = tx.send(Msg::Checked(result));
                ctx.request_repaint();
            })
            .ok();
    }

    fn download(&mut self, release: Release, ctx: &egui::Context) {
        let received = Arc::new(AtomicU64::new(0));
        self.state = State::Downloading(release.clone(), received.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("zog-maj".into())
            .spawn(move || {
                let result = update::download(&release, |n| {
                    received.store(n, Ordering::Relaxed);
                    ctx.request_repaint();
                })
                .map_err(|e| format!("{e:#}"));
                let _ = tx.send(Msg::Downloaded(result));
                ctx.request_repaint();
            })
            .ok();
    }
}

impl App {
    /// À appeler à chaque image, avant les autres panneaux : vérifie de temps
    /// en temps, suit le téléchargement et affiche le bandeau.
    pub(super) fn update_tick(&mut self, ctx: &egui::Context) {
        let u = &mut self.updates;
        // Le Microsoft Store met lui-même ses applications à jour.
        if u.kind == Kind::Store {
            return;
        }
        let due = u.last_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
        if self.settings.check_updates && due {
            u.check(ctx);
        }
        self.update_poll(ctx);
        self.ui_update_banner(ctx);
    }

    /// Suit la vérification et le téléchargement en cours.
    fn update_poll(&mut self, ctx: &egui::Context) {
        let u = &mut self.updates;
        while let Some(msg) = u.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            match msg {
                Msg::Checked(result) => {
                    u.checking = false;
                    match result {
                        Ok(Some(release)) => {
                            u.note =
                                Some((tf!("Zogmate {} est disponible.", release.version), false));
                            if !matches!(&u.state, State::Available(r) | State::Failed(r, _) if *r == release)
                            {
                                u.state = State::Available(release);
                            }
                        }
                        Ok(None) => {
                            u.note = Some((tr("Zogmate est à jour.").to_string(), false));
                            u.state = State::Idle;
                        }
                        Err(e) => u.note = Some((te(e), true)),
                    }
                }
                Msg::Downloaded(result) => {
                    let State::Downloading(release, _) = std::mem::take(&mut u.state) else {
                        continue;
                    };
                    if result.is_ok() {
                        // Si l'installation échoue, le prochain lancement ne
                        // la retente pas tout seul : pas de boucle.
                        self.settings.update_tried = release.version.clone();
                        self.settings.save();
                    }
                    let launched = result.and_then(|path| {
                        update::launch_installer(&path).map_err(|e| format!("{e:#}"))
                    });
                    match launched {
                        Ok(()) => {
                            u.state = State::Installing;
                            // L'installeur attend la fermeture pour remplacer
                            // l'application, puis la relance.
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => u.state = State::Failed(release, e),
                    }
                }
            }
        }
    }

    /// Au lancement, avant tout le reste : cherche une version plus récente,
    /// l'installe et relance. Renvoie vrai tant que cet écran occupe la fenêtre.
    pub(super) fn update_at_start(&mut self, ctx: &egui::Context) -> bool {
        let since = match self.updates.startup {
            Startup::Done => return false,
            Startup::Since(t) => t,
            Startup::Pending => {
                // Ouverte par un lien d'invitation : on rejoint d'abord.
                if self.updates.kind != Kind::Installed
                    || !self.settings.check_updates
                    || !self.settings.auto_update
                    || self.auto_connect
                {
                    self.updates.startup = Startup::Done;
                    return false;
                }
                let now = Instant::now();
                self.updates.startup = Startup::Since(now);
                self.updates.check(ctx);
                now
            }
        };
        self.update_poll(ctx);
        let u = &mut self.updates;
        let mut done = match &u.state {
            State::Idle => !u.checking || since.elapsed() >= START_WAIT,
            State::Available(r)
                if r.installer.is_none() || r.version == self.settings.update_tried =>
            {
                true
            }
            State::Available(r) => {
                let release = r.clone();
                u.download(release, ctx);
                false
            }
            State::Downloading(..) | State::Installing => false,
            State::Failed(..) => true,
        };
        if !done {
            done = splash(ctx, self.logo.id(), &u.state);
            if done && let State::Downloading(release, _) = std::mem::take(&mut u.state) {
                // « Plus tard » : le téléchargement s'arrête là, le bandeau
                // reste caché jusqu'au prochain lancement.
                u.rx = None;
                u.state = State::Available(release);
                u.later = true;
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if done {
            u.startup = Startup::Done;
        }
        !done
    }

    fn ui_update_banner(&mut self, ctx: &egui::Context) {
        let p = pal();
        let u = &mut self.updates;
        if matches!(u.state, State::Idle) || (u.later && matches!(u.state, State::Available(_))) {
            return;
        }
        let mut start: Option<Release> = None;
        let mut later = false;
        egui::TopBottomPanel::top("update_banner")
            .exact_height(38.0)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(super::theme::mix(p.panel, p.accent, 0.22))
                    .inner_margin(egui::Margin::symmetric(14, 0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| match &u.state {
                    State::Idle => {}
                    State::Available(release) | State::Failed(release, _) => {
                        if let State::Failed(_, error) = &u.state {
                            ui.label(
                                RichText::new(tf!("Mise à jour impossible : {}", te(error)))
                                    .color(p.strong),
                            );
                        } else {
                            ui.label(bold(
                                tf!("Zogmate {} est disponible.", release.version),
                                14.0,
                            ));
                            ui.label(
                                RichText::new(tf!("Vous avez la version {}.", update::CURRENT))
                                    .color(p.text),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(tr("Plus tard")).clicked() {
                                later = true;
                            }
                            let auto = u.kind == Kind::Installed && release.installer.is_some();
                            let label = match (&u.state, auto) {
                                (State::Failed(..), _) => tr("Réessayer"),
                                (_, true) => tr("Mettre à jour"),
                                (_, false) => tr("Télécharger"),
                            };
                            let clicked = tinted(
                                ui,
                                true,
                                p.accent,
                                egui::Button::new(RichText::new(label).color(Color32::WHITE)),
                            )
                            .clicked();
                            if clicked {
                                if auto {
                                    start = Some(release.clone());
                                } else {
                                    let _ = open::that(&release.page);
                                }
                            }
                            if auto && matches!(u.state, State::Available(_)) {
                                ui.label(
                                    RichText::new(tr(
                                        "L'application se ferme, se met à jour puis se relance.",
                                    ))
                                    .color(p.text)
                                    .size(12.0),
                                );
                            }
                        });
                    }
                    State::Downloading(release, received) => {
                        let done = received.load(Ordering::Relaxed);
                        ui.label(bold(
                            tf!("Téléchargement de Zogmate {}…", release.version),
                            14.0,
                        ));
                        if release.size > 0 {
                            ui.add(
                                egui::ProgressBar::new(done as f32 / release.size as f32)
                                    .desired_width(220.0)
                                    .show_percentage(),
                            );
                        } else {
                            ui.spinner();
                        }
                    }
                    State::Installing => {
                        ui.label(bold(tr("Installation de la mise à jour…"), 14.0));
                    }
                });
            });
        if later {
            if matches!(u.state, State::Failed(..))
                && let State::Failed(release, _) = std::mem::take(&mut u.state)
            {
                u.state = State::Available(release);
            }
            u.later = true;
        }
        if let Some(release) = start {
            u.download(release, ctx);
        }
    }
}

/// L'écran du lancement : le logo, ce qui se passe, l'avancement. Renvoie vrai
/// si « Plus tard » a été cliqué.
fn splash(ctx: &egui::Context, logo: egui::TextureId, state: &State) -> bool {
    let p = pal();
    let mut later = false;
    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(p.panel))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() / 2.0 - 120.0).max(20.0));
                ui.add(egui::Image::new((logo, egui::Vec2::splat(96.0))));
                ui.add_space(18.0);
                match state {
                    State::Downloading(release, received) => {
                        ui.label(bold(
                            tf!("Téléchargement de Zogmate {}…", release.version),
                            16.0,
                        ));
                        ui.add_space(10.0);
                        let done = received.load(Ordering::Relaxed) as f32;
                        ui.add(
                            egui::ProgressBar::new(done / release.size.max(1) as f32)
                                .desired_width(280.0)
                                .desired_height(8.0),
                        );
                        ui.add_space(14.0);
                        later = ui.button(tr("Plus tard")).clicked();
                    }
                    State::Installing => {
                        ui.label(bold(tr("Installation de la mise à jour…"), 16.0));
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr("Zogmate se relance tout seul.")).color(p.dim));
                    }
                    _ => {
                        ui.label(RichText::new(tr("Recherche de mises à jour…")).color(p.dim));
                    }
                }
            });
        });
    later
}

/// Section « Mises à jour » des réglages. Renvoie vrai si le réglage a changé.
pub(super) fn settings_section(
    ui: &mut egui::Ui,
    check: &mut bool,
    auto: &mut bool,
    u: &mut UpdateUi,
) -> bool {
    let p = pal();
    ui.add_space(10.0);
    ui.heading(tr("Mises à jour"));
    ui.label(RichText::new(tf!("Version installée : {}", update::CURRENT)).color(p.dim));
    if u.kind == Kind::Store {
        ui.label(
            RichText::new(tr("Le Microsoft Store met Zogmate à jour automatiquement."))
                .color(p.dim)
                .size(12.5),
        );
        return false;
    }
    let mut changed = ui
        .checkbox(
            check,
            tr("Me prévenir quand une nouvelle version est disponible"),
        )
        .changed();
    if u.kind == Kind::Installed {
        changed |= ui
            .add_enabled(
                *check,
                egui::Checkbox::new(auto, tr("L'installer automatiquement au lancement")),
            )
            .changed();
    }
    ui.label(
        RichText::new(tr(
            "Zogmate demande à GitHub le numéro de la dernière version, au lancement puis \
             toutes les six heures. Rien d'autre n'est envoyé.",
        ))
        .color(p.dim)
        .size(12.5),
    );
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!u.checking, egui::Button::new(tr("Vérifier maintenant")))
            .clicked()
        {
            u.later = false;
            u.note = None;
            u.check(ui.ctx());
        }
        if u.checking {
            ui.spinner();
        } else if let Some((text, error)) = &u.note {
            ui.label(RichText::new(text).color(if *error { p.red } else { p.green }));
        }
    });
    changed
}

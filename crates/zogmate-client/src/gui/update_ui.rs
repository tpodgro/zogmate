//! Mises à jour : bandeau « nouvelle version disponible », téléchargement et
//! lancement de l'installeur, réglage pour couper la vérification.

use super::form;
use super::i18n::{te, tr};
use super::theme::{bold, pal};
use super::{App, tinted};
use eframe::egui::{self, RichText};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zogmate_client::update::{self, Kind, Release};

/// Délai entre deux vérifications quand l'application reste ouverte.
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

/// Temps laissé pour lire l'avertissement avant de redémarrer.
const COUNTDOWN: Duration = Duration::from_secs(20);

/// « Plus tard » : on ne redemande pas avant.
const SNOOZE: Duration = Duration::from_secs(2 * 3600);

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
    /// Le Store a téléchargé cette version (ou n'en a pas).
    Store(Option<String>),
    StoreFailed,
}

/// Ce qui est prêt à être installé.
enum Package {
    Installer(std::path::PathBuf),
    Store,
}

#[derive(Default)]
enum State {
    /// Rien à proposer (ou pas encore vérifié).
    #[default]
    Idle,
    Available(Release),
    Downloading(Release, Arc<AtomicU64>),
    /// Téléchargée : elle s'installe dès que ça ne dérange pas.
    Ready(Release, Package),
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
    /// Le téléchargement en cours a été lancé tout seul, sans clic.
    quiet: bool,
    /// Quand l'application redémarrera, une fois l'avertissement affiché.
    restart_at: Option<Instant>,
    snoozed: Option<Instant>,
    /// Résultat de la dernière vérification, pour les réglages.
    note: Option<(String, bool)>,
    /// Demandée depuis l'icône : la réponse s'affiche en bulle.
    asked: bool,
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
            quiet: false,
            restart_at: None,
            snoozed: None,
            note: None,
            asked: false,
        }
    }
}

impl UpdateUi {
    pub fn store(&self) -> bool {
        self.kind == Kind::Store
    }

    pub fn installed(&self) -> bool {
        self.kind == Kind::Installed
    }

    fn check(&mut self, ctx: &egui::Context) {
        let busy = matches!(
            self.state,
            State::Downloading(..) | State::Ready(..) | State::Installing
        );
        if self.checking || busy {
            return;
        }
        self.checking = true;
        self.last_check = Some(Instant::now());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        let store = self.kind == Kind::Store;
        std::thread::Builder::new()
            .name("zog-maj".into())
            .spawn(move || {
                if store {
                    // Une erreur ici n'a rien à dire à l'utilisateur : le Store
                    // fera la mise à jour à son rythme.
                    let found = update::store::download().unwrap_or_else(|e| {
                        tracing::warn!("Microsoft Store : {e:#}");
                        None
                    });
                    let _ = tx.send(Msg::Store(found));
                    ctx.request_repaint();
                    return;
                }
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
        let due = u.last_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
        let wanted = match u.kind {
            Kind::Store => self.settings.auto_update,
            _ => self.settings.check_updates,
        };
        if wanted && due {
            u.check(ctx);
        }
        self.update_poll(ctx);
        let u = &mut self.updates;
        // L'application est ouverte : la nouvelle version arrive en silence.
        if let State::Available(r) = &u.state
            && self.settings.auto_update
            && u.kind == Kind::Installed
            && r.installer.is_some()
            && r.version != self.settings.update_tried
            && !u.later
        {
            let release = r.clone();
            u.quiet = true;
            u.download(release, ctx);
        }
        self.update_countdown(ctx);
        self.ui_update_banner(ctx);
    }

    /// « Rechercher une mise à jour », depuis l'icône près de l'horloge.
    pub(super) fn update_asked(&mut self, ctx: &egui::Context) {
        let u = &mut self.updates;
        u.later = false;
        u.snoozed = None;
        let text = match &u.state {
            State::Downloading(r, _) => tf!("Téléchargement de Zogmate {}…", r.version),
            // Le bandeau ou l'avertissement est déjà à l'écran.
            State::Ready(..) | State::Installing => return,
            _ => {
                u.note = None;
                u.asked = true;
                u.check(ctx);
                tr("Recherche de mises à jour…").to_string()
            }
        };
        self.toast(text, false);
    }

    /// Suit la vérification et le téléchargement en cours.
    fn update_poll(&mut self, ctx: &egui::Context) {
        let mut answer = None;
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
                    if std::mem::take(&mut u.asked) {
                        answer = u.note.clone();
                    }
                }
                Msg::Downloaded(result) => {
                    let State::Downloading(release, _) = std::mem::take(&mut u.state) else {
                        continue;
                    };
                    if u.quiet
                        && let Ok(path) = result
                    {
                        u.state = State::Ready(release, Package::Installer(path));
                        continue;
                    }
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
                            self.closing = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        Err(e) => u.state = State::Failed(release, e),
                    }
                }
                Msg::Store(found) => {
                    u.checking = false;
                    if let Some(version) = found
                        && version != self.settings.update_tried
                    {
                        let release = Release {
                            version,
                            page: update::RELEASES_PAGE.into(),
                            installer: None,
                            size: 0,
                            sha256: None,
                        };
                        u.state = State::Ready(release, Package::Store);
                        u.asked = false;
                    }
                    if std::mem::take(&mut u.asked) {
                        let text =
                            tr("Le Microsoft Store n'a pas de nouvelle version à installer.");
                        answer = Some((text.to_string(), false));
                    }
                }
                Msg::StoreFailed => {
                    // Le Store s'en chargera lui-même.
                    u.state = State::Idle;
                }
            }
        }
        if let Some((text, error)) = answer {
            self.toast(text, error);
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
                    || self.resume.is_some()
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
            State::Failed(..) | State::Ready(..) => true,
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
        let hidden = match &u.state {
            State::Idle => true,
            State::Available(_) => u.later,
            State::Downloading(..) => u.quiet,
            // L'avertissement est à l'écran, ou remis à plus tard.
            State::Ready(..) => u.restart_at.is_some() || u.snoozed.is_some(),
            _ => false,
        };
        if hidden {
            return;
        }
        let mut now = false;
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
                                RichText::new(tf!("Tu as la version {}.", update::CURRENT))
                                    .color(p.text),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if super::plain(ui, tr("Plus tard")).clicked() {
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
                                egui::Button::new(RichText::new(label).color(super::theme::INK)),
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
                    State::Ready(release, _) => {
                        ui.label(bold(tf!("Zogmate {} est prêt.", release.version), 14.0));
                        let text = tr("Il s'installera dès que tu auras terminé.");
                        ui.label(RichText::new(text).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let text = RichText::new(tr("Redémarrer maintenant"));
                            let button = egui::Button::new(text.color(super::theme::INK));
                            now = tinted(ui, true, p.accent, button).clicked();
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
            u.quiet = false;
            u.download(release, ctx);
        }
        if now {
            self.install_ready(ctx);
        }
    }

    /// Redémarrer maintenant interromprait quelque chose.
    fn update_would_disturb(&self) -> bool {
        let sharing = self.view.as_ref().is_some_and(|v| v.sharing);
        let writing = !self.chat_input.trim().is_empty();
        let editing = self.desk.is_some() || self.room.is_some() || self.calibrate.is_some();
        sharing
            || writing
            || editing
            || self.in_call()
            || !self.transfers.is_empty()
            || !matches!(self.dialog, super::Dialog::None)
            // Mon serveur s'arrêterait pour tout le monde.
            || self.hostings.iter().any(|h| h.active())
            || zogmate_client::front::busy()
    }

    /// Mise à jour prête : lance le compte à rebours quand c'est le moment.
    fn update_countdown(&mut self, ctx: &egui::Context) {
        if !matches!(self.updates.state, State::Ready(..)) {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(
            if self.updates.restart_at.is_some() {
                200
            } else {
                2000
            },
        ));
        if self.update_would_disturb() {
            self.updates.restart_at = None;
            return;
        }
        let u = &mut self.updates;
        if u.snoozed.is_some_and(|t| t.elapsed() < SNOOZE) {
            return;
        }
        u.snoozed = None;
        match u.restart_at {
            None => {
                u.restart_at = Some(Instant::now() + COUNTDOWN);
                // La fenêtre est peut-être derrière une autre : la barre des
                // tâches clignote.
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
            Some(at) if Instant::now() >= at => self.install_ready(ctx),
            Some(_) => {}
        }
    }

    /// Installe la version téléchargée. L'application se ferme, se remplace et
    /// revient au même endroit.
    fn install_ready(&mut self, ctx: &egui::Context) {
        let state = std::mem::replace(&mut self.updates.state, State::Installing);
        self.updates.restart_at = None;
        let State::Ready(release, package) = state else {
            self.updates.state = state;
            return;
        };
        self.remember_place();
        // Si l'installation échoue, on ne la retente pas en boucle.
        self.settings.update_tried = release.version.clone();
        self.settings.save();
        match package {
            Package::Installer(path) => match update::launch_installer(&path) {
                Ok(()) => self.close_now(ctx),
                Err(e) => self.updates.state = State::Failed(release, format!("{e:#}")),
            },
            Package::Store => {
                let (tx, rx) = mpsc::channel();
                self.updates.rx = Some(rx);
                let ctx = ctx.clone();
                let thread = std::thread::Builder::new().name("zog-maj".into());
                let _ = thread.spawn(move || {
                    if let Err(e) = update::store::install() {
                        tracing::warn!("Microsoft Store : {e:#}");
                    }
                    let _ = tx.send(Msg::StoreFailed);
                    ctx.request_repaint();
                });
            }
        }
    }

    /// L'avertissement, en haut de la fenêtre, avec le temps qui reste.
    pub(super) fn ui_update_countdown(&mut self, ctx: &egui::Context) {
        let u = &self.updates;
        let (State::Ready(release, _), Some(at)) = (&u.state, u.restart_at) else {
            return;
        };
        let left = at.saturating_duration_since(Instant::now());
        let p = pal();
        let (mut now, mut later) = (false, false);
        egui::Area::new(egui::Id::new("update_countdown"))
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 18.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .stroke(egui::Stroke::new(1.0_f32, p.accent))
                    .corner_radius(12)
                    .inner_margin(16)
                    .show(ui, |ui| {
                        ui.set_width(400.0);
                        ui.horizontal(|ui| {
                            let icon = super::icons::UPDATE;
                            ui.label(super::icons::text_sized(icon, "", 20.0, Some(p.accent)));
                            let title = tf!("Zogmate {} s'installe", release.version);
                            ui.label(bold(title, 15.0));
                        });
                        let seconds = left.as_secs() + 1;
                        ui.label(if self.view.is_some() {
                            tf!(
                                "Redémarrage dans {} s. Tu reviendras dans le même canal.",
                                seconds
                            )
                        } else {
                            tf!("Redémarrage dans {} s.", seconds)
                        });
                        let part = left.as_secs_f32() / COUNTDOWN.as_secs_f32();
                        super::blaze::bar(ui, "compte-a-rebours", part, 5.0);
                        let row = egui::Layout::right_to_left(egui::Align::Center);
                        ui.allocate_ui_with_layout(egui::vec2(400.0, 32.0), row, |ui| {
                            let text = RichText::new(tr("Maintenant")).color(super::theme::INK);
                            now = tinted(ui, true, p.accent, egui::Button::new(text)).clicked();
                            later = super::plain(ui, tr("Plus tard")).clicked();
                        });
                    });
            });
        if now {
            self.install_ready(ctx);
        } else if later {
            self.updates.restart_at = None;
            self.updates.snoozed = Some(Instant::now());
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
                        let part = done / release.size.max(1) as f32;
                        ui.scope(|ui| {
                            ui.set_max_width(280.0);
                            super::blaze::bar(ui, "telechargement", part, 8.0);
                        });
                        ui.add_space(14.0);
                        later = super::plain(ui, tr("Plus tard")).clicked();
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
    ui.label(RichText::new(tf!("Version installée : {}", update::CURRENT)).color(p.strong));
    if u.kind == Kind::Store {
        let changed = form::group(ui, "", |ui| {
            let label = tr("Installer les mises à jour dès qu'elles arrivent");
            let hint = tr("Même quand Zogmate est ouvert, après un avertissement");
            form::toggle(ui, auto, label, hint)
        });
        form::note(
            ui,
            tr("Sinon, le Microsoft Store met Zogmate à jour quand il le décide."),
        );
        return changed;
    }
    let changed = form::group(ui, "", |ui| {
        let notify = tr("Me prévenir quand une nouvelle version est disponible");
        let mut changed = form::toggle(ui, check, notify, "");
        if u.kind == Kind::Installed {
            ui.add_enabled_ui(*check, |ui| {
                let hint = tr("Même quand Zogmate est ouvert, après un avertissement");
                changed |= form::toggle(ui, auto, tr("L'installer automatiquement"), hint);
            });
        }
        changed
    });
    ui.label(
        RichText::new(tr(
            "Zogmate demande à GitHub le numéro de la dernière version, au lancement puis \
             toutes les demi-heures. Rien d'autre n'est envoyé.",
        ))
        .color(p.dim)
        .size(12.5),
    );
    super::finder::title(ui, tr("Vérifier maintenant"));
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

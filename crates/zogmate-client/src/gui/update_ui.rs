//! Mises à jour : bandeau « nouvelle version disponible », téléchargement et
//! lancement de l'installeur, réglage pour couper la vérification.

use super::alerts::Go;
use super::form;
use super::i18n::{te, tr};
use super::theme::{bold, pal};
use super::{App, tinted};
use eframe::egui::{self, RichText};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::update::store::{self, Found, Offer};
use zogmate_client::update::{self, Kind, Release};

/// Délai entre deux vérifications quand l'application reste ouverte.
const CHECK_EVERY: Duration = Duration::from_secs(30 * 60);

/// Temps laissé pour lire l'avertissement avant de redémarrer.
const COUNTDOWN: Duration = Duration::from_secs(20);

/// « Plus tard » : on ne redemande pas avant.
const SNOOZE: Duration = Duration::from_secs(2 * 3600);

/// Au lancement, on n'attend pas la réponse de GitHub plus longtemps.
const START_WAIT: Duration = Duration::from_secs(3);

/// Au lancement toujours, un téléchargement plus long que ça continue doucement
/// pendant qu'on se sert de Zogmate. On le devine au bout de `START_GUESS`.
const START_MOST: Duration = Duration::from_secs(12);
const START_GUESS: Duration = Duration::from_secs(3);

/// Allure d'un téléchargement que personne n'a demandé, en octets par seconde, quand le
/// réglage « Limiter la vitesse de téléchargement » est activé : une
/// petite connexion garde l'essentiel pour le reste, surtout pendant un jeu.
const GENTLE: u64 = 120_000;
const GENTLE_GAMING: u64 = 40_000;

/// L'allure du moment, zéro pour toute la vitesse. `limited` : c'est le réglage.
/// `gentle` : personne n'a cliqué.
fn pace(limited: bool, gentle: bool, gaming: impl Fn() -> bool) -> u64 {
    match limited && gentle {
        false => 0,
        true if gaming() => GENTLE_GAMING,
        true => GENTLE,
    }
}

/// Windows ne rouvre après une mise à jour qu'une application ouverte depuis une
/// minute.
const REOPENS: Duration = Duration::from_secs(62);

/// Un téléchargement du Store plus court que ça ne s'annonce pas.
const BRIEF: Duration = Duration::from_secs(2);

/// Après avoir quitté, le temps laissé au Store pour installer.
const AT_EXIT_MOST: Duration = Duration::from_secs(30);

/// La version du Store téléchargée mais pas encore installée quand on quitte.
static AT_EXIT: Mutex<Option<Arc<Offer>>> = Mutex::new(None);

/// À appeler une fois la fenêtre fermée : rien n'est interrompu, c'est le bon
/// moment pour installer. Si le Store traîne ou refuse, la prochaine ouverture
/// s'en chargera.
pub fn install_on_exit() {
    let Some(offer) = AT_EXIT.lock().ok().and_then(|mut o| o.take()) else {
        return;
    };
    tracing::info!("Microsoft Store : installation en quittant");
    store::stay_closed();
    let (tx, rx) = mpsc::channel();
    let thread = std::thread::Builder::new().name("zog-maj".into());
    let _ = thread.spawn(move || {
        let _ = tx.send(offer.install());
    });
    match rx.recv_timeout(AT_EXIT_MOST) {
        Ok(Ok(done)) => tracing::info!("Microsoft Store : installée en quittant : {done}"),
        Ok(Err(e)) => tracing::warn!("Microsoft Store : {e:#}"),
        Err(_) => tracing::warn!("Microsoft Store : pas de réponse en quittant"),
    }
}

/// Où en est la mise à jour faite au lancement.
enum Startup {
    Pending,
    Since(Instant),
    Done,
}

enum Msg {
    Checked(Result<Option<Release>, String>),
    Downloaded(Result<std::path::PathBuf, String>),
    /// Le Store télécharge tout seul : la part reçue, sur `Release::size`.
    StoreLoading(Arc<AtomicU64>),
    /// Ce que le Store propose.
    Store(Result<Found, String>),
    /// Le Store a fini : installée (vrai), refusée par l'utilisateur (faux).
    StoreDone(Result<bool, String>),
}

/// Ce qui est prêt à être installé.
enum Package {
    Installer(std::path::PathBuf),
    /// Par le Store : `UpdateUi::offer`.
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
    /// Il laisse la connexion au reste. Un clic lui rend toute sa vitesse.
    gentle: Arc<AtomicBool>,
    /// Le réglage « Limiter la vitesse de téléchargement ».
    limited: Arc<AtomicBool>,
    /// Quand il a commencé.
    began: Instant,
    /// Quand l'application redémarrera, une fois l'avertissement affiché.
    restart_at: Option<Instant>,
    snoozed: Option<Instant>,
    /// Résultat de la dernière vérification, pour les réglages.
    note: Option<(String, bool)>,
    /// Demandée depuis l'icône : la réponse s'affiche en bulle.
    asked: bool,
    /// Demandée d'un clic : la version trouvée s'installe et Zogmate redémarre,
    /// sans rien demander de plus.
    go: bool,
    /// Le bouton des réglages vient d'être cliqué.
    clicked: bool,
    /// Ce que le Store propose d'installer.
    offer: Option<Arc<Offer>>,
    /// La version que le Store est en train d'installer.
    trying: Option<Release>,
    opened: Instant,
}

/// « Zogmate 0.32.0 », ou « Zogmate » quand le Store tait le numéro.
fn named(release: &Release) -> String {
    format!("Zogmate {}", release.version)
        .trim_end()
        .to_string()
}

/// Ce qu'on a déjà tenté d'installer tout seul par le Store, depuis quelle
/// version et quel jour. Une réussite change la version ; après un échec, on
/// retente le lendemain.
fn attempt(release: &Release) -> String {
    attempt_on(release, chrono::Local::now().date_naive())
}

fn attempt_on(release: &Release, day: chrono::NaiveDate) -> String {
    format!("{}>{} {day}", update::CURRENT, release.version)
}

/// Ce que le Store propose, comme une version de GitHub.
fn from_store(version: String) -> Release {
    Release {
        version,
        page: update::STORE_PAGE.into(),
        installer: None,
        size: 0,
        sha256: None,
    }
}

/// Le Store ne donne qu'une part du téléchargement : on la compte en millièmes.
const PARTS: u64 = 1000;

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
            gentle: Arc::default(),
            limited: Arc::default(),
            began: Instant::now(),
            restart_at: None,
            snoozed: None,
            note: None,
            asked: false,
            go: false,
            clicked: false,
            offer: None,
            trying: None,
            opened: Instant::now(),
        }
    }
}

impl Drop for UpdateUi {
    /// Zogmate se ferme alors qu'une version du Store est prête.
    fn drop(&mut self) {
        if matches!(self.state, State::Ready(_, Package::Store))
            && !std::thread::panicking()
            && let Ok(mut left) = AT_EXIT.lock()
        {
            *left = self.offer.take();
        }
    }
}

impl UpdateUi {
    pub fn store(&self) -> bool {
        self.kind == Kind::Store
    }

    /// Rien à installer en quittant.
    pub fn nothing_at_exit(&mut self) {
        self.offer = None;
    }

    pub fn installed(&self) -> bool {
        self.kind == Kind::Installed
    }

    /// Le compte à rebours attend que Windows accepte de rouvrir Zogmate.
    fn too_soon(&self) -> bool {
        matches!(self.state, State::Ready(_, Package::Store))
            && self.opened.elapsed() + COUNTDOWN < REOPENS
    }

    /// `auto` : le Store peut télécharger tout de suite, sans demander.
    fn check(&mut self, ctx: &egui::Context, auto: bool) {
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
                    let part = Arc::new(AtomicU64::new(0));
                    let (loading, wake) = (tx.clone(), ctx.clone());
                    let progress = move |done: f64| {
                        let done = (done * PARTS as f64) as u64;
                        if part.swap(done, Ordering::Relaxed) == 0 {
                            let _ = loading.send(Msg::StoreLoading(part.clone()));
                        }
                        wake.request_repaint();
                    };
                    let found = store::look(auto, progress).map_err(|e| {
                        tracing::warn!("Microsoft Store : {e:#}");
                        "vérification des mises à jour impossible".to_string()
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

    /// `gentle` : sans gêner ce qui se sert de la connexion.
    fn download(&mut self, release: Release, ctx: &egui::Context, gentle: bool) {
        self.gentle = Arc::new(AtomicBool::new(gentle));
        self.began = Instant::now();
        let slow = self.gentle.clone();
        let limited = self.limited.clone();
        let received = Arc::new(AtomicU64::new(0));
        self.state = State::Downloading(release.clone(), received.clone());
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("zog-maj".into())
            .spawn(move || {
                let rate = || {
                    pace(
                        limited.load(Ordering::Relaxed),
                        slow.load(Ordering::Relaxed),
                        zogmate_client::front::busy,
                    )
                };
                let result = update::download(&release, rate, |n| {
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
        u.limited
            .store(self.settings.limit_updates, Ordering::Relaxed);
        let due = u.last_check.is_none_or(|t| t.elapsed() >= CHECK_EVERY);
        let wanted = match u.kind {
            Kind::Store => self.settings.auto_update,
            _ => self.settings.check_updates,
        };
        // Le Store télécharge à sa vitesse : jamais pendant un jeu.
        let fetch = self.settings.fetches_updates()
            && !(due && u.kind == Kind::Store && zogmate_client::front::busy());
        if wanted && due {
            u.check(ctx, fetch);
        }
        self.update_poll(ctx);
        let u = &mut self.updates;
        // L'application est ouverte : la nouvelle version arrive en silence.
        if let State::Available(r) = &u.state
            && self.settings.fetches_updates()
            && u.kind == Kind::Installed
            && r.installer.is_some()
            && r.version != self.settings.update_tried
            && !u.later
        {
            let release = r.clone();
            u.quiet = true;
            u.download(release, ctx, true);
        }
        if std::mem::take(&mut self.updates.clicked) {
            self.update_go(ctx);
        }
        self.update_go_on(ctx);
        self.update_countdown(ctx);
        self.ui_update_banner(ctx);
    }

    /// « Rechercher une mise à jour », depuis l'icône près de l'horloge.
    pub(super) fn update_asked(&mut self, ctx: &egui::Context) {
        self.update_go(ctx);
        let u = &mut self.updates;
        // Ailleurs, un bandeau dit déjà où on en est.
        if u.checking {
            u.asked = true;
            self.toast_to(
                tr("Recherche de mises à jour…").to_string(),
                false,
                Go::Settings(super::prefs::UPDATES),
            );
        }
    }

    /// Un clic suffit : cherche, télécharge, installe et redémarre.
    fn update_go(&mut self, ctx: &egui::Context) {
        let u = &mut self.updates;
        u.later = false;
        u.snoozed = None;
        if matches!(u.state, State::Installing) {
            return;
        }
        u.go = true;
        u.gentle.store(false, Ordering::Relaxed);
        // Une version connue est peut-être déjà dépassée : on redemande.
        if !matches!(u.state, State::Downloading(..) | State::Ready(..)) {
            u.note = None;
            // Le clic vaut accord, même si les mises à jour automatiques sont
            // coupées dans Zogmate.
            u.check(ctx, true);
        }
    }

    /// Après le clic, enchaîne chaque étape dès que la précédente est finie. Si
    /// redémarrer coupait quelque chose, le bandeau prend la suite : il attend la
    /// fin, ou un second clic.
    fn update_go_on(&mut self, ctx: &egui::Context) {
        if !self.updates.go || self.updates.checking {
            return;
        }
        let disturbs = self.update_would_interrupt();
        let u = &mut self.updates;
        let (kind, store) = (u.kind, u.kind == Kind::Store);
        match &u.state {
            State::Available(r) if kind == Kind::Installed && r.installer.is_some() => {
                let release = r.clone();
                u.quiet = true;
                u.download(release, ctx, false);
            }
            State::Downloading(..) => {}
            State::Ready(..) => {
                u.go = false;
                if !disturbs {
                    self.install_ready(ctx);
                }
            }
            // Windows veut un accord : sa fenêtre s'ouvre tout de suite.
            State::Available(_) if store => {
                u.go = false;
                if !disturbs {
                    self.install_by_asking(ctx);
                }
            }
            _ => u.go = false,
        }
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
                            if u.go
                                || !matches!(&u.state, State::Available(r) | State::Failed(r, _) if *r == release)
                            {
                                u.state = State::Available(release);
                            }
                            // Le bandeau répond à la place de la bulle.
                            u.asked = false;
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
                Msg::StoreLoading(part) => {
                    // Après un échec, le bandeau garde son bouton.
                    if matches!(u.state, State::Idle | State::Available(_)) {
                        let mut release = from_store(String::new());
                        release.size = PARTS;
                        u.began = Instant::now();
                        u.quiet = false;
                        u.state = State::Downloading(release, part);
                        u.asked = false;
                    }
                }
                Msg::Store(result) => {
                    u.checking = false;
                    if matches!(u.state, State::Downloading(..)) {
                        u.state = State::Idle;
                    }
                    let (offer, downloaded) = match result {
                        Ok(Found::Downloaded(offer)) => (Some(offer), true),
                        Ok(Found::Waiting(offer)) => (Some(offer), false),
                        Ok(Found::Nothing) => {
                            u.state = State::Idle;
                            let text =
                                tr("Le Microsoft Store n'a pas de nouvelle version à installer.");
                            u.note = Some((text.to_string(), false));
                            (None, false)
                        }
                        Err(e) => {
                            u.note = Some((te(e), true));
                            (None, false)
                        }
                    };
                    if let Some(offer) = offer {
                        let release = from_store(offer.version.clone());
                        u.note = Some((tf!("{} est disponible.", named(&release)), false));
                        u.offer = Some(Arc::new(offer));
                        // Le bandeau ou l'avertissement répond à la place de la
                        // bulle.
                        u.asked = false;
                        let tried = attempt(&release) == self.settings.update_tried;
                        if downloaded && (u.go || !tried) {
                            u.state = State::Ready(release, Package::Store);
                        } else if u.go || !matches!(&u.state, State::Failed(r, _) if *r == release)
                        {
                            u.state = State::Available(release);
                        }
                    }
                    if std::mem::take(&mut u.asked) {
                        answer = u.note.clone();
                    }
                }
                Msg::StoreDone(result) => {
                    // Toujours là : Windows n'a pas eu à fermer l'application.
                    self.closing = false;
                    let release = u.trying.take();
                    u.state = match (result, release) {
                        (Err(e), Some(release)) => State::Failed(release, e),
                        (Ok(false), Some(release)) => {
                            u.later = true;
                            State::Available(release)
                        }
                        _ => State::Idle,
                    };
                }
            }
        }
        if let Some((text, error)) = answer {
            self.toast_to(text, error, Go::Settings(super::prefs::UPDATES));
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
                    || !self.settings.fetches_updates()
                    || self.auto_connect
                    || self.resume.is_some()
                {
                    self.updates.startup = Startup::Done;
                    return false;
                }
                let now = Instant::now();
                self.updates.startup = Startup::Since(now);
                self.updates.check(ctx, true);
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
                u.download(release, ctx, false);
                false
            }
            // Trop long pour faire attendre : la suite arrive en silence.
            State::Downloading(r, received)
                if too_long(u.began.elapsed(), received.load(Ordering::Relaxed), r.size)
                    || zogmate_client::front::busy() =>
            {
                u.quiet = true;
                u.gentle.store(true, Ordering::Relaxed);
                true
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
            State::Downloading(..) if u.kind == Kind::Store => {
                // Déjà téléchargée, elle est prête aussitôt.
                let brief = BRIEF.saturating_sub(u.began.elapsed());
                ctx.request_repaint_after(brief);
                !brief.is_zero() || u.later && !u.go
            }
            State::Downloading(..) => u.quiet && !u.go,
            // L'avertissement est à l'écran, ou remis à plus tard.
            State::Ready(..) => u.restart_at.is_some() || u.snoozed.is_some() || u.too_soon(),
            _ => false,
        };
        if hidden {
            return;
        }
        let mut now = false;
        let mut start: Option<Release> = None;
        let mut later = false;
        let mut by_store = false;
        let mut leave = false;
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
                            ui.label(bold(tf!("{} est disponible.", named(release)), 14.0));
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
                            let store = u.kind == Kind::Store;
                            let failed = matches!(u.state, State::Failed(..));
                            let label = match (failed, auto || store) {
                                // Dans le Store, elle échoue tant que Zogmate
                                // est ouvert.
                                (true, _) if store => tr("Fermer et ouvrir le Store"),
                                (true, _) => tr("Réessayer"),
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
                                if store {
                                    by_store = !failed;
                                    leave = failed;
                                } else if auto {
                                    start = Some(release.clone());
                                } else {
                                    let _ = open::that(&release.page);
                                }
                            }
                            if (auto || store) && !failed {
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
                    State::Ready(release, package) => {
                        ui.label(bold(tf!("{} est prêt.", named(release)), 14.0));
                        let text = match package {
                            Package::Installer(_) => {
                                tr("Il s'installera dès que tu auras terminé.")
                            }
                            Package::Store => tr(
                                "Il s'installera dès que tu auras terminé, ou quand tu quitteras Zogmate.",
                            ),
                        };
                        ui.label(RichText::new(text).color(p.text));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let text = RichText::new(tr("Redémarrer maintenant"));
                            let button = egui::Button::new(text.color(super::theme::INK));
                            now = tinted(ui, true, p.accent, button).clicked();
                        });
                    }
                    State::Downloading(release, received) => {
                        let done = received.load(Ordering::Relaxed);
                        let title = match release.version.as_str() {
                            "" => tr("Téléchargement de la nouvelle version…").to_string(),
                            version => tf!("Téléchargement de Zogmate {}…", version),
                        };
                        ui.label(bold(title, 14.0));
                        if release.size > 0 {
                            ui.add(
                                egui::ProgressBar::new(done as f32 / release.size as f32)
                                    .desired_width(220.0)
                                    .show_percentage(),
                            );
                        } else {
                            ui.spinner();
                        }
                        if u.kind == Kind::Store {
                            let text = tr("Elle s'installera ensuite toute seule.");
                            ui.label(RichText::new(text).color(p.text));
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
            u.download(release, ctx, false);
        }
        if now {
            self.install_ready(ctx);
        }
        if by_store {
            self.install_by_asking(ctx);
        }
        if leave {
            // Sa fiche s'ouvre directement : il n'y reste qu'un bouton.
            match open::that(update::STORE_PAGE) {
                Ok(()) => self.quit(ctx),
                Err(e) => tracing::warn!("Microsoft Store : {e}"),
            }
        }
    }

    /// Demande au Store d'installer la nouvelle version : Windows demande
    /// l'accord dans ses propres fenêtres, puis ferme l'application.
    fn install_by_asking(&mut self, ctx: &egui::Context) {
        let Some(offer) = self.updates.offer.clone() else {
            return;
        };
        let State::Available(release) = std::mem::take(&mut self.updates.state) else {
            return;
        };
        self.remember_place();
        // Sinon la fenêtre se rangerait près de l'horloge au lieu de se fermer.
        self.closing = true;
        let (tx, rx) = mpsc::channel();
        let u = &mut self.updates;
        u.rx = Some(rx);
        u.checking = false;
        u.trying = Some(release);
        u.state = State::Installing;
        let (back, wake) = (tx.clone(), ctx.clone());
        let asked = offer.ask(self.tray.handle(), move |result| {
            let _ = back.send(Msg::StoreDone(result.map_err(|e| format!("{e}"))));
            wake.request_repaint();
        });
        if let Err(e) = asked {
            tracing::warn!("Microsoft Store : {e:#}");
            let text = "le Microsoft Store n'a pas installé la mise à jour".to_string();
            let _ = tx.send(Msg::StoreDone(Err(text)));
            ctx.request_repaint();
        }
    }

    /// Redémarrer maintenant interromprait quelque chose, ou tomberait mal pour
    /// une mise à jour que personne n'a demandée.
    fn update_would_disturb(&self) -> bool {
        let editing = self.desk.is_some()
            || self.room.is_some()
            || self.managing.is_some()
            || self.calibrate.is_some();
        self.update_would_interrupt()
            || editing
            || !matches!(self.dialog, super::Dialog::None)
            || zogmate_client::front::busy()
    }

    /// Redémarrer couperait un partage, un appel, une partie, un envoi ou mon
    /// serveur. Être en vocal ne compte pas : on revient dans le même canal.
    fn update_would_interrupt(&self) -> bool {
        let sharing = self.view.as_ref().is_some_and(|v| v.sharing);
        let writing = !self.chat_input.trim().is_empty();
        sharing
            || writing
            || self.in_call()
            || self.in_game()
            || !self.transfers.is_empty()
            // Mon serveur s'arrêterait pour tout le monde.
            || self.hostings.iter().any(|h| h.active())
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
        if self.updates.too_soon() {
            return;
        }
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
        self.settings.update_tried = match package {
            Package::Installer(_) => release.version.clone(),
            Package::Store => attempt(&release),
        };
        self.settings.save();
        match package {
            Package::Installer(path) => match update::launch_installer(&path) {
                Ok(()) => self.close_now(ctx),
                Err(e) => self.updates.state = State::Failed(release, format!("{e:#}")),
            },
            Package::Store => {
                let Some(offer) = self.updates.offer.clone() else {
                    self.updates.state = State::Idle;
                    return;
                };
                // Sinon la fenêtre se rangerait près de l'horloge au lieu de se
                // fermer quand Windows le demande, et l'installation échouerait.
                self.closing = true;
                let (tx, rx) = mpsc::channel();
                self.updates.rx = Some(rx);
                self.updates.trying = Some(release);
                let soon = REOPENS.saturating_sub(self.updates.opened.elapsed());
                let ctx = ctx.clone();
                let thread = std::thread::Builder::new().name("zog-maj".into());
                let _ = thread.spawn(move || {
                    std::thread::sleep(soon);
                    let result = offer.install().map_err(|e| {
                        tracing::warn!("Microsoft Store : {e:#}");
                        format!("{e}")
                    });
                    let _ = tx.send(Msg::StoreDone(result));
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
                            let title = tf!("{} s'installe", named(release));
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

/// Le téléchargement du lancement ferait-il trop attendre ? `spent` depuis son
/// début, `received` octets sur `size`.
fn too_long(spent: Duration, received: u64, size: u64) -> bool {
    let left = size.saturating_sub(received) as f64;
    let speed = received as f64 / spent.as_secs_f64().max(0.001);
    spent >= START_MOST
        || spent >= START_GUESS && left > speed * (START_MOST - START_GUESS).as_secs_f64()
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
    limit: &mut bool,
    u: &mut UpdateUi,
) -> bool {
    let p = pal();
    ui.label(RichText::new(tf!("Version installée : {}", update::CURRENT)).color(p.strong));
    let changed = if u.kind == Kind::Store {
        let changed = form::group(ui, "", |ui| {
            let label = tr("Installer les mises à jour dès qu'elles arrivent");
            let hint = tr("Même quand Zogmate est ouvert, après un avertissement");
            form::toggle(ui, auto, label, hint)
        });
        form::note(
            ui,
            tr("Sinon, le Microsoft Store met Zogmate à jour quand il le décide."),
        );
        changed
    } else {
        let changed = form::group(ui, "", |ui| {
            let notify = tr("Me prévenir quand une nouvelle version est disponible");
            let mut changed = form::toggle(ui, check, notify, "");
            if u.kind == Kind::Installed {
                ui.add_enabled_ui(*check, |ui| {
                    let hint = tr("Même quand Zogmate est ouvert, après un avertissement");
                    changed |= form::toggle(ui, auto, tr("L'installer automatiquement"), hint);
                });
                // Un clic va déjà à pleine vitesse : seul l'automatique est limité.
                ui.add_enabled_ui(*check && *auto, |ui| {
                    let label = tr("Limiter la vitesse de téléchargement");
                    let hint = tr("Pour garder un bon ping sur une petite connexion. Un clic sur « Vérifier maintenant » va toujours à pleine vitesse.");
                    changed |= form::toggle(ui, limit, label, hint);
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
        changed
    };
    super::finder::title(ui, tr("Vérifier maintenant"));
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!u.checking, egui::Button::new(tr("Vérifier maintenant")))
            .clicked()
        {
            u.clicked = true;
            ui.ctx().request_repaint();
        }
        if u.checking {
            ui.spinner();
        } else if let Some((text, error)) = &u.note {
            ui.label(RichText::new(text).color(if *error { p.red } else { p.green }));
        }
    });
    if u.kind != Kind::Manual {
        form::note(
            ui,
            tr("S'il y en a une, Zogmate l'installe tout de suite et redémarre."),
        );
    }
    super::news::show(ui);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_only_slows_down_when_asked_to() {
        assert_eq!(pace(false, true, || true), 0);
        assert_eq!(pace(true, true, || false), GENTLE);
        assert_eq!(pace(true, true, || true), GENTLE_GAMING);
        // Un clic : toute la vitesse, malgré le réglage.
        assert_eq!(pace(true, false, || true), 0);
        assert!(!super::super::settings::Settings::default().limit_updates);
    }

    #[test]
    fn a_failed_store_update_is_tried_again_the_next_day() {
        let release = from_store(String::new());
        let day = chrono::NaiveDate::from_ymd_opt(2027, 1, 2).unwrap();
        let tried = attempt_on(&release, day);
        assert_eq!(tried, attempt_on(&release, day));
        assert_ne!(tried, attempt_on(&release, day.succ_opt().unwrap()));
    }

    /// Seule une version du Store prête attend qu'on quitte Zogmate.
    #[cfg(not(windows))]
    #[test]
    fn a_ready_store_update_is_left_for_the_exit() {
        let left = |state| {
            let mut u = UpdateUi::default();
            u.offer = Some(Arc::new(Offer {
                version: String::new(),
            }));
            u.state = state;
            drop(u);
            AT_EXIT.lock().unwrap().take().is_some()
        };
        let release = || from_store(String::new());
        assert!(!left(State::Available(release())));
        assert!(!left(State::Installing));
        assert!(!left(State::Ready(
            release(),
            Package::Installer("x".into())
        )));
        assert!(left(State::Ready(release(), Package::Store)));
    }

    #[test]
    fn a_slow_line_does_not_wait_for_the_update() {
        const SIZE: u64 = 57_000_000;
        let s = Duration::from_secs;
        // Trop tôt pour savoir, puis 1 Mo/s : la suite se fera en silence.
        assert!(!too_long(s(1), 1_000_000, SIZE));
        assert!(too_long(s(3), 3_000_000, SIZE));
        // La fibre finit avant, et rien ne dure plus de douze secondes.
        assert!(!too_long(s(3), 30_000_000, SIZE));
        assert!(too_long(s(12), 50_000_000, SIZE));
    }
}

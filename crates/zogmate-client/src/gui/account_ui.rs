//! Réglages « Compte et appareils » : retrouver le même compte (identité,
//! favoris, amis, préférences) sur plusieurs appareils.

use super::App;
use super::alerts::Go;
use super::finder;
use super::form::{self, Btn};
use super::i18n::tr;
use super::settings::Settings;
use super::theme::{bold, pal};
use eframe::egui::{self, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};
use zogmate_client::account::{self, Bundle};
use zogmate_client::{net, rescue, scan, update};

/// Durée de validité d'un code d'appairage.
const OFFER_TIME: Duration = Duration::from_secs(10 * 60);
/// Entre deux regards pour savoir si le code a servi.
const CLAIM_EVERY: Duration = Duration::from_secs(5);
/// Délai entre deux synchronisations quand rien ne change.
const SYNC_EVERY: Duration = Duration::from_secs(3 * 60);
/// Attente après une modification avant de la publier (on les regroupe).
const SYNC_DEBOUNCE: Duration = Duration::from_secs(20);

/// `zogmate --exporter-compte <fichier>`, lancé par le désinstalleur.
pub const EXPORT_ARG: &str = "--exporter-compte";
/// Le mot de passe du fichier : une ligne de commande, elle, se lit depuis les
/// autres programmes.
const EXPORT_PASSWORD: &str = "ZOGMATE_MOT_DE_PASSE";

/// Entre deux rappels de sauvegarder mon compte.
const REMIND_EVERY: u64 = 7 * 24 * 3600;

/// Écrit le compte de cet appareil dans ce fichier. Faux si ça n'a pas marché.
pub fn export_to(path: PathBuf) -> bool {
    let Ok(password) = std::env::var(EXPORT_PASSWORD) else {
        return false;
    };
    let mut settings = Settings::load();
    // Relu depuis ce fichier, le compte se sait sauvegardé.
    settings.backed_up = true;
    date_unsynced(&mut settings, now());
    Bundle::from_device(
        &net::config_dir(),
        settings.shared_toml(),
        settings.account_updated,
    )
    .and_then(|b| account::export_file(&path, &password, &b))
    // Le compte reste souvent sur ce PC : réinstallé, Zogmate s'en souvient.
    .map(|()| settings.save())
    .is_ok()
}

/// Sans synchronisation, personne ne date mes changements : ceux qui partent avec
/// le compte le sont maintenant. Sinon, un vieux dépôt d'un autre appareil
/// passerait pour plus récent et les remplacerait.
fn date_unsynced(s: &mut Settings, now: u64) {
    if !s.sync_devices {
        s.account_updated = now;
    }
}

/// Désinstaller la version du Microsoft Store efface le compte, et Windows ne
/// laisse rien afficher à ce moment-là : il faut le dire avant. Ailleurs, le
/// désinstalleur s'en charge.
fn wiped_by_windows() -> bool {
    update::kind() == update::Kind::Store
}

/// Faut-il rappeler de sauvegarder ? Pas à qui n'a encore rien à perdre.
fn remind(s: &Settings, now: u64) -> bool {
    if s.backed_up {
        return false;
    }
    let something = !s.friends.is_empty() || s.servers.iter().any(|b| !b.hosted);
    something && now.saturating_sub(s.backup_told) >= REMIND_EVERY
}

#[derive(Clone, PartialEq)]
enum OfferState {
    Publishing,
    Ready,
    /// Le compte est arrivé sur l'autre appareil.
    Used,
    Failed(String),
}

struct Offer {
    code: String,
    qr: Option<egui::TextureHandle>,
    started: Instant,
    state: Arc<Mutex<OfferState>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Offer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

enum DoorState {
    Waiting,
    /// Le compte est arrivé, pas encore montré.
    Came(Box<Bundle>),
    Failed(String),
    /// Repris, ou plus personne n'attend.
    Over,
}

/// Le QR code que scanne le téléphone pour m'envoyer mon compte.
struct Door {
    qr: Option<egui::TextureHandle>,
    started: Instant,
    state: Arc<Mutex<DoorState>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Door {
    /// Plus personne n'attend : la clé disparaît, le QR code ne vaut plus rien.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct SyncShared {
    enabled: bool,
    /// Réglages partagés de cet appareil et leur date.
    local: Option<(String, u64)>,
    dirty: bool,
    /// Réglages plus récents venus d'un autre appareil, à appliquer.
    incoming: Option<(String, u64)>,
    /// Dernière synchronisation réussie, ou message d'erreur.
    last_ok: Option<Instant>,
    error: Option<String>,
    started: bool,
}

#[derive(Default)]
pub struct AccountUi {
    offer: Option<Offer>,
    door: Option<Door>,
    pub(super) rescue: super::rescue::Desk,
    join_code: String,
    join: Option<mpsc::Receiver<Result<Bundle, String>>>,
    /// Compte récupéré, en attente de confirmation.
    found: Option<Bundle>,
    password: String,
    pub(super) message: Option<(String, bool)>,
    sync: Arc<Mutex<SyncShared>>,
    last_shared: String,
    checked: Option<Instant>,
    /// Un autre compte est installé, l'application va redémarrer : l'ancien ne
    /// touche plus aux réglages.
    pub(super) adopted: bool,
}

/// Côté du QR code à l'écran, au plus.
const QR_SIDE: f32 = 210.0;
/// Bord blanc autour du QR code, en carreaux : sans lui, il ne se lit pas.
const QR_EDGE: usize = 4;

/// Le QR code du lien d'appairage, un pixel par carreau.
pub(super) fn qr_image(link: &str) -> Option<egui::ColorImage> {
    let qr = qrcode::QrCode::new(link).ok()?;
    let (width, colors) = (qr.width(), qr.to_colors());
    let side = width + 2 * QR_EDGE;
    let mut image = egui::ColorImage::filled([side, side], egui::Color32::WHITE);
    for (i, _) in colors
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == qrcode::Color::Dark)
    {
        image[(QR_EDGE + i % width, QR_EDGE + i / width)] = egui::Color32::BLACK;
    }
    Some(image)
}

/// Noir sur blanc quel que soit le thème : c'est ce que lisent les téléphones.
pub(super) fn show_qr(ui: &mut egui::Ui, qr: &egui::TextureHandle) {
    // Un nombre entier de pixels par carreau, pour des bords nets.
    let (side, scale) = (qr.size()[0] as f32, ui.ctx().pixels_per_point());
    let size = (QR_SIDE * scale / side).floor().max(1.0) * side / scale;
    let image = egui::Image::new((qr.id(), egui::Vec2::splat(size)));
    ui.add(image.corner_radius(8.0))
        .on_hover_text(tr("QR code pour ton téléphone"));
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Le pseudo que porte un compte reçu.
fn name_in(settings: &str) -> String {
    let table = settings.parse::<toml::Table>().unwrap_or_default();
    let name = table.get("nickname").and_then(|n| n.as_str());
    name.unwrap_or_default().trim().chars().take(32).collect()
}

/// Exécute une tâche réseau hors de l'interface.
fn runtime() -> Option<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()
}

fn sync_thread(shared: Arc<Mutex<SyncShared>>, ctx: egui::Context) {
    let Some(rt) = runtime() else { return };
    let Ok(secret) = account::sync_secret(&net::config_dir()) else {
        return;
    };
    let mut last_cycle: Option<Instant> = None;
    let mut dirty_since: Option<Instant> = None;
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let (enabled, local, dirty) = {
            let s = shared.lock().unwrap();
            (s.enabled, s.local.clone(), s.dirty)
        };
        let Some((settings, updated)) = local.filter(|_| enabled) else {
            continue;
        };
        if dirty && dirty_since.is_none() {
            dirty_since = Some(Instant::now());
        }
        let due = last_cycle.is_none_or(|t| t.elapsed() > SYNC_EVERY)
            || dirty_since.is_some_and(|t| t.elapsed() > SYNC_DEBOUNCE);
        if !due {
            continue;
        }
        shared.lock().unwrap().dirty = false;
        dirty_since = None;
        last_cycle = Some(Instant::now());
        let result = rt.block_on(async {
            match account::pull_settings(&secret).await? {
                // Un autre appareil a des réglages plus récents.
                Some((remote, stamp)) if stamp > updated => Ok(Some((remote, stamp))),
                // Les nôtres sont plus récents (ou les premiers) : on publie.
                other => {
                    if other.is_none_or(|(_, stamp)| stamp < updated) {
                        account::push_settings(&secret, &settings, updated).await?;
                    }
                    Ok::<_, anyhow::Error>(None)
                }
            }
        });
        let mut s = shared.lock().unwrap();
        match result {
            Ok(incoming) => {
                if incoming.is_some() {
                    s.incoming = incoming;
                }
                s.last_ok = Some(Instant::now());
                s.error = None;
            }
            Err(e) => s.error = Some(format!("{e:#}")),
        }
        drop(s);
        ctx.request_repaint();
    }
}

impl App {
    pub(super) fn my_bundle(&mut self) -> Result<Bundle, String> {
        date_unsynced(&mut self.settings, now());
        Bundle::from_device(
            &net::config_dir(),
            self.settings.shared_toml(),
            self.settings.account_updated,
        )
        .map_err(|e| format!("{e:#}"))
    }

    /// À appeler régulièrement : suit les changements de réglages et
    /// applique ceux qui arrivent d'un autre appareil.
    pub(super) fn account_tick(&mut self, ctx: &egui::Context) {
        if !self.settings.sync_devices {
            return;
        }
        // Même fenêtre au repos, on repasse ici toutes les quelques secondes.
        ctx.request_repaint_after(Duration::from_secs(3));
        if self
            .account
            .checked
            .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.account.checked = Some(Instant::now());

        // Réglages venus d'un autre appareil.
        let incoming = self.account.sync.lock().unwrap().incoming.take();
        if let Some((text, stamp)) = incoming
            && stamp > self.settings.account_updated
            && let Some(teach) = self.settings.sync_shared(&text)
        {
            // Il lui manquait quelque chose : mes réglages repartent vers lui.
            self.settings.account_updated = if teach { now().max(stamp + 1) } else { stamp };
            self.settings.save();
            self.account.last_shared = self.settings.shared_toml();
            self.kept_elsewhere();
            super::theme::apply(ctx, &self.settings.theme);
            self.toast_to(
                tr("Réglages mis à jour depuis un autre de tes appareils"),
                false,
                Go::Settings(super::prefs::DEVICES),
            );
        }

        // Changement local : on le date et on le signale.
        let shared = self.settings.shared_toml();
        let changed = shared != self.account.last_shared;
        if changed && !self.account.last_shared.is_empty() {
            self.settings.account_updated = now();
            self.settings.save();
        }
        let mut s = self.account.sync.lock().unwrap();
        s.enabled = true;
        if changed || s.local.is_none() {
            s.local = Some((shared.clone(), self.settings.account_updated));
            s.dirty = true;
        }
        if !s.started {
            s.started = true;
            let (state, ctx) = (self.account.sync.clone(), ctx.clone());
            let _ = std::thread::Builder::new()
                .name("zog-compte".into())
                .spawn(move || sync_thread(state, ctx));
        }
        drop(s);
        self.account.last_shared = shared;
    }

    /// Mes réglages sont-ils à jour ? Sinon, en dater un de maintenant ferait
    /// passer les vieux pour plus récents que ceux de mes autres appareils.
    pub(super) fn in_step(&self) -> bool {
        let sync = self.account.sync.lock().unwrap();
        !self.settings.sync_devices || sync.last_ok.is_some() && sync.incoming.is_none()
    }

    /// De temps en temps, fenêtre sous les yeux : rappelle de sauvegarder un
    /// compte qui disparaîtrait avec ce PC.
    pub(super) fn backup_tick(&mut self, ctx: &egui::Context) {
        let busy = self.welcome.is_some() || self.calibrate.is_some() || self.trial.is_some();
        // Le registre sait peut-être que c'est déjà fait.
        let busy = busy || self.sparks_awaited();
        if busy || !remind(&self.settings, now()) || !ctx.input(|i| i.focused) {
            return;
        }
        self.settings.backup_told = now();
        self.settings.save();
        let text = if wiped_by_windows() {
            tr(
                "Ton compte n'est pas sauvegardé : si ton PC a un problème ou si tu désinstalles Zogmate, tu risques de tout perdre. Clique pour le sauvegarder.",
            )
        } else {
            tr(
                "Ton compte n'est pas sauvegardé : si ton PC a un problème, tu risques de tout perdre. Clique pour le sauvegarder.",
            )
        };
        self.toast_to(text, true, Go::Backup);
    }

    fn start_offer(&mut self) {
        let bundle = match self.my_bundle() {
            Ok(b) => b,
            Err(e) => {
                self.account.message = Some((e, true));
                return;
            }
        };
        let code = account::new_code();
        let state = Arc::new(Mutex::new(OfferState::Publishing));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (code, state, stop, ctx) =
                (code.clone(), state.clone(), stop.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let Some(rt) = runtime() else { return };
                let result = rt.block_on(account::offer(&code, &bundle));
                *state.lock().unwrap() = match result {
                    Ok(()) => OfferState::Ready,
                    Err(e) => OfferState::Failed(format!("{e:#}")),
                };
                ctx.request_repaint();
                // Le code reste valable jusqu'à la fermeture ou l'expiration,
                // puis le dépôt est remplacé par du vide.
                let started = Instant::now();
                let mut looked = Instant::now();
                while !stop.load(Ordering::Relaxed) && started.elapsed() < OFFER_TIME {
                    std::thread::sleep(Duration::from_millis(300));
                    let ready = *state.lock().unwrap() == OfferState::Ready;
                    if !ready || looked.elapsed() < CLAIM_EVERY {
                        continue;
                    }
                    if rt.block_on(account::claimed(&code)).unwrap_or(false) {
                        *state.lock().unwrap() = OfferState::Used;
                        ctx.request_repaint();
                        return;
                    }
                    looked = Instant::now();
                }
                let _ = rt.block_on(account::withdraw(&code));
            });
        }
        let qr = qr_image(&account::pair_link(&code))
            .map(|i| (self.ctx).load_texture("appairage", i, egui::TextureOptions::NEAREST));
        self.account.offer = Some(Offer {
            code,
            qr,
            started: Instant::now(),
            state,
            stop,
        });
        // Les deux appareils resteront synchronisés.
        if !self.settings.sync_devices {
            self.settings.sync_devices = true;
            self.settings.save();
        }
    }

    /// Montre un QR code, et attend le compte qu'enverra le téléphone.
    fn open_door(&mut self) {
        self.account.message = None;
        let door = match scan::Door::new() {
            Ok(d) => d,
            Err(e) => {
                self.account.message = Some((format!("{e:#}"), true));
                return;
            }
        };
        let qr = qr_image(&door.link())
            .map(|i| (self.ctx).load_texture("connexion", i, egui::TextureOptions::NEAREST));
        let state = Arc::new(Mutex::new(DoorState::Waiting));
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (state, stop, ctx) = (state.clone(), stop.clone(), self.ctx.clone());
            std::thread::spawn(move || {
                let result = match runtime() {
                    Some(rt) => rt
                        .block_on(
                            door.wait(scan::SHOWN + scan::GRACE, || stop.load(Ordering::Relaxed)),
                        )
                        .map_err(|e| format!("{e:#}")),
                    None => Err(tr("démarrage impossible").to_string()),
                };
                *state.lock().unwrap() = match result {
                    Ok(Some(bundle)) => DoorState::Came(Box::new(bundle)),
                    Ok(None) => DoorState::Over,
                    Err(e) => DoorState::Failed(e),
                };
                ctx.request_repaint();
            });
        }
        self.account.door = Some(Door {
            qr,
            started: Instant::now(),
            state,
            stop,
        });
    }

    /// Le QR code à scanner avec le téléphone, et ce qu'il devient.
    fn ui_door(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let dim = |text: &str| RichText::new(text).color(p.dim).size(13.0);
        let Some(door) = &self.account.door else {
            if Btn::main(tr("Afficher un QR code")).small().show(ui) {
                self.open_door();
            }
            return;
        };
        let left = scan::SHOWN.saturating_sub(door.started.elapsed());
        let mut again = false;
        let state = door.state.lock().unwrap();
        match &*state {
            DoorState::Failed(e) => {
                let text = tf!("Connexion impossible : {}", super::i18n::te(e));
                ui.label(RichText::new(text).color(p.red));
                again = Btn::main(tr("Afficher un nouveau QR code"))
                    .small()
                    .show(ui);
            }
            DoorState::Waiting if !left.is_zero() => {
                if let Some(qr) = &door.qr {
                    show_qr(ui, qr);
                }
                ui.label(tr(
                    "Sur ton téléphone, ouvre Zogmate, Toi, Mes appareils, puis Connecter un PC.",
                ));
                ui.label(dim(&tf!(
                    "Valable encore {} min {} s. Ton téléphone te demandera ton accord.",
                    left.as_secs() / 60,
                    format!("{:02}", left.as_secs() % 60)
                )));
                ui.ctx().request_repaint_after(Duration::from_secs(1));
            }
            _ => {
                ui.label(dim(tr("Ce QR code a expiré.")));
                again = Btn::main(tr("Afficher un nouveau QR code"))
                    .small()
                    .show(ui);
            }
        }
        drop(state);
        if again {
            self.open_door();
        }
    }

    /// Ce que le téléphone ou l'autre ordinateur a envoyé entre-temps.
    fn receive_account(&mut self) {
        if let Some(door) = &self.account.door {
            let mut state = door.state.lock().unwrap();
            if let DoorState::Came(_) = &*state
                && let DoorState::Came(bundle) = std::mem::replace(&mut *state, DoorState::Over)
            {
                drop(state);
                self.account.door = None;
                self.account.found = Some(*bundle);
                self.account.message = None;
            }
        }
        if let Some(rx) = &self.account.join
            && let Ok(result) = rx.try_recv()
        {
            self.account.join = None;
            match result {
                Ok(bundle) => {
                    self.account.door = None;
                    self.account.found = Some(bundle);
                    self.account.message = None;
                }
                Err(e) => self.account.message = Some((e, true)),
            }
        }
    }

    /// Au premier lancement : reprendre le compte qu'on a déjà ailleurs. Vrai
    /// pour revenir en arrière.
    pub(super) fn ui_welcome_account(&mut self, ui: &mut egui::Ui, first: bool) -> bool {
        if first && self.account.door.is_none() && self.account.found.is_none() {
            self.open_door();
        }
        self.receive_account();
        let hint = if self.account.found.is_some() {
            ""
        } else {
            tr("Scanne ce QR code avec l'application Zogmate de ton téléphone.")
        };
        form::subject(ui, tr("Retrouve ton compte"), hint, false);
        if let Some((text, error)) = &self.account.message {
            let ink = if *error { pal().red } else { pal().green };
            ui.label(RichText::new(super::i18n::td(text)).color(ink));
        }
        self.ui_recover(ui);
        let back = form::ending(ui, |ui| Btn::quiet(tr("Retour")).show(ui));
        if back {
            self.forget_recovery();
        }
        back
    }

    fn forget_recovery(&mut self) {
        self.account.door = None;
        self.account.join = None;
        self.account.found = None;
        self.account.message = None;
    }

    /// Adopte le compte reçu, puis relance l'application.
    fn adopt(&mut self, bundle: Bundle, ctx: &egui::Context) {
        if let Err(e) = bundle.install_identity(&net::config_dir()) {
            self.account.message = Some((format!("{e:#}"), true));
            return;
        }
        if !self.settings.apply_shared(&bundle.settings) {
            self.account.message = Some((
                tr("Identité installée, mais les réglages du compte sont illisibles.").into(),
                true,
            ));
        }
        // Ces quêtes-là étaient celles de l'ancien compte.
        self.settings.sparks_deeds.clear();
        self.settings.account_updated = bundle.updated;
        self.settings.sync_devices = true;
        // Repris dès le premier lancement : ce n'en est plus un, même sans ami ni
        // serveur. Le micro se règle dans les réglages.
        let invited = self.welcome.as_ref().is_some_and(|w| w.invited());
        self.settings.mic_checked |= self.welcome.is_some();
        self.settings.save();
        self.account.adopted = true;
        // L'identité est lue au démarrage : on relance pour repartir proprement,
        // vers le serveur de l'invitation s'il y en avait une.
        if let Ok(exe) = std::env::current_exe() {
            let mut again = std::process::Command::new(exe);
            if invited {
                again.arg(format!("zogmate://{}", self.form_server.trim()));
            }
            let _ = again.spawn();
        }
        self.close_now(ctx);
    }

    /// Va chercher un compte sans bloquer la fenêtre.
    fn join(&mut self, find: impl FnOnce() -> Result<Bundle, String> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(find());
            ctx.request_repaint();
        });
        self.account.join = Some(rx);
        self.account.message = None;
    }

    /// Le compte à reprendre ici : par le téléphone, par un code, ou celui qui
    /// vient d'arriver et attend un oui.
    fn ui_recover(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let dim = |text: &str| RichText::new(text).color(p.dim).size(13.0);
        let tag = zogmate_proto::tag_of(&self.my_identity);
        let mut adopt = None;
        let mut forget = false;
        if let Some(found) = &self.account.found {
            let theirs = zogmate_proto::tag_of(&found.identity());
            if found.identity() == self.my_identity {
                ui.label(RichText::new(tr("Cet appareil utilise déjà ce compte.")).color(p.green));
                if Btn::plain(tr("Fermer")).small().show(ui) {
                    forget = true;
                }
            } else {
                let name = name_in(&found.settings);
                if !name.is_empty() {
                    ui.label(bold(format!("{name}#{theirs}"), 18.0));
                }
                ui.label(tf!(
                    "Compte trouvé : #{}. Cet appareil prendra son identité, ses favoris, \
                     ses amis et ses préférences.",
                    theirs
                ));
                ui.label(dim(tr(
                    "Vérifie que c'est bien ton compte avant de continuer.",
                )));
                // Au premier lancement, il n'y a encore rien à remplacer.
                if self.welcome.is_none() {
                    ui.label(dim(&tf!(
                        "L'identité actuelle de cet appareil (#{}) sera remplacée ; une copie \
                     est conservée dans le dossier de Zogmate. L'application redémarre ensuite.",
                        tag
                    )));
                }
                ui.horizontal(|ui| {
                    if Btn::main(tr("Utiliser ce compte")).small().show(ui) {
                        adopt = Some(found.clone());
                    }
                    if Btn::plain(tr("Annuler")).small().show(ui) {
                        forget = true;
                    }
                });
            }
        } else {
            self.ui_door(ui);
            ui.add_space(8.0);
            ui.label(dim(tr(
                "Ton compte est sur un autre ordinateur ? Saisis le code qu'il affiche. Tu as \
                 perdu tes appareils ? Saisis ton code de secours, ou ouvre son image.",
            )));
            // À la suite dans les réglages, l'un sous l'autre dans une carte étroite.
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.account.join_code)
                        .hint_text("XXXXX-XXXXX-XXXXX-XXXXX")
                        .font(egui::TextStyle::Monospace)
                        .char_limit(64)
                        .margin(egui::vec2(12.0, 9.0))
                        .desired_width(250.0),
                );
                let ready = account::normalize_code(&self.account.join_code).is_some()
                    || rescue::normalize_code(&self.account.join_code).is_some();
                if self.account.join.is_some() {
                    ui.spinner();
                } else if Btn::plain(tr("Récupérer mon compte"))
                    .small()
                    .enabled(ready)
                    .show(ui)
                {
                    let code = self.account.join_code.clone();
                    self.join(move || {
                        if let Some(code) = rescue::normalize_code(&code) {
                            return super::rescue::fetch(&code);
                        }
                        match runtime() {
                            Some(rt) => rt
                                .block_on(account::claim(&code))
                                .map_err(|e| format!("{e:#}")),
                            None => Err(tr("démarrage impossible").to_string()),
                        }
                    });
                }
                if self.account.join.is_none()
                    && Btn::quiet(tr("Ouvrir l'image du code")).small().show(ui)
                    && let Some(path) = rfd::FileDialog::new()
                        .set_title(tr("Ouvrir l'image du code"))
                        .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "bmp"])
                        .pick_file()
                {
                    self.join(move || super::rescue::fetch_from(&path));
                }
            });
        }
        if forget {
            self.account.found = None;
        }
        if let Some(bundle) = adopt {
            self.adopt(bundle, ui.ctx());
        }
    }

    pub(super) fn ui_account(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let dim = |text: &str| RichText::new(text).color(p.dim).size(13.0);
        self.receive_account();
        let tag = zogmate_proto::tag_of(&self.my_identity);
        ui.label(bold(format!("{}#{tag}", self.settings.nickname), 15.0));
        ui.label(dim(tr(
            "Ton compte vit sur tes appareils, pas sur un serveur : c'est ton identité (d'où \
             viennent ton tag, tes rôles et tes amis), tes favoris et tes préférences. Appaire \
             un autre appareil pour l'y retrouver à l'identique.",
        )));
        if let Some((text, error)) = &self.account.message {
            ui.label(RichText::new(text).color(if *error { p.red } else { p.green }));
        }

        // ---- Ajouter un appareil (depuis celui-ci) ----
        ui.add_space(20.0);
        finder::title(ui, tr("Ajouter un appareil"));
        ui.label(bold(tr("Ajouter un appareil"), 16.0));
        let mut close_offer = false;
        match &self.account.offer {
            None => {
                ui.label(dim(tr(
                    "Zogmate affiche un QR code à scanner avec ton téléphone, et un code à \
                     taper sur un autre ordinateur.",
                )));
                if Btn::main(tr("Créer un code d'appairage")).small().show(ui) {
                    self.start_offer();
                }
            }
            Some(offer) => {
                let state = offer.state.lock().unwrap().clone();
                let left = OFFER_TIME.saturating_sub(offer.started.elapsed());
                match state {
                    OfferState::Failed(e) => {
                        ui.label(
                            RichText::new(tf!("Appairage impossible : {}", super::i18n::te(e)))
                                .color(p.red),
                        );
                        ui.label(dim(tr(
                            "Sans accès à l'annuaire, utilise un fichier de compte (plus bas).",
                        )));
                    }
                    OfferState::Used => {
                        ui.label(
                            RichText::new(tr(
                                "Ton compte est arrivé sur l'autre appareil. Ce code ne marche \
                                 plus.",
                            ))
                            .color(p.green),
                        );
                    }
                    OfferState::Ready if left.is_zero() => {
                        ui.label(RichText::new(tr("Ce code a expiré.")).color(p.dim));
                    }
                    // Le code s'affiche tout de suite : le dépôt se termine
                    // pendant qu'on le recopie sur l'autre appareil.
                    OfferState::Publishing | OfferState::Ready => {
                        ui.add_space(6.0);
                        if let Some(qr) = &offer.qr {
                            ui.label(bold(tr("Sur ton téléphone"), 14.0));
                            ui.label(dim(tr("Scanne ce QR code avec l'appareil photo.")));
                            show_qr(ui, qr);
                            ui.add_space(10.0);
                        }
                        ui.label(bold(tr("Sur un autre ordinateur"), 14.0));
                        ui.label(dim(tr(
                            "Ouvre Réglages, Mes appareils, puis tape ce code. Il marche aussi \
                             sur un téléphone.",
                        )));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(&offer.code)
                                    .monospace()
                                    .size(22.0)
                                    .color(p.strong),
                            );
                            if Btn::plain(tr("Copier")).small().copies().show(ui) {
                                ui.ctx().copy_text(offer.code.clone());
                            }
                        });
                        if state == OfferState::Publishing {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr(
                                    "Envoi du compte en cours : tu peux déjà scanner ou recopier.",
                                ));
                            });
                        }
                        ui.label(dim(&tf!(
                            "Valables encore {} min {} s, pour un seul appairage. Ne montre ni le \
                             QR code ni le code : ils donnent accès à ton compte.",
                            left.as_secs() / 60,
                            format!("{:02}", left.as_secs() % 60)
                        )));
                        ui.ctx().request_repaint_after(Duration::from_secs(1));
                    }
                }
                if Btn::plain(tr("Terminer")).small().show(ui) {
                    close_offer = true;
                }
            }
        }
        if close_offer {
            self.account.offer = None;
        }

        // ---- Retrouver mon compte (sur ce nouvel appareil) ----
        ui.add_space(20.0);
        finder::title(ui, tr("Retrouver mon compte sur cet appareil"));
        ui.label(bold(tr("Retrouver mon compte sur cet appareil"), 16.0));
        self.ui_recover(ui);

        // ---- Code de secours ----
        ui.add_space(20.0);
        if !self.settings.backed_up {
            ui.label(
                RichText::new(tr(
                    "Pas encore sauvegardé. Si ton PC tombe en panne, personne ne peut te \
                     rendre ton tag, tes rôles, tes amis et tes Sparks.",
                ))
                .color(p.red),
            );
        }
        if !self.settings.backed_up && wiped_by_windows() {
            ui.label(
                RichText::new(tr(
                    "Si tu désinstalles Zogmate, Windows efface ton compte sans prévenir. \
                     Sauvegarde-le avant.",
                ))
                .color(p.red),
            );
        }
        self.ui_rescue(ui);

        // ---- Fichier de compte ----
        ui.add_space(20.0);
        finder::title(ui, tr("Fichier de compte"));
        ui.label(bold(tr("Fichier de compte"), 16.0));
        ui.label(dim(tr(
            "Une sauvegarde de ton compte dans un fichier protégé par un mot de passe : pour un \
             appareil sans accès à l'annuaire, ou pour ne jamais perdre ton identité.",
        )));
        ui.horizontal(|ui| {
            ui.label(tr("Mot de passe"));
            let hint = tr("8 caractères au moins");
            form::secret(ui, &mut self.account.password, hint, 200.0);
        });
        let strong = self.account.password.chars().count() >= 8;
        ui.horizontal(|ui| {
            if Btn::plain(tr("Exporter mon compte"))
                .small()
                .enabled(strong)
                .show(ui)
                && let Some(path) = rfd::FileDialog::new()
                    .set_file_name("mon-compte.zogmate")
                    .save_file()
            {
                // Relu depuis ce fichier, le compte se sait sauvegardé.
                let before = std::mem::replace(&mut self.settings.backed_up, true);
                let result = self.my_bundle().and_then(|b| {
                    account::export_file(&path, &self.account.password, &b)
                        .map_err(|e| format!("{e:#}"))
                });
                match result {
                    Ok(()) => self.settings.save(),
                    Err(_) => self.settings.backed_up = before,
                }
                self.account.message = Some(match result {
                    Ok(()) => (
                        tr("Compte exporté. Garde ce fichier et son mot de passe en lieu sûr.")
                            .into(),
                        false,
                    ),
                    Err(e) => (e, true),
                });
            }
            if Btn::plain(tr("Importer un fichier de compte"))
                .small()
                .enabled(!self.account.password.is_empty())
                .show(ui)
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter(tr("Compte Zogmate"), &["zogmate"])
                    .pick_file()
            {
                match account::import_file(&path, &self.account.password) {
                    Ok(bundle) => {
                        self.account.found = Some(bundle);
                        self.account.message = None;
                    }
                    Err(e) => self.account.message = Some((format!("{e:#}"), true)),
                }
            }
        });

        // ---- Synchronisation ----
        ui.add_space(12.0);
        let mut sync = self.settings.sync_devices;
        let changed = form::group(ui, tr("Synchronisation"), |ui| {
            let label = tr("Garder mes appareils synchronisés");
            let hint = tr(
                "Favoris, amis et préférences suivent d'un appareil à l'autre. Les réglages \
                 propres à chaque appareil (micro, haut-parleurs, touche pour parler) restent \
                 séparés.",
            );
            form::toggle(ui, &mut sync, label, hint)
        });
        if changed {
            self.settings.sync_devices = sync;
            self.settings.save();
            self.account.sync.lock().unwrap().enabled = sync;
        }
        if sync {
            let s = self.account.sync.lock().unwrap();
            let status = match (&s.error, s.last_ok) {
                (Some(e), _) => tf!("Synchronisation en attente : {}", super::i18n::te(e)),
                (None, Some(t)) => match t.elapsed().as_secs() {
                    0..=59 => tr("Synchronisé à l'instant.").to_string(),
                    secs => tf!("Synchronisé il y a {} min.", secs / 60),
                },
                (None, None) => tr("Première synchronisation en cours…").to_string(),
            };
            drop(s);
            ui.label(dim(&status));
            ui.label(dim(tr(
                "Les réglages voyagent chiffrés avec la clé de ton compte, par l'annuaire \
                 décentralisé : aucun serveur ne peut les lire. Un appareil éteint se met à \
                 jour à son prochain lancement, si un autre a été allumé dans les deux heures.",
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_shows_its_name() {
        assert_eq!(name_in("nickname = \" Léa \"\nvolume = 1.0\n"), "Léa");
        assert_eq!(name_in("volume = 1.0"), "");
        assert_eq!(name_in("pas du toml"), "");
    }

    #[test]
    fn the_qr_code_has_its_white_edge() {
        let image = qr_image(&account::pair_link(&account::new_code())).unwrap();
        let [w, h] = image.size;
        assert_eq!(w, h);
        // Le coin du premier repère est noir, tout le bord est blanc.
        assert_eq!(image[(QR_EDGE, QR_EDGE)], egui::Color32::BLACK);
        for i in 0..w {
            for e in 0..QR_EDGE {
                for at in [(i, e), (e, i), (i, h - 1 - e), (w - 1 - e, i)] {
                    assert_eq!(image[at], egui::Color32::WHITE);
                }
            }
        }
    }

    #[test]
    fn an_unsynced_account_leaves_with_todays_date() {
        let mut s = Settings::default();
        date_unsynced(&mut s, 500);
        assert_eq!(s.account_updated, 500);
        // Synchronisé, chaque changement a déjà la sienne.
        s.sync_devices = true;
        date_unsynced(&mut s, 900);
        assert_eq!(s.account_updated, 500);
    }

    #[test]
    fn reminds_only_who_has_something_to_lose() {
        let day = 24 * 3600;
        let mut s = Settings::default();
        assert!(!remind(&s, 100 * day));
        s.servers = toml::from_str::<Settings>("[[servers]]\naddress = \"Copains#0123456789\"")
            .unwrap()
            .servers;
        assert!(remind(&s, 100 * day));
        s.backup_told = 100 * day;
        assert!(!remind(&s, 106 * day));
        assert!(remind(&s, 107 * day));
        // Une horloge qui recule ne le répète pas.
        assert!(!remind(&s, 99 * day));
        s.backed_up = true;
        assert!(!remind(&s, 200 * day));
    }
}

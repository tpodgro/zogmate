//! Premier lancement, invitation et fermeture : les moments où l'on ne sait
//! pas encore quoi faire, ou ce qu'on s'apprête à couper.

use super::form::{Btn, Done};
use super::host::{HostRun, HostState, Kind};
use super::i18n::tr;
use super::icons;
use super::plain;
use super::theme::{self, bold, pal};
use super::{App, Page, form};
use eframe::egui::{self, RichText};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::access::{self, Access as Granted, What};
use zogmate_client::net;

/// Où l'on télécharge Zogmate.
const SITE: &str = "https://zogmate.com/";

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Name,
    /// Reprendre le compte qu'on a déjà sur son téléphone ou un autre PC.
    Account,
    Way,
    /// Coller l'adresse d'un serveur. Un message d'invitation entier convient
    /// aussi.
    Paste,
    /// Nommer son serveur, choisir ses canaux.
    Create,
    Mic,
    /// Le serveur s'allume.
    Light,
}

/// Ce que la personne est venue faire.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Elle regarde d'abord.
    Look,
    Join,
    Host,
    /// Elle vient pour quelqu'un, sans serveur.
    Friend,
}

/// Le premier lancement, ou la création d'un serveur plus tard.
pub(super) struct Welcome {
    step: Step,
    way: Way,
    /// Ouvert par un lien d'invitation : on sait déjà où aller.
    invited: bool,
    shown: bool,
    /// L'adresse en cours de frappe, et depuis quand elle n'a pas bougé.
    typed: (String, Instant),
    check: Option<Check>,
    /// « Continuer » attend la réponse du serveur.
    waiting: bool,
    /// Ouvert depuis l'application, pour créer un serveur.
    later: bool,
    kind: Kind,
    /// Un serveur hébergé par Zogmate, et non sur ce PC.
    hosted: bool,
    /// Venu pour lui seul : le choix du PC n'est pas proposé.
    offer: bool,
}

/// Le serveur de l'invitation répond-il ? Demandé avant de régler le micro,
/// pour ne pas découvrir à la fin qu'elle ne mène nulle part.
pub(super) struct Check {
    address: String,
    answer: Arc<Mutex<Option<Result<(), String>>>>,
}

/// Où en est cette vérification.
#[derive(Clone, PartialEq)]
pub(super) enum Checked {
    No,
    Running,
    Online,
    Failed(plain::Problem),
}

impl Check {
    pub fn start(address: &str, ctx: &egui::Context) -> Self {
        let answer = Arc::new(Mutex::new(None));
        // Un favori enregistré avec « http:// » devant désigne bien ce serveur.
        let server = zogmate_proto::address_in_link(address).unwrap_or_else(|| address.into());
        let (out, ctx) = (answer.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(net::probe(&server, &net::config_dir())))
                .map_err(|e| format!("{e:#}"));
            if let Err(e) = &result {
                tracing::info!("vérification d'un serveur : {e}");
            }
            if let Ok(mut o) = out.lock() {
                *o = Some(result);
            }
            ctx.request_repaint();
        });
        Self {
            address: address.into(),
            answer,
        }
    }

    pub fn state(&self) -> Checked {
        match self.answer.lock().ok().and_then(|a| a.clone()) {
            None => Checked::Running,
            Some(Ok(())) => Checked::Online,
            Some(Err(raw)) => Checked::Failed(plain::connection(&raw, &self.address)),
        }
    }
}

/// L'adresse à rejoindre dans ce qui a été collé : une invitation, ou un lien
/// vers un message.
fn target(pasted: &str) -> String {
    match zogmate_proto::find_message_links(pasted.trim())
        .into_iter()
        .next()
    {
        Some(link) => plain::find_address(&link.address),
        None => plain::find_address(pasted),
    }
}

impl Welcome {
    pub fn new(invited: bool) -> Self {
        Self {
            step: Step::Name,
            way: if invited { Way::Join } else { Way::Look },
            invited,
            shown: false,
            typed: (String::new(), Instant::now()),
            check: None,
            waiting: false,
            later: false,
            kind: Kind::default(),
            hosted: false,
            offer: false,
        }
    }

    /// Ouvert par un lien d'invitation ?
    pub fn invited(&self) -> bool {
        self.invited
    }

    /// Vient-on pour appeler quelqu'un, sans entrer dans un lobby ?
    pub fn for_a_friend(&self) -> bool {
        self.way == Way::Friend
    }

    /// Créer un serveur, une fois l'application installée.
    pub fn host() -> Self {
        Self {
            step: Step::Create,
            way: Way::Host,
            later: true,
            ..Self::new(false)
        }
    }

    /// Demander un serveur à Zogmate, depuis la page de celui de ce PC.
    pub fn offer() -> Self {
        Self {
            offer: true,
            ..Self::host()
        }
    }

    /// Rejoindre un serveur, depuis l'accueil.
    pub fn paste() -> Self {
        Self {
            step: Step::Paste,
            way: Way::Join,
            later: true,
            ..Self::new(false)
        }
    }
}

impl Welcome {
    /// Où en est la vérification de `address`. Une adresse entière se vérifie
    /// seule, dès qu'on a fini de la coller ou de l'écrire.
    fn check(&mut self, address: &str, ctx: &egui::Context) -> Checked {
        let joining = self.invited || (self.step == Step::Paste);
        if !joining || matches!(self.step, Step::Mic | Step::Light) {
            return Checked::No;
        }
        if self.typed.0 != address {
            self.typed = (address.into(), Instant::now());
        }
        if self.check.as_ref().is_some_and(|c| c.address != address) {
            self.check = None;
            self.waiting = false;
        }
        if self.check.is_none() && plain::complete(address) {
            let pause = Duration::from_millis(600);
            let quiet = self.typed.1.elapsed();
            if quiet >= pause {
                self.check = Some(Check::start(address, ctx));
            } else {
                ctx.request_repaint_after(pause - quiet);
            }
        }
        let state = self.check.as_ref().map_or(Checked::No, Check::state);
        if matches!(state, Checked::Failed(_)) {
            self.waiting = false;
        }
        state
    }
}

/// Mon serveur est-il ouvert aux gens qui viennent d'Internet ?
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Access {
    /// Oui, ou ce n'est pas mon serveur.
    Open,
    /// On cherche encore.
    Unknown,
    /// L'opérateur partage l'adresse entre plusieurs abonnés.
    Shared,
    /// Le port n'a pas été ouvert sur la box.
    Closed,
    /// Le pare-feu de Windows refuse ceux qui viennent.
    Firewall,
}

impl Access {
    fn of(reach: &zogmate_server::host::Reach) -> Self {
        if reach.shared_address {
            Self::Shared
        } else if reach.reachable() {
            Self::Open
        } else {
            Self::Closed
        }
    }

    /// Un refus du pare-feu passe avant ce que fait la box : rien n'entre.
    fn through(self, blocked: bool) -> Self {
        if blocked { Self::Firewall } else { self }
    }

    /// Ce qu'il faut savoir avant d'envoyer l'invitation.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::Open | Self::Unknown => None,
            Self::Shared => Some(tr(
                "Tes amis ne peuvent pas entrer depuis Internet : ton opérateur partage ton adresse entre plusieurs abonnés. Seules les personnes sur ton réseau peuvent venir.",
            )),
            Self::Closed => Some(tr(
                "Ta box n'a pas ouvert l'accès à ton serveur : tes amis risquent de ne pas pouvoir entrer.",
            )),
            Self::Firewall => Some(tr(
                "Le pare-feu de Windows bloque ton serveur : tes amis ne peuvent pas entrer.",
            )),
        }
    }
}

/// Message prêt à coller pour inviter quelqu'un.
pub(super) fn invitation_text(server: &str, address: &str, password: bool) -> String {
    let mut text = tf!(
        "Rejoins-moi sur le nouveau vocal Zogmate, dans « {} » !",
        server
    );
    text.push('\n');
    text.push_str(&tf!(
        "Si tu ne l'as pas encore, télécharge-le ici : {}",
        SITE
    ));
    text.push('\n');
    // Écrit en lien, un alias court se retrouve au milieu du texte.
    let alias = zogmate_proto::alias::clean(address).map(|a| format!("zogmate://{a}"));
    let address = alias.as_deref().unwrap_or(address);
    text.push_str(&tf!("IP du serveur : {}", address));
    if password {
        text.push('\n');
        text.push_str(tr("Il faut aussi un mot de passe : demande-le-moi."));
    }
    text
}

/// Ce qu'il faut donner pour rejoindre un serveur hébergé ici : son alias, son
/// nom public, ou à défaut son adresse Internet.
pub(super) fn run_address(run: &HostRun) -> Option<String> {
    let name = run.server.alias().open().or_else(|| run.share_name());
    name.or_else(|| {
        let reach = run.reach.lock().ok()?.clone()?;
        reach.share_ip.map(|ip| {
            if run.port == zogmate_proto::DEFAULT_PORT {
                ip.to_string()
            } else {
                format!("{ip}:{}", run.port)
            }
        })
    })
}

impl App {
    // -----------------------------------------------------------------------
    // Premier lancement
    // -----------------------------------------------------------------------

    pub(super) fn ui_welcome(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.welcome else {
            self.wordmark = None;
            return;
        };
        let first = !std::mem::replace(&mut w.shown, true);
        let (step, way, invited, later) = (w.step, w.way, w.invited, w.later);
        let address = target(&self.form_server);
        let checked = w.check(&address, ctx);
        let waiting = w.waiting;
        // Avancer vers le micro : tout de suite, ou une fois le serveur vu.
        let (mut next, mut anyway) = (false, false);
        let mut go: Option<Step> = None;
        let mut pick: Option<Way> = None;
        let mut end = false;
        let mut leave = false;
        let mut mic = None;
        let dark = pal().dark;
        if self.wordmark.as_ref().is_none_or(|(d, _)| *d != dark) {
            let bytes: &[u8] = if dark {
                include_bytes!("../../../../assets/zogmate-logo-sombre.png")
            } else {
                include_bytes!("../../../../assets/zogmate-logo.png")
            };
            self.wordmark = Some((dark, super::drawing(ctx, "wordmark", bytes)));
        }
        let Some((_, mark)) = self.wordmark.clone() else {
            return;
        };
        let failed = matches!(checked, Checked::Failed(_));
        // Après l'invitation : le micro, sauf quand il est déjà réglé.
        form::alone(ctx, &mark, |ui| match step {
            Step::Name => {
                if invited {
                    self.ui_seen(ui, &address, &checked);
                }
                form::subject(
                    ui,
                    tr("Comment on t'appelle ?"),
                    tr("Tes amis verront ce nom. Pas de compte à créer."),
                    false,
                );
                let edit = egui::TextEdit::singleline(&mut self.settings.nickname).char_limit(32);
                let r = form::field(ui, tr("Ton pseudo"), "", edit);
                if first {
                    r.request_focus();
                }
                let mut ok = !self.settings.nickname.trim().is_empty();
                let mut enter = pressed(ui, &r);
                if super::sparks::live() && !self.settings.sparks_off {
                    let (good, sent) = self.ui_sponsor_code(ui);
                    ok &= good;
                    enter |= sent;
                }
                let label = if failed {
                    tr("Réessayer")
                } else {
                    tr("Continuer")
                };
                let on = ok && !waiting;
                if (Btn::main(label).big().wide().enabled(on).show(ui) || enter) && ok {
                    if invited {
                        next = true;
                    } else {
                        go = Some(Step::Way);
                    }
                }
                if invited && failed {
                    anyway = Btn::quiet(tr("Continuer quand même")).enabled(ok).show(ui);
                }
                if Btn::quiet(tr("J'ai déjà Zogmate")).wide().show(ui) {
                    go = Some(Step::Account);
                }
            }
            Step::Account => {
                if self.ui_welcome_account(ui, first) {
                    go = Some(Step::Name);
                }
            }
            Step::Way => {
                let nick = self.settings.nickname.trim().to_string();
                form::subject(
                    ui,
                    tr("Que veux-tu faire ?"),
                    &tf!("Bonjour {}.", nick),
                    false,
                );
                if form::choice(
                    ui,
                    icons::PERSON_ADD,
                    tr("Rejoindre un serveur"),
                    tr("Colle l'adresse du serveur."),
                    None,
                ) {
                    pick = Some(Way::Join);
                    go = Some(Step::Paste);
                }
                if form::choice(
                    ui,
                    icons::FIRE,
                    tr("Je crée mon serveur"),
                    tr("Il tourne sur ton PC, tant que Zogmate est ouvert."),
                    None,
                ) {
                    pick = Some(Way::Host);
                    go = Some(Step::Create);
                }
                if form::choice(
                    ui,
                    icons::CALL,
                    tr("J'appelle un ami"),
                    tr("Échangez vos codes amis et parlez-vous, sans serveur."),
                    None,
                ) {
                    pick = Some(Way::Friend);
                    go = Some(Step::Mic);
                }
                form::ending(ui, |ui| {
                    if Btn::quiet(tr("Essayer le lobby")).show(ui) {
                        pick = Some(Way::Look);
                        end = true;
                    }
                    if Btn::quiet(tr("Retour")).show(ui) {
                        go = Some(Step::Name);
                    }
                });
            }
            Step::Paste => {
                form::subject(
                    ui,
                    tr("Rejoindre un serveur"),
                    tr("Colle l'adresse que ton ami t'a donnée."),
                    false,
                );
                let broken = plain::broken_code(&address);
                let error = if broken {
                    tr("Il manque la fin de l'adresse. Copie-la en entier.")
                } else {
                    ""
                };
                let edit = egui::TextEdit::singleline(&mut self.form_server)
                    .char_limit(400)
                    .hint_text("MonServeur#K7QF2M9XTB");
                let r = form::field(ui, tr("Adresse du serveur"), error, edit);
                if first {
                    r.request_focus();
                }
                if checked != Checked::No {
                    self.ui_seen(ui, &address, &checked);
                }
                let ok = !address.is_empty() && !broken;
                next = pressed(ui, &r) && ok;
                let label = if failed {
                    tr("Réessayer")
                } else {
                    tr("Continuer")
                };
                form::ending(ui, |ui| {
                    next |= Btn::main(label).enabled(ok && !waiting).show(ui);
                    if failed && ok {
                        anyway = Btn::plain(tr("Continuer quand même")).show(ui);
                    }
                    if Btn::quiet(tr("Retour")).show(ui) {
                        go = Some(Step::Way);
                    }
                });
            }
            Step::Create => self.ui_create(ui, first, &mut go),
            Step::Mic => mic = self.ui_mic_test(ui),
            Step::Light => leave = self.ui_light(ui),
        });
        if later && ctx.input(|i| i.key_pressed(egui::Key::Escape)) && step != Step::Light {
            go = Some(Step::Way);
        }
        // Depuis l'application, « Retour » y ramène.
        if later && go == Some(Step::Way) {
            self.welcome = None;
            return;
        }
        if let Some(out) = mic {
            self.calibration_done(ctx, out);
        }
        // Le test s'est fini ici, ou dans les réglages à la main.
        if step == Step::Mic && self.calibrate.is_none() {
            if way == Way::Host {
                go = Some(Step::Light);
            } else {
                end = true;
            }
        }
        if let Some(w) = &mut self.welcome {
            if let Some(way) = pick {
                w.way = way;
                // L'adresse proposée d'avance n'est pas une invitation.
                if way == Way::Join && !w.invited && self.settings.servers.is_empty() {
                    self.form_server.clear();
                }
            }
            if next && !waiting {
                w.waiting = true;
                if matches!(checked, Checked::No | Checked::Failed(_)) {
                    w.check = Some(Check::start(&address, ctx));
                }
            }
            if anyway || (w.waiting && checked == Checked::Online) {
                go = Some(Step::Mic);
            }
            if let Some(step) = go {
                w.waiting = false;
                w.step = step;
                w.shown = false;
            }
        }
        if go == Some(Step::Mic) && self.calibrate.is_none() {
            self.settings.nickname = self.settings.nickname.trim().to_string();
            self.settings.save();
            if later {
                // Le micro est réglé depuis longtemps.
                if way == Way::Host {
                    go = Some(Step::Light);
                    if let Some(w) = &mut self.welcome {
                        w.step = Step::Light;
                    }
                } else {
                    end = true;
                }
            } else {
                self.open_calibration(true);
            }
        }
        if go == Some(Step::Light) {
            self.light_up(ctx);
        }
        if leave {
            let address = self.hostings[self.host_index()].local_address();
            self.form_server = address.clone();
            self.pending_host_connect = Some(address);
            self.connecting = true;
            end = true;
        }
        if end {
            self.end_welcome(ctx);
        }
    }

    /// Le code d'un ami, si on en a un. Il part au registre une fois l'accueil
    /// passé. Rend s'il peut convenir, et si on a fait Entrée dedans.
    fn ui_sponsor_code(&mut self, ui: &mut egui::Ui) -> (bool, bool) {
        let good = sponsor_code_fits(&self.settings.sponsor_code);
        let id = egui::Id::new("code-parrainage");
        // Pas de reproche pendant qu'on le tape.
        let typing = ui.memory(|m| m.has_focus(id));
        let error = if good || typing {
            ""
        } else {
            tr("Ce code n'est pas complet. Corrige-le, ou laisse vide.")
        };
        let edit = egui::TextEdit::singleline(&mut self.settings.sponsor_code)
            .id(id)
            .hint_text(tr("Celui d'un ami ou d'un créateur"))
            .char_limit(32);
        let r = form::field(ui, tr("Code d'invitation (facultatif)"), error, edit);
        (
            sponsor_code_fits(&self.settings.sponsor_code),
            pressed(ui, &r),
        )
    }

    /// Le serveur où l'on va : on le voit avant d'écrire quoi que ce soit.
    fn ui_seen(&self, ui: &mut egui::Ui, address: &str, checked: &Checked) {
        let p = pal();
        let name = match address.split_once('#') {
            Some((name, _)) => name.replace('-', " "),
            None => address.to_string(),
        };
        let (text, ink) = match checked {
            Checked::No => (tr("Ton ami t'invite.").to_string(), p.text),
            Checked::Running => (tr("On regarde s'il est allumé…").to_string(), p.dim),
            Checked::Online => (tr("Allumé, on t'attend.").to_string(), p.green),
            Checked::Failed(why) => (why.text.clone(), p.red),
        };
        egui::Frame::new()
            .fill(p.panel)
            .corner_radius(18)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    self.server_avatar(ui, address, &name, 56.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add_space(6.0);
                        super::emoji::title(ui, &name, 16.0);
                        let text = RichText::new(text).color(ink).size(14.0);
                        ui.add(egui::Label::new(text).wrap());
                    });
                });
            });
    }

    /// Un nom suffit, le reste est déjà choisi.
    fn ui_create(&mut self, ui: &mut egui::Ui, first: bool, go: &mut Option<Step>) {
        let only = self.welcome.as_ref().is_some_and(|w| w.offer);
        if only {
            // L'offre a pu se fermer entre-temps.
            let Some(line) = self.offer_line(ui.ctx()) else {
                *go = Some(Step::Way);
                return;
            };
            form::subject(ui, tr("Hébergé par Zogmate"), &line, false);
        } else {
            let hint = tr("Tu pourras tout changer après.");
            form::subject(ui, tr("Ton serveur"), hint, false);
        }
        let i = self.host_index();
        let address = self.hostings[i].local_address();
        let name = self.hostings[i].cfg.name.clone();
        let mut hosted = self.welcome.as_ref().is_some_and(|w| w.hosted);
        let offer = only || self.ui_offer_choice(ui, &mut hosted);
        if let Some(w) = &mut self.welcome {
            w.hosted = hosted;
        }
        if offer {
            if self.ui_offer(ui, &name) {
                *go = Some(Step::Way);
            }
            return;
        }
        let mut enter = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            self.server_avatar(ui, &address, &name, 72.0);
            let edit = egui::TextEdit::singleline(&mut self.hostings[i].cfg.name).char_limit(48);
            let r = form::field(ui, tr("Nom"), "", edit);
            if first {
                r.request_focus();
            }
            enter = pressed(ui, &r);
        });
        ui.label(theme::title(tr("Des canaux pour")));
        let mut kind = self.welcome.as_ref().map_or(Kind::default(), |w| w.kind);
        for this in Kind::ALL {
            let (icon, title, hint) = match this {
                Kind::Friends => (icons::VOLUME, tr("Entre amis"), tr("Accueil, Jeux, clips")),
                Kind::Teams => (
                    icons::SHIELD,
                    tr("Équipes"),
                    tr("Accueil, trois escouades, stratégie"),
                ),
                Kind::Community => (
                    icons::PEOPLE,
                    tr("Communauté"),
                    tr("Accueil, annonces, salons de jeu"),
                ),
            };
            if form::choice(ui, icon, title, hint, Some(this == kind)) {
                kind = this;
            }
        }
        if let Some(w) = &mut self.welcome {
            w.kind = kind;
        }
        form::fold(
            ui,
            "options-serveur",
            tr("Mot de passe, places et port"),
            |ui| {
                let cfg = &mut self.hostings[i].cfg;
                form::group(ui, "", |ui| host_options(ui, cfg));
            },
        );
        if access::asks() {
            form::note(
                ui,
                tr(
                    "Si Windows demande d'autoriser Zogmate sur le réseau, clique sur « Autoriser ». Sinon, tes amis ne pourront pas entrer.",
                ),
            );
        }
        let ok = !self.hostings[i].cfg.name.trim().is_empty();
        let mut light = enter && ok;
        form::ending(ui, |ui| {
            light |= Btn::main(tr("Allumer mon serveur"))
                .icon(icons::FIRE)
                .enabled(ok)
                .show(ui);
            if Btn::quiet(tr("Retour")).show(ui) {
                *go = Some(Step::Way);
            }
        });
        if light {
            let h = &mut self.hostings[i];
            h.cfg.name = h.cfg.name.trim().to_string();
            h.cfg.channels = kind.channels();
            *go = Some(Step::Mic);
        }
    }

    /// Enregistre et démarre le serveur qu'on vient de nommer.
    fn light_up(&mut self, ctx: &egui::Context) {
        let i = self.host_index();
        self.hostings[i].save_config();
        self.start_hosting(i, ctx);
    }

    /// Le serveur s'allume : trois lignes, cochées quand c'est vraiment fait.
    /// Renvoie vrai quand on entre dans le lobby.
    fn ui_light(&mut self, ui: &mut egui::Ui) -> bool {
        let i = self.host_index();
        let state = self.hostings[i].state();
        let port = self.hostings[i].cfg.bind.port();
        let (mut enter, mut help, mut other) = (false, false, None);
        let run = match &state {
            HostState::Running(run) => Some(run.clone()),
            _ => None,
        };
        let access = run.as_ref().map_or(Access::Unknown, |run| {
            let reach = run.reach.lock().ok();
            let reach = reach.and_then(|r| r.as_ref().map(Access::of));
            let firewall = self.consent.guests == Granted::Refused;
            reach.unwrap_or(Access::Unknown).through(firewall)
        });
        let refused = access.warning().is_some();
        let size = if refused { 110.0 } else { 150.0 };
        let fire = match (&state, access) {
            (HostState::Failed(_), _) => 0.0,
            (HostState::Running(_), Access::Unknown) => 0.55,
            (HostState::Running(_), _) => 0.8,
            _ => 0.3,
        };
        ui.vertical_centered(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
            super::lobby::hearth(ui, rect, fire);
        });
        if let HostState::Failed(e) = &state {
            form::subject(ui, tr("Ton serveur ne s'allume pas"), "", true);
            plain::show(ui, &plain::hosting(e, port));
            let free = plain::port_taken(e).then(|| self.free_port(i)).flatten();
            form::ending(ui, |ui| {
                match free {
                    Some(free) => {
                        let label = tf!("Utiliser le port {}", free);
                        if Btn::main(&label).show(ui) {
                            other = Some(free);
                        }
                    }
                    None => other = Btn::main(tr("Réessayer")).show(ui).then_some(port),
                }
                if Btn::quiet(tr("Retour")).show(ui)
                    && let Some(w) = &mut self.welcome
                {
                    w.step = Step::Create;
                }
            });
            if let Some(port) = other {
                self.move_to_port(i, port);
                self.light_up(&ui.ctx().clone());
            }
            return false;
        }
        let (title, hint) = if access == Access::Firewall {
            (
                tr("Presque prêt"),
                tr("Ton serveur marche, mais seulement sur ce PC."),
            )
        } else if refused {
            (
                tr("Presque prêt"),
                tr("Ton serveur marche, mais seulement chez toi."),
            )
        } else {
            (tr("On allume ton serveur"), tr("Quelques secondes."))
        };
        form::subject(ui, title, hint, true);
        let up = run.is_some();
        let shut = tf!(
            "Ta box n'a pas ouvert le port {}. Tes amis ne peuvent pas entrer.",
            port
        );
        let reach = match access {
            _ if !up => (Done::Later, ""),
            Access::Open => (Done::Yes, ""),
            Access::Unknown => (Done::Now, tr("On demande à ta box d'ouvrir le port.")),
            Access::Shared => (Done::Failed, Access::Shared.warning().unwrap_or_default()),
            Access::Closed => (Done::Failed, shut.as_str()),
            Access::Firewall => (Done::Failed, access.warning().unwrap_or_default()),
        };
        let ready = run.as_ref().is_some_and(|run| run_address(run).is_some());
        let done = |on: bool| if on { Done::Yes } else { Done::Now };
        form::progress(
            ui,
            &[
                (tr("Serveur démarré"), done(up), ""),
                (tr("Joignable depuis Internet"), reach.0, reach.1),
                (
                    tr("Invitation prête"),
                    if ready { Done::Yes } else { Done::Later },
                    "",
                ),
            ],
        );
        form::ending(ui, |ui| {
            if refused {
                help = Btn::main(tr("Me montrer comment faire")).show(ui);
                enter = Btn::quiet(tr("Continuer quand même")).show(ui);
            } else {
                enter = Btn::main(tr("Entrer dans le lobby")).enabled(up).show(ui);
            }
        });
        if help && access == Access::Firewall {
            self.consent.card = Some(What::Guests);
        } else if help {
            self.port_help = Some(port);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(300));
        enter
    }

    /// Ouvrir le port à la main, pas à pas.
    pub(super) fn ui_port_help(&mut self, ctx: &egui::Context) {
        let Some(port) = self.port_help else { return };
        let local = self
            .hostings
            .iter()
            .filter_map(|h| h.running())
            .find(|run| run.port == port)
            .and_then(|run| run.reach.lock().ok()?.clone()?.local);
        let ip = local.map_or_else(|| tr("l'adresse de ce PC").to_string(), |ip| ip.to_string());
        let (mut close, mut copy) = (false, false);
        let open = form::dialog(
            ctx,
            "aide-port",
            560.0,
            tr("Ouvrir le port sur ta box"),
            tr("À faire une seule fois, dans la page de réglages de ta box."),
            |ui| {
                let steps = [
                    tr("Ouvre http://192.168.1.1 ou http://192.168.0.1 dans ton navigateur, et connecte-toi avec le mot de passe écrit sous la box.").to_string(),
                    tr("Cherche « UPnP » et active-le. Zogmate réessaie tout seul dans la minute : souvent, c'est fini.").to_string(),
                    tf!("Sinon, cherche « redirection de port » ou « NAT ». Ajoute une ligne : protocole UDP et TCP, port {}, vers {}.", port, ip),
                    tr("Si ta box dit que ton adresse est partagée, demande une « IP fixe » à ton opérateur.").to_string(),
                ];
                form::steps(ui, &steps);
                form::ending(ui, |ui| {
                    close = Btn::main(tr("C'est noté")).show(ui);
                    copy = Btn::quiet(tr("Copier le numéro du port")).show(ui);
                });
            },
        );
        if copy {
            ctx.copy_text(port.to_string());
            self.toast(tr("Copié."), false);
        }
        if close || !open {
            self.port_help = None;
        }
    }

    /// Le premier lancement est fini : on fait ce que la personne a choisi.
    fn end_welcome(&mut self, ctx: &egui::Context) {
        let Some(w) = self.welcome.take() else { return };
        // Le micro se teste aussi plus tard, dans les réglages.
        self.settings.mic_checked = true;
        self.settings.save();
        // Quel que soit le choix, le serveur proposé plus tard porte ce pseudo.
        let nick = self.settings.nickname.clone();
        for h in &mut self.hostings {
            if h.is_draft() {
                h.rename_draft(&nick);
            }
        }
        match w.way {
            Way::Look => self.start_trial(),
            Way::Join if w.invited => self.auto_connect = true,
            Way::Join => self.connect(ctx),
            // Son serveur est allumé, il s'y connecte.
            Way::Host => {}
            Way::Friend => self.dialog = super::Dialog::AddFriend(String::new()),
        }
    }

    // -----------------------------------------------------------------------
    // Inviter
    // -----------------------------------------------------------------------

    /// Message d'invitation pour le serveur où je suis. `None` dans un appel,
    /// ou tant que l'adresse publique de mon serveur n'est pas connue.
    pub(super) fn invitation(&self) -> Option<String> {
        if self.in_call() {
            return None;
        }
        let v = self.view.as_ref()?;
        let address = self.invite_address()?;
        let password = match self.hosted_at(&v.address) {
            Some(i) => self.hostings[i].cfg.password.is_some(),
            None => !self.form_password.is_empty(),
        };
        Some(invitation_text(&v.name, &address, password))
    }

    /// Peut-on entrer depuis Internet sur mon serveur, celui où je suis ?
    pub(super) fn access(&self) -> Access {
        let run = self
            .view
            .as_ref()
            .and_then(|v| self.hosted_running(&v.address));
        let Some(run) = run else {
            return Access::Open;
        };
        run.reach
            .lock()
            .ok()
            .and_then(|r| r.as_ref().map(Access::of))
            .unwrap_or(Access::Unknown)
            .through(self.consent.guests == Granted::Refused)
    }

    /// Copie l'invitation, et dit quoi en faire.
    pub(super) fn copy_invitation(&mut self, ctx: &egui::Context) {
        let Some(text) = self.invitation() else {
            return;
        };
        ctx.copy_text(text);
        // Quelqu'un est déjà venu : la porte est ouverte, quoi qu'en dise la box.
        if self.guests() == 0 && self.access().warning().is_some() {
            self.toast(
                tr("Invitation copiée, mais tes amis risquent de ne pas pouvoir entrer depuis Internet."),
                true,
            );
            return;
        }
        self.toast(
            tr("Invitation copiée. Colle-la dans un message à tes amis."),
            false,
        );
    }

    // -----------------------------------------------------------------------
    // Fermer
    // -----------------------------------------------------------------------

    /// Combien d'autres personnes sont sur mes serveurs hébergés ici.
    fn guests(&self) -> usize {
        self.hostings
            .iter()
            .filter_map(|h| h.running())
            .flat_map(|run| run.server.snapshot())
            .filter(|(c, _)| c.identity != self.my_identity)
            .count()
    }

    /// Ferme sans rien demander : une mise à jour, un redémarrage voulu.
    pub(super) fn close_now(&mut self, ctx: &egui::Context) {
        self.closing = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Ferme pour de bon. Ça arrêterait le serveur que j'héberge : on prévient
    /// d'abord, s'il y a du monde.
    pub(super) fn quit(&mut self, ctx: &egui::Context) {
        if self.guests() == 0 {
            self.close_now(ctx);
            return;
        }
        self.come_forward(ctx);
        self.close_ask = true;
    }

    /// La croix range la fenêtre près de l'horloge. Sans icône où la ranger, ou
    /// si on l'a choisi, elle ferme.
    pub(super) fn close_tick(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if self.tray.shown() && !self.settings.close_quits {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.put_away(ctx);
            } else if self.guests() > 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.quit(ctx);
            }
        }
        if !self.close_ask {
            return;
        }
        let guests = self.guests();
        if guests == 0 {
            // Tout le monde est parti pendant qu'on hésitait.
            self.close_ask = false;
            return;
        }
        let text = if guests == 1 {
            tr("Une personne est connectée chez toi : elle sera déconnectée.").to_string()
        } else {
            tf!(
                "{} personnes sont connectées chez toi : elles seront déconnectées.",
                guests
            )
        };
        let (mut keep, mut close, mut stay) = (false, false, false);
        let title = tr("Fermer Zogmate éteint ton serveur");
        let open = form::dialog(ctx, "fermer", 520.0, title, &text, |ui| {
            form::ending(ui, |ui| {
                keep = Btn::main(tr("Réduire et garder allumé")).show(ui);
                close = Btn::remove(tr("Fermer quand même")).show(ui);
                stay = Btn::quiet(tr("Annuler")).show(ui);
            });
        });
        if !open || stay {
            self.close_ask = false;
        }
        if keep {
            self.close_ask = false;
            self.put_away(ctx);
        }
        if close {
            self.close_ask = false;
            self.close_now(ctx);
        }
    }

    // -----------------------------------------------------------------------
    // Règlement
    // -----------------------------------------------------------------------

    /// Tant que le règlement n'est pas accepté, ma voix ne part pas et je
    /// n'entends personne. Même chose avant de savoir s'il y en a un.
    pub(super) fn hold_voice(&mut self) {
        let waiting = self.session.is_some() && self.view.is_none();
        let held = self.rules_due.is_some() || waiting;
        self.controls.held.store(held, Ordering::Relaxed);
        if let Some((text, hash)) = &self.rules_due
            && matches!(self.dialog, super::Dialog::None)
        {
            self.dialog = super::Dialog::Rules {
                text: text.clone(),
                hash: hash.clone(),
            };
        }
    }

    // -----------------------------------------------------------------------
    // Toujours en vocal, sur l'accueil et la page d'hébergement
    // -----------------------------------------------------------------------

    /// Rappel du serveur où je suis, retour en un clic, micro et son.
    pub(super) fn ui_voice_block(&mut self, ui: &mut egui::Ui, actions: &mut Vec<super::Action>) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let line = format!("{} · {}", v.name, v.channel_name(v.my_channel()));
        ui.horizontal(|ui| {
            let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
            icons::paint(
                ui.painter(),
                icons::VOLUME,
                at.center(),
                19.0,
                theme::ORANGE,
            );
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let title = bold(tr("Ta voix est ici"), 14.0);
                ui.add(egui::Label::new(title).truncate());
                let font = egui::FontId::proportional(13.0);
                super::emoji::line(ui, &line, font, p.dim, egui::Sense::hover());
            });
        });
        if Btn::plain(tr("Revenir au lobby")).small().wide().show(ui) {
            actions.push(super::Action::OpenServer);
        }
        ui.add_space(4.0);
        let talking = self.controls.transmitting.load(Ordering::Relaxed);
        self.ui_self_bar(ui, talking, actions);
    }

    /// Va sur la page d'hébergement, sur ce serveur.
    pub(super) fn show_hosting(&mut self, i: usize) {
        self.host_sel = i;
        self.host_delete = false;
        self.page = Page::Host;
    }
}

/// Rien, ou ce qui peut être le code d'un ami ou d'un créateur.
fn sponsor_code_fits(typed: &str) -> bool {
    let typed = typed.trim();
    let code = zogmate_registre::normalize_code(typed);
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == ' ';
    let whole = zogmate_registre::rules::CREATOR_CODE.contains(&code.len());
    typed.is_empty() || (typed.chars().all(plain) && whole)
}

/// Entrée dans ce champ.
fn pressed(ui: &egui::Ui, r: &egui::Response) -> bool {
    r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Les réglages d'un serveur dont on se passe presque toujours.
pub(super) fn host_options(ui: &mut egui::Ui, cfg: &mut zogmate_server::config::Config) {
    let mut word = cfg.password.clone().unwrap_or_default();
    let hint = tr("Vide : qui a l'invitation peut entrer");
    form::row(ui, tr("Mot de passe"), hint, 220.0, |ui| {
        let edit = form::text(&mut word, tr("Aucun"), 200.0).password(true);
        if ui.add(edit).changed() {
            cfg.password = Some(word.clone()).filter(|w| !w.is_empty());
        }
    });
    let hint = tr("Zéro : sans limite");
    form::row(ui, tr("Places"), hint, 120.0, |ui| {
        ui.add(egui::DragValue::new(&mut cfg.max_clients).range(0..=10_000));
    });
    let mut port = cfg.bind.port();
    form::row(ui, tr("Port"), "", 120.0, |ui| {
        if ui
            .add(egui::DragValue::new(&mut port).range(1024..=65535))
            .changed()
        {
            cfg.bind.set_port(port);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_can_come_in() {
        use zogmate_server::host::Reach;
        let mut r = Reach::default();
        assert_eq!(Access::of(&r), Access::Open);
        r.behind_box = true;
        assert_eq!(Access::of(&r), Access::Closed);
        r.shared_address = true;
        assert_eq!(Access::of(&r), Access::Shared);
        assert!(Access::Shared.warning().is_some() && Access::Unknown.warning().is_none());
    }

    #[test]
    fn a_sponsor_code_is_optional_but_whole() {
        for good in ["", "  ", "K7QF2M9X", " k7qf-2m9x ", "Tomazki"] {
            assert!(sponsor_code_fits(good), "{good}");
        }
        for bad in ["K7", "un nom beaucoup trop long", "Léa#K7QF2M9XTB", "-"] {
            assert!(!sponsor_code_fits(bad), "{bad}");
        }
    }

    #[test]
    fn target_of_a_message_link() {
        assert_eq!(target("zogmate://a.fr/m/ab12-7"), "a.fr");
        assert_eq!(target(" 82.64.1.2 "), "82.64.1.2");
    }

    /// L'invitation copiée se recolle telle quelle dans le champ d'adresse.
    #[test]
    fn invitation_round_trip() {
        for address in [
            "Les-Copains#K7QF2M9XTB",
            "82.64.1.2",
            "82.64.1.2:9988",
            "zm.zogma.club:9988",
            "zogma.club",
            "zogma",
            "vocal.exemple.fr",
        ] {
            for (name, password) in [("Les Copains", true), ("zogma.club", false)] {
                let text = invitation_text(name, address, password);
                assert_eq!(target(&text), address);
                // Un champ d'une ligne remplace les retours par des espaces.
                assert_eq!(target(&text.replace('\n', " ")), address);
            }
        }
    }
}

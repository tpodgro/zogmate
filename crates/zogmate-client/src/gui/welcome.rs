//! Premier lancement, invitation et fermeture : les moments où l'on ne sait
//! pas encore quoi faire, ou ce qu'on s'apprête à couper.

use super::host::HostRun;
use super::i18n::tr;
use super::icons;
use super::plain;
use super::theme::{self, bold, pal};
use super::{App, Page, form, tinted};
use eframe::egui::{self, Color32, RichText};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::net;

/// Où l'on télécharge Zogmate.
const SITE: &str = "https://tpodgro.github.io/zogmate/";

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Name,
    Way,
    Mic,
}

/// Ce que la personne est venue faire.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// Elle regarde d'abord.
    Look,
    Join,
    Host,
}

/// Les trois étapes du premier lancement.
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
}

/// Le serveur de l'invitation répond-il ? Demandé avant de régler le micro,
/// pour ne pas découvrir à la fin qu'elle ne mène nulle part.
struct Check {
    address: String,
    answer: Arc<Mutex<Option<Result<(), String>>>>,
}

/// Où en est cette vérification.
#[derive(Clone, PartialEq)]
enum Checked {
    No,
    Running,
    Online,
    Failed(plain::Problem),
}

impl Check {
    fn start(address: &str, ctx: &egui::Context) -> Self {
        let answer = Arc::new(Mutex::new(None));
        let (server, out, ctx) = (address.to_string(), answer.clone(), ctx.clone());
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| rt.block_on(net::probe(&server, &net::config_dir())))
                .map_err(|e| format!("{e:#}"));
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

    fn state(&self) -> Checked {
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

/// Ce que dit la vérification, et le bouton pour avancer. Renvoie
/// (avancer, avancer sans réponse du serveur).
fn ui_check(
    ui: &mut egui::Ui,
    address: &str,
    checked: &Checked,
    waiting: bool,
    ok: bool,
) -> (bool, bool) {
    let p = pal();
    match checked {
        Checked::No => {}
        Checked::Running => {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(14.0));
                form::note(ui, tr("Vérification de l'invitation…"));
            });
        }
        Checked::Online => {
            ui.horizontal(|ui| {
                ui.label(RichText::new("●").color(p.green));
                let text = match address.split_once('#') {
                    Some((name, _)) => tf!("« {} » est en ligne.", name.replace('-', " ")),
                    None => tr("Ce serveur est en ligne.").to_string(),
                };
                ui.label(RichText::new(text).color(p.text));
            });
        }
        Checked::Failed(why) => {
            ui.add(egui::Label::new(RichText::new(&why.text).color(p.red)).wrap());
        }
    }
    ui.add_space(4.0);
    let failed = matches!(checked, Checked::Failed(_));
    let label = if failed {
        tr("Réessayer")
    } else {
        tr("Continuer")
    };
    let next = big(ui, label, ok && !waiting);
    let anyway = failed && ok && ui.button(tr("Continuer quand même")).clicked();
    (next, anyway)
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
        }
    }
}

impl Welcome {
    /// Où en est la vérification de `address`. Une adresse entière se vérifie
    /// seule, dès qu'on a fini de la coller ou de l'écrire.
    fn check(&mut self, address: &str, ctx: &egui::Context) -> Checked {
        let joining = self.invited || (self.step == Step::Way && self.way == Way::Join);
        if !joining || self.step == Step::Mic {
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

    /// Ce qu'il faut savoir avant d'envoyer l'invitation.
    pub fn warning(self) -> Option<&'static str> {
        match self {
            Self::Open | Self::Unknown => None,
            Self::Shared => Some(tr(
                "Vos amis ne peuvent pas entrer depuis Internet : votre opérateur partage votre adresse entre plusieurs abonnés. Seules les personnes sur votre réseau peuvent venir.",
            )),
            Self::Closed => Some(tr(
                "Votre box n'a pas ouvert l'accès à votre serveur : vos amis risquent de ne pas pouvoir entrer.",
            )),
        }
    }
}

/// Message prêt à coller pour inviter quelqu'un.
pub(super) fn invitation_text(server: &str, address: &str, password: bool) -> String {
    let mut text = tf!(
        "Rejoins-moi sur Zogmate, dans « {} » !\nColle ceci dans l'application : {}",
        server,
        address
    );
    if password {
        text.push('\n');
        text.push_str(tr("Il faut aussi un mot de passe : demande-le-moi."));
    }
    text.push('\n');
    text.push_str(&tf!("Pour l'installer : {}", SITE));
    text
}

/// Ce qu'il faut donner pour rejoindre un serveur hébergé ici : son nom
/// public, ou à défaut son adresse Internet.
pub(super) fn run_address(run: &HostRun) -> Option<String> {
    run.name.as_ref().map(|(n, _)| n.clone()).or_else(|| {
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
        let p = pal();
        let Some(w) = &mut self.welcome else { return };
        let first = !std::mem::replace(&mut w.shown, true);
        let (step, way, invited) = (w.step, w.way, w.invited);
        let address = target(&self.form_server);
        let checked = w.check(&address, ctx);
        let waiting = w.waiting;
        // Avancer vers le micro : tout de suite, ou une fois le serveur vu.
        let (mut next, mut anyway) = (false, false);
        let mut go: Option<Step> = None;
        let mut pick: Option<Way> = None;
        let mut end = false;
        let mut mic = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat).inner_margin(24))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = ui.available_width().min(520.0);
                        let pad = ((ui.available_width() - width) / 2.0).max(0.0);
                        ui.add_space((ui.available_height() * 0.08).min(60.0));
                        ui.horizontal_top(|ui| {
                            ui.add_space(pad);
                            ui.vertical(|ui| {
                                ui.set_width(width);
                                let mark = &self.wordmark[if p.dark { 1 } else { 0 }];
                                let size = mark.size_vec2();
                                ui.image((mark.id(), size * (44.0 / size.y.max(1.0))));
                                ui.add_space(14.0);
                                let (rank, total) = match (step, invited) {
                                    (Step::Name, false) => (1, 3),
                                    (Step::Way, _) => (2, 3),
                                    (Step::Mic, false) => (3, 3),
                                    (Step::Name, true) => (1, 2),
                                    (Step::Mic, true) => (2, 2),
                                };
                                form::note(ui, &tf!("Étape {} sur {}", rank, total));
                                ui.add_space(4.0);
                                match step {
                                    Step::Name => {
                                        ui.label(bold(tr("Comment vous appelle-t-on ?"), 22.0));
                                        form::note(ui, tr("C'est le nom que vos amis verront. Pas de compte à créer, et vous pourrez en changer."));
                                        ui.add_space(8.0);
                                        let r = ui.add(
                                            egui::TextEdit::singleline(&mut self.settings.nickname)
                                                .hint_text(tr("Votre pseudo"))
                                                .char_limit(32)
                                                .margin(egui::vec2(12.0, 10.0))
                                                .desired_width(f32::INFINITY),
                                        );
                                        if first {
                                            r.request_focus();
                                        }
                                        let ok = !self.settings.nickname.trim().is_empty();
                                        let enter = r.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                        ui.add_space(10.0);
                                        if invited {
                                            (next, anyway) =
                                                ui_check(ui, &address, &checked, waiting, ok);
                                            next |= enter && ok;
                                        } else if (big(ui, tr("Continuer"), ok) || enter) && ok {
                                            go = Some(Step::Way);
                                        }
                                    }
                                    Step::Way => {
                                        ui.label(bold(tr("Que voulez-vous faire ?"), 22.0));
                                        ui.add_space(8.0);
                                        if choice(
                                            ui,
                                            icons::LINK,
                                            tr("J'ai une invitation"),
                                            tr("Un ami m'a envoyé le nom ou l'adresse de son serveur."),
                                            way == Way::Join,
                                        ) {
                                            pick = Some(Way::Join);
                                        }
                                        if way == Way::Join {
                                            ui.add_space(2.0);
                                            let r = ui.add(
                                                egui::TextEdit::singleline(&mut self.form_server)
                                                    .hint_text(tr("Collez l'invitation ici"))
                                                    .char_limit(400)
                                                    .margin(egui::vec2(12.0, 10.0))
                                                    .desired_width(f32::INFINITY),
                                            );
                                            if plain::broken_code(&address) {
                                                form::note(ui, &plain::incomplete_code().text);
                                            }
                                            let ok = !address.is_empty()
                                                && !plain::broken_code(&address);
                                            let enter = r.lost_focus()
                                                && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                            (next, anyway) =
                                                ui_check(ui, &address, &checked, waiting, ok);
                                            next |= enter && ok;
                                            ui.add_space(6.0);
                                        }
                                        if choice(
                                            ui,
                                            icons::SERVER,
                                            tr("Je crée mon serveur"),
                                            tr("Ce PC accueille mes amis. Il reste en ligne tant que Zogmate est ouvert."),
                                            false,
                                        ) {
                                            pick = Some(Way::Host);
                                            go = Some(Step::Mic);
                                        }
                                        ui.add_space(8.0);
                                        ui.horizontal(|ui| {
                                            if ui.button(tr("Retour")).clicked() {
                                                go = Some(Step::Name);
                                            }
                                            if ui.button(tr("Je regarde d'abord")).clicked() {
                                                pick = Some(Way::Look);
                                                end = true;
                                            }
                                        });
                                    }
                                    Step::Mic => mic = self.ui_mic_test(ui),
                                }
                            });
                        });
                    });
            });
        if let Some(out) = mic {
            self.calibration_done(ctx, out);
        }
        // Le test s'est fini ici, ou dans les réglages à la main.
        end |= step == Step::Mic && self.calibrate.is_none();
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
            self.open_calibration(true);
        }
        if end {
            self.end_welcome(ctx);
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
            h.rename_draft(&nick);
        }
        match w.way {
            Way::Look => {}
            Way::Join if w.invited => self.auto_connect = true,
            Way::Join => self.connect(ctx),
            Way::Host => {
                let i = self.host_index();
                let address = self.hostings[i].local_address();
                self.start_hosting(i, ctx);
                self.form_server = address.clone();
                self.pending_host_connect = Some(address);
                self.connecting = true;
            }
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
    }

    /// Copie l'invitation, et dit quoi en faire.
    pub(super) fn copy_invitation(&mut self, ctx: &egui::Context) {
        let Some(text) = self.invitation() else {
            return;
        };
        ctx.copy_text(text);
        // Quelqu'un est déjà venu : la porte est ouverte, quoi qu'en dise la box.
        if self.guests() == 0 && matches!(self.access(), Access::Shared | Access::Closed) {
            self.toast(
                tr("Invitation copiée, mais vos amis risquent de ne pas pouvoir entrer depuis Internet."),
                true,
            );
            return;
        }
        self.toast(
            tr("Invitation copiée. Collez-la dans un message à vos amis."),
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

    /// La croix de la fenêtre arrêterait le serveur que j'héberge : on
    /// prévient d'abord, s'il y a du monde.
    pub(super) fn close_tick(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing && self.guests() > 0 {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.close_ask = true;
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
        let frame = egui::Frame::popup(&ctx.style())
            .inner_margin(20)
            .corner_radius(14);
        let (mut keep, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::new("fermer"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.heading(tr("Fermer Zogmate arrête votre serveur"));
                ui.label(if guests == 1 {
                    tr("Une personne est connectée chez vous : elle sera déconnectée.").to_string()
                } else {
                    tf!(
                        "{} personnes sont connectées chez vous : elles seront déconnectées.",
                        guests
                    )
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    keep = form::accent(ui, tr("Réduire et garder en ligne"), true).clicked();
                    close = ui.button(tr("Fermer quand même")).clicked();
                    if ui.button(tr("Annuler")).clicked() {
                        self.close_ask = false;
                    }
                });
            });
        if modal.should_close() {
            self.close_ask = false;
        }
        if keep {
            self.close_ask = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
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
            ui.label(RichText::new("●").color(p.green));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let title = bold(tr("Connecté en vocal"), 12.5).color(p.green);
                ui.add(egui::Label::new(title).truncate());
                let font = egui::FontId::proportional(11.5);
                super::emoji::line(ui, &line, font, p.dim, egui::Sense::hover());
            });
        });
        let back = egui::Button::new(tr("Revenir au serveur"))
            .min_size(egui::vec2(ui.available_width(), 26.0));
        if tinted(ui, true, p.raised, back).clicked() {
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

/// Bouton principal d'une étape.
pub(super) fn big(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let text = RichText::new(label).color(Color32::WHITE).size(15.0);
    let b = egui::Button::new(text).min_size(egui::vec2(150.0, 38.0));
    // Sur une ligne, le texte du bouton est centré.
    ui.horizontal(|ui| tinted(ui, enabled, pal().accent, b).clicked())
        .inner
}

/// Une grande carte à cliquer : un choix et ce qu'il veut dire.
fn choice(ui: &mut egui::Ui, icon: &str, title: &str, hint: &str, on: bool) -> bool {
    let p = pal();
    let width = ui.available_width();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 68.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, title));
    let lit = r.hovered() || r.has_focus();
    let fill = if lit { p.hover } else { p.raised };
    let edge = if on || r.has_focus() {
        p.accent
    } else {
        p.line
    };
    ui.painter().rect(
        rect,
        12.0,
        fill,
        egui::Stroke::new(if on { 2.0_f32 } else { 1.0 }, edge),
        egui::StrokeKind::Inside,
    );
    let at = egui::pos2(rect.left() + 34.0, rect.center().y);
    icons::paint(ui.painter(), icon, at, 26.0, p.accent);
    let left = rect.left() + 66.0;
    let up = egui::Align2::LEFT_BOTTOM;
    ui.painter().text(
        egui::pos2(left, rect.center().y),
        up,
        title,
        theme::bold_font(16.0),
        p.strong,
    );
    let galley = ui.painter().layout(
        hint.to_string(),
        egui::FontId::proportional(12.5),
        if lit { p.text } else { p.dim },
        rect.right() - left - 12.0,
    );
    ui.painter()
        .galley(egui::pos2(left, rect.center().y + 3.0), galley, p.dim);
    ui.add_space(4.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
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
    fn target_of_a_message_link() {
        assert_eq!(target("zogmate://a.fr/m/ab12-7"), "a.fr");
        assert_eq!(target(" 82.64.1.2 "), "82.64.1.2");
    }

    /// L'invitation copiée se recolle telle quelle dans le champ d'adresse.
    #[test]
    fn invitation_round_trip() {
        for address in ["Les-Copains#K7QF2M9XTB", "82.64.1.2", "82.64.1.2:9988"] {
            let text = invitation_text("Les Copains", address, true);
            assert_eq!(plain::find_address(&text), address);
            // Un champ d'une ligne remplace les retours par des espaces.
            assert_eq!(plain::find_address(&text.replace('\n', " ")), address);
        }
    }
}

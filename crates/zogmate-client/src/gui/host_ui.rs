//! La page « Ton serveur » : l'allumer, y inviter ses amis, le surveiller.

use super::form::{self, Btn, Done};
use super::host::{HostRun, HostState, Hosting};
use super::i18n::tr;
use super::icons;
use super::plain;
use super::theme::{self, pal};
use super::welcome::invitation_text;
use super::{App, Page};
use eframe::egui::{self, RichText};
use std::sync::Arc;
use std::time::{Duration, Instant};
use zogmate_client::access::{Access, What};

impl App {
    /// Le serveur hébergé affiché dans l'onglet « Héberger ».
    pub(super) fn host_index(&self) -> usize {
        self.host_sel.min(self.hostings.len().saturating_sub(1))
    }

    /// Le serveur hébergé ici qui répond à cette adresse locale.
    pub(super) fn hosted_at(&self, address: &str) -> Option<usize> {
        self.hostings
            .iter()
            .position(|h| h.local_address() == address)
    }

    /// Le serveur hébergé ici, en ligne, qui répond à cette adresse locale.
    pub(super) fn hosted_running(&self, address: &str) -> Option<Arc<HostRun>> {
        self.hosted_at(address)
            .and_then(|i| self.hostings[i].running())
    }

    /// Démarre un serveur hébergé (le propriétaire devient administrateur).
    pub(super) fn start_hosting(&mut self, i: usize, ctx: &egui::Context) {
        let owner = (
            self.my_identity.clone(),
            self.settings.nickname.trim().to_string(),
        );
        if let Some(h) = self.hostings.get_mut(i) {
            h.start(owner, ctx.clone());
        }
    }

    /// Un port libre pour ce serveur, après le sien.
    pub(super) fn free_port(&self, i: usize) -> Option<u16> {
        let from = self.hostings[i].cfg.bind.port();
        (from.saturating_add(1)..from.saturating_add(50)).find(|port| {
            !self.hostings.iter().any(|h| h.cfg.bind.port() == *port)
                && std::net::UdpSocket::bind(("0.0.0.0", *port)).is_ok()
        })
    }

    /// Change le port d'un serveur arrêté. Son favori suit la nouvelle adresse.
    pub(super) fn move_to_port(&mut self, i: usize, port: u16) {
        let old = self.hostings[i].local_address();
        self.hostings[i].cfg.bind.set_port(port);
        self.hostings[i].save_config();
        let new = self.hostings[i].local_address();
        if let Some(b) = self
            .settings
            .servers
            .iter_mut()
            .find(|b| b.hosted && b.address == old)
        {
            b.address = new;
            self.settings.save();
        }
    }

    /// Ajoute un serveur hébergé et l'affiche.
    fn new_hosting(&mut self) {
        for h in &mut self.hostings {
            h.save_config();
        }
        let h = Hosting::create(&self.hostings, &self.settings.nickname);
        self.hostings.push(h);
        self.host_sel = self.hostings.len() - 1;
        self.host_delete = false;
    }

    /// Créer un autre serveur : le même pas à pas qu'au premier lancement, sur un
    /// serveur encore jamais allumé.
    fn create_server(&mut self) {
        match self.hostings.iter().position(Hosting::is_draft) {
            Some(i) => self.host_sel = i,
            None => self.new_hosting(),
        }
        self.settings_open = false;
        self.desk = None;
        self.room = None;
        self.welcome = Some(super::welcome::Welcome::host());
    }

    /// Arrête et efface un serveur hébergé, et son favori.
    fn delete_hosting(&mut self, i: usize) {
        let address = self.hostings[i].local_address();
        if self.view.as_ref().is_some_and(|v| v.address == address) || self.connecting {
            self.leave_server();
        }
        let name = self.hostings[i].cfg.name.clone();
        let h = self.hostings.remove(i);
        match h.delete() {
            Ok(()) => self.toast(tf!("Serveur « {} » supprimé.", name), false),
            Err(e) => self.toast(tf!("Suppression incomplète : {}", format!("{e}")), true),
        }
        self.settings
            .servers
            .retain(|b| !(b.hosted && b.address == address));
        self.settings.save();
        if self.hostings.is_empty() {
            self.hostings.push(Hosting::fresh(&self.settings.nickname));
        }
        self.host_sel = i.min(self.hostings.len() - 1);
        self.host_delete = false;
    }

    /// Suivi de l'hébergement, appelé à chaque image.
    pub(super) fn host_tick(&mut self, ctx: &egui::Context) {
        if self.host_polled.elapsed() > Duration::from_millis(900) {
            self.host_polled = Instant::now();
            for h in &mut self.hostings {
                h.poll();
            }
        }
        for i in 0..self.hostings.len() {
            let addr = self.hostings[i].local_address();
            let pending = self.pending_host_connect.as_deref() == Some(addr.as_str());
            match self.hostings[i].state() {
                HostState::Running(_) => {
                    // Un serveur hébergé ici est toujours dans les favoris.
                    let name = self.hostings[i].cfg.name.clone();
                    let known = self
                        .settings
                        .servers
                        .iter()
                        .any(|b| b.address == addr && b.hosted && b.favorite && b.name == name);
                    if !known {
                        self.settings.set_favorite(&addr, &name, true);
                        if let Some(b) =
                            self.settings.servers.iter_mut().find(|b| b.address == addr)
                        {
                            b.hosted = true;
                            b.name = name;
                        }
                        self.settings.save();
                    }
                    if pending {
                        self.pending_host_connect = None;
                        self.form_server = addr;
                        self.form_password =
                            self.hostings[i].cfg.password.clone().unwrap_or_default();
                        // L'identité du serveur local peut avoir changé (réinstallation).
                        self.connecting = false;
                        self.connect(ctx);
                    }
                }
                HostState::Failed(_) => {
                    if pending {
                        self.pending_host_connect = None;
                        self.connecting = false;
                        // Sa page dit pourquoi, et propose un autre port.
                        self.show_hosting(i);
                    }
                }
                HostState::Starting => ctx.request_repaint_after(Duration::from_millis(200)),
                HostState::Stopped => {
                    if pending {
                        self.pending_host_connect = None;
                        self.connecting = false;
                    }
                }
            }
        }
    }

    pub(super) fn ui_host(&mut self, ctx: &egui::Context) {
        let p = pal();
        let sel = self.host_index();
        let state = self.hostings[sel].state();
        let mut ask = None;
        let here = self
            .view
            .as_ref()
            .is_some_and(|v| v.address == self.hostings[sel].local_address());
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat))
            .show(ctx, |ui| {
                form::sheet(ui, "heberger", 760.0, |ui| {
                    let hint = match &state {
                        HostState::Running(_) => tr("Garde Zogmate ouvert : il s'éteint avec lui."),
                        _ => tr("Il tourne sur ton PC, sans limite et sans rien payer."),
                    };
                    form::heading(ui, tr("Ton serveur"), hint);
                    if self.hostings.len() > 1 {
                        self.ui_host_tabs(ui, sel, &mut ask);
                    }
                    self.ui_host_state(ui, sel, &state, &mut ask);
                    if self.ui_offer_card(ui) {
                        ask = Some(Ask::Offer);
                    }
                    ui.add_space(20.0);
                    match &state {
                        HostState::Running(run) => self.ui_host_on(ui, sel, run, here, &mut ask),
                        _ => self.ui_host_off(ui, sel, &state, &mut ask),
                    }
                    self.ui_host_journal(ui, sel);
                });
            });
        self.ui_host_delete(ctx, sel, &mut ask);
        if let Some(ask) = ask {
            self.host_asked(ctx, sel, here, ask);
        }
    }

    /// Un onglet par serveur hébergé ici.
    fn ui_host_tabs(&self, ui: &mut egui::Ui, sel: usize, ask: &mut Option<Ask>) {
        let p = pal();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            for (i, h) in self.hostings.iter().enumerate() {
                let color = match h.state() {
                    HostState::Running(_) => theme::ONLINE,
                    HostState::Failed(_) => p.red,
                    _ => p.dim,
                };
                let name = match h.cfg.name.trim() {
                    "" => tr("Sans nom"),
                    name => name,
                };
                let mut text = egui::text::LayoutJob::default();
                for (part, color) in [("●  ", color), (name, p.strong)] {
                    RichText::new(part).size(15.0).color(color).append_to(
                        &mut text,
                        ui.style(),
                        egui::FontSelection::Default,
                        egui::Align::Center,
                    );
                }
                let fill = if i == sel { p.hover } else { p.raised };
                let b = egui::Button::new(text)
                    .fill(fill)
                    .corner_radius(18)
                    .min_size(egui::vec2(0.0, 36.0));
                if ui.add(b).clicked() {
                    *ask = Some(Ask::Pick(i));
                }
            }
        });
        ui.add_space(12.0);
    }

    /// La grande carte : le feu dit si le serveur est allumé, un bouton
    /// l'allume ou l'éteint.
    fn ui_host_state(
        &self,
        ui: &mut egui::Ui,
        sel: usize,
        state: &HostState,
        ask: &mut Option<Ask>,
    ) {
        let p = pal();
        let port = self.hostings[sel].cfg.bind.port();
        let mut help = None;
        let (fire, title, hint) = match state {
            HostState::Running(run) => {
                let hint = match run.server.snapshot().len() {
                    0 => tr("Personne pour l'instant").to_string(),
                    1 => tr("1 personne est là").to_string(),
                    n => tf!("{} personnes sont là", n),
                };
                (0.8, tr("Ton serveur est allumé"), hint)
            }
            HostState::Starting => (
                0.3,
                tr("On allume ton serveur"),
                tr("Quelques secondes").into(),
            ),
            HostState::Stopped => (
                0.0,
                tr("Ton serveur est éteint"),
                tr("Personne ne peut entrer").into(),
            ),
            HostState::Failed(e) => {
                let hint = if plain::port_taken(e) {
                    tf!("Le port {} est déjà pris par un autre programme.", port)
                } else {
                    help = Some(plain::hosting(e, port));
                    String::new()
                };
                (0.0, tr("Ton serveur ne s'allume pas"), hint)
            }
        };
        let failed = matches!(state, HostState::Failed(_));
        egui::Frame::new()
            .fill(if failed {
                theme::danger_soft()
            } else {
                p.panel
            })
            .corner_radius(22)
            .inner_margin(egui::Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 18.0;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(96.0), egui::Sense::hover());
                    super::lobby::hearth(ui, rect, fire);
                    let side = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(side, |ui| {
                        let named = !self.hostings[sel].cfg.name.trim().is_empty();
                        match state {
                            HostState::Running(_) => {
                                let r = Btn::plain(tr("Éteindre")).ui(ui);
                                let tip = tr("Déconnecte tout le monde et referme le port");
                                if r.on_hover_text(tip).clicked() {
                                    *ask = Some(Ask::Stop);
                                }
                            }
                            HostState::Starting => {
                                Btn::main(tr("Allumer")).enabled(false).show(ui);
                                ui.spinner();
                            }
                            HostState::Stopped => {
                                if Btn::main(tr("Allumer")).enabled(named).show(ui) {
                                    *ask = Some(Ask::Start);
                                }
                            }
                            HostState::Failed(e) => {
                                let free = plain::port_taken(e).then(|| self.free_port(sel));
                                match free.flatten() {
                                    Some(free) => {
                                        let label = tf!("Utiliser le port {}", free);
                                        if Btn::main(&label).show(ui) {
                                            *ask = Some(Ask::Port(free));
                                        }
                                    }
                                    None => {
                                        if Btn::main(tr("Réessayer")).enabled(named).show(ui) {
                                            *ask = Some(Ask::Start);
                                        }
                                    }
                                }
                            }
                        }
                        let rest = egui::Layout::top_down(egui::Align::Min)
                            .with_main_align(egui::Align::Center);
                        ui.with_layout(rest, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.add_space(if hint.is_empty() { 34.0 } else { 23.0 });
                            ui.label(
                                RichText::new(title)
                                    .font(theme::title_font(20.0))
                                    .color(p.strong),
                            );
                            if !hint.is_empty() {
                                let text = RichText::new(hint).size(15.0).color(p.text);
                                ui.add(egui::Label::new(text).wrap());
                            }
                        });
                    });
                });
                if let Some(help) = &help {
                    plain::show(ui, help);
                }
            });
    }

    /// Le serveur éteint : ses réglages.
    fn ui_host_off(
        &mut self,
        ui: &mut egui::Ui,
        sel: usize,
        state: &HostState,
        ask: &mut Option<Ask>,
    ) {
        let mut port = self.hostings[sel].cfg.bind.port();
        let before = port;
        let mut changed = false;
        let idle = !matches!(state, HostState::Starting);
        ui.add_enabled_ui(idle, |ui| {
            let cfg = &mut self.hostings[sel].cfg;
            let port_row = |ui: &mut egui::Ui, port: &mut u16| {
                let hint = tr("Zogmate propose le prochain port libre");
                form::row(ui, tr("Port utilisé"), hint, 120.0, |ui| {
                    ui.add(egui::DragValue::new(port).range(1024..=65535));
                });
            };
            let failed = matches!(state, HostState::Failed(_));
            form::group(ui, "", |ui| {
                if failed {
                    port_row(ui, &mut port);
                }
                form::row(ui, tr("Nom"), "", 280.0, |ui| {
                    let edit = form::text(&mut cfg.name, tr("Nom"), 260.0).char_limit(48);
                    changed |= ui.add(edit).lost_focus();
                });
                let mut alias = cfg.alias.clone().unwrap_or_default();
                let hint = alias_rule(&alias);
                form::row(ui, tr("Alias"), hint, 280.0, |ui| {
                    let most = zogmate_proto::alias::MAX;
                    let edit = form::text(&mut alias, tr("Aucun"), 260.0).char_limit(most);
                    if ui.add(edit).changed() {
                        cfg.alias = Some(alias.clone()).filter(|a| !a.trim().is_empty());
                        changed = true;
                    }
                });
                let mut word = cfg.password.clone().unwrap_or_default();
                let hint = tr("Vide : qui a l'invitation peut entrer");
                form::row(ui, tr("Mot de passe"), hint, 280.0, |ui| {
                    let edit = form::text(&mut word, tr("Aucun"), 260.0).password(true);
                    if ui.add(edit).changed() {
                        cfg.password = Some(word.clone()).filter(|w| !w.is_empty());
                        changed = true;
                    }
                });
                let room = tr("Sans limite");
                let own = cfg.max_clients.to_string();
                let mut rooms = vec![(0, room), (10, "10"), (25, "25"), (50, "50")];
                if !rooms.iter().any(|(n, _)| *n == cfg.max_clients) {
                    rooms.push((cfg.max_clients, own.as_str()));
                }
                changed |= form::pick(ui, tr("Places"), "", &mut cfg.max_clients, &rooms);
                changed |= form::toggle(
                    ui,
                    &mut cfg.upnp,
                    tr("Ouvrir le port sur la box"),
                    tr("Pour que tes amis entrent depuis chez eux"),
                );
                changed |= form::toggle(
                    ui,
                    &mut cfg.web,
                    tr("Entrer depuis un navigateur"),
                    tr("Téléphone, Mac, ou PC sans Zogmate"),
                );
            });
            form::fold(ui, "heberger-plus", tr("Réglages avancés"), |ui| {
                form::group(ui, "", |ui| {
                    if !failed {
                        port_row(ui, &mut port);
                    }
                    changed |= form::toggle(
                        ui,
                        &mut cfg.announce,
                        tr("Se connecter par le nom du serveur"),
                        tr(
                            "Son adresse est déposée chiffrée dans un annuaire : seul quelqu'un \
                             qui connaît le nom peut la retrouver.",
                        ),
                    );
                    changed |= form::toggle(
                        ui,
                        &mut cfg.count,
                        tr("Compter ce serveur"),
                        tr(
                            "Zogmate sait ainsi combien de serveurs sont allumés. Ni le nom, ni \
                             le code, ni les membres ne sont envoyés.",
                        ),
                    );
                });
            });
        });
        if changed {
            self.hostings[sel].save_config();
        }
        if port != before {
            self.move_to_port(sel, port);
        }
        form::ending(ui, |ui| {
            if self.hostings[sel].is_draft() {
                return;
            }
            let r = Btn::remove(tr("Supprimer ce serveur")).icon(icons::DELETE);
            if r.show(ui) {
                *ask = Some(Ask::Delete);
            }
            if Btn::quiet(tr("Créer un autre serveur")).show(ui) {
                *ask = Some(Ask::Add);
            }
        });
    }

    /// Le serveur allumé : inviter, voir s'il est joignable, y aller.
    fn ui_host_on(
        &self,
        ui: &mut egui::Ui,
        sel: usize,
        run: &HostRun,
        here: bool,
        ask: &mut Option<Ask>,
    ) {
        let p = pal();
        let reach = run.reach.lock().ok().and_then(|r| r.clone());
        if let Some(address) = super::welcome::run_address(run) {
            let cfg = &self.hostings[sel].cfg;
            ui.label(theme::title(tr("Fais venir ta bande")));
            ui.add_space(4.0);
            if invitation(ui, &address) {
                let text = invitation_text(&cfg.name, &address, cfg.password.is_some());
                ui.ctx().copy_text(text);
                *ask = Some(Ask::Copied(tr(
                    "Invitation copiée. Colle-la dans un message à tes amis.",
                )));
            }
            ui.add_space(6.0);
            form::fold(ui, "autres-adresses", tr("Autres façons d'entrer"), |ui| {
                if let Some(done) = other_ways(ui, run, reach.as_ref()) {
                    *ask = Some(Ask::Copied(done));
                }
            });
            ui.add_space(20.0);
        }
        ui.label(theme::title(tr("Joignable")));
        ui.add_space(4.0);
        let firewall = self.consent.guests == Access::Refused;
        let (done, why) = match &reach {
            _ if firewall => (
                Done::Failed,
                tr("Le pare-feu de Windows bloque ton serveur : tes amis ne peuvent pas entrer.")
                    .into(),
            ),
            None => (
                Done::Now,
                tr("On demande à ta box d'ouvrir le port.").to_string(),
            ),
            Some(r) if r.shared_address => (
                Done::Failed,
                tr(
                    "Ton opérateur partage ton adresse entre plusieurs abonnés. Demande-lui une \
                    « IP fixe ». Les personnes sur ton réseau peuvent quand même venir.",
                )
                .into(),
            ),
            Some(r) if !r.behind_box || r.mapping.is_some() => (Done::Yes, String::new()),
            Some(r) if r.tried_map => (
                Done::Failed,
                tf!(
                    "Ta box n'a pas ouvert le port {}. Tes amis ne peuvent pas entrer.",
                    run.port
                ),
            ),
            Some(_) => (
                Done::Failed,
                tr("L'ouverture du port sur la box est coupée dans les réglages du serveur.")
                    .into(),
            ),
        };
        let shut = matches!(done, Done::Failed);
        let mut steps = vec![
            (tr("Serveur démarré"), Done::Yes, ""),
            (tr("Joignable depuis Internet"), done, why.as_str()),
        ];
        if run.web_port.is_some() {
            steps.push((tr("Ouvert aux navigateurs"), Done::Yes, ""));
        }
        form::progress(ui, &steps);
        if shut {
            form::ending(ui, |ui| {
                if Btn::plain(tr("Me montrer comment faire")).show(ui) {
                    *ask = Some(if firewall {
                        Ask::Firewall
                    } else {
                        Ask::Help(run.port)
                    });
                }
            });
        }

        let mut people = run.server.snapshot();
        people.sort_by_key(|(c, _)| c.nickname.to_lowercase());
        let styles = run.server.settings().roles;
        if !people.is_empty() {
            ui.add_space(20.0);
            ui.label(theme::title(tr("Qui est là")));
            ui.add_space(4.0);
            form::group(ui, "", |ui| {
                for (c, channel) in &people {
                    form::row(ui, &c.nickname, channel, 160.0, |ui| {
                        if c.role > zogmate_proto::Role::Member
                            && let Some(st) = styles.get(c.role as usize)
                        {
                            form::tag(ui, &st.name, p.text);
                        }
                    });
                }
            });
        }
        form::ending(ui, |ui| {
            if Btn::plain(tr("Aller dans le lobby")).show(ui) {
                *ask = Some(Ask::Join);
            }
            let r = Btn::quiet(tr("Personnaliser")).icon(icons::PALETTE).ui(ui);
            let tip = tr("Nom, message d'accueil, règlement, rôles et permissions");
            if r.on_hover_text(tip).clicked() {
                *ask = Some(Ask::Customize);
            }
            if !here && Btn::quiet(tr("Créer un autre serveur")).show(ui) {
                *ask = Some(Ask::Add);
            }
        });
    }

    fn ui_host_journal(&self, ui: &mut egui::Ui, sel: usize) {
        let p = pal();
        let journal = &self.hostings[sel].journal;
        if journal.is_empty() {
            return;
        }
        ui.add_space(8.0);
        form::fold(ui, "journal", tr("Journal"), |ui| {
            for (time, text) in journal.iter().rev().take(40) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(time).color(p.dim).size(13.0));
                    ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
                });
            }
        });
    }

    /// Supprimer un serveur efface tout : on le demande clairement.
    fn ui_host_delete(&mut self, ctx: &egui::Context, sel: usize, ask: &mut Option<Ask>) {
        if !self.host_delete {
            return;
        }
        let title = tf!("Supprimer « {} » ?", self.hostings[sel].cfg.name);
        let hint = tr(
            "Le serveur s'arrête. Ses canaux, rôles, messages et fichiers sont effacés de ce PC. \
             C'est définitif.",
        );
        let mut keep = true;
        let open = form::dialog(ctx, "supprimer-serveur", 460.0, &title, hint, |ui| {
            form::ending(ui, |ui| {
                if Btn::danger(tr("Supprimer")).show(ui) {
                    *ask = Some(Ask::Erase);
                }
                keep = !Btn::quiet(tr("Annuler")).show(ui);
            });
        });
        self.host_delete = open && keep;
    }

    fn host_asked(&mut self, ctx: &egui::Context, sel: usize, here: bool, ask: Ask) {
        match ask {
            Ask::Pick(i) => {
                self.host_sel = i;
                self.host_delete = false;
            }
            Ask::Add => self.create_server(),
            Ask::Offer => self.welcome = Some(super::welcome::Welcome::offer()),
            Ask::Start => self.start_hosting(sel, ctx),
            Ask::Port(port) => {
                self.move_to_port(sel, port);
                // On voulait y aller : on y entre dès qu'il est en ligne.
                if self.view.is_none() {
                    self.pending_host_connect = Some(self.hostings[sel].local_address());
                    self.connecting = true;
                }
                self.start_hosting(sel, ctx);
            }
            Ask::Stop => {
                if here {
                    self.leave_server();
                }
                self.hostings[sel].stop();
            }
            Ask::Copied(text) => self.toast(text, false),
            Ask::Help(port) => self.port_help = Some(port),
            Ask::Firewall => self.consent.card = Some(What::Guests),
            Ask::Delete => self.host_delete = true,
            Ask::Erase => self.delete_hosting(sel),
            Ask::Join | Ask::Customize => {
                let customize = matches!(ask, Ask::Customize);
                if here {
                    self.page = Page::Server;
                    if customize {
                        self.send(zogmate_proto::ClientMsg::GetSettings);
                    }
                    return;
                }
                self.disconnect();
                self.open_settings_after_join = customize;
                self.form_server = self.hostings[sel].local_address();
                self.form_password = self.hostings[sel].cfg.password.clone().unwrap_or_default();
                self.connect(ctx);
            }
        }
    }
}

/// Ce qu'on a demandé sur la page.
enum Ask {
    Pick(usize),
    Add,
    /// Demander un serveur hébergé par Zogmate.
    Offer,
    Start,
    /// Changer de port, puis allumer.
    Port(u16),
    Stop,
    Copied(&'static str),
    Delete,
    Erase,
    Join,
    Customize,
    /// Comment ouvrir ce port sur la box.
    Help(u16),
    /// Comment ouvrir le pare-feu de Windows.
    Firewall,
}

/// L'invitation, et le bouton qui la copie. Renvoie vrai quand on le demande.
pub(super) fn invitation(ui: &mut egui::Ui, address: &str) -> bool {
    let p = pal();
    let mut copy = false;
    egui::Frame::new()
        .fill(p.panel)
        .corner_radius(16)
        .inner_margin(egui::Margin {
            left: 18,
            right: 10,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let side = egui::Layout::right_to_left(egui::Align::Center);
            let size = egui::vec2(ui.available_width(), 36.0);
            ui.allocate_ui_with_layout(size, side, |ui| {
                let b = Btn::main(tr("Copier l'invitation"))
                    .icon(icons::COPY)
                    .copies();
                copy = b.small().show(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let mut text = egui::text::LayoutJob::default();
                    // Le nom d'abord, la clé en retrait.
                    let (name, key) = address.split_at(address.find('#').unwrap_or(address.len()));
                    for (part, color) in [(name, p.strong), (key, p.dim)] {
                        let format = egui::TextFormat::simple(egui::FontId::monospace(15.0), color);
                        text.append(part, 0.0, format);
                    }
                    ui.add(egui::Label::new(text).truncate().selectable(true));
                });
            });
        });
    copy
}

/// Les autres adresses du serveur. Renvoie la confirmation quand on en copie une.
fn other_ways(
    ui: &mut egui::Ui,
    run: &HostRun,
    reach: Option<&zogmate_server::host::Reach>,
) -> Option<&'static str> {
    use zogmate_server::names::Published;
    let mut copied = None;
    let suffix = if run.port == zogmate_proto::DEFAULT_PORT {
        String::new()
    } else {
        format!(":{}", run.port)
    };
    form::group(ui, "", |ui| {
        let alias = run.server.alias();
        if let Some(name) = &alias.name
            && way(ui, tr("Alias"), name, &alias_hint(alias.standing))
        {
            copied = Some(tr("Alias copié."));
        }
        if let (Some(name), Some(status)) = (run.share_name(), &run.published) {
            let hint = match status.lock().map(|s| s.clone()).unwrap_or_default() {
                Published::Ok => tr("Il suit le serveur même si ton adresse change").to_string(),
                Published::Pending => tr("Publication dans l'annuaire en cours…").to_string(),
                Published::Failed(e) => tf!(
                    "Pas encore publié ({}) : nouvel essai automatique",
                    super::i18n::te(&e)
                ),
            };
            if way(ui, tr("Nom du serveur"), &name, &hint) {
                copied = Some(tr("Nom du serveur copié."));
            }
        }
        let Some(r) = reach else { return };
        if let Some(ip) = r.share_ip.filter(|_| !r.shared_address) {
            let hint = tr("Adresse directe de ce PC");
            if way(ui, tr("Adresse Internet"), &format!("{ip}{suffix}"), hint) {
                copied = Some(tr("Adresse copiée."));
            }
            let open = !r.behind_box || r.mapping.as_ref().is_some_and(|m| m.tcp);
            if let Some(port) = run.web_port.filter(|_| open) {
                let hint = tr("Sans rien installer");
                let host = std::net::SocketAddr::new(ip, port).to_string();
                let link = super::browser_link(&super::host_only(&host), port);
                if way(ui, tr("Depuis un navigateur"), &link, hint) {
                    copied = Some(tr("Lien navigateur copié."));
                }
            }
        }
        if let Some(ip) = r.local.filter(|_| r.behind_box) {
            let hint = tr("Pour les appareils connectés à la même box");
            if way(ui, tr("Sur ton réseau"), &format!("{ip}{suffix}"), hint) {
                copied = Some(tr("Adresse locale copiée."));
            }
        }
    });
    copied
}

/// Ce qu'il faut savoir d'un alias pendant qu'on l'écrit.
pub(super) fn alias_rule(typed: &str) -> &'static str {
    match typed.trim() {
        "" => tr("Un nom court à taper pour entrer, comme « zogma »"),
        a if zogmate_proto::alias::clean(a).is_none() => {
            tr("3 à 24 lettres sans accent, chiffres ou tirets")
        }
        _ => tr("Il s'ouvre après une semaine en ligne, avec au moins 3 personnes passées"),
    }
}

/// Où en est l'alias du serveur.
pub(super) fn alias_hint(standing: Option<zogmate_proto::alias::Standing>) -> String {
    use zogmate_proto::alias::{HOURS, Standing};
    match standing {
        None => tr("Demande en cours…").into(),
        Some(Standing::Active) => tr("Il suffit de le taper pour entrer").into(),
        Some(Standing::Waiting { hours, .. }) if hours < HOURS => {
            tf!(
                "Réservé. Il s'ouvre après {} h en ligne sur une semaine ({} h pour l'instant)",
                HOURS,
                hours
            )
        }
        Some(Standing::Waiting { .. }) => {
            tr("Réservé. Il s'ouvre dès que 3 personnes sont passées dans la semaine").into()
        }
        Some(Standing::Quiet { days }) => {
            tf!(
                "Ton serveur est trop calme : alias suspendu dans {} j",
                days
            )
        }
        Some(Standing::Suspended { days }) => tf!(
            "Suspendu, et libéré dans {} j. Il revient dès que 3 personnes passent dans la semaine",
            days
        ),
        Some(Standing::Taken) => tr("Déjà pris par un autre serveur : choisis-en un autre").into(),
        Some(Standing::Refused | Standing::Free) => {
            tr("Ce nom n'est pas accepté : choisis-en un autre").into()
        }
        Some(Standing::TooMany) => tr("Trop d'alias demandés depuis ta connexion").into(),
    }
}

/// Une adresse et son bouton « Copier ». Renvoie vrai si on a copié.
fn way(ui: &mut egui::Ui, label: &str, value: &str, hint: &str) -> bool {
    let hint = format!("{value}\n{hint}");
    let copied = form::row(ui, label, &hint, 110.0, |ui| {
        Btn::plain(tr("Copier")).small().copies().show(ui)
    });
    if copied {
        ui.ctx().copy_text(value.to_string());
    }
    copied
}

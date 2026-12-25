//! Onglet « Héberger » : démarrer, partager et surveiller son serveur.

use super::host::{HostRun, HostState, Hosting};
use super::i18n::tr;
use super::icons;
use super::plain;
use super::theme::{self, bold, pal};
use super::welcome::invitation_text;
use super::{App, Page, avatar, card, tinted};
use eframe::egui::{self, Color32, RichText};
use std::sync::Arc;
use std::time::{Duration, Instant};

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
        let mut pick: Option<usize> = None;
        let mut add = false;
        let mut delete = false;
        let mut start = false;
        let mut other_port: Option<u16> = None;
        let mut stop = false;
        let mut join = false;
        let mut customize = false;
        let mut copied: Option<&'static str> = None;
        let connected_here = self
            .view
            .as_ref()
            .is_some_and(|v| v.address == self.hostings[sel].local_address());
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.chat).inner_margin(egui::Margin::symmetric(24, 18)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    let width = ui.available_width().min(760.0);
                    let pad = ((ui.available_width() - width) / 2.0).max(0.0);
                    ui.horizontal_top(|ui| {
                        ui.add_space(pad);
                        ui.vertical(|ui| {
                            ui.set_width(width);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(bold(tr("Héberger un serveur"), 24.0));
                                let (text, color) = match &state {
                                    HostState::Running(_) => (tr("EN LIGNE"), p.green),
                                    HostState::Starting => (tr("DÉMARRAGE"), p.gold),
                                    HostState::Failed(_) => (tr("ERREUR"), p.red),
                                    HostState::Stopped => (tr("ARRÊTÉ"), p.dim),
                                };
                                egui::Frame::new()
                                    .fill(theme::mix(p.chat, color, 0.22))
                                    .corner_radius(10)
                                    .inner_margin(egui::Margin::symmetric(10, 3))
                                    .show(ui, |ui| ui.label(bold(text, 11.5).color(color)));
                            });
                            ui.label(
                                RichText::new(
                                    tr("Ton PC devient le serveur : tes amis s'y connectent \
                                     directement, sans limite et sans rien payer. Il reste en \
                                     ligne tant que Zogmate est ouvert."),
                                )
                                .color(p.dim),
                            );
                            ui.add_space(10.0);

                            // --- Mes serveurs : un onglet par serveur hébergé ---
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                for (i, h) in self.hostings.iter().enumerate() {
                                    let color = match h.state() {
                                        HostState::Running(_) => p.green,
                                        HostState::Starting => p.gold,
                                        HostState::Failed(_) => p.red,
                                        HostState::Stopped => p.dim,
                                    };
                                    let name = if h.cfg.name.trim().is_empty() {
                                        tr("Sans nom").to_string()
                                    } else {
                                        h.cfg.name.clone()
                                    };
                                    let mut text = egui::text::LayoutJob::default();
                                    RichText::new("● ").color(color).append_to(
                                        &mut text,
                                        ui.style(),
                                        egui::FontSelection::Default,
                                        egui::Align::Center,
                                    );
                                    RichText::new(name).color(p.strong).append_to(
                                        &mut text,
                                        ui.style(),
                                        egui::FontSelection::Default,
                                        egui::Align::Center,
                                    );
                                    let b = egui::Button::selectable(i == sel, text)
                                        .min_size(egui::vec2(0.0, 30.0));
                                    if ui.add(b).clicked() {
                                        pick = Some(i);
                                    }
                                }
                                if ui
                                    .add(egui::Button::new(tr("+  Héberger un autre serveur")).min_size(egui::vec2(0.0, 30.0)))
                                    .on_hover_text(tr("Chaque serveur a ses salons, ses membres et son port"))
                                    .clicked()
                                {
                                    add = true;
                                }
                            });
                            ui.add_space(10.0);

                            let running = matches!(state, HostState::Running(_));
                            let busy = matches!(state, HostState::Starting);

                            // --- Identité du serveur et bouton principal ---
                            card(ui, |ui| {
                                ui.horizontal(|ui| {
                                    self.server_avatar(ui, &self.hostings[sel].local_address(), &self.hostings[sel].cfg.name, 52.0);
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(tr("NOM DU SERVEUR")).color(p.dim).small());
                                        let r = ui.add_enabled(
                                            !running && !busy,
                                            egui::TextEdit::singleline(&mut self.hostings[sel].cfg.name)
                                                .char_limit(48)
                                                .margin(egui::vec2(10.0, 8.0))
                                                .desired_width(320.0),
                                        );
                                        if r.lost_focus() {
                                            self.hostings[sel].save_config();
                                        }
                                        if running {
                                            r.on_disabled_hover_text(
                                                tr("Serveur en ligne : change le nom avec « Personnaliser »"),
                                            );
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if running {
                                        let label = if connected_here { tr("Ouvrir mon serveur") } else { tr("Rejoindre mon serveur") };
                                        let b = egui::Button::new(RichText::new(label).color(theme::INK).size(15.0))
                                            .min_size(egui::vec2(190.0, 36.0));
                                        if tinted(ui, true, p.accent, b).clicked() {
                                            join = true;
                                        }
                                        if ui
                                            .add(egui::Button::new(icons::text(icons::PALETTE, tr("Personnaliser"))).min_size(egui::vec2(0.0, 36.0)))
                                            .on_hover_text(tr("Nom, message d'accueil, règlement, rôles et permissions"))
                                            .clicked()
                                        {
                                            customize = true;
                                        }
                                        if ui
                                            .add(egui::Button::new(icons::text_sized(icons::STOP, tr("Arrêter"), 14.5, Some(p.red))).min_size(egui::vec2(0.0, 36.0)))
                                            .on_hover_text(tr("Déconnecte tout le monde et referme le port"))
                                            .clicked()
                                        {
                                            stop = true;
                                        }
                                    } else {
                                        let label = if busy { tr("Démarrage…") } else { tr("Démarrer le serveur") };
                                        let b = egui::Button::new(icons::text_sized(icons::PLAY, label, 15.0, Some(theme::INK)))
                                            .min_size(egui::vec2(220.0, 36.0));
                                        let ok = !busy && !self.hostings[sel].cfg.name.trim().is_empty();
                                        if tinted(ui, ok, p.accent, b).clicked() {
                                            start = true;
                                        }
                                        if busy {
                                            ui.spinner();
                                        }
                                    }
                                });
                                if let HostState::Failed(e) = &state {
                                    let port = self.hostings[sel].cfg.bind.port();
                                    plain::show(ui, &plain::hosting(e, port));
                                    if plain::port_taken(e)
                                        && let Some(free) = self.free_port(sel)
                                        && ui
                                            .button(tf!("Utiliser le port {} et démarrer", free))
                                            .clicked()
                                    {
                                        other_port = Some(free);
                                    }
                                }
                                ui.add_space(4.0);
                                if self.host_delete {
                                    egui::Frame::new()
                                        .fill(theme::mix(p.raised, p.red, 0.14))
                                        .corner_radius(10)
                                        .inner_margin(egui::Margin::symmetric(12, 10))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(tf!(
                                                        "Supprimer « {} » ? Le serveur s'arrête, et ses salons, rôles, messages, \
                                                         fichiers et son identité sont effacés de ce PC. C'est définitif.",
                                                        self.hostings[sel].cfg.name
                                                    ))
                                                    .color(p.text),
                                                )
                                                .wrap(),
                                            );
                                            ui.horizontal(|ui| {
                                                let b = egui::Button::new(RichText::new(tr("Supprimer définitivement")).color(theme::INK));
                                                if tinted(ui, true, p.red, b).clicked() {
                                                    delete = true;
                                                }
                                                if ui.button(tr("Annuler")).clicked() {
                                                    self.host_delete = false;
                                                }
                                            });
                                        });
                                } else if ui
                                    .add(egui::Button::new(icons::text_sized(icons::DELETE, tr("Supprimer ce serveur"), 12.5, Some(p.dim))).frame(false))
                                    .on_hover_text(tr("Efface ce serveur et tout son contenu de ce PC"))
                                    .clicked()
                                {
                                    self.host_delete = true;
                                }
                            });

                            // --- Partage ---
                            if let HostState::Running(run) = &state {
                                ui.add_space(12.0);
                                let reach = run.reach.lock().ok().and_then(|r| r.clone());
                                let suffix = if run.port == zogmate_proto::DEFAULT_PORT {
                                    String::new()
                                } else {
                                    format!(":{}", run.port)
                                };
                                card(ui, |ui| {
                                    ui.label(bold(tr("Inviter des amis"), 16.0));
                                    match &reach {
                                        None => {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(
                                                    RichText::new(tr("Recherche de ton adresse et ouverture du port sur la box…"))
                                                        .color(p.dim),
                                                );
                                            });
                                        }
                                        Some(r) => {
                                            let (color, text) = if r.shared_address {
                                                (p.red, tr("Injoignable depuis Internet avec cette \
                                                 connexion : ton opérateur partage ton adresse \
                                                 entre plusieurs abonnés (4G/5G, ou fibre sans \
                                                 IP fixe). Demande une « IP fixe » à \
                                                 l'opérateur. Les personnes sur ton réseau \
                                                 peuvent quand même venir.").to_string())
                                            } else if !r.behind_box {
                                                (p.green, tr("Ce PC a une adresse publique : rien à configurer.").to_string())
                                            } else if let Some(m) = &r.mapping {
                                                (p.green, tf!("Port ouvert automatiquement sur la box ({}). Tes amis peuvent te rejoindre.", m.method.label()))
                                            } else if r.tried_map {
                                                (p.gold, tf!("La box a refusé l'ouverture automatique du \
                                                 port. Active « UPnP » dans son interface \
                                                 (nouvel essai toutes les 90 secondes), ou \
                                                 redirige le port UDP {} vers ce PC.", run.port))
                                            } else {
                                                (p.gold, tr("Ouverture automatique du port désactivée dans les options.").to_string())
                                            };
                                            ui.horizontal_top(|ui| {
                                                ui.label(RichText::new("●").color(color));
                                                ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
                                            });
                                            ui.add_space(4.0);
                                            if let Some(address) = super::welcome::run_address(run) {
                                                let cfg = &self.hostings[sel].cfg;
                                                let text = invitation_text(&cfg.name, &address, cfg.password.is_some());
                                                egui::Frame::new()
                                                    .fill(p.raised)
                                                    .corner_radius(10)
                                                    .inner_margin(egui::Margin::symmetric(12, 10))
                                                    .show(ui, |ui| {
                                                        ui.set_width(ui.available_width());
                                                        ui.add(egui::Label::new(RichText::new(&text).color(p.text)).wrap().selectable(true));
                                                    });
                                                ui.add_space(2.0);
                                                if super::welcome::big(ui, tr("Copier l'invitation"), true) {
                                                    ui.ctx().copy_text(text);
                                                    copied = Some(tr("Invitation copiée. Colle-la dans un message à tes amis."));
                                                }
                                                ui.add_space(4.0);
                                            }
                                            let title = RichText::new(tr("Autres façons de se connecter")).color(p.dim);
                                            egui::CollapsingHeader::new(title).id_salt("autres-adresses").show(ui, |ui| {
                                            if let Some((name, status)) = &run.name {
                                                use zogmate_server::names::Published;
                                                let hint = match status.lock().map(|s| s.clone()).unwrap_or_default() {
                                                    Published::Ok => tr("À donner à tes amis à la place de l'adresse IP : il suit le serveur si ton adresse change").to_string(),
                                                    Published::Pending => tr("Publication dans l'annuaire en cours…").to_string(),
                                                    Published::Failed(e) => tf!("Pas encore publié ({}) : nouvel essai automatique", super::i18n::te(e)),
                                                };
                                                if share_row(ui, tr("Nom du serveur"), name, &hint) {
                                                    copied = Some(tr("Nom du serveur copié."));
                                                }
                                            }
                                            if let Some(ip) = r.share_ip.filter(|_| !r.shared_address) {
                                                if share_row(ui, tr("Adresse Internet"), &format!("{ip}{suffix}"), tr("Adresse directe de ce PC")) {
                                                    copied = Some(tr("Adresse copiée."));
                                                }
                                                if let Some(wp) = run.web_port {
                                                    let tcp = !r.behind_box || r.mapping.as_ref().is_some_and(|m| m.tcp);
                                                    if tcp && share_row(ui, tr("Depuis un navigateur"), &format!("https://{ip}:{wp}"), tr("Sans rien installer (avertissement de sécurité à la première visite)")) {
                                                        copied = Some(tr("Lien navigateur copié."));
                                                    }
                                                }
                                            }
                                            if let Some(ip) = r.local.filter(|_| r.behind_box)
                                                && share_row(ui, tr("Sur ton réseau"), &format!("{ip}{suffix}"), tr("Pour les appareils connectés à la même box"))
                                            {
                                                copied = Some(tr("Adresse locale copiée."));
                                            }
                                            });
                                        }
                                    }
                                });

                                // --- Connectés ---
                                ui.add_space(12.0);
                                let mut people = run.server.snapshot();
                                people.sort_by_key(|(c, _)| c.nickname.to_lowercase());
                                let styles = run.server.settings().roles;
                                card(ui, |ui| {
                                    ui.label(bold(tf!("Connectés · {}", people.len()), 16.0));
                                    if people.is_empty() {
                                        ui.label(RichText::new(tr("Personne pour l'instant.")).color(p.dim));
                                    }
                                    for (c, channel) in &people {
                                        ui.horizontal(|ui| {
                                            avatar(ui, &c.nickname, Default::default(), 26.0, false);
                                            ui.label(RichText::new(&c.nickname).color(p.strong));
                                            ui.label(RichText::new(tf!("# {}", channel)).color(p.dim).small());
                                            if c.role > zogmate_proto::Role::Member
                                                && let Some(st) = styles.get(c.role as usize)
                                            {
                                                let col = Color32::from_rgb((st.color >> 16) as u8, (st.color >> 8) as u8, st.color as u8);
                                                ui.label(RichText::new(&st.name).color(col).small());
                                            }
                                        });
                                    }
                                });
                            }

                            // --- Options ---
                            ui.add_space(12.0);
                            let mut changed = false;
                            let mut new_port: Option<u16> = None;
                            card(ui, |ui| {
                                ui.label(bold(tr("Options"), 16.0));
                                if running || busy {
                                    ui.label(RichText::new(tr("Arrête le serveur pour modifier ces options.")).color(p.dim).small());
                                }
                                ui.add_enabled_ui(!running && !busy, |ui| {
                                    let cfg = &mut self.hostings[sel].cfg;
                                    egui::Grid::new("host_opts").num_columns(2).spacing([16.0, 8.0]).show(ui, |ui| {
                                        ui.label(tr("Mot de passe (facultatif)"));
                                        let mut pw = cfg.password.clone().unwrap_or_default();
                                        if ui.add(egui::TextEdit::singleline(&mut pw).password(true).desired_width(220.0)).changed() {
                                            cfg.password = Some(pw).filter(|p| !p.is_empty());
                                            changed = true;
                                        }
                                        ui.end_row();
                                        ui.label(tr("Nombre de places"));
                                        ui.horizontal(|ui| {
                                            changed |= ui.add(egui::DragValue::new(&mut cfg.max_clients).range(0..=10_000)).changed();
                                            if cfg.max_clients == 0 {
                                                ui.label(RichText::new(tr("illimité")).color(p.dim));
                                            }
                                        });
                                        ui.end_row();
                                        ui.label(tr("Port"));
                                        let mut port = cfg.bind.port();
                                        if ui.add(egui::DragValue::new(&mut port).range(1024..=65535)).changed() {
                                            new_port = Some(port);
                                        }
                                        ui.end_row();
                                    });
                                    changed |= ui.checkbox(&mut cfg.upnp, tr("Ouvrir automatiquement le port sur la box (UPnP, NAT-PMP)")).changed();
                                    changed |= ui.checkbox(&mut cfg.web, tr("Autoriser l'accès depuis un navigateur")).changed();
                                    changed |= ui
                                        .checkbox(&mut cfg.announce, tr("Publier le nom du serveur (pour se connecter sans adresse IP)"))
                                        .on_hover_text(
                                            tr("L'adresse est déposée chiffrée dans un annuaire décentralisé : seul quelqu'un \
                                             qui connaît le nom du serveur peut la retrouver."),
                                        )
                                        .changed();
                                });
                            });
                            if changed {
                                self.hostings[sel].save_config();
                            }
                            if let Some(port) = new_port {
                                self.move_to_port(sel, port);
                            }

                            // --- Journal ---
                            if !self.hostings[sel].journal.is_empty() {
                                ui.add_space(12.0);
                                card(ui, |ui| {
                                    ui.label(bold(tr("Journal"), 16.0));
                                    for (time, text) in self.hostings[sel].journal.iter().rev().take(40) {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(time).color(p.dim).small());
                                            ui.add(egui::Label::new(RichText::new(text).color(p.text)).wrap());
                                        });
                                    }
                                });
                            }
                            ui.add_space(20.0);
                        });
                    });
                });
            });
        if let Some(text) = copied {
            self.toast(text, false);
        }
        if let Some(port) = other_port {
            self.move_to_port(sel, port);
            // On voulait y aller : on y entre dès qu'il est en ligne.
            if self.view.is_none() {
                self.pending_host_connect = Some(self.hostings[sel].local_address());
                self.connecting = true;
            }
        }
        if start || other_port.is_some() {
            self.start_hosting(sel, ctx);
        }
        if let Some(i) = pick {
            self.host_sel = i;
            self.host_delete = false;
        }
        if add {
            self.new_hosting();
        }
        if delete {
            self.delete_hosting(sel);
            return;
        }
        if stop {
            if connected_here {
                self.leave_server();
            }
            self.hostings[sel].stop();
        }
        if join || customize {
            if connected_here {
                self.page = Page::Server;
                if customize {
                    self.send(zogmate_proto::ClientMsg::GetSettings);
                }
            } else {
                self.disconnect();
                self.open_settings_after_join = customize;
                self.form_server = self.hostings[sel].local_address();
                self.form_password = self.hostings[sel].cfg.password.clone().unwrap_or_default();
                self.connect(ctx);
            }
        }
    }
}

/// Ligne « libellé, valeur, bouton Copier ». Renvoie vrai si on a copié.
fn share_row(ui: &mut egui::Ui, label: &str, value: &str, hint: &str) -> bool {
    let p = pal();
    let mut copied = false;
    egui::Frame::new()
        .fill(p.raised)
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(RichText::new(label.to_uppercase()).color(p.dim).small());
                    ui.add(egui::Label::new(bold(value, 15.0)).selectable(true));
                    ui.label(RichText::new(hint).color(p.dim).small());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if tinted(ui, true, p.hover, egui::Button::new(tr("Copier"))).clicked() {
                        ui.ctx().copy_text(value.to_string());
                        copied = true;
                    }
                });
            });
        });
    ui.add_space(2.0);
    copied
}

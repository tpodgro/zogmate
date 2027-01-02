//! Régler un serveur sans y entrer, en restant sur le sien.
//!
//! Une connexion à part, que personne ne voit là-bas, porte les mêmes fenêtres
//! de réglages : le temps de les dessiner, elle prend la place de celle où je
//! suis (voir [`App::flip`]).

use super::form::{self, Btn};
use super::i18n::{te, tr};
use super::{App, Purpose, ServerView, Transfer, plain, server_ui};
use eframe::egui;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use zogmate_client::net;
use zogmate_client::session::{Event, ManageParams, Session};
use zogmate_proto::{ServerMsg, rights};

pub(super) struct Managing {
    pub address: String,
    password: String,
    /// Son nom, tant qu'il n'a pas répondu.
    name: String,
    fingerprint: String,
    session: Option<Session>,
    view: Option<ServerView>,
    transfers: BTreeMap<u64, Transfer>,
    downloads: HashMap<PathBuf, Purpose>,
    /// Ses réglages se sont ouverts : les fermer ferme la connexion.
    opened: bool,
    problem: Option<plain::Problem>,
}

/// Ce que les réglages affichent, et qui se traite comme sur mon serveur. Le
/// reste (sons, annonces, tchat) ne regarde que celui où je suis.
fn concerns_desk(msg: &ServerMsg) -> bool {
    matches!(
        msg,
        ServerMsg::CustomRoles(_)
            | ServerMsg::RoleKeys(_)
            | ServerMsg::ChannelRules(_)
            | ServerMsg::ChannelSilences(_)
            | ServerMsg::RoleRights(_)
            | ServerMsg::ChannelAccesses(_)
            | ServerMsg::Staff(_)
            | ServerMsg::BotIdentities(_)
            | ServerMsg::Bots(_)
            | ServerMsg::BotToken { .. }
            | ServerMsg::RoleIcons(_)
            | ServerMsg::Afk { .. }
            | ServerMsg::IdleKick(_)
            | ServerMsg::OpenAlias(_)
            | ServerMsg::Alias(_)
            | ServerMsg::PokeLimit(_)
            | ServerMsg::ChannelGuards(_)
            | ServerMsg::EntryPowers(_)
            | ServerMsg::NoWhispers(_)
            | ServerMsg::HiddenChannels(_)
            | ServerMsg::OpenChannels { .. }
            | ServerMsg::ChannelCreated(_)
            | ServerMsg::ChannelUpdated(_)
            | ServerMsg::ChannelDeleted { .. }
            | ServerMsg::ChannelAbout { .. }
            | ServerMsg::Extras { .. }
            | ServerMsg::Permissions(_)
            | ServerMsg::Bans(_)
            | ServerMsg::ChannelBans { .. }
            | ServerMsg::Notice { .. }
            | ServerMsg::Error { .. }
            | ServerMsg::ServerInfo { .. }
            | ServerMsg::Settings(_)
    )
}

impl App {
    /// Une page de réglages prend-elle la place du serveur ?
    pub(super) fn desk_shown(&self) -> bool {
        self.settings_open || self.server_desk_shown()
    }

    fn server_desk_shown(&self) -> bool {
        self.desk.is_some() || self.room.is_some() || self.managing.is_some()
    }

    /// Ferme les réglages, les miens comme ceux d'un serveur.
    pub(super) fn close_desks(&mut self) {
        self.settings_open = false;
        self.devices = None;
        self.desk = None;
        self.room = None;
        self.managing = None;
    }

    /// Ouvre les réglages de ce serveur sans y entrer.
    pub(super) fn manage(&mut self, address: String, password: String, name: String) {
        if self.hosted_running(&address).is_some() {
            // Notre propre serveur : son identité est sûre, même réinstallé.
            net::forget_server(&net::config_dir(), &address);
        }
        let ctx = self.ctx.clone();
        let session = Session::manage(ManageParams {
            server: address.clone(),
            nickname: self.settings.nickname.trim().to_string(),
            password: Some(password.clone()).filter(|p| !p.is_empty()),
            home: net::config_dir(),
            controls: self.controls.clone(),
            notify: Arc::new(move || ctx.request_repaint()),
        });
        self.managing = Some(Box::new(Managing {
            address,
            password,
            name,
            fingerprint: String::new(),
            session: Some(session),
            view: None,
            transfers: BTreeMap::new(),
            downloads: HashMap::new(),
            opened: false,
            problem: None,
        }));
    }

    /// Échange le serveur où je suis et celui que je règle. Toujours par deux :
    /// le second appel remet tout en place.
    pub(super) fn flip(&mut self) {
        if let Some(m) = &mut self.managing {
            std::mem::swap(&mut self.session, &mut m.session);
            std::mem::swap(&mut self.view, &mut m.view);
            std::mem::swap(&mut self.transfers, &mut m.transfers);
            std::mem::swap(&mut self.downloads, &mut m.downloads);
        }
    }

    /// À chaque image : écoute le serveur que je règle, et ne laisse qu'une page
    /// de réglages à l'écran.
    pub(super) fn managing_tick(&mut self) {
        let heard: Vec<Event> = match &self.managing {
            Some(m) => m.session.iter().flat_map(|s| s.events.try_iter()).collect(),
            None => Vec::new(),
        };
        for event in heard {
            self.hear_desk(event);
        }
        let open = self.desk.is_some() || self.room.is_some();
        if let Some(m) = &mut self.managing {
            m.opened |= open;
            if m.opened && !open {
                self.managing = None;
            }
        }
        // La dernière ouverte remplace l'autre, sauf des changements à enregistrer.
        let server = self.server_desk_shown();
        if self.settings_open && server {
            if !self.desk_was {
                self.settings_open = false;
            } else if self.desk_unsaved() {
                self.settings_open = false;
                self.toast(
                    tr("Enregistre ou annule d'abord tes changements sur le serveur."),
                    true,
                );
            } else {
                self.close_desks();
                self.settings_open = true;
            }
        }
        self.desk_was = self.server_desk_shown();
    }

    fn hear_desk(&mut self, event: Event) {
        let developer = self.settings.developer;
        let Some(m) = &mut self.managing else { return };
        match event {
            Event::Connected { fingerprint, .. } => m.fingerprint = fingerprint,
            Event::Server(msg @ ServerMsg::Welcome { .. }) => {
                let fingerprint = std::mem::take(&mut m.fingerprint);
                m.view = ServerView::new(msg, fingerprint, m.address.clone(), developer);
            }
            Event::Server(ServerMsg::Described { .. }) => {
                let Some(v) = &mut m.view else { return };
                v.described = true;
                let may = v.may(rights::SERVER | rights::ROLES);
                self.flip();
                if may {
                    self.open_server_desk(server_ui::IDENTITY);
                }
                self.flip();
            }
            // Qui est là sert à choisir des personnes : rien à annoncer.
            Event::Server(ServerMsg::ClientJoined(c) | ServerMsg::ClientUpdated(c)) => {
                if let Some(v) = &mut m.view {
                    v.clients.insert(c.id, c);
                }
            }
            Event::Server(ServerMsg::ClientLeft { id, .. }) => {
                if let Some(v) = &mut m.view {
                    v.clients.remove(&id);
                    v.role_keys.remove(&id);
                }
            }
            Event::Server(ServerMsg::ClientMoved { id, channel }) => {
                let known = m.view.as_mut().and_then(|v| v.clients.get_mut(&id));
                if let Some(c) = known {
                    c.channel = channel;
                }
            }
            Event::Server(msg) if !concerns_desk(&msg) => {}
            Event::Disconnected { reason, .. } => self.desk_lost(&reason),
            // Dépôts et téléchargements d'images compris.
            event => {
                self.flip();
                self.handle_event(event);
                self.flip();
            }
        }
    }

    /// Le serveur refuse ses réglages, ou la connexion s'est coupée.
    fn desk_lost(&mut self, reason: &str) {
        let Some(m) = &mut self.managing else { return };
        m.session = None;
        if reason.contains("plus administrateur") && self.settings.admin_of.remove(&m.address) {
            self.settings.save();
        }
        if !m.opened {
            m.problem = Some(plain::connection(reason, &m.address));
            return;
        }
        let name = m.view.as_ref().map_or(&m.name, |v| &v.name).clone();
        self.desk = None;
        self.room = None;
        self.managing = None;
        let why = te(reason);
        self.toast(
            tf!("Les réglages de {} se sont fermés : {}", name, why),
            true,
        );
    }

    /// En attendant ses réglages, ou s'ils ne s'ouvrent pas.
    pub(super) fn ui_managing(&mut self, ctx: &egui::Context) {
        if self.desk.is_some() || self.room.is_some() {
            return;
        }
        let Some(m) = &self.managing else { return };
        let (address, name, problem) = (m.address.clone(), m.name.clone(), m.problem.clone());
        let (mut again, mut enter) = (false, false);
        let (open, _) = form::window(
            ctx,
            "reglages-serveur",
            &name,
            &[],
            &mut 0,
            true,
            None,
            None,
            |ui, tab| {
                if tab.is_none() {
                    return self.ui_desk_bar(ui);
                }
                self.server_avatar(ui, &address, &name, 76.0);
                ui.add_space(6.0);
                form::subject(ui, &name, "", false);
                let Some(problem) = &problem else {
                    form::banner(ui, "", tr("On ouvre ses réglages…"), "");
                    return;
                };
                plain::show(ui, problem);
                form::ending(ui, |ui| {
                    again = Btn::main(tr("Réessayer")).show(ui);
                    enter = Btn::plain(tr("Entrer sur le serveur")).show(ui);
                });
            },
        );
        if open && !again && !enter {
            return;
        }
        let Some(m) = self.managing.take() else {
            return;
        };
        if again {
            self.manage(m.address, m.password, m.name);
        } else if enter {
            self.enter_for_settings(ctx, m.address, m.password);
        }
    }
}

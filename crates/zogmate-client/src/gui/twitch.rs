//! Streams Twitch des autres, regardés dans Zogmate comme un partage d'écran.
//!
//! L'image vient du lecteur officiel de Twitch : une page web posée sur la
//! tuile (`web`). Rien ne doit le recouvrir, donc il s'efface dès qu'un menu ou
//! une fenêtre de Zogmate passe devant.

use super::i18n::{te, tr};
use super::icons;
use super::theme::{self, pal};
use super::{App, tinted};
use eframe::egui::{self, Color32, RichText};
use std::collections::{BTreeSet, HashMap, HashSet};
use zogmate_proto::{ClientId, ClientMsg, twitch_channel};

#[cfg(windows)]
#[path = "twitch/web.rs"]
mod web;
/// Seul Windows a de quoi montrer une page web dans une fenêtre.
#[cfg(not(windows))]
#[path = "twitch/none.rs"]
mod web;

/// Un stream Twitch a sa propre tuile : la personne, plus ce bit.
pub const TWITCH: ClientId = 1 << 30;

/// Violet de Twitch.
pub const PURPLE: Color32 = Color32::from_rgb(0x91, 0x46, 0xff);

pub fn is_twitch(tile: ClientId) -> bool {
    tile & TWITCH != 0
}

pub fn address(channel: &str) -> String {
    format!("https://www.twitch.tv/{channel}")
}

#[derive(Default)]
pub struct Twitch {
    /// Personnes dont je regarde le stream.
    pub watched: BTreeSet<ClientId>,
    /// Lecteurs ouverts : chacun avec sa chaîne.
    players: HashMap<ClientId, (String, web::Player)>,
    /// Lecteurs montrés pendant cette image.
    shown: BTreeSet<ClientId>,
    /// Ma chaîne, en cours de saisie dans les réglages.
    draft: Option<String>,
    wrong: bool,
}

impl Twitch {
    /// Le stream où l'on vient de cliquer, dans son lecteur.
    pub(super) fn clicked(&self) -> Option<ClientId> {
        let mut players = self.players.iter();
        players.find_map(|(id, (_, p))| p.clicked().then_some(*id))
    }

    /// Ferme les pages des lecteurs : elles se rouvrent à l'image suivante. Faux
    /// s'il n'y en a pas.
    pub(super) fn reopen(&mut self) -> bool {
        let any = !self.players.is_empty();
        self.players.clear();
        any
    }

    /// Fait taire les lecteurs dont la tuile n'est pas dans `heard`.
    pub(super) fn listen(&mut self, heard: &HashSet<ClientId>) {
        for (id, (_, player)) in &mut self.players {
            player.listen(heard.contains(&(id | TWITCH)));
        }
    }
}

impl super::ServerView {
    /// Chaîne Twitch d'une personne.
    pub(super) fn twitch_of(&self, identity: &str) -> Option<&str> {
        self.twitch.as_ref()?.get(identity).map(String::as_str)
    }

    /// Cette personne est-elle en direct sur Twitch ?
    pub(super) fn on_twitch(&self, identity: &str) -> bool {
        self.twitch_of(identity)
            .is_some_and(|c| self.twitch_live.iter().any(|l| l == c))
    }
}

impl App {
    pub(super) fn unwatch_twitch(&mut self, id: ClientId) {
        self.twitch.watched.remove(&id);
        self.twitch.players.remove(&id);
    }

    /// Tuiles des streams regardés, parmi les personnes encore là.
    pub(super) fn twitch_tiles(&mut self) -> Vec<ClientId> {
        let Some(v) = &self.view else {
            self.twitch.watched.clear();
            return Vec::new();
        };
        self.twitch.watched.retain(|id| {
            let c = v.clients.get(id);
            c.is_some_and(|c| v.twitch_of(&c.identity).is_some())
        });
        self.twitch.watched.iter().map(|id| id | TWITCH).collect()
    }

    /// À la fin de chaque image : cache les lecteurs qui n'ont plus de place à
    /// l'écran, et ferme ceux qu'on ne regarde plus.
    pub(super) fn twitch_tick(&mut self) {
        let t = &mut self.twitch;
        let shown = std::mem::take(&mut t.shown);
        t.players.retain(|id, _| t.watched.contains(id));
        for (id, (_, player)) in &mut t.players {
            if !shown.contains(id) {
                player.hide();
            }
        }
    }

    /// Le lecteur, dans ce rectangle de la fenêtre en cours.
    pub(super) fn ui_twitch_player(&mut self, ui: &mut egui::Ui, rect: egui::Rect, id: ClientId) {
        let channel = self.view.as_ref().and_then(|v| {
            let c = v.clients.get(&id)?;
            v.twitch_of(&c.identity).map(String::from)
        });
        let Some(channel) = channel else { return };
        let covered = covered(ui, rect);
        let players = &mut self.twitch.players;
        if players.get(&id).is_some_and(|(c, _)| *c != channel) {
            players.remove(&id);
        }
        let (_, player) = players
            .entry(id)
            .or_insert_with(|| (channel.clone(), web::Player::new(&channel, ui.ctx())));
        let state = if covered {
            Ok(false)
        } else {
            player.place(
                self.stage.window_title(),
                rect * ui.ctx().pixels_per_point(),
            )
        };
        if !covered {
            self.twitch.shown.insert(id);
        }
        let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        inside.set_clip_rect(rect.intersect(ui.clip_rect()));
        let note = |ui: &mut egui::Ui, text: &str| {
            ui.label(RichText::new(text).color(Color32::from_gray(170)));
        };
        inside.vertical_centered(|ui| {
            ui.add_space((rect.height() / 2.0 - 30.0).max(6.0));
            match state {
                Ok(true) => {}
                Ok(false) if covered => {
                    note(ui, tr("Le stream revient dès que rien ne le recouvre"))
                }
                Ok(false) => note(ui, tr("Ouverture du stream…")),
                Err(e) => {
                    note(ui, &te(&e));
                    ui.add_space(8.0);
                    let text = RichText::new(tr("Regarder dans le navigateur")).color(theme::INK);
                    if tinted(ui, true, PURPLE, egui::Button::new(text)).clicked() {
                        let _ = open::that(address(&channel));
                    }
                }
            }
        });
    }

    /// Donne ma chaîne au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_twitch(&mut self) {
        let Some(v) = &self.view else { return };
        let Some(mine) = &self.settings.twitch else {
            return;
        };
        if v.twitch.is_some() && v.twitch_of(&self.my_identity).unwrap_or_default() != mine {
            self.send(ClientMsg::SetTwitch(mine.clone()));
        }
    }

    /// Ma chaîne, dans les réglages du profil.
    pub(super) fn ui_twitch_settings(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        ui.label(super::bold(tr("Ma chaîne Twitch"), 13.5));
        let saved = self.settings.twitch.clone().unwrap_or_default();
        let mut draft = self.twitch.draft.take().unwrap_or_else(|| saved.clone());
        ui.horizontal(|ui| {
            let field = egui::TextEdit::singleline(&mut draft)
                .hint_text(tr("Nom ou adresse de la chaîne"))
                .desired_width((ui.available_width() - 130.0).min(260.0))
                .margin(egui::vec2(8.0, 6.0))
                .char_limit(80);
            let r = ui.add(field);
            let changed = draft.trim() != saved;
            let ink = if changed { theme::INK } else { p.dim };
            let b = egui::Button::new(RichText::new(tr("Enregistrer")).color(ink));
            let tint = if changed { p.accent } else { p.raised };
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (tinted(ui, changed, tint, b).clicked() || enter) && changed {
                let empty = draft.trim().is_empty();
                match twitch_channel(&draft) {
                    None if !empty => self.twitch.wrong = true,
                    channel => {
                        self.twitch.wrong = false;
                        draft = channel.unwrap_or_default();
                        self.settings.twitch = Some(draft.clone());
                        self.settings.save();
                        self.send_twitch();
                    }
                }
            }
        });
        let known = self.view.as_ref().is_none_or(|v| v.twitch.is_some());
        let (text, ink) = if self.twitch.wrong {
            (tr("Ce n'est pas le nom d'une chaîne Twitch."), p.red)
        } else if !known {
            (
                tr("Ce serveur ne connaît pas encore Twitch : il faut qu'il passe à la 0.21."),
                p.dim,
            )
        } else {
            (
                tr("Quand tu es en direct, les autres peuvent regarder ton stream dans Zogmate."),
                p.dim,
            )
        };
        ui.label(RichText::new(text).color(ink).small());
        self.twitch.draft =
            Some(draft).filter(|d| *d != self.settings.twitch.clone().unwrap_or_default());
    }

    /// Sa chaîne, dans la carte d'une personne.
    pub(super) fn ui_twitch_card(
        &self,
        ui: &mut egui::Ui,
        identity: &str,
        id: Option<ClientId>,
        actions: &mut Vec<super::Action>,
    ) {
        let Some(v) = &self.view else { return };
        let Some(channel) = v.twitch_of(identity) else {
            return;
        };
        let width = egui::vec2(ui.available_width(), 30.0);
        if let Some(id) = id.filter(|_| v.on_twitch(identity)) {
            let text = icons::text_sized(
                icons::LIVE,
                tr("Regarder son stream Twitch"),
                13.5,
                Some(theme::INK),
            );
            let b = egui::Button::new(text).min_size(width);
            if tinted(ui, true, PURPLE, b).clicked() {
                actions.push(super::Action::WatchTwitch(id));
            }
            return;
        }
        let ink = theme::mix(PURPLE, pal().strong, 0.35);
        let text = icons::text_sized(
            icons::LIVE,
            &format!("twitch.tv/{channel}"),
            13.0,
            Some(ink),
        );
        let link = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
        let link = link.on_hover_cursor(egui::CursorIcon::PointingHand);
        if link
            .on_hover_text(tr("Ouvrir la chaîne dans le navigateur"))
            .clicked()
        {
            let _ = open::that(address(channel));
        }
    }
}

/// Quelque chose de Zogmate passe-t-il devant ce rectangle ?
fn covered(ui: &egui::Ui, rect: egui::Rect) -> bool {
    let mine = ui.layer_id();
    ui.ctx().memory(|m| {
        let layers: Vec<egui::LayerId> = m.layer_ids().collect();
        let above = layers.iter().skip_while(|l| **l != mine).skip(1);
        above.filter(|l| l.order != egui::Order::Debug).any(|l| {
            let seen = m.areas().is_visible(l);
            seen && m.area_rect(l.id).is_some_and(|r| r.intersects(rect))
        })
    })
}

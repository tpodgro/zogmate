//! Plusieurs personnes à la fois : Maj + clic les choisit, dans l'arbre, la liste
//! des membres ou autour du feu, puis on agit sur toutes d'un seul coup.

use super::i18n::tr;
use super::theme::{self, pal};
use super::{Action, App, ServerView, ban, can_ban, can_kick, can_move, can_muzzle, emoji, icons};
use eframe::egui;
use zogmate_client::audio::Controls;
use zogmate_proto::{ChannelId, ClientId, ClientInfo, ClientMsg};

/// Maj + clic : choisit la personne au lieu d'ouvrir son profil. Vrai si le clic
/// est pris ; un bot ne se choisit pas, mais n'ouvre pas sa carte non plus.
pub fn clicked(r: &egui::Response, v: &ServerView, c: &ClientInfo, acts: &mut Vec<Action>) -> bool {
    let taken = r.clicked() && r.ctx.input(|i| i.modifiers.shift);
    if taken && !v.is_bot(c) {
        acts.push(Action::Pick(c.id));
    }
    taken
}

/// La coche posée sur la flamme d'une personne choisie.
pub fn badge(painter: &egui::Painter, center: egui::Pos2, radius: f32) {
    painter.circle_filled(center, radius + 1.5, pal().panel);
    painter.circle_filled(center, radius, theme::ORANGE);
    icons::paint(painter, icons::CHECK, center, radius * 1.7, theme::INK);
}

impl ServerView {
    /// Les personnes choisies, par ordre alphabétique.
    fn chosen(&self) -> Vec<&ClientInfo> {
        let ids = self.picked.iter();
        let mut list: Vec<_> = ids.filter_map(|id| self.clients.get(id)).collect();
        list.sort_by_key(|c| (c.nickname.to_lowercase(), c.id));
        list
    }

    /// Cette personne fait-elle partie d'un groupe choisi ?
    pub fn grouped(&self, id: ClientId) -> bool {
        self.picked.len() > 1 && self.picked.contains(&id)
    }

    /// Qui l'on emporte en faisant glisser cette personne : elle seule, ou avec
    /// elle toutes celles choisies que je peux déplacer.
    pub fn carried(&self, id: ClientId) -> Vec<ClientId> {
        if !self.grouped(id) {
            return vec![id];
        }
        let list = self.chosen().into_iter();
        list.filter(|c| c.id == self.me || can_move(self, c))
            .map(|c| c.id)
            .collect()
    }

    /// « Léa », ou « 3 personnes ».
    pub fn crowd(&self, ids: &[ClientId]) -> String {
        match ids {
            [id] => self.nick(*id),
            _ => tf!("{} personnes", ids.len()),
        }
    }

    /// Leurs pseudos, à la suite.
    pub fn names(&self, ids: &[ClientId]) -> String {
        let names: Vec<_> = ids.iter().map(|id| self.nick(*id)).collect();
        names.join(", ")
    }

    /// Celles, parmi les personnes choisies, sur qui cette action est permise.
    fn among(&self, may: impl Fn(&ServerView, &ClientInfo) -> bool) -> Vec<ClientId> {
        let list = self.chosen().into_iter();
        list.filter(|c| may(self, c)).map(|c| c.id).collect()
    }

    fn kickable(&self) -> Vec<ClientId> {
        self.among(|v, c| c.id != v.me && can_kick(v, c))
    }

    fn bannable(&self) -> Vec<ClientId> {
        self.among(|v, c| c.id != v.me && can_ban(v, c))
    }

    fn movable(&self) -> Vec<ClientId> {
        self.among(|v, c| c.id == v.me || can_move(v, c))
    }

    /// Ceux de ce groupe qui ne sont pas déjà dans ce canal.
    pub fn elsewhere(&self, ids: &[ClientId], channel: ChannelId) -> Vec<ClientId> {
        let away = |id: &ClientId| self.clients.get(id).is_some_and(|c| c.channel != channel);
        ids.iter().copied().filter(away).collect()
    }
}

/// Les canaux où envoyer ces personnes.
fn channels(ui: &mut egui::Ui, v: &ServerView, ids: &[ClientId], actions: &mut Vec<Action>) {
    for target in v.channels.values() {
        let going = v.elsewhere(ids, target.id);
        if going.is_empty() || v.text_only(target.id) || v.locked_out(target.id) {
            continue;
        }
        if emoji::item(ui, icons::VOLUME, &target.name).clicked() {
            actions.push(Action::Move(going, target.id));
            ui.close();
        }
    }
}

/// Ce qu'on peut faire du groupe. Chaque ligne dit combien de personnes elle
/// touche : je n'ai pas forcément les mêmes droits sur toutes.
pub fn menu(ui: &mut egui::Ui, v: &ServerView, controls: &Controls, actions: &mut Vec<Action>) {
    ui.set_max_width(310.0);
    let all = v.among(|_, _| true);
    emoji::title(ui, &v.crowd(&all), 14.5);
    if all.len() > 1 {
        emoji::paragraph(ui, &v.names(&all), 13.0, pal().dim);
    }
    ui.separator();
    let going = v.movable();
    if !going.is_empty() {
        let label = tf!("Déplacer {} vers", v.crowd(&going));
        ui.menu_button(icons::text(icons::MOVE, &label), |ui| {
            channels(ui, v, &going, actions);
        });
    }
    let quiet = v.among(can_muzzle);
    if !quiet.is_empty() {
        let on = quiet.iter().all(|id| v.muzzled.contains(id));
        let label = if on {
            tf!("Rendre la parole à {}", v.crowd(&quiet))
        } else {
            tf!("Couper le micro de {} pour tous", v.crowd(&quiet))
        };
        let icon = if on { icons::MIC } else { icons::MIC_OFF };
        if icons::item(ui, icon, &label).clicked() {
            for client in quiet {
                if v.muzzled.contains(&client) == on {
                    actions.push(Action::Send(ClientMsg::Muzzle { client, on: !on }));
                }
            }
            ui.close();
        }
    }
    let ranked = v.among(|v, c| c.id != v.me && v.may_assign(v.key_of(c)));
    if !ranked.is_empty() {
        let label = tf!("Rôle de {}", v.crowd(&ranked));
        ui.menu_button(icons::text(icons::SHIELD, &label), |ui| {
            let roles = v.role_order().into_iter().rev();
            for role in roles.filter(|r| v.may_assign(*r)) {
                let has = |id: &ClientId| v.clients.get(id).is_some_and(|c| v.key_of(c) == role);
                let icon = if ranked.iter().all(has) {
                    icons::CHECK
                } else {
                    ""
                };
                if emoji::item(ui, icon, &v.role_name(role)).clicked() {
                    let others = ranked.iter().filter(|id| !has(id));
                    actions.extend(others.map(|id| Action::SetRole(*id, role)));
                    ui.close();
                }
            }
        });
    }
    // Sans aucun droit sur le serveur, il reste au moins mes propres oreilles.
    let others = v.among(|v, c| c.id != v.me);
    if !others.is_empty() {
        let off = others.iter().all(|id| controls.user_volume(*id) <= 0.0);
        let (icon, label) = if off {
            (icons::VOLUME, tr("Réactiver le son"))
        } else {
            (icons::VOLUME_OFF, tr("Couper pour toi seulement"))
        };
        if icons::item(ui, icon, label).clicked() {
            actions.push(Action::Hush(others, !off));
            ui.close();
        }
    }
    let (kicked, banned) = (v.kickable(), v.bannable());
    if !kicked.is_empty() || !banned.is_empty() {
        ui.separator();
    }
    if !kicked.is_empty()
        && icons::danger(ui, icons::LEAVE, &tf!("Expulser {}", v.crowd(&kicked))).clicked()
    {
        actions.push(Action::Kick(kicked));
        ui.close();
    }
    if !banned.is_empty()
        && icons::danger(ui, icons::BLOCK, &tf!("Bannir {}", v.crowd(&banned))).clicked()
    {
        actions.push(Action::Ban(ban::Target::Server(banned)));
        ui.close();
    }
    ui.separator();
    if icons::item(ui, icons::CLOSE, tr("Tout désélectionner")).clicked() {
        actions.push(Action::Unpick);
        ui.close();
    }
}

/// La barre sous les canaux, tant que quelqu'un est choisi.
pub fn bar(ui: &mut egui::Ui, v: &ServerView, controls: &Controls, actions: &mut Vec<Action>) {
    let p = pal();
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if icons::button(ui, icons::CLOSE, tr("Tout désélectionner")).clicked() {
                actions.push(Action::Unpick);
            }
            let more = icons::button(ui, icons::MORE, tr("Autres actions"));
            egui::Popup::menu(&more).show(|ui| menu(ui, v, controls, actions));
            let banned = v.bannable();
            if !banned.is_empty() {
                let tip = tf!("Bannir {}", v.crowd(&banned));
                if icons::button_with(ui, icons::BLOCK, &tip, 28.0, Some(p.red), false).clicked() {
                    actions.push(Action::Ban(ban::Target::Server(banned)));
                }
            }
            let kicked = v.kickable();
            if !kicked.is_empty() {
                let tip = tf!("Expulser {}", v.crowd(&kicked));
                if icons::button_with(ui, icons::LEAVE, &tip, 28.0, Some(p.red), false).clicked() {
                    actions.push(Action::Kick(kicked));
                }
            }
            let going = v.movable();
            if !going.is_empty() {
                let tip = tf!("Déplacer {} vers", v.crowd(&going));
                let r = icons::button(ui, icons::MOVE, &tip);
                egui::Popup::menu(&r).show(|ui| {
                    ui.set_max_width(260.0);
                    channels(ui, v, &going, actions);
                });
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let text = v.picked.len().to_string();
                let text = icons::text_sized(icons::PEOPLE, &text, 15.0, Some(p.strong));
                ui.add(egui::Label::new(text).truncate())
                    .on_hover_text(v.names(&v.among(|_, _| true)));
            });
        });
    });
}

impl App {
    /// Échap oublie les personnes choisies, si rien d'autre ne l'attend.
    pub(super) fn unpick_on_escape(&mut self, ctx: &egui::Context) {
        let Some(v) = self.view.as_mut().filter(|v| !v.picked.is_empty()) else {
            return;
        };
        let busy = !matches!(self.dialog, super::Dialog::None)
            || egui::Popup::is_any_open(ctx)
            || ctx.memory(|m| m.focused().is_some())
            || self.settings_open;
        if !busy && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            v.picked.clear();
        }
    }

    /// Envoie ces personnes dans un canal ; m'y envoyer, c'est y entrer.
    pub(super) fn move_all(&mut self, ids: &[ClientId], channel: ChannelId) {
        let Some(v) = &mut self.view else { return };
        let me = v.me;
        v.picked.retain(|id| !ids.contains(id));
        for &client in ids.iter().filter(|id| **id != me) {
            self.send(ClientMsg::Move { client, channel });
        }
        if ids.contains(&me) {
            self.apply(Action::Join(channel));
        }
    }

    /// Coupe ces voix pour moi seulement, ou me les rend.
    pub(super) fn hush(&mut self, ids: &[ClientId], off: bool) {
        for &id in ids {
            let known = self.view.as_ref().and_then(|v| v.clients.get(&id));
            let Some(identity) = known.map(|c| c.identity.clone()) else {
                continue;
            };
            if (self.controls.user_volume(id) > 0.0) == off {
                self.controls.toggle_user_mute(id);
                self.note_volume(id, &identity);
            }
        }
    }
}

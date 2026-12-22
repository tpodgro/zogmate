//! Rôles ajoutés, verrou et « Ne pas déranger » d'un canal, canal AFK.
use crate::i18n::tr;
use crate::theme::pal;
use crate::{Action, ServerView, bold, emoji, i18n, icons, profile};
use eframe::egui::{self, Color32, RichText};
use zogmate_proto::{
    ChannelId, ChannelRule, ChannelSilence, ClientInfo, CustomRole, Permissions, Role, RoleKey,
    RoleStyle,
};

pub const NO_POKE_QUIET: &str =
    "Cette personne est dans un canal « Ne pas déranger » : seuls ceux qui y sont peuvent la poker";
pub const LOCKED: &str = "Ce canal est verrouillé : votre rôle ne permet pas d'y entrer.";

pub fn color_of(style: &RoleStyle) -> Color32 {
    let c = style.color;
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

/// Prochain numéro libre pour un rôle ajouté.
pub fn free_key(roles: &[CustomRole]) -> Option<RoleKey> {
    if roles.len() >= zogmate_proto::MAX_CUSTOM_ROLES {
        return None;
    }
    (zogmate_proto::FIRST_CUSTOM_ROLE..=u8::MAX).find(|k| !roles.iter().any(|r| r.id == *k))
}

impl ServerView {
    /// Rôle précis de quelqu'un.
    pub fn key_of(&self, c: &ClientInfo) -> RoleKey {
        match self.role_keys.get(&c.id) {
            Some(k) if self.custom_role(*k).is_some() => *k,
            _ => c.role as RoleKey,
        }
    }

    pub fn my_key(&self) -> RoleKey {
        self.my().map_or(0, |c| self.key_of(c))
    }

    fn custom_role(&self, key: RoleKey) -> Option<&CustomRole> {
        self.custom_roles.iter().find(|r| r.id == key)
    }

    fn style(&self, key: RoleKey) -> Option<&RoleStyle> {
        match self.custom_role(key) {
            Some(r) => Some(&r.style),
            None => self.roles.get(key as usize),
        }
    }

    /// Nom donné à un rôle sur ce serveur.
    pub fn role_name(&self, key: RoleKey) -> String {
        match self.style(key) {
            // Les noms par défaut du serveur sont en français.
            Some(s) => i18n::td(&s.name),
            None => tr("Membre").into(),
        }
    }

    pub fn role_color(&self, key: RoleKey) -> Color32 {
        self.style(key).map_or(pal().dim, color_of)
    }

    /// Tous les rôles, du plus au moins important.
    pub fn role_order(&self) -> Vec<RoleKey> {
        let customs = |base: Role| {
            self.custom_roles
                .iter()
                .filter(move |r| r.base == base)
                .map(|r| r.id)
        };
        let mut keys = vec![Role::Admin as RoleKey];
        keys.extend(customs(Role::Moderator));
        keys.push(Role::Moderator as RoleKey);
        keys.extend(customs(Role::Member));
        keys.push(Role::Member as RoleKey);
        keys
    }

    /// Ma force suffit-elle à agir sur cette personne ? Il faut dépasser la
    /// protection de son rôle ; un administrateur est intouchable.
    pub fn overcomes(&self, power: u8, c: &ClientInfo) -> bool {
        let protection = match c.role {
            Role::Admin => zogmate_proto::ADMIN_PROTECTION,
            _ => self.style(self.key_of(c)).map_or(0, |s| s.protection),
        };
        Permissions::overcomes(power, protection)
    }

    /// Pourquoi on ne peut pas poker cette personne en ce moment.
    pub fn no_poke(&self, c: &ClientInfo) -> Option<&'static str> {
        if c.sharing {
            Some(tr(profile::NO_POKE))
        } else if c.channel != self.my_channel() && self.quiet(c.channel) {
            Some(tr(NO_POKE_QUIET))
        } else {
            None
        }
    }

    pub fn quiet(&self, channel: ChannelId) -> bool {
        self.channel_rules.get(&channel).is_some_and(|r| r.quiet)
    }

    pub fn lock(&self, channel: ChannelId) -> Option<&Vec<RoleKey>> {
        self.channel_rules.get(&channel)?.lock.as_ref()
    }

    /// Ce canal est verrouillé et mon rôle ne l'ouvre pas.
    pub fn locked_out(&self, channel: ChannelId) -> bool {
        self.my_role() != Role::Admin
            && self
                .lock(channel)
                .is_some_and(|l| !l.contains(&self.my_key()))
    }

    /// Rôles qui passent un verrou posé en un clic : les modérateurs, et moi.
    pub fn default_lock(&self) -> Vec<RoleKey> {
        let mut keys = vec![Role::Moderator as RoleKey];
        let customs = self.custom_roles.iter();
        keys.extend(customs.filter(|r| r.base == Role::Moderator).map(|r| r.id));
        let mine = self.my_key();
        if mine != Role::Admin as RoleKey && !keys.contains(&mine) {
            keys.push(mine);
        }
        keys
    }

    fn rule(&self, channel: ChannelId) -> ChannelRule {
        let known = self.channel_rules.get(&channel).cloned();
        known.unwrap_or(ChannelRule {
            channel,
            quiet: false,
            lock: None,
        })
    }

    pub fn silence(&self, channel: ChannelId) -> ChannelSilence {
        let known = self.silences.get(&channel).copied();
        known.unwrap_or(ChannelSilence {
            channel,
            text: false,
            voice: false,
        })
    }

    /// Les messages sont désactivés ici, et mon rôle n'y échappe pas.
    pub fn text_off(&self, channel: ChannelId) -> bool {
        self.silence(channel).text
            && self.my_role() < Role::Moderator
            && !self.perms.manage_channels
    }

    /// Puis-je regarder les partages d'écran de ce canal ? Depuis un autre
    /// canal, il faut avoir de quoi y entrer.
    pub fn may_watch(&self, channel: ChannelId) -> bool {
        self.my_channel() == channel
            || self.listening.get(&self.me) == Some(&channel)
            || self.far_watch
                && !self.locked_out(channel)
                && (self.my_role() >= Role::Moderator
                    || self.unlocked.contains(&channel)
                    || self.channels.get(&channel).is_some_and(|c| !c.has_password))
    }

    /// Entrées du menu d'un canal.
    pub fn rule_menu(&self, ui: &mut egui::Ui, channel: ChannelId, actions: &mut Vec<Action>) {
        let mut rule = self.rule(channel);
        let locked = rule.lock.is_some();
        if icons::check(ui, icons::LOCKED, tr("Verrouillé"), locked)
            .on_hover_text(tr(
                "Plus personne ne peut entrer, sauf les rôles choisis dans « Modifier le canal ». \
                 Ceux qui y sont déjà restent.",
            ))
            .clicked()
        {
            rule.lock = (!locked).then(|| self.default_lock());
            actions.push(Action::SetRule(rule));
            return ui.close();
        }
        if icons::check(ui, icons::QUIET, tr("Ne pas déranger"), rule.quiet)
            .on_hover_text(tr(NO_POKE_HERE))
            .clicked()
        {
            rule.quiet = !rule.quiet;
            actions.push(Action::SetRule(rule));
            return ui.close();
        }
        if !self.far_watch {
            return;
        }
        let mut silence = self.silence(channel);
        if icons::check(ui, icons::FORUM, tr(TEXT_OFF), silence.text)
            .on_hover_text(tr(TEXT_OFF_TIP))
            .clicked()
        {
            silence.text = !silence.text;
            actions.push(Action::SetSilence(silence));
            return ui.close();
        }
        if !self.text_only(channel)
            && icons::check(ui, icons::MIC_OFF, tr(VOICE_OFF), silence.voice)
                .on_hover_text(tr(VOICE_OFF_TIP))
                .clicked()
        {
            silence.voice = !silence.voice;
            actions.push(Action::SetSilence(silence));
            ui.close();
        }
    }
}

const NO_POKE_HERE: &str = "Impossible de poker les personnes de ce canal, sauf entre elles";
const TEXT_OFF: &str = "Messages interdits";
const TEXT_OFF_TIP: &str =
    "Personne ne peut écrire dans ce canal, sauf ceux qui peuvent gérer les canaux";
const VOICE_OFF: &str = "Voix interdite";
const VOICE_OFF_TIP: &str = "Personne n'est entendu dans ce canal, et le soundboard y est coupé. \
     Le son des partages d'écran et les chuchotements passent.";

/// Règles d'un canal en cours de modification.
#[derive(Clone, PartialEq)]
pub struct RuleEdit(pub ChannelRule, pub ChannelSilence);

impl RuleEdit {
    pub fn new(v: &ServerView, channel: ChannelId) -> Self {
        Self(v.rule(channel), v.silence(channel))
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, v: &ServerView, text_only: bool) {
        let Self(rule, silence) = self;
        if v.far_watch {
            ui.checkbox(&mut silence.text, tr(TEXT_OFF))
                .on_hover_text(tr(TEXT_OFF_TIP));
            if !text_only {
                ui.checkbox(&mut silence.voice, tr(VOICE_OFF))
                    .on_hover_text(tr(VOICE_OFF_TIP));
            }
        }
        ui.checkbox(&mut rule.quiet, tr("Ne pas déranger"))
            .on_hover_text(tr(NO_POKE_HERE));
        let mut locked = rule.lock.is_some();
        if ui
            .checkbox(&mut locked, tr("Verrouillé"))
            .on_hover_text(tr("Plus personne ne peut entrer, sauf les rôles cochés"))
            .changed()
        {
            rule.lock = locked.then(|| v.default_lock());
        }
        let Some(keys) = &mut rule.lock else { return };
        ui.indent("verrou", |ui| {
            ui.label(
                RichText::new(tr("Peuvent quand même entrer, avec les administrateurs :"))
                    .color(pal().dim)
                    .small(),
            );
            ui.horizontal_wrapped(|ui| {
                for key in v.role_order() {
                    if key == Role::Admin as RoleKey {
                        continue;
                    }
                    let mut on = keys.contains(&key);
                    let name = RichText::new(v.role_name(key)).color(v.role_color(key));
                    if ui.checkbox(&mut on, name).changed() {
                        keys.retain(|k| *k != key);
                        if on {
                            keys.push(key);
                        }
                    }
                }
            });
        });
    }
}

/// Réglages du serveur ajoutés par le protocole 11, en cours de modification.
#[derive(Clone, PartialEq)]
pub struct Extra {
    pub roles: Vec<CustomRole>,
    pub afk: bool,
    pub afk_minutes: u16,
    pub afk_channel: Option<ChannelId>,
    pub board: bool,
    /// Canaux où l'on peut envoyer les personnes inactives.
    channels: Vec<(ChannelId, String)>,
}

impl Extra {
    pub fn new(v: &ServerView) -> Self {
        let (minutes, channel) = v.afk;
        let mut channels: Vec<_> = v
            .channels
            .values()
            .filter(|c| c.permanent && !v.text_only(c.id))
            .collect();
        channels.sort_by_key(|c| (c.position, c.id));
        let afk_channel = channel.filter(|id| v.channels.contains_key(id));
        Self {
            roles: v.custom_roles.clone(),
            afk: minutes > 0 && afk_channel.is_some(),
            afk_minutes: if minutes > 0 { minutes } else { 30 },
            afk_channel,
            board: v.board.as_ref().is_none_or(|b| b.enabled),
            channels: channels.iter().map(|c| (c.id, c.name.clone())).collect(),
        }
    }

    /// Onglet « Options ».
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        ui.label(bold(tr("Personnes inactives"), 14.5));
        ui.checkbox(
            &mut self.afk,
            tr("Déplacer les personnes inactives dans un canal"),
        );
        ui.add_enabled_ui(self.afk, |ui| {
            egui::Grid::new("srv_afk")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label(tr("Après"));
                    ui.add(
                        egui::DragValue::new(&mut self.afk_minutes)
                            .range(1..=24 * 60)
                            .suffix(tr(" min d'inactivité")),
                    );
                    ui.end_row();
                    ui.label(tr("Vers le canal"));
                    let known = self.afk_channel;
                    let name = self.channels.iter().find(|(id, _)| Some(*id) == known);
                    let new = tr("Nouveau canal « AFK »");
                    egui::ComboBox::from_id_salt("afk")
                        .width(240.0)
                        .selected_text(name.map_or(new, |(_, n)| n.as_str()))
                        .show_ui(ui, |ui| {
                            for (id, name) in &self.channels {
                                ui.selectable_value(&mut self.afk_channel, Some(*id), name);
                            }
                            if !self.channels.iter().any(|(_, n)| n == "AFK") {
                                ui.selectable_value(&mut self.afk_channel, None, new);
                            }
                        });
                    ui.end_row();
                });
        });
        ui.label(
            RichText::new(tr(
                "Est inactif qui ne parle pas, n'écrit pas et ne touche ni à son clavier ni à sa \
                 souris. Une personne qui partage son écran ou regarde un partage n'est jamais \
                 déplacée.",
            ))
            .color(p.dim)
            .small(),
        );
        ui.add_space(12.0);
        ui.label(bold(tr("Soundboard"), 14.5));
        ui.checkbox(&mut self.board, tr("Soundboard activé sur ce serveur"));
    }
}

/// Carte d'un rôle dans l'onglet « Rôles ».
pub enum RoleAct {
    Duplicate,
    Remove,
}

pub fn role_card(
    ui: &mut egui::Ui,
    id: &str,
    style: &mut RoleStyle,
    hint: &str,
    duplicate: Option<bool>,
    removable: bool,
) -> Option<RoleAct> {
    let p = pal();
    let mut act = None;
    egui::Frame::new()
        .fill(p.raised)
        .corner_radius(10)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let c = color_of(style);
                let mut rgb = [c.r(), c.g(), c.b()];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    style.color = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32;
                }
                ui.scope(|ui| {
                    ui.set_max_width(210.0);
                    emoji::field(ui, id, &mut style.name, 24, "");
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if removable
                        && icons::button(ui, icons::DELETE, tr("Supprimer ce rôle")).clicked()
                    {
                        act = Some(RoleAct::Remove);
                    }
                    if let Some(room) = duplicate {
                        let b = egui::Button::new(icons::text(icons::COPY, tr("Dupliquer")));
                        if ui
                            .add_enabled(room, b)
                            .on_hover_text(tr(
                                "Crée un rôle avec la même couleur et les mêmes permissions",
                            ))
                            .clicked()
                        {
                            act = Some(RoleAct::Duplicate);
                        }
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(hint).color(p.dim).small()).truncate(),
                        );
                    });
                });
            });
        });
    ui.add_space(4.0);
    act
}

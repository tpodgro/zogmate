//! Réglages d'un serveur et d'un canal : deux fenêtres à rubriques, avec un
//! brouillon enregistré d'un coup.
use super::chat::BannerEdit;
use super::form::{self, Btn, Foot, Page, Section};
use super::i18n::{self, tr};
use super::prefs::POKE_LIMITS;
use super::rules::{self, Extra};
use super::theme::{self, bold, pal};
use super::{Action, App, ServerView, emoji, extras, icons, look};
use eframe::egui::{self, Color32, RichText};
use std::collections::BTreeMap;
use std::path::PathBuf;
use zogmate_client::session::{Command, Deposit};
use zogmate_proto::rights::{self, Access, ChannelAccess, Person, Rights, RoleRule};
use zogmate_proto::{
    ChannelId, ChannelRule, ChannelSilence, ClientMsg, CustomRole, MAX_POWER, Role, RoleKey,
    RolePerms, RoleStyle, ServerSettings,
};

pub const IDENTITY: usize = 0;
const WELCOME: usize = 1;
const LIMITS: usize = 2;
const IDLE: usize = 3;
pub const ROLES: usize = 4;
const STAFF: usize = 5;
const CHANNELS: usize = 6;
pub const BANS: usize = 7;
const BOTS: usize = 8;

/// Comment écrire un bot.
pub const BOT_GUIDE: &str = "https://github.com/tpodgro/zogmate/tree/main/bots";
/// Nom d'un bot, en caractères.
const BOT_NAME: usize = 32;

/// Ce qui s'enregistre d'un coup.
#[derive(Clone, PartialEq)]
struct Draft {
    settings: ServerSettings,
    /// Alias écrit, si le serveur peut en avoir un.
    alias: Option<String>,
    banner: BannerEdit,
    extra: Extra,
    rights: BTreeMap<RoleKey, Rights>,
    /// Force d'entrée des rôles, si le serveur la connaît.
    entry: Option<BTreeMap<RoleKey, u8>>,
}

pub struct ServerEdit {
    now: Draft,
    was: Draft,
    tab: usize,
    /// Rôle affiché.
    role: RoleKey,
    /// Rubrique dont la liste a été demandée au serveur.
    asked: Option<usize>,
    /// Nom du bot à créer.
    bot_name: String,
    /// Bot dont on s'apprête à changer le jeton, ou à le supprimer (`true`).
    bot_sure: Option<(String, bool)>,
}

/// Personnes qu'on peut ajouter à une liste : connectées, amis, puis équipe.
fn people(app: &App) -> Vec<Person> {
    let mut list: Vec<Person> = Vec::new();
    let mut add = |identity: &str, name: &str| {
        if rights::valid_identity(identity) && !list.iter().any(|p| p.identity == identity) {
            list.push(Person {
                identity: identity.into(),
                name: name.into(),
            });
        }
    };
    if let Some(v) = &app.view {
        for c in v.clients.values() {
            add(&c.identity, &c.nickname);
        }
        for s in v.staff.iter().flatten() {
            add(&s.person.identity, &s.person.name);
        }
    }
    for f in &app.settings.friends {
        add(&f.identity, &f.name);
    }
    list.sort_by_key(|p| p.name.to_lowercase());
    list
}

/// Bouton qui déroule des personnes, avec une recherche. Renvoie la choisie.
fn person_menu(ui: &mut egui::Ui, label: &str, from: &[Person]) -> Option<Person> {
    let mut chosen = None;
    let id = ui.id().with(("cherche", label));
    let button = super::plain(ui, icons::text(icons::PERSON_ADD, label));
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(250.0)
        .show(|ui| {
            let mut search: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            emoji::search_field(ui, &mut search, tr("Chercher quelqu'un"));
            ui.add_space(4.0);
            let wanted = search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .max_height(230.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let mut none = true;
                    let known = |p: &&Person| p.name.to_lowercase().contains(&wanted);
                    for p in from.iter().filter(known) {
                        none = false;
                        if emoji::item(ui, icons::PERSON, &p.name).clicked() {
                            chosen = Some(p.clone());
                            ui.close();
                        }
                    }
                    if none {
                        form::note(
                            ui,
                            tr("Personne à ajouter parmi les connectés et tes amis."),
                        );
                    }
                });
            ui.data_mut(|d| d.insert_temp(id, search));
        });
    chosen
}

/// Les invités d'un canal privé qu'on crée.
pub(super) fn guest_list(app: &App, ui: &mut egui::Ui, v: &ServerView, guests: &mut Vec<Person>) {
    let mut from = people(app);
    from.retain(|p| v.my().is_none_or(|me| me.identity != p.identity));
    let hint = tr("Tu y entres toujours, comme les administrateurs du serveur");
    person_list(ui, v, guests, &from, tr("Inviter"), hint);
}

/// Une liste de personnes à compléter ou à vider.
fn person_list(
    ui: &mut egui::Ui,
    v: &ServerView,
    list: &mut Vec<Person>,
    from: &[Person],
    add: &str,
    empty: &str,
) {
    let mut gone = None;
    form::group(ui, "", |ui| {
        for (i, p) in list.iter().enumerate() {
            let online = v.clients.values().find(|c| c.identity == p.identity);
            let name = online.map_or(p.name.as_str(), |c| c.nickname.as_str());
            let sub = if online.is_some() {
                tr("En ligne")
            } else {
                tr("Absent")
            };
            let hint = format!("#{} · {sub}", zogmate_proto::tag_of(&p.identity));
            form::row_from(ui, icons::PERSON, pal().dim, name, &hint, 34.0, |ui| {
                if icons::button(ui, icons::CLOSE, tr("Retirer")).clicked() {
                    gone = Some(i);
                }
            });
        }
        let hint = if list.is_empty() { empty } else { "" };
        let label = if list.is_empty() {
            tr("Personne pour l'instant")
        } else {
            tr("Ajouter quelqu'un")
        };
        form::row(ui, label, hint, 190.0, |ui| {
            let mut free = from.to_vec();
            free.retain(|p| !list.iter().any(|q| q.identity == p.identity));
            if let Some(p) = person_menu(ui, add, &free) {
                list.push(p);
            }
        });
    });
    if let Some(i) = gone {
        list.remove(i);
    }
}

// ---------------------------------------------------------------------------
// Serveur
// ---------------------------------------------------------------------------

impl App {
    /// Ouvre les réglages du serveur. Leur contenu se demande au serveur
    /// quand mon rôle permet de les changer.
    pub(super) fn open_server_desk(&mut self, tab: usize) {
        let Some(v) = &self.view else { return };
        self.desk_tab = tab;
        if v.may(rights::SERVER) {
            self.send(ClientMsg::GetSettings);
        } else {
            self.show_server_desk(ServerSettings {
                name: v.name.clone(),
                ..ServerSettings::default()
            });
        }
    }

    pub(super) fn show_server_desk(&mut self, settings: ServerSettings) {
        let Some(v) = &self.view else { return };
        let mut keys: Vec<RoleKey> = v.role_order();
        keys.retain(|_| v.fine());
        let draft = Draft {
            settings,
            alias: (v.alias.as_ref().filter(|a| a.able))
                .map(|a| a.name.clone().unwrap_or_default()),
            banner: BannerEdit::new(v.banner.as_ref()),
            extra: Extra::new(v),
            rights: keys.into_iter().map(|k| (k, v.rights_of(k))).collect(),
            entry: (v.guards.is_some())
                .then(|| v.entry_powers.iter().map(|(k, p)| (*k, *p)).collect()),
        };
        self.desk = Some(Box::new(ServerEdit {
            was: draft.clone(),
            now: draft,
            tab: std::mem::take(&mut self.desk_tab),
            role: Role::Member as RoleKey,
            asked: None,
            bot_name: String::new(),
            bot_sure: None,
        }));
    }

    /// Des changements attendent-ils d'être enregistrés ?
    pub(super) fn desk_unsaved(&self) -> bool {
        self.desk.as_ref().is_some_and(|d| d.now != d.was)
            || self.room.as_ref().is_some_and(|r| r.now != r.was)
    }

    pub(super) fn desk_banner(&mut self) -> Option<&mut BannerEdit> {
        match (&mut self.desk, &mut self.room) {
            (Some(d), _) => Some(&mut d.now.banner),
            (_, Some(r)) => Some(&mut r.now.banner),
            _ => None,
        }
    }

    pub(super) fn desk_icon(&mut self, id: &str) {
        if let Some(d) = &mut self.desk {
            d.now.settings.icon = Some(id.to_string());
        }
    }

    pub(super) fn ui_server_desk(&mut self, ctx: &egui::Context) {
        let Some(mut desk) = self.desk.take() else {
            return;
        };
        let Some(v) = &self.view else { return };
        let page = |id, icon, label, hint| Page {
            id,
            icon,
            label,
            hint,
            wide: false,
        };
        let mut sections: Vec<Section> = Vec::new();
        if v.may(rights::SERVER) {
            let mut pages = vec![
                page(
                    IDENTITY,
                    icons::SERVER,
                    tr("Identité"),
                    tr("Le nom et les images du serveur"),
                ),
                page(
                    WELCOME,
                    icons::MOOD,
                    tr("Accueil"),
                    tr("Ce que voit une personne qui arrive"),
                ),
                page(
                    LIMITS,
                    icons::LOCK,
                    tr("Accès et limites"),
                    tr("Mot de passe, places et taille des fichiers"),
                ),
            ];
            pages.push(page(
                IDLE,
                icons::RECENT,
                tr("Inactivité"),
                tr("Que faire des personnes qui ne sont plus là"),
            ));
            sections.push((tr("Serveur"), pages));
        }
        let mut pages = Vec::new();
        if v.my_role() == Role::Admin {
            pages.push(page(
                ROLES,
                icons::SHIELD,
                tr("Rôles et droits"),
                tr("Ce que chaque rôle peut faire"),
            ));
        }
        if v.fine() && v.may(rights::ROLES) {
            pages.push(page(
                STAFF,
                icons::PEOPLE,
                tr("Qui a quel rôle"),
                tr("Toute l'équipe, même absente"),
            ));
        }
        if v.may(rights::BAN) {
            pages.push(page(
                BANS,
                icons::BLOCK,
                tr("Bannissements"),
                tr("Les personnes qui ne peuvent plus revenir"),
            ));
        }
        sections.push((tr("Personnes"), pages));
        if v.fine() && v.may(rights::CHANNELS) {
            sections.push((
                tr("Canaux"),
                vec![page(
                    CHANNELS,
                    icons::VOLUME,
                    tr("Accès aux canaux"),
                    tr("Qui entre où, en un coup d'œil"),
                )],
            ));
        }
        if self.settings.developer && v.protocol >= 36 && v.my_role() == Role::Admin {
            sections.push((
                tr("Développeur"),
                vec![page(
                    BOTS,
                    icons::ROBOT,
                    tr("Bots"),
                    tr("Des programmes qui ajoutent des fonctions au serveur"),
                )],
            ));
        }
        if !sections.iter().flat_map(|s| &s.1).any(|p| p.id == desk.tab)
            && let Some(first) = sections.iter().flat_map(|s| &s.1).next()
        {
            desk.tab = first.id;
        }
        if desk.asked != Some(desk.tab) {
            desk.asked = Some(desk.tab);
            match desk.tab {
                STAFF => self.send(ClientMsg::GetStaff),
                BANS => self.send(ClientMsg::ListBans),
                BOTS => self.send(ClientMsg::ListBots),
                _ => {}
            }
        }
        let dirty = desk.now != desk.was;
        let typed = desk.now.alias.as_deref().map_or("", str::trim);
        let ready = desk.now.banner.valid()
            && !desk.now.settings.name.trim().is_empty()
            && (typed.is_empty() || zogmate_proto::alias::clean(typed).is_some());
        let title = desk.was.settings.name.clone();
        let mut out = Asked::default();
        let mut tab = desk.tab;
        let (open, foot) = form::window(
            ctx,
            "reglages-serveur",
            &title,
            &sections,
            &mut tab,
            !dirty,
            Some((dirty, ready)),
            None,
            |ui, tab| match tab {
                Some(tab) => self.server_page(ui, tab, &mut desk, &mut out),
                None => {
                    // Ma barre reste celle du serveur où je suis.
                    self.flip();
                    self.ui_desk_bar(ui);
                    self.flip();
                }
            },
        );
        desk.tab = tab;
        if out.pick_icon {
            self.pick_icon();
        }
        for m in out.send {
            self.send(m);
        }
        // Le jeton ne reste pas à l'écran une fois la page quittée.
        if (out.forget_token || !open || tab != BOTS)
            && let Some(v) = &mut self.view
        {
            v.bot_token = None;
        }
        match foot {
            Foot::Save => {
                self.save_server(&desk);
                desk.was = desk.now.clone();
            }
            Foot::Cancel => desk.now = desk.was.clone(),
            Foot::None => {}
        }
        if let Some(channel) = out.channel {
            self.open_channel_desk(channel, false);
        } else if open {
            self.desk = Some(desk);
        }
        if out.pick_banner {
            self.pick_banner();
        }
    }

    fn pick_icon(&mut self) {
        // Essais sans fenêtre de choix de fichier.
        #[cfg(debug_assertions)]
        let preset = std::env::var_os("ZOGMATE_TEST_ICON").map(PathBuf::from);
        #[cfg(not(debug_assertions))]
        let preset: Option<PathBuf> = None;
        let picked = preset.or_else(|| {
            rfd::FileDialog::new()
                .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                .pick_file()
        });
        let Some(source) = picked else { return };
        match extras::prepare_icon(&source) {
            Ok(path) => self.cmd(Command::Upload {
                kind: Deposit::Icon,
                path,
            }),
            Err(e) => self.toast(super::capitalize(&tf!("image refusée : {}", e)), true),
        }
    }

    fn save_server(&mut self, desk: &ServerEdit) {
        let (new, old) = (&desk.now, &desk.was);
        if new.settings != old.settings {
            let mut wanted = new.settings.clone();
            wanted.sanitize();
            self.send(ClientMsg::UpdateSettings(wanted));
        }
        if new.alias != old.alias
            && let Some(alias) = &new.alias
        {
            let alias = zogmate_proto::alias::clean(alias);
            let named = alias.is_some();
            self.send(ClientMsg::SetAlias(alias));
            // L'administrateur de Zogmate n'attend pas la semaine habituelle.
            if named && self.sparks_admin() {
                let server = self.view.as_ref().map(|v| v.fingerprint.clone());
                if let Some(server) = server {
                    self.ask_sparks(zogmate_registre::signed::Action::TrustServer(server));
                }
            }
        }
        if new.banner != old.banner {
            self.send(ClientMsg::SetServerBanner {
                banner: new.banner.wanted(),
            });
        }
        {
            let (new, old) = (&new.extra, &old.extra);
            if new.roles != old.roles {
                self.send(ClientMsg::SetCustomRoles {
                    roles: new.roles.clone(),
                });
            }
            if new.icons != old.icons
                && let Some(icons) = &new.icons
            {
                let list = icons.iter().map(|(k, i)| (*k, i.clone())).collect();
                self.send(ClientMsg::SetRoleIcons(list));
            }
            let afk = |e: &Extra| (e.afk, e.afk_minutes, e.afk_channel);
            if afk(new) != afk(old) {
                self.send(ClientMsg::SetAfk {
                    minutes: if new.afk { new.afk_minutes } else { 0 },
                    channel: new.afk_channel,
                });
            }
            if (new.kick, new.kick_minutes) != (old.kick, old.kick_minutes)
                && let Some(on) = new.kick
            {
                let minutes = if on { new.kick_minutes } else { 0 };
                self.send(ClientMsg::SetIdleKick(minutes));
            }
            if new.pokes != old.pokes
                && let Some(limit) = new.pokes
            {
                self.send(ClientMsg::SetPokeLimit(limit));
            }
        }
        if new.rights != old.rights {
            let list = new.rights.iter().map(|(k, r)| (*k, *r)).collect();
            self.send(ClientMsg::SetRoleRights(list));
        }
        if new.entry != old.entry
            && let Some(entry) = &new.entry
        {
            let list = entry.iter().map(|(k, p)| (*k, *p)).collect();
            self.send(ClientMsg::SetEntryPowers(list));
        }
    }

    fn server_page(&self, ui: &mut egui::Ui, tab: usize, desk: &mut ServerEdit, out: &mut Asked) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let now = &mut desk.now;
        match tab {
            IDENTITY => {
                form::group(ui, "", |ui| {
                    form::row(ui, tr("Nom"), "", 330.0, |ui| {
                        ui.add(form::text(&mut now.settings.name, "", 310.0).char_limit(48));
                    });
                    if let (Some(typed), Some(known)) = (&mut now.alias, &v.alias) {
                        let kept = known.name.as_deref() == Some(typed.trim());
                        let hint = match kept {
                            true => super::host_ui::alias_hint(known.standing),
                            false => super::host_ui::alias_rule(typed).to_string(),
                        };
                        form::row(ui, tr("Alias"), &hint, 330.0, |ui| {
                            let most = zogmate_proto::alias::MAX;
                            ui.add(form::text(typed, tr("Aucun"), 310.0).char_limit(most));
                        });
                    }
                });
                form::group(ui, tr("Image du serveur"), |ui| {
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::Vec2::splat(64.0), egui::Sense::hover());
                        let texture = now.settings.icon.as_ref().and_then(|id| self.icons.get(id));
                        match texture.and_then(|t| t.as_ref()) {
                            Some(t) => egui::Image::new(t).corner_radius(16).paint_at(ui, rect),
                            None => {
                                ui.painter().rect_filled(rect, 16.0, p.raised);
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    super::initials(&now.settings.name),
                                    egui::FontId::new(22.0, egui::FontFamily::Name("bold".into())),
                                    p.strong,
                                );
                            }
                        }
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            form::note(ui, tr("Affichée dans la barre des serveurs, à la place des initiales."));
                            ui.horizontal(|ui| {
                                let b = Btn::plain(tr("Choisir une image")).icon(icons::IMAGE_ADD);
                                out.pick_icon = b.small().show(ui);
                                if now.settings.icon.is_some()
                                    && Btn::remove(tr("Retirer")).small().show(ui)
                                {
                                    now.settings.icon = None;
                                }
                            });
                        });
                    });
                    ui.add_space(10.0);
                });
                form::group(ui, tr("Bannière"), |ui| {
                    ui.add_space(10.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    form::note(ui, tr("Elle s'affiche au-dessus des canaux."));
                    out.pick_banner |= now.banner.ui(ui, &self.images);
                    ui.add_space(10.0);
                });
            }
            WELCOME => {
                ui.label(bold(tr("Mot de bienvenue"), 14.5));
                emoji::entry(
                    ui,
                    "accueil",
                    &mut now.settings.motd,
                    500,
                    tr("Affiché à chaque personne qui arrive"),
                    3,
                );
                ui.add_space(8.0);
                ui.label(bold(tr("Règlement"), 14.5));
                form::note(
                    ui,
                    tr("On l'accepte avant d'entrer. Laisse vide pour ne rien demander."),
                );
                emoji::entry(ui, "reglement", &mut now.settings.rules, 4000, "", 11);
            }
            LIMITS => {
                let s = &mut now.settings;
                form::group(ui, "", |ui| {
                    let hint = tr("Demandé à chaque nouvelle personne");
                    form::row(ui, tr("Mot de passe"), hint, 230.0, |ui| {
                        let mut pw = s.password.clone().unwrap_or_default();
                        if ui
                            .add(form::text(&mut pw, tr("Aucun"), 210.0).char_limit(128))
                            .changed()
                        {
                            s.password = Some(pw).filter(|p| !p.is_empty());
                        }
                    });
                    let own = s.max_clients.to_string();
                    let mut rooms =
                        vec![(0, tr("Sans limite")), (10, "10"), (25, "25"), (50, "50")];
                    if !rooms.iter().any(|(n, _)| *n == s.max_clients) {
                        rooms.push((s.max_clients, own.as_str()));
                    }
                    form::pick(ui, tr("Places"), "", &mut s.max_clients, &rooms);
                    let own = tf!("{} Mo", s.max_file_mb);
                    let mut sizes = vec![
                        (50, tr("50 Mo")),
                        (100, tr("100 Mo")),
                        (500, tr("500 Mo")),
                        (0, tr("Sans limite")),
                    ];
                    if !sizes.iter().any(|(n, _)| *n == s.max_file_mb) {
                        sizes.insert(0, (s.max_file_mb, own.as_str()));
                    }
                    form::pick(
                        ui,
                        tr("Taille d'un fichier"),
                        "",
                        &mut s.max_file_mb,
                        &sizes,
                    );
                });
                if let Some(pokes) = &mut now.extra.pokes {
                    ui.add_space(12.0);
                    form::group(ui, tr("Pokes"), |ui| {
                        let own = pokes.to_string();
                        let mut limits = POKE_LIMITS.map(|(n, label)| (n, tr(label))).to_vec();
                        if !limits.iter().any(|(n, _)| n == pokes) {
                            limits.push((*pokes, own.as_str()));
                        }
                        let label = tr("Pokes par minute, au plus");
                        let hint = tr("D'une personne à une autre");
                        form::pick(ui, label, hint, pokes, &limits);
                    });
                    form::note(
                        ui,
                        tr("Chacun peut choisir une autre limite pour les pokes qu'il reçoit."),
                    );
                }
            }
            IDLE => {
                let x = &mut now.extra;
                form::group(ui, "", |ui| {
                    form::toggle(
                        ui,
                        &mut x.afk,
                        tr("Déplacer les personnes inactives"),
                        tr("Jamais celles qui partagent ou regardent un écran"),
                    );
                    ui.add_enabled_ui(x.afk, |ui| idle_rows(ui, x));
                });
                if let Some(kick) = &mut x.kick {
                    ui.add_space(12.0);
                    form::group(ui, "", |ui| {
                        form::toggle(
                            ui,
                            kick,
                            tr("Déconnecter les personnes inactives"),
                            tr("Elles peuvent revenir quand elles veulent"),
                        );
                        ui.add_enabled_ui(*kick, |ui| {
                            let times = [
                                (30, tr("30 minutes")),
                                (60, tr("1 heure")),
                                (120, tr("2 heures")),
                                (240, tr("4 heures")),
                            ];
                            // Mêmes choix que plus haut : sans ce nom, un clic
                            // pourrait se tromper de réglage.
                            ui.push_id("kick", |ui| {
                                pick_minutes(ui, &mut x.kick_minutes, &times);
                            });
                        });
                    });
                }
                ui.add_space(12.0);
                form::note(
                    ui,
                    tr(
                        "Est inactif qui ne parle pas, n'écrit pas et ne touche ni à son clavier ni à sa souris. Une personne qui partage son écran ou regarde un stream n'est jamais concernée.",
                    ),
                );
            }
            ROLES => self.roles_page(ui, desk),
            STAFF => self.staff_page(ui, v, out),
            CHANNELS => channels_page(ui, v, out),
            BOTS => bots_page(ui, v, desk, out),
            _ => bans_page(ui, v, out),
        }
    }

    fn roles_page(&self, ui: &mut egui::Ui, desk: &mut ServerEdit) {
        let p = pal();
        let Draft {
            settings,
            extra,
            rights: all,
            entry,
            ..
        } = &mut desk.now;
        let fine = !all.is_empty();
        let customs = &extra.roles;
        // Les rôles, du plus au moins important.
        let mut order: Vec<(RoleKey, String, Color32)> = Vec::new();
        for (key, base) in [
            (2, None),
            (1, Some(Role::Moderator)),
            (0, Some(Role::Member)),
        ] {
            let added = customs.iter().filter(|r| Some(r.base) == base);
            order.extend(added.map(|r| (r.id, r.style.name.clone(), rules::color_of(&r.style))));
            if let Some(style) = settings.roles.get(key as usize) {
                order.push((key, i18n::td(&style.name), rules::color_of(style)));
            }
        }
        if !order.iter().any(|o| o.0 == desk.role) {
            desk.role = 0;
        }
        let mut copy = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(6.0);
            for (key, name, color) in &order {
                if role_chip(ui, name, *color, desk.role == *key) {
                    desk.role = *key;
                }
            }
            {
                let x = &*extra;
                let b = Btn::quiet(tr("Nouveau rôle")).icon(icons::ADD).small();
                if b.enabled(rules::free_key(&x.roles).is_some())
                    .ui(ui)
                    .on_hover_text(tr("Copie du rôle affiché, à renommer et à régler"))
                    .clicked()
                {
                    copy = Some(desk.role);
                }
            }
        });
        let key = desk.role;
        let admin = key == Role::Admin as RoleKey;
        let mut remove = false;
        // Le rôle affiché, d'origine ou ajouté.
        let base = customs.iter().find(|r| r.id == key).map(|r| r.base);
        let base = base.unwrap_or(match key {
            1 => Role::Moderator,
            2 => Role::Admin,
            _ => Role::Member,
        });
        let mut icons = extra.icons.take();
        {
            let mut full = RolePerms::ALL;
            let mut chosen = icons.as_ref().and_then(|i| i.get(&key)).cloned();
            let shown = icons
                .is_some()
                .then(|| chosen.get_or_insert_with(String::new));
            let custom = extra.roles.iter_mut().find(|r| r.id == key);
            let removable = custom.is_some();
            let (style, perms) = match custom {
                Some(r) => (&mut r.style, &mut r.perms),
                None => {
                    let perms = match key {
                        0 => &mut settings.member,
                        1 => &mut settings.moderator,
                        _ => &mut full,
                    };
                    let Some(style) = settings.roles.get_mut(key as usize) else {
                        return;
                    };
                    (style, perms)
                }
            };
            role_head(ui, key, style, base, removable, shown, &mut remove);
            if let (Some(icons), Some(c)) = (&mut icons, chosen) {
                if c.is_empty() {
                    icons.remove(&key);
                } else {
                    icons.insert(key, c);
                }
            }
            if admin {
                form::note(
                    ui,
                    tr(
                        "Un administrateur a tous les droits, entre dans tous les canaux et reste intouchable.",
                    ),
                );
            } else {
                let mut mine = match all.get(&key) {
                    Some(r) => *r,
                    None => rights::of_role(base, *perms, None),
                };
                let before = mine;
                for (title, list) in rules::catalog() {
                    form::group(ui, title, |ui| {
                        for (bit, label, hint) in list {
                            // Un serveur plus ancien ne connaît que dix droits.
                            if !fine && bit & rights::LEGACY == 0
                                || entry.is_none() && bit == rights::NO_LOCK
                            {
                                continue;
                            }
                            let mut on = mine & bit != 0;
                            if form::toggle(ui, &mut on, label, hint) {
                                mine ^= bit;
                            }
                        }
                    });
                }
                if mine != before {
                    rights::store_legacy(perms, mine);
                    if fine {
                        all.insert(key, mine);
                    }
                }
                let power = entry
                    .as_mut()
                    .map(|e| e.entry(key).or_insert(rights::ENTRY_POWER));
                powers(ui, perms, power, mine);
                style.protection = perms.protection;
            }
        }
        extra.icons = icons;
        let x = extra;
        if let Some(from) = copy
            && let Some(id) = rules::free_key(&x.roles)
        {
            let source = x.roles.iter().find(|r| r.id == from);
            let (style, perms) = match (source, from) {
                (Some(r), _) => (r.style.clone(), r.perms),
                (_, 0) => (settings.roles[0].clone(), settings.member),
                _ => (settings.roles[1].clone(), settings.moderator),
            };
            let base = if base == Role::Member {
                Role::Member
            } else {
                Role::Moderator
            };
            let name: String = tf!("{} (copie)", i18n::td(&style.name));
            if let Some(icons) = &mut x.icons
                && let Some(icon) = icons.get(&from).cloned()
            {
                icons.insert(id, icon);
            }
            x.roles.push(CustomRole {
                id,
                base,
                style: RoleStyle {
                    name: name.chars().take(24).collect(),
                    ..style
                },
                perms,
            });
            if fine {
                let source = if admin {
                    Role::Moderator as RoleKey
                } else {
                    from
                };
                let rights = all.get(&source).copied();
                all.insert(
                    id,
                    rights.unwrap_or_else(|| rights::of_role(base, perms, None)),
                );
            }
            if let Some(entry) = entry {
                let from = if admin {
                    Role::Moderator as RoleKey
                } else {
                    from
                };
                let power = entry.get(&from).copied();
                entry.insert(id, power.unwrap_or(rights::ENTRY_POWER));
            }
            desk.role = id;
        } else if remove {
            x.roles.retain(|r| r.id != key);
            if let Some(icons) = &mut x.icons {
                icons.remove(&key);
            }
            all.remove(&key);
            if let Some(entry) = entry {
                entry.remove(&key);
            }
            desk.role = base as RoleKey;
        }
        if fine {
            ui.add_space(4.0);
            ui.label(
                RichText::new(tr("Un canal peut changer ces droits chez lui : clic droit sur le canal, « Régler le canal »."))
                    .color(p.dim)
                    .size(13.0),
            );
        }
    }

    fn staff_page(&self, ui: &mut egui::Ui, v: &ServerView, out: &mut Asked) {
        let Some(staff) = &v.staff else {
            ui.spinner();
            return;
        };
        let me = v.my().map_or("", |c| &c.identity);
        let mut set = |identity: &str, role| {
            out.send.push(ClientMsg::AssignIdentity {
                identity: identity.into(),
                role,
            });
        };
        form::group(ui, "", |ui| {
            for s in staff {
                let online = v.clients.values().find(|c| c.identity == s.person.identity);
                let name = online.map_or(&s.person.name, |c| &c.nickname);
                let state = if online.is_some() {
                    tr("Connecté")
                } else {
                    tr("Absent")
                };
                let tag = zogmate_proto::tag_of(&s.person.identity);
                let color = v.role_color(s.role);
                let hint = format!("#{tag} · {state}");
                form::row_from(ui, icons::SHIELD, color, name, &hint, 210.0, |ui| {
                    let free = s.person.identity != me && v.may_assign(s.role);
                    ui.add_enabled_ui(free, |ui| {
                        if let Some(role) = role_combo(ui, v, &s.person.identity, s.role) {
                            set(&s.person.identity, role);
                        }
                    });
                });
            }
            let mut others = people(self);
            others.retain(|p| {
                v.clients.values().any(|c| c.identity == p.identity)
                    && !staff.iter().any(|s| s.person.identity == p.identity)
            });
            form::row(
                ui,
                tr("Donner un rôle à quelqu'un"),
                tr("Il commence par le rôle juste au-dessus de membre, à changer ensuite ici"),
                190.0,
                |ui| {
                    let first = v
                        .role_order()
                        .into_iter()
                        .rev()
                        .find(|k| *k != 0 && v.may_assign(*k));
                    ui.add_enabled_ui(first.is_some(), |ui| {
                        if let Some(p) = person_menu(ui, tr("Choisir…"), &others) {
                            set(&p.identity, first.unwrap_or_default());
                        }
                    });
                },
            );
        });
        form::note(
            ui,
            tr("Tous les autres ont le rôle de base. Le changement est immédiat."),
        );
    }
}

/// Ce que demande une page, à faire une fois la fenêtre dessinée.
#[derive(Default)]
struct Asked {
    pick_icon: bool,
    pick_banner: bool,
    send: Vec<ClientMsg>,
    /// Quelqu'un à bannir du canal affiché.
    ban: Option<Person>,
    /// Le jeton montré a été noté.
    forget_token: bool,
    /// Passer aux réglages de ce canal.
    channel: Option<ChannelId>,
}

/// Un délai parmi `times`, plus celui déjà réglé s'il n'y est pas.
fn pick_minutes(ui: &mut egui::Ui, minutes: &mut u16, times: &[(u16, &str)]) {
    let own = tf!("{} minutes", minutes);
    let mut times = times.to_vec();
    if !times.iter().any(|(n, _)| n == minutes) {
        times.insert(0, (*minutes, own.as_str()));
    }
    form::pick(ui, tr("Après"), "", minutes, &times);
}

fn idle_rows(ui: &mut egui::Ui, x: &mut Extra) {
    let times = [
        (15, tr("15 minutes")),
        (30, tr("30 minutes")),
        (60, tr("1 heure")),
    ];
    pick_minutes(ui, &mut x.afk_minutes, &times);
    form::row(ui, tr("Vers le canal"), "", 250.0, |ui| {
        let known = x.afk_channel;
        let name = x.channels.iter().find(|(id, _)| Some(*id) == known);
        let new = tr("Nouveau canal « AFK »");
        egui::ComboBox::from_id_salt("afk")
            .width(230.0)
            .selected_text(name.map_or(new, |(_, n)| n.as_str()))
            .show_ui(ui, |ui| {
                for (id, name) in &x.channels {
                    ui.selectable_value(&mut x.afk_channel, Some(*id), name);
                }
                if !x.channels.iter().any(|(_, n)| n == "AFK") {
                    ui.selectable_value(&mut x.afk_channel, None, new);
                }
            });
    });
}

fn role_chip(ui: &mut egui::Ui, name: &str, color: Color32, on: bool) -> bool {
    let p = pal();
    let ink = if on { p.strong } else { p.text };
    let mut job = egui::text::LayoutJob::default();
    let font = theme::bold_font(15.0);
    job.append("●", 0.0, egui::TextFormat::simple(font.clone(), color));
    job.append(name, 9.0, egui::TextFormat::simple(font, ink));
    let b = egui::Button::new(job)
        .corner_radius(20)
        .min_size(egui::vec2(0.0, 40.0));
    let b = if on { b.fill(p.hover) } else { b };
    ui.add(b).clicked()
}

/// Nom, couleur, et suppression du rôle affiché.
fn role_head(
    ui: &mut egui::Ui,
    key: RoleKey,
    style: &mut RoleStyle,
    base: Role,
    removable: bool,
    icon: Option<&mut String>,
    remove: &mut bool,
) {
    let hint = match (key, base) {
        (0, _) => tr("Rôle de base, donné à tout le monde"),
        (1, _) => tr("Aide à la modération"),
        (2, _) => tr("Tous les droits"),
        (_, Role::Member) => tr("Rôle ajouté, rangé avec les membres"),
        _ => tr("Rôle ajouté, rangé avec les modérateurs"),
    };
    form::group(ui, "", |ui| {
        let label = if icon.is_some() {
            tr("Nom, couleur et icône")
        } else {
            tr("Nom et couleur")
        };
        form::row(ui, label, hint, 330.0, |ui| {
            if removable && icons::button(ui, icons::DELETE, tr("Supprimer ce rôle")).clicked() {
                *remove = true;
            }
            let c = rules::color_of(style);
            let mut rgb = [c.r(), c.g(), c.b()];
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                style.color =
                    (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2]);
            }
            if let Some(icon) = icon {
                let color = theme::readable(rules::color_of(style));
                look::role_icon_button(ui, icon, key, base > Role::Member, color);
            }
            let line = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(egui::vec2(190.0, 29.0), line, |ui| {
                emoji::field(ui, &format!("role{key}"), &mut style.name, 24, "");
            });
        });
    });
}

/// Force et protection d'un rôle.
fn powers(ui: &mut egui::Ui, perms: &mut RolePerms, entry: Option<&mut u8>, mine: Rights) {
    let p = pal();
    form::group(ui, tr("Force et protection"), |ui| {
        type Power = fn(&mut RolePerms) -> &mut u8;
        let rows: [(Rights, &str, &str, Power); 4] = [
            (
                0,
                tr("Protection"),
                tr("Force qu'il faut dépasser pour agir sur ce rôle"),
                |r| &mut r.protection,
            ),
            (
                rights::KICK | rights::MUZZLE,
                tr("Force d'expulsion"),
                "",
                |r| &mut r.kick_power,
            ),
            (rights::BAN, tr("Force de bannissement"), "", |r| {
                &mut r.ban_power
            }),
            (rights::MOVE, tr("Force de déplacement"), "", |r| {
                &mut r.move_power
            }),
        ];
        for (need, label, hint, field) in rows {
            if need == 0 || mine & need != 0 {
                form::slide(
                    ui,
                    label,
                    hint,
                    egui::Slider::new(field(perms), 0..=MAX_POWER),
                );
            }
        }
        if let Some(entry) = entry
            && mine & rights::BYPASS != 0
        {
            form::slide(
                ui,
                tr("Force d'entrée"),
                tr("Doit dépasser la protection du canal pour ignorer ce qui le ferme"),
                egui::Slider::new(entry, 0..=MAX_POWER),
            );
        }
        if mine & rights::BAN != 0 {
            let hint = tr("0 : sans limite, bannissement définitif compris");
            form::row(
                ui,
                tr("Durée maximale d'un bannissement"),
                hint,
                170.0,
                |ui| {
                    ui.add(
                        egui::DragValue::new(&mut perms.max_ban_hours)
                            .range(0..=87_600)
                            .suffix(" h"),
                    );
                    if perms.max_ban_hours == 0 {
                        ui.label(RichText::new(tr("sans limite")).color(p.dim));
                    }
                },
            );
        }
    });
    form::note(
        ui,
        tr(
            "Un rôle agit sur ceux dont la protection est plus basse que sa force. Avec une force de 50, \
             un modérateur agit sur les membres (0) mais pas sur un autre modérateur (50).",
        ),
    );
}

fn role_combo(ui: &mut egui::Ui, v: &ServerView, salt: &str, role: RoleKey) -> Option<RoleKey> {
    let mut chosen = None;
    egui::ComboBox::from_id_salt(("role", salt))
        .width(185.0)
        .selected_text(RichText::new(v.role_name(role)).color(v.role_color(role)))
        .show_ui(ui, |ui| {
            for key in v.role_order() {
                if key != role && !v.may_assign(key) {
                    continue;
                }
                let name = RichText::new(v.role_name(key)).color(v.role_color(key));
                if ui.selectable_label(key == role, name).clicked() && key != role {
                    chosen = Some(key);
                }
            }
        });
    chosen
}

/// Résumé de qui entre dans un canal.
fn access_summary(v: &ServerView, channel: ChannelId) -> String {
    let mut facts: Vec<String> = Vec::new();
    if v.hides(channel) {
        facts.push(tr("Invisible pour les autres").into());
    }
    match v.lock(channel) {
        Some(keys) if keys.is_empty() => facts.push(tr("Privé, sur invitation").into()),
        Some(keys) => {
            let names: Vec<String> = keys.iter().map(|k| v.role_name(*k)).collect();
            facts.push(tf!("Privé : {}", names.join(", ")));
        }
        None => facts.push(tr("Ouvert à tous").into()),
    }
    if v.channels.get(&channel).is_some_and(|c| c.has_password) {
        facts.push(tr("mot de passe").into());
    }
    if let Some(a) = v.access(channel) {
        if !a.admins.is_empty() {
            let names: Vec<&str> = a.admins.iter().map(|p| p.name.as_str()).collect();
            facts.push(tf!("administré par {}", names.join(", ")));
        }
        if !a.guests.is_empty() {
            facts.push(tf!("{} invité(s)", a.guests.len()));
        }
        if !a.rules.is_empty() {
            facts.push(tr("droits modifiés").into());
        }
    }
    facts.join(" · ")
}

fn channels_page(ui: &mut egui::Ui, v: &ServerView, out: &mut Asked) {
    let p = pal();
    let mut list: Vec<_> = v.channels.values().collect();
    list.sort_by_key(|c| (c.parent, c.position, c.id));
    form::group(ui, "", |ui| {
        for c in list {
            let locked = v.lock(c.id).is_some();
            let icon = if v.text_only(c.id) {
                icons::TAG
            } else {
                icons::VOLUME
            };
            let tint = if locked { p.gold } else { p.dim };
            let hint = access_summary(v, c.id);
            form::row_from(ui, icon, tint, &c.name, &hint, 110.0, |ui| {
                let b = Btn::plain(tr("Régler")).small();
                if b.enabled(v.manages(c.id)).show(ui) {
                    out.channel = Some(c.id);
                }
            });
        }
    });
}

/// De quoi lancer un bot : son fichier de réglages, `bot.env`.
fn bot_env(v: &ServerView, token: &str) -> String {
    let host = if v.address.contains('#') {
        // Le nom d'un serveur ne donne pas son adresse.
        "ADRESSE-DU-SERVEUR".to_string()
    } else {
        super::host_only(&v.address)
    };
    format!(
        "ZOGMATE_URL=wss://{host}:{}{}\nZOGMATE_TOKEN={token}\nZOGMATE_FINGERPRINT={}\n",
        v.web_port,
        zogmate_proto::bots::BOT_PATH,
        v.fingerprint
    )
}

fn token_group(ui: &mut egui::Ui, v: &ServerView, out: &mut Asked) {
    let Some((identity, token)) = &v.bot_token else {
        return;
    };
    let bots = v.bots.iter().flatten();
    let name = bots.clone().find(|b| b.identity == *identity);
    let title = tf!("Jeton de {}", name.map_or("", |b| &b.name));
    form::group(ui, &title, |ui| {
        ui.add_space(10.0);
        form::note(
            ui,
            tr(
                "Copie ces réglages dans un fichier « bot.env », à côté de ton bot. Le jeton ne sera plus jamais affiché. Ne le montre à personne : qui l'a peut agir à la place du bot.",
            ),
        );
        if v.address.contains('#') {
            form::note(
                ui,
                tr("Remplace ADRESSE-DU-SERVEUR par l'adresse de la machine du serveur."),
            );
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let copy = Btn::main(tr("Copier les réglages du bot")).icon(icons::COPY);
            if copy.small().copies().show(ui) {
                ui.ctx().copy_text(bot_env(v, token));
            }
            if Btn::plain(tr("C'est noté")).small().show(ui) {
                out.forget_token = true;
            }
        });
        ui.add_space(10.0);
    });
}

fn bots_page(ui: &mut egui::Ui, v: &ServerView, desk: &mut ServerEdit, out: &mut Asked) {
    let Some(bots) = &v.bots else {
        ui.spinner();
        return;
    };
    if v.web_port == 0 {
        form::note(
            ui,
            tr(
                "Les bots se connectent par le client web, qui est coupé sur ce serveur : mets « web = true » dans sa configuration.",
            ),
        );
    }
    token_group(ui, v, out);
    for b in bots {
        form::group(ui, "", |ui| {
            let (state, tint) = if b.online {
                (tr("Connecté"), pal().accent)
            } else {
                (tr("Absent"), pal().dim)
            };
            form::row_from(ui, icons::ROBOT, tint, &b.name, state, 210.0, |ui| {
                if let Some(role) = role_combo(ui, v, &b.identity, b.role) {
                    out.send.push(ClientMsg::AssignIdentity {
                        identity: b.identity.clone(),
                        role,
                    });
                }
            });
            // Les lignes de deux bots portent les mêmes noms.
            ui.push_id(&b.identity, |ui| {
                let mut all = b.reads_all;
                let hint = tr("Dans les canaux où il peut entrer. Sinon, il ne reçoit que ses messages privés, ceux qui le taguent et ceux qui commencent par « ! »");
                if form::toggle(ui, &mut all, tr("Lire tous les messages"), hint) {
                    out.send.push(ClientMsg::SaveBot {
                        identity: Some(b.identity.clone()),
                        name: b.name.clone(),
                        reads_all: all,
                    });
                }
                let asked = desk.bot_sure.as_ref().filter(|(id, _)| *id == b.identity);
                let asked = asked.map(|(_, remove)| *remove);
                let hint = match asked {
                    Some(true) => tr("Il sera déconnecté, et son jeton ne marchera plus."),
                    Some(false) => tr("L'ancien jeton cessera aussitôt de marcher."),
                    None => "",
                };
                form::row(ui, tr("Accès"), hint, 330.0, |ui| match asked {
                    Some(remove) => {
                        let label = if remove { tr("Supprimer") } else { tr("Changer") };
                        if Btn::danger(label).small().show(ui) {
                            let identity = b.identity.clone();
                            out.send.push(if remove {
                                ClientMsg::RemoveBot { identity }
                            } else {
                                ClientMsg::RenewBot { identity }
                            });
                            desk.bot_sure = None;
                        }
                        if Btn::plain(tr("Annuler")).small().show(ui) {
                            desk.bot_sure = None;
                        }
                    }
                    None => {
                        if Btn::remove(tr("Supprimer")).small().show(ui) {
                            desk.bot_sure = Some((b.identity.clone(), true));
                        }
                        if Btn::plain(tr("Nouveau jeton")).small().show(ui) {
                            desk.bot_sure = Some((b.identity.clone(), false));
                        }
                    }
                });
            });
        });
    }
    form::group(ui, tr("Ajouter un bot"), |ui| {
        let hint = tr("Il commence avec le rôle de base, sans lire tous les messages");
        form::row(ui, tr("Nom"), hint, 330.0, |ui| {
            let ready = !desk.bot_name.trim().is_empty();
            let add = Btn::main(tr("Créer")).small().enabled(ready).show(ui);
            let field = form::text(&mut desk.bot_name, "", 210.0).char_limit(BOT_NAME);
            let enter = ui.add(field).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ready && (add || enter) {
                out.send.push(ClientMsg::SaveBot {
                    identity: None,
                    name: std::mem::take(&mut desk.bot_name),
                    reads_all: false,
                });
            }
        });
    });
    ui.hyperlink_to(tr("Écrire son premier bot"), BOT_GUIDE);
}

fn bans_page(ui: &mut egui::Ui, v: &ServerView, out: &mut Asked) {
    let Some(bans) = &v.bans else {
        ui.spinner();
        return;
    };
    if bans.is_empty() {
        let hint = tr("Un clic droit sur quelqu'un permet de le bannir.");
        super::home::nothing(ui, tr("Personne n'est banni"), hint);
        return;
    }
    form::group(ui, "", |ui| {
        if let Some(i) = super::ban::list(ui, bans) {
            out.send.push(if v.bans_from_channels() {
                ClientMsg::LiftBan(bans[i].clone())
            } else {
                ClientMsg::Unban { index: i as u32 }
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Canal
// ---------------------------------------------------------------------------

const GENERAL: usize = 0;
const ACCESS: usize = 1;
const RIGHTS: usize = 2;
const BOSSES: usize = 3;
const HABITS: usize = 4;
const LOOK: usize = 5;

#[derive(Clone, PartialEq)]
struct Room {
    name: String,
    topic: String,
    about: String,
    /// Nouveau mot de passe, une fois qu'on a choisi d'en changer.
    password: Option<String>,
    limit: u32,
    text_only: bool,
    banner: BannerEdit,
    rule: ChannelRule,
    hidden: bool,
    /// Peut-on y chuchoter d'un autre canal ? `None` : le serveur ne sait pas.
    whispers: Option<bool>,
    /// Protection du canal, si le serveur la connaît.
    guard: Option<u8>,
    silence: ChannelSilence,
    open: bool,
    access: Access,
}

pub struct ChannelEdit {
    channel: ChannelId,
    now: Room,
    was: Room,
    tab: usize,
    role: RoleKey,
    /// Demande de confirmation avant de supprimer.
    deleting: bool,
}

impl App {
    /// `access` : à la page de qui peut entrer.
    pub(super) fn open_channel_desk(&mut self, channel: ChannelId, access: bool) {
        let Some(v) = &self.view else { return };
        let Some(c) = v.channels.get(&channel) else {
            return;
        };
        let custom = v.custom.get(&channel);
        let room = Room {
            name: c.name.clone(),
            topic: c.topic.clone(),
            about: v.abouts.get(&channel).cloned().unwrap_or_default(),
            password: None,
            limit: c.max_clients.unwrap_or(0),
            text_only: custom.is_some_and(|c| c.text_only),
            banner: BannerEdit::new(custom.and_then(|c| c.banner.as_ref())),
            rule: v.rule(channel),
            hidden: v.hides(channel),
            whispers: v.no_whispers.as_ref().map(|n| !n.contains(&channel)),
            guard: v.guards.is_some().then(|| v.guard(channel)),
            silence: v.silence(channel),
            open: v.open_channels.contains(&channel),
            // Les bannis ont leur propre liste, tenue par le serveur.
            access: Access {
                banned: Vec::new(),
                ..v.access(channel).cloned().unwrap_or_default()
            },
        };
        let asks = v.bans_from_channels();
        self.room = Some(Box::new(ChannelEdit {
            channel,
            was: room.clone(),
            now: room,
            tab: if access { ACCESS } else { GENERAL },
            role: Role::Member as RoleKey,
            deleting: false,
        }));
        if asks {
            self.send(ClientMsg::ListChannelBans { channel });
        }
    }

    pub(super) fn ui_channel_desk(&mut self, ctx: &egui::Context) {
        let Some(mut edit) = self.room.take() else {
            return;
        };
        let Some(v) = &self.view else { return };
        // Supprimé, ou plus à moi, pendant que la fenêtre est ouverte.
        if !v.manages(edit.channel) {
            return;
        }
        let page = |id, icon, label, hint| Page {
            id,
            icon,
            label,
            hint,
            wide: false,
        };
        let mut sections: Vec<Section> = vec![(
            tr("Canal"),
            vec![page(
                GENERAL,
                icons::VOLUME,
                tr("Général"),
                tr("Nom, sujet et description"),
            )],
        )];
        if v.fine() || v.may(rights::CHANNELS) {
            sections[0].1.push(page(
                LOOK,
                icons::BANNER,
                tr("Bannière"),
                tr("Une image en haut des infos du canal"),
            ));
        }
        sections[0].1.push(page(
            HABITS,
            icons::TUNE,
            tr("Ambiance"),
            tr("Ce qui est permis à tous ici"),
        ));
        let mut access = vec![page(
            ACCESS,
            icons::LOCK,
            tr("Qui peut entrer"),
            tr("Ouvert à tous, ou réservé à certains"),
        )];
        if v.fine() {
            access.push(page(
                RIGHTS,
                icons::SHIELD,
                tr("Droits des rôles"),
                tr("Ce que chaque rôle peut faire dans ce canal"),
            ));
            access.push(page(
                BOSSES,
                icons::CROWN,
                tr("Administrateurs"),
                tr("Ils règlent ce canal, et seulement lui"),
            ));
        }
        sections.push((tr("Accès"), access));

        let dirty = edit.now != edit.was;
        let ready = !edit.now.name.trim().is_empty() && edit.now.banner.valid();
        let title = edit.was.name.clone();
        let mut out = Asked::default();
        let mut tab = edit.tab;
        let (mut open, foot) = form::window(
            ctx,
            "reglages-canal",
            &title,
            &sections,
            &mut tab,
            !dirty,
            Some((dirty, ready)),
            None,
            |ui, tab| match tab {
                Some(tab) => self.channel_page(ui, tab, &mut edit, &mut out),
                None => {
                    // Ma barre reste celle du serveur où je suis.
                    self.flip();
                    self.ui_desk_bar(ui);
                    self.flip();
                }
            },
        );
        edit.tab = tab;
        if let Some(p) = out.ban {
            let who = super::ban::Target::Channel(edit.channel, p);
            self.apply(Action::Ban(who));
        }
        for m in out.send {
            open &= !matches!(m, ClientMsg::DeleteChannel { .. });
            self.send(m);
        }
        match foot {
            Foot::Save => {
                self.save_channel(&edit);
                edit.now.password = None;
                edit.was = edit.now.clone();
                self.toast(tr("Réglages du canal enregistrés."), false);
            }
            Foot::Cancel => edit.now = edit.was.clone(),
            Foot::None => {}
        }
        if open {
            self.room = Some(edit);
        }
        if out.pick_banner {
            self.pick_banner();
        }
    }

    fn save_channel(&self, edit: &ChannelEdit) {
        let (channel, new, old) = (edit.channel, &edit.now, &edit.was);
        let base = |r: &Room| (r.name.clone(), r.topic.clone(), r.password.clone(), r.limit);
        if base(new) != base(old) {
            self.send(ClientMsg::EditChannel {
                channel,
                name: new.name.trim().to_string(),
                topic: new.topic.trim().to_string(),
                password: new.password.clone().filter(|p| !p.is_empty()),
                keep_password: new.password.is_none(),
                max_clients: Some(new.limit).filter(|n| *n > 0),
            });
        }
        if new.about != old.about {
            self.send(ClientMsg::SetChannelAbout {
                channel,
                about: new.about.clone(),
            });
        }
        // Les invités avant le verrou : personne ne reste dehors entre les deux.
        if new.access != old.access {
            self.send(ClientMsg::SetChannelAccess(ChannelAccess {
                channel,
                access: new.access.clone(),
            }));
        }
        if new.rule != old.rule {
            self.send(ClientMsg::SetChannelRule(new.rule.clone()));
        }
        // Rouvert à tous, il n'est déjà plus privé.
        if new.hidden != old.hidden && new.rule.lock.is_some() {
            self.send(ClientMsg::HideChannel {
                channel,
                hidden: new.hidden,
            });
        }
        if new.guard != old.guard
            && let Some(guard) = new.guard
        {
            self.send(ClientMsg::SetChannelGuard { channel, guard });
        }
        if new.whispers != old.whispers
            && let Some(allowed) = new.whispers
        {
            self.send(ClientMsg::SetChannelWhispers { channel, allowed });
        }
        if new.silence != old.silence {
            self.send(ClientMsg::SetChannelSilence(new.silence));
        }
        if new.open != old.open {
            self.send(ClientMsg::SetOpenListen {
                channel,
                open: new.open,
            });
        }
        if (new.text_only, &new.banner) != (old.text_only, &old.banner) {
            self.send(ClientMsg::SetChannelExtra {
                channel,
                text_only: new.text_only,
                banner: new.banner.wanted(),
            });
        }
    }

    fn channel_page(&self, ui: &mut egui::Ui, tab: usize, edit: &mut ChannelEdit, out: &mut Asked) {
        let Some(v) = &self.view else { return };
        let channel = edit.channel;
        let now = &mut edit.now;
        match tab {
            GENERAL => {
                ui.label(bold(tr("Nom"), 14.5));
                emoji::field(ui, "canal", &mut now.name, 40, "");
                ui.add_space(4.0);
                ui.label(bold(tr("Sujet"), 14.5));
                emoji::field(
                    ui,
                    "sujet",
                    &mut now.topic,
                    200,
                    tr("Une phrase, affichée au survol du canal"),
                );
                ui.add_space(4.0);
                ui.label(bold(tr("Description"), 14.5));
                form::note(
                    ui,
                    tr("Affichée dans le panneau « i », à droite de la discussion."),
                );
                // Une longue description défile dans son cadre : les réglages
                // du dessous restent à portée.
                egui::ScrollArea::vertical()
                    .id_salt("description-canal")
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        emoji::area(
                            ui,
                            "description",
                            &mut now.about,
                            zogmate_proto::MAX_CHANNEL_ABOUT,
                            5,
                        )
                    });
                form::group(ui, "", |ui| {
                    if !now.text_only {
                        let own = now.limit.to_string();
                        let mut rooms = vec![
                            (0, tr("Sans limite")),
                            (2, "2"),
                            (5, "5"),
                            (10, "10"),
                            (25, "25"),
                        ];
                        if !rooms.iter().any(|(n, _)| *n == now.limit) {
                            rooms.push((now.limit, own.as_str()));
                        }
                        form::pick(ui, tr("Places"), "", &mut now.limit, &rooms);
                    }
                    let permanent = v.channels.get(&channel).is_some_and(|c| c.permanent);
                    if permanent && v.may(rights::CHANNELS) {
                        let hint = tr(
                            "On y écrit sans y entrer. Les personnes présentes sont ramenées dans le canal d'accueil.",
                        );
                        form::toggle(ui, &mut now.text_only, tr("Canal textuel"), hint);
                    }
                    if v.may_delete(channel) {
                        form::row(
                            ui,
                            tr("Supprimer ce canal"),
                            tr("Avec sa discussion. C'est définitif."),
                            210.0,
                            |ui| {
                                let label = if edit.deleting {
                                    tr("Confirmer la suppression")
                                } else {
                                    tr("Supprimer")
                                };
                                if Btn::remove(label).icon(icons::DELETE).small().show(ui) {
                                    if edit.deleting {
                                        out.send.push(ClientMsg::DeleteChannel { channel });
                                    }
                                    edit.deleting = true;
                                }
                            },
                        );
                    }
                });
            }
            LOOK => {
                form::group(ui, "", |ui| {
                    ui.add_space(12.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    out.pick_banner |= now.banner.ui(ui, &self.images);
                    ui.add_space(12.0);
                });
                form::note(
                    ui,
                    tr(
                        "Une image de présentation, affichée en haut de la discussion et dans le panneau « i ».",
                    ),
                );
            }
            HABITS => {
                form::group(ui, "", |ui| {
                    form::toggle(
                        ui,
                        &mut now.rule.quiet,
                        tr("Ne pas déranger"),
                        v.quiet_tip(),
                    );
                    // « Ne pas déranger » les refuse déjà.
                    if let Some(whispers) = &mut now.whispers
                        && !now.text_only
                        && !now.rule.quiet
                    {
                        let hint = tr(
                            "Depuis un autre canal, on peut chuchoter aux personnes de celui-ci, même s'il est privé. Celui qui chuchote n'apprend pas si elles sont là.",
                        );
                        form::toggle(ui, whispers, tr("Chuchotements"), hint);
                    }
                    form::toggle(
                        ui,
                        &mut now.silence.text,
                        tr(rules::TEXT_OFF),
                        tr(rules::TEXT_OFF_TIP),
                    );
                    if !now.text_only {
                        form::toggle(
                            ui,
                            &mut now.silence.voice,
                            tr(rules::VOICE_OFF),
                            tr(rules::VOICE_OFF_TIP),
                        );
                        let hint = tr(
                            "Tout le monde peut écouter ce canal depuis un autre canal, sans le rejoindre (pratique pendant un stream).",
                        );
                        form::toggle(ui, &mut now.open, tr("Écoute ouverte"), hint);
                    }
                });
            }
            ACCESS => self.access_page(ui, v, channel, now, &edit.was, out),
            RIGHTS => rights_page(ui, v, &mut now.access, &mut edit.role),
            _ => {
                form::note(
                    ui,
                    tr("Un administrateur du canal choisit qui entre et range le tchat."),
                );
                let from = people(self);
                person_list(
                    ui,
                    v,
                    &mut now.access.admins,
                    &from,
                    tr("Nommer quelqu'un"),
                    tr("Seuls les rôles qui gèrent les canaux le règlent"),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn access_page(
        &self,
        ui: &mut egui::Ui,
        v: &ServerView,
        channel: ChannelId,
        now: &mut Room,
        was: &Room,
        out: &mut Asked,
    ) {
        let home = v.is_home(channel);
        let private = now.rule.lock.is_some();
        if !home {
            let hint = tr("Chaque personne du serveur");
            if form::choice(ui, icons::GLOBAL, tr("Tout le monde"), hint, Some(!private)) {
                now.rule.lock = None;
                now.hidden = false;
                now.access.guests = was.access.guests.clone();
            }
            ui.add_space(4.0);
            let hint = if now.hidden || !private && v.hidden.is_some() {
                tr("Les autres ne voient pas le canal")
            } else {
                tr("Les autres voient le canal, fermé")
            };
            let label = tr("Certains rôles ou personnes");
            if form::choice(ui, icons::LOCKED, label, hint, Some(private)) && !private {
                now.rule.lock = Some(Vec::new());
                now.hidden = v.hidden.is_some();
                // Ceux qui y sont déjà restent, sauf si on les retire.
                if v.fine() {
                    for c in v.clients.values() {
                        let known = now.access.is_welcome(&c.identity);
                        if c.channel == channel && c.id != v.me && !known {
                            now.access.guests.push(Person {
                                identity: c.identity.clone(),
                                name: c.nickname.clone(),
                            });
                        }
                    }
                }
            }
            if private && v.hidden.is_some() {
                form::group(ui, "", |ui| {
                    form::toggle(
                        ui,
                        &mut now.hidden,
                        tr("Invisible pour les autres"),
                        tr(
                            "Ils ne voient ni le canal, ni ceux qui y sont, qui leur semblent déconnectés. Ceux qui n'y ont pas droit en sortent.",
                        ),
                    );
                });
            }
        } else if home {
            form::note(
                ui,
                tr(
                    "C'est le canal d'accueil : tout le monde y arrive en se connectant, il reste donc ouvert.",
                ),
            );
        }
        if let Some(keys) = &mut now.rule.lock {
            form::group(ui, tr("Rôles qui entrent"), |ui| {
                for key in v.role_order() {
                    let admin = key == Role::Admin as RoleKey;
                    let mut on = admin || keys.contains(&key);
                    let name = v.role_name(key);
                    let hint = if admin { tr("Entre toujours") } else { "" };
                    ui.add_enabled_ui(!admin, |ui| {
                        if form::toggle_from(
                            ui,
                            icons::SHIELD,
                            v.role_color(key),
                            &mut on,
                            &name,
                            hint,
                        ) {
                            keys.retain(|k| *k != key);
                            if on {
                                keys.push(key);
                            }
                        }
                    });
                }
            });
        }
        let from = people(self);
        if v.fine() && !home {
            ui.add_space(8.0);
            ui.label(bold(tr("Personnes invitées"), 14.5));
            person_list(
                ui,
                v,
                &mut now.access.guests,
                &from,
                tr("Inviter"),
                tr(
                    "Une personne invitée entre toujours, quel que soit son rôle, sans mot de passe",
                ),
            );
        }
        form::group(ui, tr("Mot de passe"), |ui| {
            let protected = v.channels.get(&channel).is_some_and(|c| c.has_password);
            match &mut now.password {
                Some(password) => {
                    let hint = tr("Laisse vide pour ne plus en demander");
                    form::row(ui, tr("Nouveau mot de passe"), hint, 250.0, |ui| {
                        ui.add(form::text(password, "", 230.0).password(true));
                    });
                }
                None => {
                    let state = if protected {
                        tr("Ce canal est protégé")
                    } else {
                        tr("Aucun mot de passe")
                    };
                    let hint = tr("Demandé une fois à chaque personne qui entre");
                    form::row(ui, state, hint, 200.0, |ui| {
                        let label = if protected {
                            tr("Changer ou retirer")
                        } else {
                            tr("En mettre un")
                        };
                        if Btn::plain(label).small().show(ui) {
                            now.password = Some(String::new());
                        }
                    });
                }
            }
        });
        if let Some(guard) = &mut now.guard {
            form::group(ui, tr("Force et protection"), |ui| {
                form::slide(
                    ui,
                    tr("Protection du canal"),
                    tr(
                        "Force d'entrée à dépasser pour ignorer le verrou, le mot de passe ou la limite",
                    ),
                    egui::Slider::new(guard, 0..=MAX_POWER),
                );
            });
            form::note(ui, &overriders(v, *guard));
        }
        if v.bans_from_channels() && !home {
            ui.add_space(8.0);
            ui.label(bold(tr("Personnes bannies de ce canal"), 14.5));
            let bans = v.channel_bans.get(&channel);
            let bans = bans.map(Vec::as_slice).unwrap_or_default();
            form::group(ui, "", |ui| {
                let lifted = super::ban::list(ui, bans).and_then(|i| bans[i].identity.clone());
                if let Some(identity) = lifted {
                    out.send
                        .push(ClientMsg::UnbanFromChannel { channel, identity });
                }
                let (label, hint) = if bans.is_empty() {
                    let hint = tr("Une personne bannie n'entre pas, même invitée");
                    (tr("Personne pour l'instant"), hint)
                } else {
                    (tr("Bannir quelqu'un d'autre"), "")
                };
                form::row(ui, label, hint, 190.0, |ui| {
                    let mut free = from.clone();
                    free.retain(|p| {
                        let known = bans
                            .iter()
                            .any(|b| b.identity.as_ref() == Some(&p.identity));
                        let bot = v.bot_ids.contains(&p.identity);
                        !known && !bot && v.my().is_none_or(|me| me.identity != p.identity)
                    });
                    if let Some(p) = person_menu(ui, tr("Bannir…"), &free) {
                        out.ban = Some(p);
                    }
                });
            });
        }
    }
}

/// Les rôles qui ignorent quelque chose dans un canal de cette protection.
fn overriders(v: &ServerView, guard: u8) -> String {
    let mut names = Vec::new();
    for key in v.role_order() {
        if key == Role::Admin as RoleKey {
            continue;
        }
        let mut what = Vec::new();
        for (right, name) in [
            (rights::NO_LOCK, tr("verrou")),
            (rights::NO_PASSWORD, tr("mot de passe")),
            (rights::NO_LIMIT, tr("limite de places")),
        ] {
            if v.overrides(key, guard, right) {
                what.push(name);
            }
        }
        if !what.is_empty() {
            names.push(format!("{} ({})", v.role_name(key), what.join(", ")));
        }
    }
    if names.is_empty() {
        tr("Aucun rôle ne passe outre ici, sauf les administrateurs.").into()
    } else {
        tf!("Passent outre ici : {}.", names.join(" ; "))
    }
}

/// Droits changés dans un canal, rôle par rôle.
fn rights_page(ui: &mut egui::Ui, v: &ServerView, access: &mut Access, role: &mut RoleKey) {
    let mut keys = v.role_order();
    keys.retain(|k| *k != Role::Admin as RoleKey);
    if !keys.contains(role) {
        *role = 0;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(6.0);
        for key in keys {
            if role_chip(ui, &v.role_name(key), v.role_color(key), *role == key) {
                *role = key;
            }
        }
    });
    form::note(
        ui,
        tr("« Comme ailleurs » suit les droits du rôle sur le serveur."),
    );
    let known = access.rules.iter().find(|r| r.role == *role).copied();
    let mut rule = known.unwrap_or(RoleRule {
        role: *role,
        allow: 0,
        deny: 0,
    });
    let usual = v.rights_of(*role);
    for (title, list) in rules::catalog() {
        let list: Vec<_> = list
            .into_iter()
            .filter(|r| r.0 & rights::IN_CHANNEL != 0)
            .collect();
        if list.is_empty() {
            continue;
        }
        form::group(ui, title, |ui| {
            for (bit, label, _) in list {
                let hint = if usual & bit != 0 {
                    tr("Ailleurs : permis")
                } else {
                    tr("Ailleurs : refusé")
                };
                let mut state = i8::from(rule.allow & bit != 0) - i8::from(rule.deny & bit != 0);
                let choices = [
                    (-1, tr("Refuser")),
                    (0, tr("Comme ailleurs")),
                    (1, tr("Permettre")),
                ];
                if form::pick(ui, label, hint, &mut state, &choices) {
                    rule.allow &= !bit;
                    rule.deny &= !bit;
                    match state {
                        1 => rule.allow |= bit,
                        -1 => rule.deny |= bit,
                        _ => {}
                    }
                }
            }
        });
    }
    if known != Some(rule) {
        access.rules.retain(|r| r.role != *role);
        if rule.allow | rule.deny != 0 {
            access.rules.push(rule);
            access.rules.sort_by_key(|r| r.role);
        }
    }
}

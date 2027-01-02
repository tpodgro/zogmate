//! Profils : la flamme et le texte de chacun, la carte qui s'ouvre d'un clic
//! sur quelqu'un, et le panneau de droite (membres ou description).

use super::i18n::tr;
use super::look::Face;
use super::theme::{self, pal};
use super::{
    Action, App, ChatTab, ImgState, ServerView, badges, emoji, form, icons, look, motion,
    paint_avatar, player, tinted,
};
use eframe::egui::{self, RichText};
use std::time::{Duration, Instant};
use zogmate_client::audio::Controls;
use zogmate_proto::{ClientId, ClientMsg, Profile, rights};

const CARD_WIDTH: f32 = 288.0;
/// Largeur à partir de laquelle mon profil se met en deux colonnes, et ce qui
/// les sépare.
const TWO_COLUMNS: f32 = 620.0;
const GUTTER: f32 = 32.0;
/// Largeur la plus grande de « Mes infos » : des lignes plus longues se lisent mal.
const INFOS_WIDTH: f32 = 700.0;
/// Hauteur à partir de laquelle les Sparks aussi restent en vue sur une colonne.
const ROOMY: f32 = 440.0;
/// Ce qui entoure ma flamme dans son cadre : mon pseudo, les boutons, les marges.
const PREVIEW_REST: f32 = 172.0;
/// La place gardée dessous : les Sparks avec leurs boutons, l'envie et le cadeau.
const UNDER_PREVIEW: f32 = 206.0;
/// Plus basse, ma flamme passe à côté de ses boutons.
const SMALLEST_FLAME: f32 = 130.0;
/// On redemande la présence de la personne affichée à ce rythme.
const REFRESH: Duration = Duration::from_secs(10);

/// La personne dont la carte est ouverte.
#[derive(Clone)]
pub struct Card {
    pub identity: String,
    pub name: String,
    /// Ce qui a été cliqué : la carte s'ouvre au-dessus.
    pub anchor: egui::Rect,
}

#[derive(Default)]
pub struct ProfileUi {
    card: Option<Card>,
    asked: Option<Instant>,
    /// L'onglet « Mes infos » est ouvert, au lieu de « Ma flamme ».
    pub(super) infos: bool,
    /// Texte en cours de modification dans les réglages.
    draft: Option<String>,
    /// Le dernier objet cliqué dans l'atelier, ou le dernier pack, à moi ou non :
    /// celui que je peux offrir.
    pub(super) pointed: Option<super::sparks::Trying>,
    /// La personne dont la flamme est montrée en grand.
    pub(super) portrait: Option<super::portrait::Portrait>,
    /// Mon apparence vient de changer : elle part une fois le choix posé.
    pub(super) look_changed: Option<Instant>,
    /// Ce que j'essaie dans l'atelier, pas encore validé.
    pub(super) fitting: Option<look::Fitting>,
    /// Ce que je cherche dans l'atelier.
    pub(super) sought: look::Sought,
    /// Le nom de la tenue que j'enregistre, et celle que je modifie.
    pub(super) outfit_name: String,
    pub(super) editing: Option<super::closet::Editing>,
}

/// Depuis quand quelqu'un est connecté et inactif, tel que reçu.
pub struct Presence {
    connected: u64,
    idle: u64,
    at: Instant,
}

impl Presence {
    pub fn new(connected: u64, idle: u64) -> Self {
        Self {
            connected,
            idle,
            at: Instant::now(),
        }
    }
}

/// Une durée en clair : « 5 min », « 2 h 07 », « 3 j 4 h ».
pub(super) fn duration(secs: u64) -> String {
    match secs {
        0..60 => tr("moins d'une minute").to_string(),
        60..3600 => tf!("{} min", secs / 60),
        3600..86_400 => tf!("{} h {}", secs / 3600, format!("{:02}", secs % 3600 / 60)),
        _ => tf!("{} j {} h", secs / 86_400, secs % 86_400 / 3600),
    }
}

impl ServerView {
    /// Ce qui représente cette personne.
    pub fn face<'a>(&'a self, identity: &'a str) -> Face<'a> {
        Face {
            look: self.look(identity),
            key: identity,
            shape: self.shapes.get(identity).copied().unwrap_or(0),
            skin: self.skin(identity),
        }
    }

    /// Tenue de la flamme de cette personne.
    pub fn skin(&self, identity: &str) -> &[u8] {
        self.skins.get(identity).map_or(&[], Vec::as_slice)
    }

    pub fn learn_profiles(&mut self, list: Vec<Profile>) {
        for p in list {
            if p.avatar.is_none() && p.about.is_empty() {
                self.profiles.remove(&p.identity);
            } else {
                self.profiles.insert(p.identity.clone(), p);
            }
        }
    }
}

impl App {
    pub(super) fn my_face(&self) -> Face<'_> {
        Face {
            look: Some(&self.settings.look),
            key: &self.my_identity,
            shape: self.settings.shape,
            skin: &self.settings.skin,
        }
    }

    /// Donne mon texte au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_profile(&mut self) {
        let Some(v) = &self.view else {
            return;
        };
        if !self.settings.profile_set {
            return;
        }
        let known = v.profiles.get(&self.my_identity);
        let about = self.settings.about.trim().to_string();
        if known.map_or("", |p| p.about.as_str()) != about {
            // L'image d'une version d'avant ne se montre plus, mais elle reste.
            let avatar = known.and_then(|p| p.avatar.as_ref()).map(|f| f.id.clone());
            self.send(ClientMsg::SetProfile { avatar, about });
        }
    }

    pub(super) fn card_open(&self) -> bool {
        self.profile.card.is_some()
    }

    /// Ouvre la carte de quelqu'un, ou la referme si c'était la sienne.
    pub(super) fn show_card(&mut self, card: Card) {
        let same = self
            .profile
            .card
            .as_ref()
            .is_some_and(|c| c.identity == card.identity && c.anchor.intersects(card.anchor));
        self.profile.card = (!same).then_some(card);
        self.profile.asked = None;
    }

    pub(super) fn close_card(&mut self) {
        self.profile.card = None;
    }

    pub(super) fn ui_card(&mut self, ctx: &egui::Context) {
        let Some(card) = self.profile.card.clone() else {
            return;
        };
        let Some(v) = &self.view else {
            self.profile.card = None;
            return;
        };
        let p = pal();
        let here = v.clients.values().find(|c| c.identity == card.identity);
        // Le temps d'inactivité se met à jour tant que la carte est ouverte.
        if let Some(c) = here
            && self.profile.asked.is_none_or(|t| t.elapsed() > REFRESH)
        {
            self.send(ClientMsg::GetPresence { client: c.id });
            self.profile.asked = Some(Instant::now());
        }
        let id = egui::Id::new("carte-profil");
        let height = ctx
            .memory(|m| m.area_rect(id))
            .map_or(260.0, |r| r.height());
        let a = card.anchor;
        // Au-dessus de la personne ; en dessous s'il n'y a pas la place.
        let (pivot, at) = if a.top() - height - 14.0 > 0.0 {
            (
                egui::Align2::LEFT_BOTTOM,
                a.left_top() - egui::vec2(0.0, 6.0),
            )
        } else {
            (
                egui::Align2::LEFT_TOP,
                a.left_bottom() + egui::vec2(0.0, 6.0),
            )
        };
        let mut actions = Vec::new();
        let mut close = false;
        let mut edit = false;
        let area = egui::Area::new(id)
            .order(egui::Order::Foreground)
            .pivot(pivot)
            .fixed_pos(at)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.raised)
                    .stroke(egui::Stroke::new(1.0_f32, p.line))
                    .corner_radius(14)
                    .shadow(ui.visuals().popup_shadow)
                    .show(ui, |ui| {
                        ui.set_width(CARD_WIDTH);
                        self.person(ui, &card.identity, &card.name, &mut actions, &mut edit);
                    });
            });
        let rect = area.response.rect;
        ctx.input(|i| {
            close |= i.key_pressed(egui::Key::Escape);
            // Un appui ailleurs la referme (sur la même personne aussi, mais
            // c'est `show_card` qui s'en charge au relâchement).
            if i.pointer.any_pressed()
                && let Some(pos) = i.pointer.interact_pos()
            {
                close |= !rect.contains(pos) && !a.contains(pos);
            }
            close |= i.smooth_scroll_delta.y != 0.0
                && i.pointer.hover_pos().is_some_and(|pos| !rect.contains(pos));
        });
        if edit {
            self.settings_open = true;
            self.settings_tab = super::prefs::PROFILE;
        }
        // Copier mon code laisse la carte ouverte : elle le confirme sur place.
        let leaves = |a: &Action| !matches!(a, Action::CopyFriendCode);
        if close || edit || actions.iter().any(leaves) {
            self.profile.card = None;
        }
        for a in actions {
            self.apply_ctx(ctx, a);
        }
    }

    /// Image, nom, rôle, texte, présence et gestes utiles : le contenu de la
    /// carte, et du panneau de droite dans une conversation privée.
    fn person(
        &self,
        ui: &mut egui::Ui,
        identity: &str,
        name: &str,
        actions: &mut Vec<Action>,
        edit: &mut bool,
    ) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let here = v.clients.values().find(|c| c.identity == identity);
        let name = here.map_or(name, |c| c.nickname.as_str());
        let me = identity == self.my_identity;
        let width = ui.available_width();
        let (band, _) = ui.allocate_exact_size(egui::vec2(width, 54.0), egui::Sense::hover());
        let round = egui::CornerRadius {
            nw: 14,
            ne: 14,
            sw: 0,
            se: 0,
        };
        let tint = theme::mix(look::badge_color(name, v.look(identity)), p.panel, 0.35);
        ui.painter().rect_filled(band, round, tint);
        let center = egui::pos2(band.left() + 54.0, band.bottom() + 6.0);
        ui.painter().circle_filled(center, 44.0, p.raised);
        paint_avatar(ui, center, 40.0, name, v.face(identity));
        // Sa flamme s'ouvre en grand : une icône le dit au survol.
        let tip = tr("Voir sa flamme en grand");
        let spot = egui::Rect::from_center_size(center, egui::Vec2::splat(88.0));
        let open = ui
            .interact(spot, ui.id().with("portrait"), egui::Sense::click())
            .on_hover_text(tip);
        open.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
        let lit = motion::toward(
            ui.ctx(),
            open.id.with("survol"),
            open.hovered() || open.has_focus(),
            motion::QUICK,
        );
        if lit > 0.0 {
            let veil = egui::Color32::from_black_alpha((150.0 * lit) as u8);
            ui.painter().circle_filled(center, 44.0, veil);
            let ink = egui::Color32::WHITE.gamma_multiply(lit);
            icons::paint(ui.painter(), icons::FULLSCREEN, center, 30.0, ink);
        }
        if open.clicked() {
            actions.push(Action::ShowFlame(identity.into(), name.into()));
        }
        if here.is_some() {
            let dot = center + egui::vec2(29.0, 29.0);
            ui.painter().circle_filled(dot, 9.0, p.raised);
            ui.painter().circle_filled(dot, 6.0, p.green);
        }
        // Le rôle, à droite de l'image.
        if let Some(key) = here.map(|c| v.key_of(c)).filter(|k| *k > 0) {
            let label = v.role_name(key);
            let color = v.role_color(key);
            let font = egui::FontId::new(11.5, egui::FontFamily::Name("bold".into()));
            let text = ui
                .painter()
                .layout_no_wrap(label.clone(), font.clone(), color);
            let icon = v.role_icon(key);
            let lead = if icon == look::RoleIcon::None {
                0.0
            } else {
                18.0
            };
            let size = egui::vec2(text.size().x + 18.0 + lead, 21.0);
            let pill = egui::Rect::from_min_size(
                egui::pos2(band.right() - size.x - 12.0, band.bottom() + 9.0),
                size,
            );
            ui.painter()
                .rect_filled(pill, 10.0, theme::mix(p.raised, color, 0.16));
            let spot = egui::pos2(pill.left() + 16.0, pill.center().y);
            icon.paint(ui, spot, 15.0, color);
            let at = egui::pos2(pill.left() + 9.0 + lead, pill.center().y);
            emoji::paint_line(ui, at, &label, font, color, size.x);
        }
        ui.add_space(50.0);
        egui::Frame::new()
            .inner_margin(egui::Margin {
                left: 16,
                right: 16,
                top: 4,
                bottom: 14,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 5.0;
                let ink = look::name_color(name, v.look(identity));
                let font = theme::bold_font(18.0);
                emoji::line(ui, name, font, ink, egui::Sense::hover());
                let tag = format!("#{}", zogmate_proto::tag_of(identity));
                if !me {
                    ui.label(RichText::new(tag).color(p.dim).small());
                } else if my_tag(ui, &tag, self.my_friend_code().is_some()) {
                    actions.push(Action::CopyFriendCode);
                }
                let about = v.profiles.get(identity).map_or("", |p| p.about.as_str());
                let bot = v.bot_ids.contains(identity);
                if bot {
                    bot_about(ui, about, actions);
                } else if !about.is_empty() {
                    ui.add_space(3.0);
                    emoji::paragraph(ui, about, 13.5, p.text);
                }
                if let Some(owned) = self.proven(identity).filter(|_| !bot) {
                    badges::row(ui, owned);
                }
                let wishes = if bot { vec![] } else { self.wishes(identity) };
                if !wishes.is_empty() {
                    ui.add_space(3.0);
                    let label = if me {
                        tr("Tes envies")
                    } else {
                        tr("Ses envies")
                    };
                    ui.label(RichText::new(label).color(p.dim).size(13.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(5.0, 5.0);
                        for (slot, n) in wishes {
                            let name = tr(super::skin::item_name(slot, n));
                            let give = !me && self.trial.is_none() && self.can_give();
                            let label = icons::text_sized(icons::HEART, name, 13.0, None);
                            let b = egui::Button::new(label).min_size(egui::vec2(0.0, 28.0));
                            let r = tinted(ui, give, p.hover, b);
                            if r.on_hover_text(tr("Lui offrir cet objet")).clicked() {
                                actions.push(Action::GiveWish(identity.into(), (slot, n)));
                            }
                        }
                    });
                }
                ui.add_space(3.0);
                let fact = |ui: &mut egui::Ui, icon: &str, text: &str| {
                    let size = egui::vec2(ui.available_width(), 19.0);
                    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let y = r.center().y;
                    icons::paint(
                        ui.painter(),
                        icon,
                        egui::pos2(r.left() + 8.0, y),
                        15.0,
                        p.dim,
                    );
                    let at = egui::pos2(r.left() + 24.0, y);
                    let font = egui::FontId::proportional(13.0);
                    emoji::paint_line(ui, at, text, font, p.text, r.width() - 24.0);
                };
                self.ui_twitch_card(ui, identity, here.map(|c| c.id), actions);
                let Some(c) = here else {
                    fact(ui, icons::POWER, tr("Pas connecté en ce moment"));
                    return;
                };
                // Un bot n'est montré dans aucun canal, et sa présence ne dit rien.
                if !bot {
                    fact(ui, icons::VOLUME, &v.channel_name(c.channel));
                }
                if let Some(s) = v.presence.get(&c.id).filter(|_| !bot) {
                    let more = s.at.elapsed().as_secs();
                    let since = match s.connected + more {
                        0..60 => tr("Vient de se connecter").to_string(),
                        secs => tf!("Connecté depuis {}", duration(secs)),
                    };
                    fact(ui, icons::POWER, &since);
                    // Mon ordinateur ne sait pas si l'autre a bougé depuis la
                    // réponse : on s'en tient à ce que le serveur a dit.
                    let idle = if s.idle < 60 {
                        tr("Actif en ce moment").to_string()
                    } else {
                        tf!("Inactif depuis {}", duration(s.idle))
                    };
                    fact(ui, icons::RECENT, &idle);
                }
                if c.sharing {
                    fact(ui, icons::SCREEN, tr("Partage son écran"));
                }
                ui.add_space(5.0);
                if me {
                    let b = egui::Button::new(icons::text(icons::EDIT, tr("Modifier mon profil")))
                        .min_size(egui::vec2(ui.available_width(), 32.0));
                    *edit |= tinted(ui, true, p.hover, b).clicked();
                    return;
                }
                if !bot {
                    volume_row(ui, &self.controls, c.id, Some(identity), 130.0);
                }
                if self.trial.is_some() {
                    return;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let b = egui::Button::new(icons::text_sized(
                        icons::MAIL,
                        tr("Message"),
                        13.5,
                        Some(theme::INK),
                    ))
                    .min_size(egui::vec2(0.0, 32.0));
                    if tinted(ui, true, p.accent, b).clicked() {
                        actions.push(Action::OpenDm(c.id));
                    }
                    if bot {
                        return;
                    }
                    if v.may(rights::POKE) {
                        let b = egui::Button::new(icons::text_sized(
                            icons::POKE,
                            tr("Poke"),
                            13.5,
                            None,
                        ))
                        .min_size(egui::vec2(0.0, 32.0));
                        let r = tinted(ui, v.no_poke(c).is_none(), p.hover, b)
                            .on_disabled_hover_text(v.no_poke(c).unwrap_or_default());
                        if r.clicked() {
                            actions.push(Action::AskPoke(c.id));
                        }
                    }
                    let friend = self.settings.friends.iter().any(|f| f.identity == identity);
                    if !friend && !v.sent_requests.contains(&c.id) {
                        let r = icons::button_with(
                            ui,
                            icons::PERSON_ADD,
                            tr("Ajouter en ami"),
                            32.0,
                            None,
                            false,
                        );
                        if r.clicked() {
                            actions.push(Action::AddFriend(c.id));
                        }
                    }
                });
            });
    }

    // -----------------------------------------------------------------------
    // Réglages : mon profil
    // -----------------------------------------------------------------------

    /// Deux onglets. Dans « Ma flamme », elle reste en vue avec ses boutons : seuls
    /// les objets défilent.
    pub(super) fn ui_profile_settings(&mut self, ui: &mut egui::Ui) {
        let title = (
            tr("Mon profil"),
            tr("Ta flamme et ton texte, vus d'un clic sur ton nom"),
        );
        let tabs = [(false, tr("Ma flamme")), (true, tr("Mes infos"))];
        form::tabbed(ui, title, &mut self.profile.infos, &tabs);
        if self.profile.infos {
            form::below(ui, "mes-infos", |ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width().min(INFOS_WIDTH));
                    super::finder::within(ui, super::finder::INFOS, |ui| {
                        self.ui_about(ui);
                        ui.add_space(10.0);
                        self.ui_badges(ui);
                    });
                });
            });
            return;
        }
        let (top, width) = (ui.cursor().min, ui.available_width());
        let room = ui.clip_rect().bottom() - top.y - 12.0;
        if width < TWO_COLUMNS {
            self.ui_flame_preview(ui, None);
            // Dans une fenêtre basse, il ne resterait plus de place aux objets.
            let roomy = room >= ROOMY;
            if roomy {
                self.ui_buy(ui);
            }
            form::below(ui, "ma-flamme", |ui| {
                if !roomy {
                    self.ui_buy(ui);
                }
                self.ui_wish(ui);
                self.ui_give(ui);
                ui.add_space(8.0);
                self.ui_look_settings(ui, None);
            });
            return;
        }
        let side = (width * 0.36).clamp(290.0, 388.0);
        form::below(ui, "ma-flamme", |ui| {
            let start = side + GUTTER;
            let layout = egui::Layout::top_down(egui::Align::Min);
            let area = egui::Rect::from_min_size(top, egui::vec2(side, room));
            let left = egui::UiBuilder::new().id_salt("gauche").max_rect(area);
            // Posée à la même place quel que soit le défilement, mais dans ce qui
            // défile : la molette y marche aussi.
            self.ui_flame_column(&mut ui.new_child(left.layout(layout)), room);
            let at = ui.cursor().min + egui::vec2(start, 0.0);
            let area = egui::Rect::from_min_size(at, egui::vec2(width - start, f32::INFINITY));
            let right = egui::UiBuilder::new().id_salt("droite").max_rect(area);
            let mut right = ui.new_child(right.layout(layout));
            right.set_width(width - start);
            self.ui_look_settings(&mut right, Some(GUTTER));
            ui.advance_cursor_after_rect(right.min_rect());
        });
    }

    /// Ma flamme et ses boutons, puis les Sparks : tout tient dans `room`.
    fn ui_flame_column(&mut self, ui: &mut egui::Ui, room: f32) {
        let tall = room - PREVIEW_REST - UNDER_PREVIEW;
        self.ui_flame_preview(ui, Some(tall).filter(|t| *t >= SMALLEST_FLAME));
        // Un long message peut dépasser : il défile, sans pousser la flamme.
        egui::ScrollArea::vertical()
            .id_salt("sous-la-flamme")
            .auto_shrink([false, true])
            .show(ui, |ui| {
                self.ui_buy(ui);
                self.ui_wish(ui);
                self.ui_give(ui);
            });
    }

    /// Mon texte, puis ma chaîne.
    fn ui_about(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        super::finder::title(ui, tr("À propos de moi"));
        ui.label(super::bold(tr("À propos de moi"), 13.5));
        let mut draft = self
            .profile
            .draft
            .take()
            .unwrap_or_else(|| self.settings.about.clone());
        emoji::area(ui, "a-propos", &mut draft, zogmate_proto::MAX_ABOUT, 3);
        let mut save = false;
        ui.horizontal(|ui| {
            let changed = draft.trim() != self.settings.about;
            let b = egui::Button::new(RichText::new(tr("Enregistrer")).color(if changed {
                theme::INK
            } else {
                p.dim
            }));
            save = tinted(ui, changed, if changed { p.accent } else { p.raised }, b).clicked();
            ui.label(
                RichText::new(format!(
                    "{}/{}",
                    draft.chars().count(),
                    zogmate_proto::MAX_ABOUT
                ))
                .color(p.dim)
                .small(),
            );
        });
        ui.add_space(10.0);
        self.ui_twitch_settings(ui);
        if save {
            self.settings.about = zogmate_proto::clean_text(&draft, zogmate_proto::MAX_ABOUT);
        } else {
            self.profile.draft = Some(draft);
        }
        if save {
            self.settings.profile_set = true;
            self.settings.save();
            self.send_profile();
        }
    }

    // -----------------------------------------------------------------------
    // Panneau de droite
    // -----------------------------------------------------------------------

    /// La bannière est-elle déjà montrée dans le panneau de droite ?
    pub(super) fn banner_beside(&self) -> bool {
        self.side_open() && self.side_tab() == 2
    }

    /// Présentation de ce qu'on lit : canal, serveur, ou personne.
    pub(super) fn ui_info(&self, ui: &mut egui::Ui, actions: &mut Vec<Action>, edit: &mut bool) {
        let p = pal();
        let Some(v) = &self.view else { return };
        let banner = match v.tab {
            ChatTab::Server => v.banner.as_ref(),
            ChatTab::Channel(c) => v.custom.get(&c).and_then(|c| c.banner.as_ref()),
            ChatTab::Dm(id) => {
                let dm = v.dms.get(&id);
                let identity = v
                    .clients
                    .get(&id)
                    .map(|c| c.identity.as_str())
                    .or(dm.map(|d| d.identity.as_str()))
                    .unwrap_or_default();
                let name = dm.map(|d| d.name.as_str()).unwrap_or_default();
                egui::Frame::new()
                    .fill(p.raised)
                    .corner_radius(14)
                    .show(ui, |ui| self.person(ui, identity, name, actions, edit));
                return;
            }
        };
        if let Some(b) = banner {
            let width = ui.available_width();
            let height = match self.images.get(&b.image.id) {
                Some(ImgState::Ready(picture)) => {
                    (width * picture.size.y / picture.size.x).clamp(56.0, 170.0)
                }
                _ => 72.0,
            };
            self.banner_image(ui, b, height);
            ui.add_space(8.0);
        }
        let section = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(10.0);
            ui.label(RichText::new(text.to_uppercase()).color(p.dim).size(13.0));
            ui.add_space(2.0);
        };
        match v.tab {
            ChatTab::Channel(id) => {
                let Some(c) = v.channels.get(&id) else { return };
                ui.horizontal(|ui| {
                    let icon = if v.text_only(id) {
                        icons::TAG
                    } else {
                        icons::VOLUME
                    };
                    ui.label(icons::text_sized(icon, "", 17.0, Some(p.accent)));
                    emoji::title(ui, &c.name, 17.0);
                });
                if !c.topic.is_empty() {
                    emoji::paragraph(ui, &c.topic, 13.0, p.dim);
                }
                // Sans description, rien : ni titre, ni bouton.
                let about = v.abouts.get(&id).map_or("", String::as_str);
                if !about.is_empty() {
                    section(ui, tr("Description"));
                    emoji::rich(ui, about, 13.5, p.text);
                }
                if !about.is_empty() && v.manages(id) {
                    ui.add_space(6.0);
                    let b = icons::text_sized(icons::EDIT, tr("Modifier"), 13.0, None);
                    if ui
                        .button(b)
                        .on_hover_text(tr("Description, bannière et réglages de ce canal"))
                        .clicked()
                    {
                        actions.push(Action::EditChannel(id));
                    }
                }
                let mut facts: Vec<(&str, String)> = Vec::new();
                if let Some(n) = c.max_clients.filter(|_| !v.text_only(id)) {
                    facts.push((icons::PEOPLE, tf!("{} places", n)));
                }
                if c.has_password {
                    facts.push((icons::LOCK, tr("Protégé par un mot de passe").into()));
                }
                if v.hides(id) {
                    let label = tr("Privé, invisible pour les autres");
                    facts.push((icons::LOCKED, label.into()));
                } else if v.lock(id).is_some() {
                    facts.push((icons::LOCKED, tr("Verrouillé").into()));
                }
                let silence = v.silence(id);
                if silence.text {
                    facts.push((
                        icons::FORUM,
                        tr("Les messages sont désactivés dans ce canal").into(),
                    ));
                }
                if silence.voice {
                    facts.push((
                        icons::MIC_OFF,
                        tr("La voix est désactivée dans ce canal").into(),
                    ));
                }
                if v.quiet(id) {
                    facts.push((icons::QUIET, tr("Ne pas déranger").into()));
                }
                if v.afk.0 > 0 && v.afk.1 == Some(id) {
                    facts.push((
                        icons::RECENT,
                        tf!("On y est déplacé après {} min d'inactivité", v.afk.0),
                    ));
                }
                if v.open_channels.contains(&id) {
                    facts.push((icons::HEARING, tr("Écoute ouverte").into()));
                }
                if !facts.is_empty() {
                    ui.add_space(8.0);
                }
                for (icon, text) in facts {
                    ui.label(icons::text_sized(icon, &text, 12.5, Some(p.dim)));
                }
            }
            _ => {
                emoji::title(ui, &v.name, 17.0);
                ui.label(
                    RichText::new(tf!(
                        "{} connecté{}",
                        v.clients.len(),
                        if v.clients.len() > 1 { "s" } else { "" }
                    ))
                    .color(p.dim)
                    .small(),
                );
                if !v.motd.is_empty() {
                    section(ui, tr("Bienvenue"));
                    emoji::rich(ui, &v.motd, 13.5, p.text);
                }
                if !v.rules.is_empty() {
                    section(ui, tr("Règlement"));
                    emoji::rich(ui, &v.rules, 13.5, p.text);
                }
            }
        }
        ui.add_space(10.0);
    }

    // -----------------------------------------------------------------------
    // Volumes
    // -----------------------------------------------------------------------

    /// Remet à chacun le volume que je lui avais choisi.
    pub(super) fn restore_volume(&self, id: ClientId, identity: &str) {
        for (saved, live) in [
            (&self.settings.user_volumes, &self.controls.user_volume),
            (&self.settings.muted_volumes, &self.controls.muted_volume),
            (&self.settings.share_volumes, &self.controls.share_volume),
            (&self.settings.muted_shares, &self.controls.muted_share),
        ] {
            if let Ok(mut live) = live.lock() {
                match saved.get(identity) {
                    Some(v) => live.insert(id, *v),
                    None => live.remove(&id),
                };
            }
        }
        let b = self.settings.blocked.get(identity);
        let what = b.map(|b| b.what()).unwrap_or_default();
        self.controls.set_blocked(id, what);
    }

    /// `muted` : le volume à rendre, si on vient de couper d'un clic.
    pub(super) fn remember_volume(
        &mut self,
        identity: &str,
        volume: f32,
        muted: Option<f32>,
        share: bool,
    ) {
        let s = &mut self.settings;
        let (saved, before) = if share {
            (&mut s.share_volumes, &mut s.muted_shares)
        } else {
            (&mut s.user_volumes, &mut s.muted_volumes)
        };
        match muted.filter(|_| !identity.is_empty()) {
            Some(v) => before.insert(identity.to_string(), v),
            None => before.remove(identity),
        };
        if identity.is_empty() || (volume - 1.0).abs() < 0.005 {
            saved.remove(identity);
        } else {
            saved.insert(identity.to_string(), volume);
        }
        self.unsaved = Some(Instant::now());
    }

    /// Retient le volume que cette personne a maintenant.
    pub(super) fn note_volume(&mut self, id: ClientId, identity: &str) {
        self.keep_volume(VolumeNote {
            identity: identity.to_string(),
            volume: self.controls.user_volume(id),
            muted: self.controls.muted_volume(id),
        });
    }

    fn keep_volume(&mut self, note: VolumeNote) {
        self.remember_volume(&note.identity, note.volume, note.muted, false);
    }

    /// Retient le volume réglé dans un menu ou une carte, et l'écrit sur le
    /// disque une fois le curseur relâché.
    pub(super) fn volumes_tick(&mut self, ctx: &egui::Context) {
        let note = ctx.data_mut(|d| d.remove_temp::<VolumeNote>(volume_note()));
        if let Some(note) = note {
            self.keep_volume(note);
        }
        if let Some(at) = self.unsaved {
            if at.elapsed() > Duration::from_millis(700) {
                self.unsaved = None;
                self.settings.save();
            } else {
                ctx.request_repaint_after(Duration::from_millis(750));
            }
        }
    }
}

/// Pourquoi le poke est grisé.
pub const NO_POKE: &str = "Cette personne partage son écran : pas de poke pendant un stream";

/// Un volume réglé dans un menu ou une carte, à retenir pour cette identité.
#[derive(Clone, Default)]
struct VolumeNote {
    identity: String,
    volume: f32,
    /// Le volume à lui rendre, si elle vient d'être coupée.
    muted: Option<f32>,
}

/// Mon tag, sur ma carte et sous mon pseudo : un clic copie de quoi m'ajouter en ami, et une coche le
/// confirme. `ready` : ai-je déjà un code à donner ?
pub(super) fn my_tag(ui: &mut egui::Ui, tag: &str, ready: bool) -> bool {
    let p = pal();
    let font = egui::TextStyle::Small.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(tag.to_string(), font, egui::Color32::PLACEHOLDER);
    let size = egui::vec2(text.size().x + 20.0, text.size().y.max(18.0));
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let tip = tr("Copier ton code ami : qui le reçoit peut t'ajouter de n'importe où");
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    let done = r.id.with("copie");
    if r.clicked() && ready {
        motion::copy(ui.ctx(), done);
    }
    let lit = if r.has_focus() {
        1.0
    } else {
        motion::hover(ui, &r)
    };
    let ink = theme::mix(p.dim, p.strong, lit);
    let at = egui::pos2(rect.left(), rect.center().y - text.size().y / 2.0);
    let icon_at = egui::pos2(rect.right() - 7.0, rect.center().y);
    ui.painter().galley(at, text, ink);
    let (icon, ink) = if motion::copied(ui.ctx(), done) {
        (icons::CHECK, p.green)
    } else {
        (icons::COPY, ink)
    };
    icons::paint(ui.painter(), icon, icon_at, 14.0, ink);
    r.on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// Où un curseur de volume laisse son réglage, pour qu'il soit retenu.
fn volume_note() -> egui::Id {
    egui::Id::new("volume-regle")
}

/// Volume d'une personne : l'icône la coupe ou la rétablit, le curseur la règle.
/// Retenu pour la prochaine fois si on donne son identité.
pub fn volume_row(
    ui: &mut egui::Ui,
    controls: &Controls,
    id: ClientId,
    identity: Option<&str>,
    width: f32,
) {
    let mut vol = controls.user_volume(id);
    let row = egui::vec2(ui.available_width(), 24.0);
    let center = egui::Layout::left_to_right(egui::Align::Center);
    let changed = ui
        .allocate_ui_with_layout(row, center, |ui| {
            let p = pal();
            let (icon, tip, ink) = if vol > 0.0 {
                (icons::VOLUME, tr("Couper pour toi seulement"), p.text)
            } else {
                (icons::VOLUME_OFF, tr("Réactiver le son"), p.red)
            };
            let muted = icons::button_with(ui, icon, tip, 24.0, Some(ink), false).clicked();
            if muted {
                controls.toggle_user_mute(id);
                vol = controls.user_volume(id);
            }
            ui.spacing_mut().slider_width = width;
            // Le fond des cartes a la couleur habituelle du rail.
            ui.visuals_mut().widgets.inactive.bg_fill = theme::mix(p.hover, p.strong, 0.12);
            let tip = tr("Son volume, pour toi seulement");
            let changed = player::level(ui, &mut vol, 2.0, tip);
            if changed {
                controls.set_user_volume(id, vol);
            }
            muted || changed
        })
        .inner;
    if let Some(identity) = identity.filter(|_| changed) {
        let note = VolumeNote {
            identity: identity.to_string(),
            volume: vol,
            muted: controls.muted_volume(id),
        };
        ui.data_mut(|d| d.insert_temp(volume_note(), note));
    }
}

/// Curseur en pour cent.
pub fn percent(value: &mut f32, max: f32) -> egui::Slider<'_> {
    egui::Slider::new(value, 0.0..=max)
        .step_by(0.01)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
        .custom_parser(|t| {
            let t = t.trim().trim_end_matches('%').trim();
            t.parse::<f64>().ok().map(|v| v / 100.0)
        })
}

/// Une ligne du texte d'un bot.
#[derive(Debug, PartialEq)]
enum BotLine<'a> {
    /// « !commande Pseudo : ce qu'elle fait »
    Command(&'a str, &'a str),
    Text(&'a str),
}

fn bot_lines(about: &str) -> Vec<BotLine<'_>> {
    let lines = about.lines().map(str::trim).filter(|l| !l.is_empty());
    lines
        .map(|line| {
            let name = line.strip_prefix(['!', '/']);
            if !name.is_some_and(|n| n.starts_with(char::is_alphanumeric)) {
                return BotLine::Text(line);
            }
            let (command, what) = line.split_once(" : ").unwrap_or((line, ""));
            BotLine::Command(command.trim(), what.trim())
        })
        .collect()
}

/// Ce qu'un clic sur une commande écrit : son nom, et une espace s'il reste
/// quelque chose à préciser.
fn typed(command: &str) -> String {
    match command.split_once(char::is_whitespace) {
        Some((name, _)) => format!("{name} "),
        None => command.to_string(),
    }
}

/// Ce que sait faire un bot : ses commandes, à écrire d'un clic.
fn bot_about(ui: &mut egui::Ui, about: &str, actions: &mut Vec<Action>) {
    let p = pal();
    ui.add_space(3.0);
    for (i, line) in bot_lines(about).into_iter().enumerate() {
        let (command, what) = match line {
            BotLine::Text(text) => {
                emoji::paragraph(ui, text, 13.5, p.text);
                continue;
            }
            BotLine::Command(command, what) => (command, what),
        };
        let tall = if what.is_empty() { 28.0 } else { 44.0 };
        let size = egui::vec2(ui.available_width(), tall);
        let (_, rect) = ui.allocate_space(size);
        let r = ui.interact(rect, ui.id().with(("commande", i)), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, command));
        let lit = r.hovered() || r.has_focus();
        let fill = if lit { p.hover } else { p.panel };
        ui.painter().rect_filled(rect, 9.0, fill);
        let (left, room) = (rect.left() + 10.0, rect.width() - 20.0);
        let y = if what.is_empty() {
            rect.center().y
        } else {
            rect.top() + 14.5
        };
        let font = theme::bold_font(13.5);
        emoji::paint_line(ui, egui::pos2(left, y), command, font, p.strong, room);
        let font = egui::FontId::proportional(12.5);
        let at = egui::pos2(left, rect.top() + 31.0);
        emoji::paint_line(ui, at, what, font, p.dim, room);
        let tip = tr("Clique pour l'écrire dans le tchat");
        let tip = if what.is_empty() {
            tip.to_string()
        } else {
            format!("{what}\n{tip}")
        };
        if emoji::tip(r, tip).clicked() {
            actions.push(Action::Type(typed(command)));
        }
    }
    ui.add_space(3.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bot_lists_its_commands() {
        let about = "Stats du club :\n!club : le classement\n\n!stats Pseudo : élo\n!aide\n!!";
        assert_eq!(
            bot_lines(about),
            [
                BotLine::Text("Stats du club :"),
                BotLine::Command("!club", "le classement"),
                BotLine::Command("!stats Pseudo", "élo"),
                BotLine::Command("!aide", ""),
                BotLine::Text("!!"),
            ]
        );
        assert_eq!(
            (typed("!club"), typed("!stats Pseudo")),
            ("!club".into(), "!stats ".into())
        );
    }

    use zogmate_client::audio::TransmitMode;

    /// Un clic sur l'icône coupe la personne, le suivant lui rend son volume.
    #[test]
    fn the_icon_mutes_and_gives_the_volume_back() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let controls = Controls::new(TransmitMode::Continuous, -45, 1.0);
        controls.set_user_volume(7, 0.5);
        let frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut at = egui::Pos2::ZERO;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    at = ui.cursor().min + egui::vec2(12.0, 12.0);
                    volume_row(ui, &controls, 7, Some("elle"), 110.0);
                });
            });
            at
        };
        let click = || {
            let pos = frame(Vec::new());
            for pressed in [true, false] {
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ]);
            }
            let note = ctx.data_mut(|d| d.remove_temp::<VolumeNote>(volume_note()));
            let note = note.expect("à retenir");
            assert_eq!(note.identity, "elle");
            (controls.user_volume(7), note.volume, note.muted)
        };
        assert_eq!(click(), (0.0, 0.0, Some(0.5)));
        assert_eq!(click(), (0.5, 0.5, None));
        // Descendue à zéro au curseur : rien à rendre, elle revient à 100 %.
        controls.set_user_volume(7, 0.0);
        assert_eq!(click(), (1.0, 1.0, None));
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(20), "moins d'une minute");
        assert_eq!(duration(5 * 60 + 40), "5 min");
        assert_eq!(duration(2 * 3600 + 7 * 60), "2 h 07");
        assert_eq!(duration(3 * 86_400 + 4 * 3600), "3 j 4 h");
    }
}

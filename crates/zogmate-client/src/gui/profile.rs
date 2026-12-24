//! Profils : l'image et le texte de chacun, la carte qui s'ouvre d'un clic
//! sur quelqu'un, et le panneau de droite (membres ou description).

use super::i18n::tr;
use super::look::Face;
use super::pictures::{self, Picture};
use super::theme::{self, pal};
use super::{
    Action, App, ChatTab, ImgState, Purpose, ServerView, avatar, emoji, icons, look, net,
    paint_avatar, tinted,
};
use eframe::egui::{self, Color32, RichText};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zogmate_client::session::{Command, Deposit};
use zogmate_proto::rights;
use zogmate_proto::{ClientId, ClientMsg, FileInfo, Profile};

/// Côté des images de profil envoyées, en pixels.
const AVATAR: u32 = 256;
const CARD_WIDTH: f32 = 288.0;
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
    /// Texte en cours de modification dans les réglages.
    draft: Option<String>,
    /// Mon apparence vient de changer : elle part une fois le choix posé.
    pub(super) look_changed: Option<Instant>,
    /// Mon image, pour l'écran d'accueil et les réglages (nom du fichier).
    face: Option<(String, Option<Picture>)>,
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
fn duration(secs: u64) -> String {
    match secs {
        0..60 => tr("moins d'une minute").to_string(),
        60..3600 => tf!("{} min", secs / 60),
        3600..86_400 => tf!("{} h {}", secs / 3600, format!("{:02}", secs % 3600 / 60)),
        _ => tf!("{} j {} h", secs / 86_400, secs % 86_400 / 3600),
    }
}

fn avatars_dir() -> PathBuf {
    net::config_dir().join("avatars")
}

/// Mon image de profil : carrée, réduite, rangée sous un nom qui contient son
/// condensé. Renvoie ce nom.
fn prepare_avatar(source: &Path) -> Result<String, String> {
    let img = pictures::load_upright(source)
        .ok_or_else(|| tr("ce fichier n'est pas une image lisible").to_string())?;
    let img = img.resize_to_fill(AVATAR, AVATAR, image::imageops::FilterType::Lanczos3);
    let opaque = !img.color().has_alpha() || img.to_rgba8().pixels().all(|px| px[3] == 255);
    let mut bytes = std::io::Cursor::new(Vec::new());
    let ext = if opaque { "jpg" } else { "png" };
    if opaque {
        let coder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 88);
        img.to_rgb8().write_with_encoder(coder)
    } else {
        img.write_to(&mut bytes, image::ImageFormat::Png)
    }
    .map_err(|e| e.to_string())?;
    let bytes = bytes.into_inner();
    let hash: String = Sha256::digest(&bytes)[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let name = format!("avatar-{hash}.{ext}");
    let dir = avatars_dir();
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(dir.join(&name), bytes))
        .map_err(|e| e.to_string())?;
    Ok(name)
}

impl ServerView {
    /// Image de profil de cette personne, si elle en a une et qu'elle est là.
    /// Sinon, elle est demandée au serveur.
    pub fn face(&self, identity: &str) -> Face<'_> {
        Face {
            picture: self.picture(identity),
            look: self.look(identity),
        }
    }

    pub fn picture(&self, identity: &str) -> Option<&Picture> {
        let avatar = self.profiles.get(identity)?.avatar.as_ref()?;
        let known = self.faces.get(&avatar.id);
        if known.is_none() {
            let mut wanted = self.wanted_faces.borrow_mut();
            if !wanted.iter().any(|f| f.id == avatar.id) {
                wanted.push(avatar.clone());
            }
        }
        known?.as_ref()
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
    pub(super) fn profile_tick(&mut self) {
        let wanted: Vec<FileInfo> = match &self.view {
            Some(v) => std::mem::take(&mut v.wanted_faces.borrow_mut()),
            None => return,
        };
        for file in wanted {
            if !zogmate_proto::valid_file_id(&file.id)
                || !file.is_image()
                || file.size > zogmate_proto::MAX_AVATAR_BYTES
            {
                self.set_face(file.id, None);
                continue;
            }
            let path = Self::cache_path(&file);
            if path.exists() {
                self.set_face(file.id, Picture::from_file(&path));
                continue;
            }
            self.set_face(file.id.clone(), None);
            self.downloads
                .insert(path.clone(), Purpose::Face(file.id.clone()));
            self.cmd(Command::Download { file, dest: path });
        }
    }

    fn set_face(&mut self, id: String, face: Option<Picture>) {
        if let Some(v) = &mut self.view {
            v.faces.insert(id, face);
        }
    }

    pub(super) fn face_arrived(&mut self, id: String, name: &str, path: &Path) {
        self.set_face(id, Picture::from_file(path));
        // Mon image, choisie sur un autre de mes appareils.
        let mine = avatars_dir().join(name);
        if name == self.settings.avatar && !mine.exists() {
            let _ = std::fs::create_dir_all(avatars_dir());
            let _ = std::fs::copy(path, mine);
            self.profile.face = None;
        }
    }

    /// Mon image de profil, avec ou sans serveur.
    pub(super) fn load_my_face(&mut self) {
        let name = &self.settings.avatar;
        if self.profile.face.as_ref().is_none_or(|(n, _)| n != name) {
            let path = avatars_dir().join(name);
            let face = (!name.is_empty())
                .then(|| Picture::from_file(&path))
                .flatten();
            self.profile.face = Some((name.clone(), face));
        }
    }

    pub(super) fn my_face(&self) -> Face<'_> {
        Face {
            picture: self.profile.face.as_ref().and_then(|f| f.1.as_ref()),
            look: Some(&self.settings.look),
        }
    }

    pub(super) fn sweep_faces(&self) {
        let faces = self.view.iter().flat_map(|v| v.faces.values()).flatten();
        for face in faces.chain(self.my_face().picture) {
            face.sweep();
        }
    }

    /// Donne mon profil au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_profile(&mut self) {
        let Some(v) = self.view.as_ref().filter(|v| v.social) else {
            return;
        };
        if !self.settings.profile_set {
            return;
        }
        let known = v.profiles.get(&self.my_identity);
        let there = known.and_then(|p| p.avatar.as_ref());
        let about = self.settings.about.trim().to_string();
        let same_about = known.map_or("", |p| p.about.as_str()) == about;
        let wanted = &self.settings.avatar;
        if there.map_or("", |f| f.name.as_str()) == wanted {
            if !same_about {
                let avatar = there.map(|f| f.id.clone());
                self.send(ClientMsg::SetProfile { avatar, about });
            }
            return;
        }
        let path = avatars_dir().join(wanted);
        if !wanted.is_empty() && path.exists() && v.may(rights::UPLOAD) {
            // La suite à l'arrivée du fichier, dans `avatar_deposited`.
            self.cmd(Command::Upload {
                kind: Deposit::Avatar,
                path,
            });
        } else if wanted.is_empty() || !same_about {
            let avatar = there.map(|f| f.id.clone()).filter(|_| !wanted.is_empty());
            self.send(ClientMsg::SetProfile { avatar, about });
        }
    }

    pub(super) fn avatar_deposited(&mut self, file: FileInfo) {
        self.send(ClientMsg::SetProfile {
            avatar: Some(file.id),
            about: self.settings.about.trim().to_string(),
        });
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
        if v.social
            && let Some(c) = here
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
        if close || edit || !actions.is_empty() {
            self.profile.card = None;
        }
        for a in actions {
            self.apply(a);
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
                ui.label(
                    RichText::new(format!("#{}", zogmate_proto::tag_of(identity)))
                        .color(p.dim)
                        .small(),
                );
                let about = v.profiles.get(identity).map_or("", |p| p.about.as_str());
                if !about.is_empty() {
                    ui.add_space(3.0);
                    emoji::paragraph(ui, about, 13.5, p.text);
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
                    let font = egui::FontId::proportional(12.5);
                    emoji::paint_line(ui, at, text, font, p.text, r.width() - 24.0);
                };
                self.ui_twitch_card(ui, identity, here.map(|c| c.id), actions);
                let Some(c) = here else {
                    fact(ui, icons::POWER, tr("Pas connecté en ce moment"));
                    return;
                };
                fact(ui, icons::VOLUME, &v.channel_name(c.channel));
                if let Some(s) = v.presence.get(&c.id) {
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
                self.person_volume(ui, c.id, identity);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let b = egui::Button::new(icons::text_sized(
                        icons::MAIL,
                        tr("Message"),
                        13.5,
                        Some(Color32::WHITE),
                    ))
                    .min_size(egui::vec2(0.0, 32.0));
                    if tinted(ui, true, p.accent, b).clicked() {
                        actions.push(Action::OpenDm(c.id));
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

    fn person_volume(&self, ui: &mut egui::Ui, id: ClientId, identity: &str) {
        if let Some(vol) = volume_slider(ui, self.controls.user_volume(id), 130.0) {
            self.controls.set_user_volume(id, vol);
            ui.data_mut(|d| d.insert_temp(volume_note(), (identity.to_string(), vol)));
        }
    }

    // -----------------------------------------------------------------------
    // Réglages : mon profil
    // -----------------------------------------------------------------------

    pub(super) fn ui_profile_settings(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let mut pick = false;
        let mut remove = false;
        ui.horizontal(|ui| {
            let nick = self.settings.nickname.clone();
            avatar(ui, &nick, self.my_face(), 96.0, false);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(8.0);
                emoji::title(ui, &nick, 17.0);
                ui.horizontal(|ui| {
                    let b = egui::Button::new(icons::text(
                        icons::IMAGE_ADD,
                        if self.settings.avatar.is_empty() {
                            tr("Choisir une image")
                        } else {
                            tr("Changer l'image")
                        },
                    ));
                    pick = ui
                        .add(b)
                        .on_hover_text(tr("Elle est recadrée au centre, en carré."))
                        .clicked();
                    if !self.settings.avatar.is_empty() {
                        remove = icons::danger(ui, icons::DELETE, tr("Retirer")).clicked();
                    }
                });
            });
        });
        ui.add_space(6.0);
        self.ui_look_settings(ui);
        ui.add_space(10.0);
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
                Color32::WHITE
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
        if self.view.as_ref().is_some_and(|v| !v.social) {
            ui.add_space(6.0);
            ui.label(
                RichText::new(tr(
                    "Ce serveur utilise une version de Zogmate sans profils : il faut qu'il passe à la 0.13.",
                ))
                .color(p.dim)
                .small(),
            );
        }
        if save {
            self.settings.about = zogmate_proto::clean_text(&draft, zogmate_proto::MAX_ABOUT);
        } else {
            self.profile.draft = Some(draft);
        }
        if remove {
            self.settings.avatar.clear();
        }
        let mut picked = false;
        if pick && let Some(source) = self.pick_image("ZOGMATE_TEST_AVATAR") {
            match prepare_avatar(&source) {
                Ok(name) => {
                    self.settings.avatar = name;
                    picked = true;
                }
                Err(e) => {
                    self.toast(super::capitalize(&tf!("image refusée : {}", e)), true);
                }
            }
        }
        if save || remove || picked {
            self.settings.profile_set = true;
            self.settings.save();
            self.load_my_face();
            self.send_profile();
        }
    }

    /// Fait choisir une image. La variable d'environnement sert aux essais
    /// sans fenêtre de choix de fichier.
    pub(super) fn pick_image(&self, test: &str) -> Option<PathBuf> {
        if cfg!(debug_assertions)
            && let Some(path) = std::env::var_os(test)
        {
            return Some(path.into());
        }
        rfd::FileDialog::new()
            .add_filter(tr("Images"), &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
            .pick_file()
    }

    // -----------------------------------------------------------------------
    // Panneau de droite
    // -----------------------------------------------------------------------

    /// La bannière est-elle déjà montrée dans le panneau de droite ?
    pub(super) fn banner_beside(&self) -> bool {
        self.settings.show_people && self.settings.side_info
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
            ui.label(RichText::new(text.to_uppercase()).color(p.dim).size(11.5));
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
                if v.lock(id).is_some() {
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

    /// Les deux boutons du panneau de droite, au bout des onglets. Chacun
    /// ouvre sa vue, et la referme si elle est déjà là. Renvoie ce qu'il faut
    /// montrer désormais : le panneau ou non, et la description ou non.
    pub(super) fn side_buttons(&self, ui: &mut egui::Ui) -> Option<(bool, bool)> {
        let mut wanted = None;
        let (open, info) = (self.settings.show_people, self.settings.side_info);
        for (icon, tip, is_info) in [
            (icons::INFO, tr("Description et bannière"), true),
            (icons::PEOPLE, tr("Liste des membres"), false),
        ] {
            let on = open && info == is_info;
            if icons::button_with(ui, icon, tip, 30.0, None, on).clicked() {
                wanted = Some((!on, is_info));
            }
        }
        wanted
    }

    // -----------------------------------------------------------------------
    // Volumes
    // -----------------------------------------------------------------------

    /// Remet à chacun le volume que je lui avais choisi.
    pub(super) fn restore_volume(&self, id: ClientId, identity: &str) {
        for (saved, live) in [
            (&self.settings.user_volumes, &self.controls.user_volume),
            (&self.settings.share_volumes, &self.controls.share_volume),
        ] {
            if let Ok(mut live) = live.lock() {
                match saved.get(identity) {
                    Some(v) => live.insert(id, *v),
                    None => live.remove(&id),
                };
            }
        }
        let b = self.settings.blocked.get(identity);
        let (pokes, whispers) = b.map_or((false, false), |b| (b.pokes, b.whispers));
        self.controls.set_blocked(id, pokes, whispers);
    }

    pub(super) fn remember_volume(&mut self, identity: &str, volume: f32, share: bool) {
        let saved = if share {
            &mut self.settings.share_volumes
        } else {
            &mut self.settings.user_volumes
        };
        if identity.is_empty() || (volume - 1.0).abs() < 0.005 {
            saved.remove(identity);
        } else {
            saved.insert(identity.to_string(), volume);
        }
        self.unsaved = Some(Instant::now());
    }

    /// Retient le volume réglé dans un menu ou une carte, et l'écrit sur le
    /// disque une fois le curseur relâché.
    pub(super) fn volumes_tick(&mut self, ctx: &egui::Context) {
        let note = ctx.data_mut(|d| d.remove_temp::<(String, f32)>(volume_note()));
        if let Some((identity, volume)) = note {
            self.remember_volume(&identity, volume, false);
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

/// Où un curseur de volume laisse son réglage, pour qu'il soit retenu.
pub fn volume_note() -> egui::Id {
    egui::Id::new("volume-regle")
}

/// Curseur de volume d'une personne. Renvoie le nouveau volume s'il a changé.
pub fn volume_slider(ui: &mut egui::Ui, volume: f32, width: f32) -> Option<f32> {
    let mut vol = volume;
    let row = egui::vec2(ui.available_width(), 24.0);
    let center = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(row, center, |ui| {
        ui.add_space(4.0);
        let icon = if vol > 0.0 {
            icons::VOLUME
        } else {
            icons::VOLUME_OFF
        };
        ui.label(icons::text_sized(icon, "", 14.5, Some(pal().text)));
        ui.spacing_mut().slider_width = width;
        // Le fond des cartes a la couleur habituelle du rail.
        let p = pal();
        ui.visuals_mut().widgets.inactive.bg_fill = theme::mix(p.hover, p.strong, 0.12);
        let r = ui
            .add(percent(&mut vol, 2.0).show_value(false))
            .on_hover_text(tr("Son volume, pour vous seulement"));
        let shown = format!("{:.0} %", vol * 100.0);
        ui.label(RichText::new(shown).color(p.dim).size(12.5));
        r.changed()
    })
    .inner
    .then_some(vol)
}

/// Curseur en pour cent.
pub fn percent(value: &mut f32, max: f32) -> egui::Slider<'_> {
    egui::Slider::new(value, 0.0..=max)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
        .custom_parser(|t| {
            let t = t.trim().trim_end_matches('%').trim();
            t.parse::<f64>().ok().map(|v| v / 100.0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_well() {
        assert_eq!(duration(20), "moins d'une minute");
        assert_eq!(duration(5 * 60 + 40), "5 min");
        assert_eq!(duration(2 * 3600 + 7 * 60), "2 h 07");
        assert_eq!(duration(3 * 86_400 + 4 * 3600), "3 j 4 h");
    }
}

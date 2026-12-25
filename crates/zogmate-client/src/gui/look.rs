//! Apparence de chacun : l'icône de son rôle, la couleur de son pseudo, et la
//! pastille qui remplace l'image de profil quand il n'y en a pas.

use super::flame::{self, Flame, Form, Gaze, Mood, Now, Pose};
use super::i18n::tr;
use super::pictures::Picture;
use super::theme::{self, pal};
use super::{App, ServerView, emoji, form, icons, tinted};
use eframe::egui::{self, Color32, Pos2, RichText};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::{Duration, Instant};
use zogmate_proto::{ClientMsg, Look, NO_ROLE_ICON, RoleKey};

/// Ce qui représente une personne : son image, sinon sa pastille.
#[derive(Clone, Copy, Default)]
pub struct Face<'a> {
    pub picture: Option<&'a Picture>,
    pub look: Option<&'a Look>,
    /// Son identité, et la silhouette choisie (0 : celle de son identité).
    pub key: &'a str,
    pub shape: u8,
}

pub fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn packed(c: [u8; 3]) -> u32 {
    (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
}

/// Couleur de la pastille de quelqu'un.
pub fn badge_color(name: &str, look: Option<&Look>) -> Color32 {
    let own = look.and_then(|l| l.badge);
    own.map_or_else(|| super::avatar_color(name), rgb)
}

/// Couleur du pseudo de quelqu'un.
pub fn name_color(name: &str, look: Option<&Look>) -> Color32 {
    match look.and_then(|l| l.name) {
        Some(c) => theme::readable(rgb(c)),
        None => super::name_color(name),
    }
}

/// Clé et silhouette de la flamme de quelqu'un.
fn form_of(name: &str, face: Face) -> Form {
    let key = if face.key.is_empty() { name } else { face.key };
    Form::new(key, face.shape)
}

/// Peint la flamme de quelqu'un, au repos, dans un cercle de ce rayon.
pub fn paint_badge(ui: &egui::Ui, center: Pos2, radius: f32, name: &str, face: Face) {
    paint_flame(ui, center, radius, name, face, Mood::Calm, 0.0);
}

/// La même avec son humeur. Au-dessus de zéro, `level` l'anime.
pub fn paint_flame(
    ui: &egui::Ui,
    center: Pos2,
    radius: f32,
    name: &str,
    face: Face,
    mood: Mood,
    level: f32,
) {
    let u = radius / 180.0;
    let (at, size) = (center + egui::vec2(0.0, 184.0 * u), 400.0 * u);
    let pixel = 1.0 / ui.ctx().pixels_per_point();
    let color = flame::dimmed(badge_color(name, face.look), mood);
    let draw = |form: &Form, now: Now, at: Pos2| {
        let mut mesh = egui::Mesh::default();
        let flame = Flame {
            form,
            now,
            mood,
            color,
            gaze: Gaze::default(),
            back: false,
        };
        flame.mesh(&mut mesh, at, size, pixel);
        mesh
    };
    let mut now = Now {
        pose: Pose::of(mood),
        ..Default::default()
    };
    if level > 0.0 {
        now.level = level;
        now.t = ui.input(|i| i.time) as f32;
        ui.painter().add(draw(&form_of(name, face), now, at));
        super::lobby::animate(ui.ctx(), Duration::from_millis(33));
        return;
    }
    // Une flamme au repos ne change pas : on garde son dessin.
    thread_local! {
        static DRAWN: RefCell<HashMap<u64, egui::Mesh>> = RefCell::default();
    }
    let mut key = std::hash::DefaultHasher::new();
    (name, face.key, face.shape, mood, color.to_array()).hash(&mut key);
    (radius.to_bits(), pixel.to_bits()).hash(&mut key);
    let mut mesh = DRAWN.with_borrow_mut(|drawn| {
        if drawn.len() > 600 {
            drawn.clear();
        }
        let new = || draw(&form_of(name, face), now, Pos2::ZERO);
        drawn.entry(key.finish()).or_insert_with(new).clone()
    });
    mesh.translate(at.to_vec2());
    ui.painter().add(mesh);
}

/// Icônes proposées pour les rôles. Les noms sont ceux du client web.
const ROLE_ICONS: [(&str, &str); 30] = [
    ("crown", icons::CROWN),
    ("shield", icons::SHIELD),
    ("star", icons::STAR),
    ("diamond", icons::DIAMOND),
    ("trophy", icons::TROPHY),
    ("medal", icons::MEDAL),
    ("verified", icons::VERIFIED),
    ("gavel", icons::GAVEL),
    ("key", icons::KEY),
    ("bolt", icons::BOLT),
    ("fire", icons::FIRE),
    ("rocket", icons::ROCKET),
    ("swords", icons::SWORDS),
    ("gamepad", icons::GAMEPAD),
    ("skull", icons::SKULL),
    ("robot", icons::ROBOT),
    ("paw", icons::PAW),
    ("leaf", icons::LEAF),
    ("snow", icons::SNOW),
    ("moon", icons::MOON),
    ("heart", icons::HEART),
    ("handshake", icons::HANDSHAKE),
    ("megaphone", icons::MEGAPHONE),
    ("mic", icons::MIC),
    ("music", icons::MUSIC),
    ("movie", icons::MOVIE),
    ("palette", icons::PALETTE),
    ("code", icons::CODE),
    ("tool", icons::TOOL),
    ("school", icons::SCHOOL),
];

/// Icône d'un rôle, prête à peindre.
#[derive(Clone, PartialEq)]
pub enum RoleIcon {
    None,
    Glyph(&'static str),
    Emoji(String),
}

impl RoleIcon {
    /// `chosen` vide : celle d'origine du rôle.
    pub fn of(chosen: &str, key: RoleKey, staff: bool) -> Self {
        match chosen {
            NO_ROLE_ICON => Self::None,
            "" if key == 2 => Self::Glyph(icons::CROWN),
            "" if staff => Self::Glyph(icons::SHIELD),
            "" => Self::None,
            _ => match ROLE_ICONS.iter().find(|(n, _)| *n == chosen) {
                Some((_, glyph)) => Self::Glyph(glyph),
                None => Self::Emoji(chosen.to_string()),
            },
        }
    }

    /// Faux s'il n'y a rien à montrer (pas d'icône, ou émoji inconnu ici).
    pub fn paint(&self, ui: &egui::Ui, center: egui::Pos2, size: f32, color: Color32) -> bool {
        match self {
            Self::None => false,
            Self::Glyph(g) => {
                icons::paint(ui.painter(), g, center, size, color);
                true
            }
            Self::Emoji(e) => {
                let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(size * 0.9));
                emoji::paint_named(ui, e, rect, Color32::WHITE)
            }
        }
    }
}

/// Couleurs des flammes.
pub const FLAMES: [Color32; 5] = [
    Color32::from_rgb(0xff, 0x50, 0x2b),
    Color32::from_rgb(0xe8, 0xb0, 0x4a),
    Color32::from_rgb(0x6d, 0xb3, 0xa4),
    Color32::from_rgb(0x8f, 0xa3, 0xd9),
    Color32::from_rgb(0xd9, 0x8f, 0xa6),
];

impl ServerView {
    pub fn look(&self, identity: &str) -> Option<&Look> {
        self.looks.as_ref()?.get(identity)
    }

    pub fn role_icon(&self, key: RoleKey) -> RoleIcon {
        let chosen = self.role_icons.get(&key).map_or("", String::as_str);
        RoleIcon::of(chosen, key, self.role_is_staff(key))
    }
}

/// Bouton qui déroule les icônes possibles d'un rôle. `chosen` vide : celle
/// d'origine. Vrai si elle a changé.
pub fn role_icon_button(
    ui: &mut egui::Ui,
    chosen: &mut String,
    key: RoleKey,
    staff: bool,
    color: Color32,
) -> bool {
    let p = pal();
    let before = chosen.clone();
    let button = ui
        .add(egui::Button::new("").min_size(egui::vec2(34.0, 29.0)))
        .on_hover_text(tr("Choisir l'icône du rôle"));
    let shown = RoleIcon::of(chosen, key, staff);
    if !shown.paint(ui, button.rect.center(), 19.0, color) {
        icons::paint(ui.painter(), icons::ADD, button.rect.center(), 17.0, p.dim);
    }
    egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(324.0)
        .show(|ui| {
            ui.set_width(324.0);
            ui.horizontal(|ui| {
                if icons::line(ui, tr("Sans icône")).clicked() {
                    *chosen = NO_ROLE_ICON.into();
                    ui.close();
                }
                if (key == 2 || staff) && icons::line(ui, tr("Celle d'origine")).clicked() {
                    chosen.clear();
                    ui.close();
                }
            });
            ui.add_space(4.0);
            egui::Grid::new("icones-role")
                .spacing(egui::Vec2::splat(2.0))
                .min_col_width(0.0)
                .show(ui, |ui| {
                    for (i, (name, glyph)) in ROLE_ICONS.iter().enumerate() {
                        let size = egui::Vec2::splat(30.0);
                        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                        let on = chosen == name;
                        if on || r.hovered() {
                            ui.painter().rect_filled(rect, 7.0, p.hover);
                        }
                        icons::paint(ui.painter(), glyph, rect.center(), 20.0, color);
                        if r.clicked() {
                            *chosen = (*name).into();
                            ui.close();
                        }
                        if i % 10 == 9 {
                            ui.end_row();
                        }
                    }
                });
            ui.separator();
            if let Some(e) = emoji_grid(ui, "emoji-role") {
                *chosen = e.into();
                ui.close();
            }
        });
    *chosen != before
}

/// Tous les émojis, dans un panneau déjà ouvert.
fn emoji_grid(ui: &mut egui::Ui, key: &str) -> Option<&'static str> {
    let id = egui::Id::new(("choix-emoji", key));
    let picker = ui.ctx().data_mut(|d| {
        d.get_temp_mut_or_default::<std::sync::Arc<std::sync::Mutex<emoji::Picker>>>(id)
            .clone()
    });
    let mut picker = picker.lock().ok()?;
    emoji::panel(ui, &mut picker, &[], egui::vec2(324.0, 230.0))
}

/// Couleur au choix, avec de quoi revenir à l'automatique. Vrai si elle change.
fn color_choice(ui: &mut egui::Ui, value: &mut Option<u32>, auto: Color32) -> bool {
    let c = value.map_or(auto, rgb);
    let mut parts = [c.r(), c.g(), c.b()];
    let mut changed = false;
    if ui.color_edit_button_srgb(&mut parts).changed() {
        *value = Some(packed(parts));
        changed = true;
    }
    if value.is_some() && ui.button(tr("Automatique")).clicked() {
        *value = None;
        changed = true;
    }
    changed
}

impl App {
    /// Réglages de mon apparence, dans la page du profil.
    pub(super) fn ui_look_settings(&mut self, ui: &mut egui::Ui) {
        let p = pal();
        let nick = self.settings.nickname.clone();
        let look = &mut self.settings.look;
        let mut changed = false;
        form::group(ui, tr("Mon apparence"), |ui| {
            let hint = tr("Dans le tchat et sur ton profil, pour tout le monde");
            form::row(ui, tr("Couleur de mon pseudo"), hint, 330.0, |ui| {
                changed |= color_choice(ui, &mut look.name, super::name_color(&nick));
                let shown = name_color(&nick, Some(look));
                let width = (ui.available_width() - 6.0).max(20.0);
                let laid = emoji::fit(ui, &nick, &theme::bold_font(14.5), shown, width);
                let (rect, _) = ui.allocate_exact_size(laid.galley.size(), egui::Sense::hover());
                ui.painter().galley(rect.min, laid.galley.clone(), shown);
                laid.paint(ui, rect.min);
            });
        });
        ui.label(theme::title(tr("Ma flamme")));
        ui.horizontal(|ui| {
            for c in FLAMES {
                let (rect, r) =
                    ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::click());
                let now = badge_color(&nick, Some(look)) == c;
                ui.painter().circle_filled(rect.center(), 15.0, c);
                if now || r.hovered() {
                    let ink = if now { p.strong } else { p.dim };
                    let ring = egui::Stroke::new(2.0_f32, ink);
                    ui.painter().circle_stroke(rect.center(), 19.0, ring);
                }
                if r.clicked() {
                    look.badge = Some(packed([c.r(), c.g(), c.b()]));
                    changed = true;
                }
            }
        });
        ui.add_space(6.0);
        let mut shape = self.settings.shape;
        let own = Form::natural(&self.my_identity);
        ui.horizontal_wrapped(|ui| {
            for n in 1..=zogmate_proto::SHAPES {
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(82.0, 96.0), egui::Sense::click());
                let on = n == if shape == 0 { own } else { shape };
                let fill = if on || r.hovered() { p.hover } else { p.raised };
                ui.painter().rect_filled(rect, 12.0, fill);
                if on {
                    let line = egui::Stroke::new(2.0_f32, p.strong);
                    ui.painter()
                        .rect_stroke(rect, 12.0, line, egui::StrokeKind::Inside);
                }
                let face = Face {
                    look: Some(look),
                    key: &self.my_identity,
                    shape: n,
                    ..Default::default()
                };
                paint_badge(ui, rect.center() - egui::vec2(0.0, 8.0), 26.0, &nick, face);
                ui.painter().text(
                    rect.center_bottom() - egui::vec2(0.0, 13.0),
                    egui::Align2::CENTER_CENTER,
                    tr(flame::shape_name(n)),
                    egui::FontId::proportional(13.0),
                    if on { p.strong } else { p.text },
                );
                if r.clicked() {
                    shape = n;
                }
            }
        });
        if shape != self.settings.shape {
            self.settings.shape = shape;
            changed = true;
        }
        if self.view.as_ref().is_some_and(|v| v.looks.is_none()) {
            ui.label(
                RichText::new(tr(
                    "Ce serveur ne montre pas encore les apparences : il faut qu'il passe à la 0.19.",
                ))
                .color(p.dim)
                .small(),
            );
        }
        if changed {
            self.settings.look_set = true;
            self.profile.look_changed = Some(Instant::now());
        }
    }

    /// Enregistre et envoie mon apparence une fois le choix posé.
    pub(super) fn look_tick(&mut self, ctx: &egui::Context) {
        let Some(at) = self.profile.look_changed else {
            return;
        };
        if at.elapsed() < Duration::from_millis(600) {
            ctx.request_repaint_after(Duration::from_millis(650));
            return;
        }
        self.profile.look_changed = None;
        self.settings.save();
        self.send_look();
    }

    /// Donne mon apparence au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_look(&mut self) {
        let Some(looks) = self.view.as_ref().and_then(|v| v.looks.as_ref()) else {
            return;
        };
        if self.view.as_ref().is_some_and(|v| {
            let known = v.shapes.get(&self.my_identity).copied().unwrap_or(0);
            v.places.is_some() && self.settings.shape != 0 && known != self.settings.shape
        }) {
            self.send(ClientMsg::SetShape(self.settings.shape));
        }
        let mine = &self.settings.look;
        let known = looks.get(&self.my_identity);
        let same = known.map_or(mine.is_empty(), |k| {
            (k.name, k.badge, &k.mark) == (mine.name, mine.badge, &mine.mark)
        });
        if self.settings.look_set && !same {
            self.send(ClientMsg::SetLook {
                name: mine.name,
                badge: mine.badge,
                mark: mine.mark.clone(),
            });
        }
    }

    /// Personnes dont je bloque les pokes ou les chuchotements.
    pub(super) fn ui_blocked(&mut self, ui: &mut egui::Ui) {
        let mut free = None;
        form::group(ui, tr("Personnes bloquées"), |ui| {
            for (identity, b) in &self.settings.blocked {
                let what = match (b.pokes, b.whispers) {
                    (true, true) => tr("Pokes et chuchotements"),
                    (true, false) => tr("Pokes"),
                    _ => tr("Chuchotements"),
                };
                let hint = format!("#{} · {what}", zogmate_proto::tag_of(identity));
                form::row(ui, &b.name, &hint, 150.0, |ui| {
                    let b = egui::Button::new(tr("Débloquer"));
                    if tinted(ui, true, pal().raised, b).clicked() {
                        free = Some(identity.clone());
                    }
                });
            }
            if self.settings.blocked.is_empty() {
                form::note(
                    ui,
                    tr(
                        "Personne. Un clic droit sur quelqu'un permet de bloquer ses pokes ou ses chuchotements.",
                    ),
                );
            }
        });
        if let Some(identity) = free {
            self.block(&identity, "", false, false);
        }
    }

    /// Bloque ou débloque les pokes et les chuchotements de quelqu'un.
    pub(super) fn block(&mut self, identity: &str, name: &str, pokes: bool, whispers: bool) {
        if pokes || whispers {
            let b = super::settings::Blocked {
                name: name.into(),
                pokes,
                whispers,
            };
            self.settings.blocked.insert(identity.into(), b);
        } else {
            self.settings.blocked.remove(identity);
        }
        self.settings.save();
        let here = self.view.iter().flat_map(|v| v.clients.values());
        for c in here.filter(|c| c.identity == identity) {
            self.controls.set_blocked(c.id, pokes, whispers);
        }
    }
}

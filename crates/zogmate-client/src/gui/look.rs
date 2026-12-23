//! Apparence de chacun : l'icône de son rôle, la couleur de son pseudo, et la
//! pastille qui remplace l'image de profil quand il n'y en a pas.

use super::i18n::tr;
use super::pictures::Picture;
use super::theme::{self, pal};
use super::{App, ServerView, emoji, form, icons, tinted};
use eframe::egui::{self, Color32, RichText};
use std::time::{Duration, Instant};
use zogmate_proto::{ClientMsg, Look, NO_ROLE_ICON, RoleKey};

/// Ce qui représente une personne : son image, sinon sa pastille.
#[derive(Clone, Copy, Default)]
pub struct Face<'a> {
    pub picture: Option<&'a Picture>,
    pub look: Option<&'a Look>,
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

/// Peint une pastille ronde, sans image.
pub fn paint_badge(
    ui: &egui::Ui,
    center: egui::Pos2,
    radius: f32,
    name: &str,
    look: Option<&Look>,
) {
    let fill = badge_color(name, look);
    ui.painter().circle_filled(center, radius, fill);
    let mark = look.map_or("", |l| l.mark.as_str());
    let side = egui::Vec2::splat(radius * 1.24);
    let inner = egui::Rect::from_center_size(center, side);
    if !mark.is_empty() && emoji::paint_named(ui, mark, inner, Color32::WHITE) {
        return;
    }
    let text = if mark.is_empty() {
        super::initials(name).chars().take(1).collect()
    } else {
        mark.to_string()
    };
    let size = radius * if text.chars().count() > 1 { 0.72 } else { 0.86 };
    // Une pastille claire porte un texte sombre.
    let ink = if theme::luminance(fill) > 0.5 {
        Color32::from_rgb(0x1a, 0x1c, 0x22)
    } else {
        Color32::WHITE
    };
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::new(size, egui::FontFamily::Name("bold".into())),
        ink,
    );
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
                if ui.button(tr("Sans icône")).clicked() {
                    *chosen = NO_ROLE_ICON.into();
                    ui.close();
                }
                if (key == 2 || staff) && ui.button(tr("Celle d'origine")).clicked() {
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
            let hint = tr("Dans le tchat et sur votre profil, pour tout le monde");
            form::row(ui, tr("Couleur de mon pseudo"), hint, 330.0, |ui| {
                changed |= color_choice(ui, &mut look.name, super::name_color(&nick));
                let shown = name_color(&nick, Some(look));
                let width = (ui.available_width() - 6.0).max(20.0);
                let laid = emoji::fit(ui, &nick, &theme::bold_font(14.5), shown, width);
                let (rect, _) = ui.allocate_exact_size(laid.galley.size(), egui::Sense::hover());
                ui.painter().galley(rect.min, laid.galley.clone(), shown);
                laid.paint(ui, rect.min);
            });
            let hint = tr("Ce qu'on voit tant que vous n'avez pas d'image");
            form::row(ui, tr("Couleur de ma pastille"), hint, 330.0, |ui| {
                changed |= color_choice(ui, &mut look.badge, super::avatar_color(&nick));
            });
            let hint = tr("Une ou deux lettres, ou un émoji. Vide : la première lettre du pseudo");
            form::row(ui, tr("Texte de ma pastille"), hint, 330.0, |ui| {
                let line = egui::Layout::left_to_right(egui::Align::Center);
                ui.allocate_ui_with_layout(egui::vec2(130.0, 29.0), line, |ui| {
                    let mut text = look.mark.clone();
                    let first = super::initials(&nick).chars().take(1).collect::<String>();
                    if emoji::field(ui, "pastille", &mut text, 16, &first).changed()
                        || text != look.mark
                    {
                        // Un émoji choisi remplace ce qui était écrit.
                        let added = text.strip_prefix(look.mark.as_str()).unwrap_or(&text);
                        let next = if emoji::find(added).is_empty() {
                            zogmate_proto::clean_mark(&text)
                        } else {
                            zogmate_proto::clean_mark(added)
                        };
                        changed |= next != look.mark;
                        look.mark = next;
                    }
                });
                let (rect, _) =
                    ui.allocate_exact_size(egui::Vec2::splat(30.0), egui::Sense::hover());
                paint_badge(ui, rect.center(), 15.0, &nick, Some(look));
            });
        });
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

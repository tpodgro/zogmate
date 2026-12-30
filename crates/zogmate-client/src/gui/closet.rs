//! Ce que je garde sous la main dans l'atelier : mes tenues entières, enregistrées
//! sous un nom, et mes objets favoris. Rien ne part au serveur : c'est rangé avec mes
//! réglages, et suit mon compte d'un appareil à l'autre.

use super::form::{self, Btn};
use super::i18n::tr;
use super::look::{self, Dressed, Face, Model, Stir};
use super::theme::{self, pal};
use super::{App, flame::Mood, icons};
use eframe::egui::{self, Rect, Sense, pos2, vec2};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use zogmate_proto::{Look, skin as slots};

/// Un objet : sa famille et son numéro.
pub type Item = (u8, u8);
/// Après les familles d'une tenue, ce qui se choisit aussi dans l'atelier : une
/// silhouette et un pack. Enregistré : ces numéros ne changent plus.
pub const SHAPE: u8 = 255;
pub const PACK: u8 = 254;

/// Assez pour chaque humeur, et le compte reste petit à synchroniser.
const MOST: usize = 40;
/// Un nom plus long serait coupé sous sa flamme.
const NAME: usize = 24;

/// Une tenue enregistrée : tout ce que montre ma flamme.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    pub shape: u8,
    pub skin: Vec<u8>,
}

impl Kept {
    fn new(name: String, Dressed { color, outfit }: Dressed) -> Self {
        let (shape, skin) = outfit;
        Self {
            name,
            color,
            shape,
            skin,
        }
    }

    fn dressed(&self) -> Dressed {
        Dressed {
            color: self.color,
            outfit: (
                self.shape,
                slots::tidy(self.skin.clone()).unwrap_or_default(),
            ),
        }
    }
}

/// La tenue dont la fenêtre est ouverte, telle qu'elle était, et son nouveau nom.
pub struct Editing {
    was: Kept,
    name: String,
}

/// Met cet objet dans mes favoris, ou l'en sort.
pub fn flip(favorites: &mut BTreeSet<Item>, item: Item) {
    if !favorites.remove(&item) {
        favorites.insert(item);
    }
}

/// Le nom tapé, ou « Tenue 3 » : le premier numéro libre.
fn named(typed: &str, kept: &[Kept]) -> String {
    let typed = typed.trim();
    if !typed.is_empty() {
        return typed.to_string();
    }
    let free = |name: &String| kept.iter().all(|k| k.name != *name);
    let mut names = (1..=kept.len() + 1).map(|n| tf!("Tenue {}", n));
    names.find(free).unwrap_or_default()
}

/// Un bouton rond dans le coin de la case `name` : visible au survol, au clavier, ou
/// `lit`.
fn corner(
    ui: &egui::Ui,
    (case, id, name): (Rect, egui::Id, &str),
    icon: &str,
    tip: &str,
    lit: bool,
) -> bool {
    let place = Rect::from_min_size(case.min + vec2(3.0, 3.0), vec2(28.0, 28.0));
    let r = ui.interact(place, id.with("coin"), Sense::click());
    let said = format!("{tip} : {name}");
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, lit, &said));
    let (p, near) = (pal(), ui.rect_contains_pointer(case));
    if lit || near || r.has_focus() {
        let ink = match (lit, r.hovered() || r.has_focus()) {
            (true, _) => theme::ORANGE,
            (_, true) => p.strong,
            _ => p.dim,
        };
        if r.hovered() || r.has_focus() {
            ui.painter().circle_filled(place.center(), 14.0, p.panel);
        }
        icons::paint(ui.painter(), icon, place.center(), 18.0, ink);
    }
    r.on_hover_text(tip).clicked()
}

/// Le cœur d'un objet : vrai si on vient de cliquer dessus.
pub fn heart(ui: &egui::Ui, case: Rect, id: egui::Id, on: bool, name: &str) -> bool {
    let tip = if on {
        tr("Retirer de mes favoris")
    } else {
        tr("Ajouter à mes favoris")
    };
    corner(ui, (case, id, name), icons::HEART, tip, on)
}

impl App {
    /// La page « Mes tenues ». Rend celle qu'on vient de cliquer.
    pub(super) fn ui_outfits(&mut self, ui: &mut egui::Ui, me: &Model) -> Option<Dressed> {
        let shown = self.fitted();
        form::note(
            ui,
            tr(
                "Garde la tenue que montre ta flamme : sa couleur, sa silhouette et tous ses objets. Ensuite, un clic l'essaie, et « Valider » la porte.",
            ),
        );
        ui.add_space(4.0);
        let known = (self.settings.outfits.iter()).any(|k| k.dressed() == shown);
        let full = self.settings.outfits.len() >= MOST;
        let mut keep = false;
        ui.horizontal_wrapped(|ui| {
            let width = ui.available_width().min(230.0);
            let hint = tr("Nom de la tenue");
            let name = &mut self.profile.outfit_name;
            let field = form::text(name, hint, width).char_limit(NAME);
            let field = ui.add(field);
            field.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, true, hint));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let button = Btn::main(tr("Enregistrer cette tenue")).icon(icons::ADD);
            let r = button.small().enabled(!known && !full).ui(ui);
            keep = (r.clicked() || enter) && !known && !full;
            if full {
                let said = tf!("Tu as déjà {} tenues : supprimes-en une d'abord.", MOST);
                r.on_hover_text(said);
            } else if known {
                r.on_hover_text(tr("Cette tenue est déjà enregistrée."));
            }
        });
        if keep {
            let typed = std::mem::take(&mut self.profile.outfit_name);
            let name = named(&typed, &self.settings.outfits);
            let new = Kept::new(name, shown.clone());
            self.settings.outfits.push(new);
            self.settings.save();
        }
        ui.add_space(6.0);
        let (mut picked, mut edit) = (None, None);
        let wide = look::case_width(ui);
        let p = pal();
        ui.horizontal_wrapped(|ui| {
            for kept in &self.settings.outfits {
                let size = vec2(wide, 104.0 + look::SECOND_LINE);
                let (rect, r) = ui.allocate_exact_size(size, Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let dressed = kept.dressed();
                let on = dressed == shown;
                let fill = if on || r.hovered() { p.hover } else { p.raised };
                ui.painter().rect_filled(rect, 12.0, fill);
                if on {
                    let line = egui::Stroke::new(2.0_f32, p.strong);
                    (ui.painter()).rect_stroke(rect, 12.0, line, egui::StrokeKind::Inside);
                }
                let at = rect.center() - vec2(0.0, 6.0 + look::SECOND_LINE / 2.0);
                let voice = r.hovered().then_some(0.6).or(on.then_some(0.0));
                paint(ui, (at, 28.0), me.nick, me.key, &dressed, voice);
                let ink = if on { p.strong } else { p.text };
                let text = look::caption(ui, &kept.name, ink, wide - 6.0);
                let spare = (look::SECOND_LINE + 15.0 - text.size().y) / 2.0;
                let at = rect.center_bottom() - vec2(0.0, 21.0 + look::SECOND_LINE - spare);
                ui.painter().galley(at, text, ink);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, &kept.name)
                });
                if r.clicked() {
                    picked = Some(dressed);
                }
                let tip = tr("Modifier la tenue");
                if corner(ui, (rect, r.id, &kept.name), icons::EDIT, tip, false) {
                    edit = Some(kept.clone());
                }
            }
        });
        if let Some(was) = edit {
            let name = was.name.clone();
            self.profile.editing = Some(Editing { was, name });
        }
        picked
    }

    /// La fenêtre d'une tenue : son nom, ce qu'elle porte, ou la supprimer.
    pub(super) fn ui_outfit_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editing) = self.profile.editing.take() else {
            return;
        };
        // Un autre de mes appareils a pu la changer entre-temps.
        let mut all = self.settings.outfits.iter();
        let Some(at) = all.position(|k| *k == editing.was) else {
            return;
        };
        let shown = self.fitted();
        let worn = editing.was.dressed();
        let (nick, key) = (&self.settings.nickname, &self.my_identity);
        let (mut save, mut swap, mut remove) = (false, false, false);
        let title = tr("Modifier la tenue");
        let open = form::dialog(ctx, "tenue", 440.0, title, "", |ui| {
            let size = vec2(ui.available_width(), 170.0);
            let (stage, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(stage, 16.0, pal().rail);
            let place = pos2(stage.center().x, stage.center().y + 6.0);
            paint(ui, (place, 46.0), nick, key, &worn, None);
            let edit = egui::TextEdit::singleline(&mut editing.name).char_limit(NAME);
            let field = form::field(ui, tr("Nom de la tenue"), "", edit);
            save = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let button = Btn::plain(tr("Remplacer par la tenue affichée")).wide();
            let r = button.enabled(shown != worn).ui(ui);
            swap = r
                .on_hover_text(tr(
                    "Elle prendra la couleur, la silhouette et les objets que montre ta flamme en ce moment.",
                ))
                .clicked();
            form::ending(ui, |ui| {
                save |= Btn::main(tr("Enregistrer")).show(ui);
                remove = Btn::remove(tr("Supprimer")).show(ui);
            });
        });
        if remove {
            self.settings.outfits.remove(at);
        } else if save || swap {
            let kept = &mut self.settings.outfits[at];
            let name = editing.name.trim();
            if !name.is_empty() {
                kept.name = name.to_string();
            }
            if swap {
                *kept = Kept::new(std::mem::take(&mut kept.name), shown);
            }
        } else {
            if open {
                self.profile.editing = Some(editing);
            }
            return;
        }
        self.settings.save();
    }
}

/// Ma flamme dans cette tenue, avec sa couleur à elle.
fn paint(
    ui: &egui::Ui,
    place: (egui::Pos2, f32),
    nick: &str,
    key: &str,
    Dressed { color, outfit }: &Dressed,
    voice: Option<f32>,
) {
    let look = Look {
        name: *color,
        badge: *color,
        ..Default::default()
    };
    let face = Face {
        look: Some(&look),
        key,
        shape: outfit.0,
        skin: &outfit.1,
    };
    let mood = match voice {
        Some(level) if level > 0.0 => Mood::Talking,
        _ => Mood::Calm,
    };
    look::paint_with(ui, place, nick, face, mood, voice, Stir::default());
}

#[cfg(test)]
mod tests {
    use super::super::settings::Settings;
    use super::*;

    fn kept(name: &str) -> Kept {
        let outfit = (3, look::wearing(&[], slots::HEAD, 2));
        let color = Some(0xff502b);
        Kept::new(name.into(), Dressed { color, outfit })
    }

    /// Mes tenues et mes favoris suivent mon compte, tels quels.
    #[test]
    fn they_follow_the_account() {
        let bare = Kept {
            name: "Nue".into(),
            ..Default::default()
        };
        let mine = Settings {
            outfits: vec![kept("Pirate « du soir »"), bare],
            favorites: [(slots::HEAD as u8, 2), (SHAPE, 4), (PACK, 1)].into(),
            ..Default::default()
        };
        let mut other = Settings::default();
        assert!(other.apply_shared(&mine.shared_toml()));
        assert_eq!(other.outfits, mine.outfits);
        assert_eq!(other.favorites, mine.favorites);
    }

    #[test]
    fn a_kept_outfit_comes_back_whole() {
        let one = kept("Une");
        assert_eq!(Kept::new("Une".into(), one.dressed()), one);
    }

    /// Un autre test change la langue pendant ce temps : le numéro suffit.
    #[test]
    fn an_outfit_without_a_name_takes_the_first_free_number() {
        assert_eq!(named("  Soirée ", &[]), "Soirée");
        assert!(named(" ", &[]).ends_with('1'));
        let all = [kept("Tenue 1"), kept("Outfit 1"), kept("Soirée")];
        assert!(named("", &all).ends_with('2'));
    }

    #[test]
    fn a_heart_goes_on_and_off() {
        let mut all = BTreeSet::new();
        flip(&mut all, (3, 2));
        flip(&mut all, (SHAPE, 2));
        assert_eq!(all.len(), 2);
        flip(&mut all, (3, 2));
        assert_eq!(all, [(SHAPE, 2)].into());
    }

    /// Les numéros à part ne tombent jamais sur une famille de la tenue.
    #[test]
    fn no_family_takes_the_place_of_a_pack() {
        assert!(slots::MAX_SLOTS < usize::from(PACK));
    }
}

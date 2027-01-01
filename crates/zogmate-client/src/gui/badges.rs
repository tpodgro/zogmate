//! Les badges du profil : ceux d'une personne sur sa carte, six au plus, et les
//! miens dans mon profil, avec ce qu'il faut faire pour avoir les autres.
//!
//! La liste est dans `assets/badges.json`, les dessins dans `assets/badges.webp`, que
//! fabrique `tools/gen-badges.js`. Le registre signe ceux qu'on a gagnés ; ceux de
//! l'ancienneté se déduisent de la date, qu'il signe aussi (voir `seniority`). Le
//! client web suit les mêmes règles (`app.js`).

use super::alerts::Go;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, finder, form, seniority};
use chrono::NaiveDate;
use eframe::egui::{self, Color32, RichText};
use serde::Deserialize;
use std::sync::OnceLock;
use zogmate_registre::medals::SHOWN;
use zogmate_registre::signed::{Action, Unlocked};

/// Le badge des premiers, que la preuve donne à part.
const ALPHA: u8 = 54;
/// Une case de l'image, et combien par ligne.
const CELL: f32 = 72.0;
const COLUMNS: usize = 18;
/// Côté d'un badge à l'écran : la moitié d'une case.
const SIDE: f32 = 36.0;

#[derive(Deserialize)]
struct Family {
    id: String,
    nom: String,
    badges: Vec<Badge>,
}

#[derive(Deserialize)]
pub struct Badge {
    /// Son numéro, qui ne change jamais.
    pub n: u8,
    pub nom: String,
    /// Ce qu'il faut faire pour l'avoir.
    but: String,
    /// Ancienneté : mois d'attente, zéro pour une semaine.
    pub mois: Option<u32>,
}

fn families() -> &'static [Family] {
    static ALL: OnceLock<Vec<Family>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/badges.json"))
            .expect("badges.json lisible")
    })
}

/// Ceux de l'ancienneté, du plus récent au plus ancien.
pub fn ages() -> &'static [Badge] {
    &families()[0].badges
}

fn badge(n: u8) -> Option<&'static Badge> {
    families().iter().flat_map(|f| &f.badges).find(|b| b.n == n)
}

/// Tous les badges de quelqu'un, le plus parlant d'abord : le dernier de chaque
/// famille, puis l'avant-dernier...
fn earned(owned: &Unlocked, now: NaiveDate) -> Vec<u8> {
    const ORDER: [&str; 10] = [
        "special",
        "anciennete",
        "contributeur",
        "joueur",
        "quetes",
        "vocal",
        "bande",
        "garde-robe",
        "scene",
        "arrivee",
    ];
    let aged = seniority::earned(owned.since, now);
    let has = |b: &&Badge| match b.mois {
        Some(_) => b.n <= aged,
        None if b.n == ALPHA => owned.alpha,
        None => owned.badges.contains(&b.n),
    };
    let of = |id: &str| -> Vec<u8> {
        let family = families().iter().find(|f| f.id == id);
        let all = family.into_iter().flat_map(|f| &f.badges);
        let mut got: Vec<u8> = all.filter(has).map(|b| b.n).collect();
        got.reverse();
        got
    };
    let rows = ORDER.map(of);
    let most = rows.iter().map(Vec::len).max().unwrap_or(0);
    (0..most)
        .flat_map(|rank| rows.iter().filter_map(move |r| r.get(rank).copied()))
        .collect()
}

/// Ceux de sa carte : tous s'ils tiennent, sinon ceux que la personne a choisis.
fn shown(owned: &Unlocked, now: NaiveDate) -> Vec<u8> {
    let mut all = earned(owned, now);
    if all.len() > SHOWN {
        let mut chosen = owned.shown.clone();
        chosen.retain(|n| all.contains(n));
        if !chosen.is_empty() {
            all = chosen;
        }
        all.truncate(SHOWN);
    }
    all
}

/// Dessine un badge dans un carré de côté `side`. `got` : débloqué, sinon grisé.
pub fn paint(ui: &egui::Ui, center: egui::Pos2, side: f32, n: u8, got: bool) {
    let id = egui::Id::new("badges");
    let known: Option<egui::TextureHandle> = ui.data(|d| d.get_temp(id));
    let sheet = known.unwrap_or_else(|| {
        let bytes = include_bytes!("../../../../assets/badges.webp");
        let sheet = super::sparks::picture(ui.ctx(), "badges", bytes);
        ui.data_mut(|d| d.insert_temp(id, sheet.clone()));
        sheet
    });
    let count: usize = families().iter().map(|f| f.badges.len()).sum();
    let block = match (got, pal().dark) {
        (true, _) => 0,
        (false, true) => 1,
        (false, false) => 2,
    };
    let at = usize::from(n) - 1 + block * count.next_multiple_of(COLUMNS);
    let size = sheet.size_vec2();
    let cell = egui::vec2(CELL / size.x, CELL / size.y);
    let corner = egui::pos2(
        (at % COLUMNS) as f32 * cell.x,
        (at / COLUMNS) as f32 * cell.y,
    );
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(side));
    let uv = egui::Rect::from_min_size(corner, cell);
    ui.painter().image(sheet.id(), rect, uv, Color32::WHITE);
}

/// Un badge qui se dit au survol : son nom, et ce qu'il récompense.
fn one(ui: &mut egui::Ui, b: &'static Badge, got: bool, sense: egui::Sense) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(egui::Vec2::splat(SIDE), sense);
    paint(ui, r.center(), SIDE, b.n, got);
    let (name, why) = (tr(&b.nom), tr(&b.but));
    let label = format!("{name}. {why}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &label));
    response.on_hover_ui(|ui| {
        let p = pal();
        let text = |t: &str, font, ink| {
            let text = RichText::new(t).font(font).color(ink);
            egui::Label::new(text).selectable(false)
        };
        ui.add(text(name, theme::bold_font(13.5), p.strong));
        ui.add(text(why, egui::FontId::proportional(12.5), p.dim));
        if !got {
            let locked = tr("Pas encore débloqué");
            ui.add(text(locked, egui::FontId::proportional(12.5), p.dim));
        }
    })
}

/// Les badges de quelqu'un, côte à côte. Rien tant qu'il n'en a aucun.
pub fn row(ui: &mut egui::Ui, owned: &Unlocked) {
    let all = shown(owned, seniority::today());
    if all.is_empty() {
        return;
    }
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for b in all.into_iter().filter_map(badge) {
            one(ui, b, true, egui::Sense::hover());
        }
    });
}

impl App {
    /// Ce que le registre a signé pour cette personne.
    pub(super) fn proven(&self, identity: &str) -> Option<&Unlocked> {
        if identity == self.my_identity {
            return self.sparks.owned.as_ref();
        }
        Some(&self.view.as_ref()?.proofs.get(identity)?.1)
    }

    /// Annonce les badges que le registre vient de me donner. Un nouvel appareil
    /// retient ceux d'avant sans rien dire.
    pub(super) fn new_badges(&mut self, got: &[u8]) {
        let seen = &mut self.settings.sparks_badges_seen;
        let mut new = got.to_vec();
        new.retain(|n| !seen.contains(n));
        if new.is_empty() {
            return;
        }
        seen.extend(&new);
        self.settings.save();
        if self.settings.sparks_receipt.is_none() {
            return;
        }
        let text = match new[..] {
            [n] => {
                let Some(b) = badge(n) else { return };
                tf!("Nouveau badge : {}. {}.", tr(&b.nom), tr(&b.but))
            }
            _ => tf!("{} nouveaux badges sur ton profil.", new.len()),
        };
        self.toast_to(text, false, Go::Settings(super::prefs::PROFILE));
    }

    /// Mes badges dans mon profil : tous, par famille, et ceux de ma carte.
    pub(super) fn ui_badges(&mut self, ui: &mut egui::Ui) {
        let owned = self.sparks.owned.clone();
        let none = self.settings.sparks_off || self.settings.sparks_receipt.is_none();
        let day = owned.as_ref().and_then(|o| o.since);
        // Compte ouvert, mais le registre ne dit pas encore depuis quand.
        if day.is_none() && !none {
            return;
        }
        finder::title(ui, tr("Badges"));
        ui.label(super::bold(tr("Badges"), 13.5));
        let (Some(mut owned), Some(day)) = (owned, day) else {
            form::note(
                ui,
                tr(
                    "Ta date de création et tes badges arrivent avec les Sparks : active-les dans Réglages, Sparks.",
                ),
            );
            ui.add_space(10.0);
            return;
        };
        seniority::line(ui, day);
        if let Some(asked) = &self.sparks.showing {
            owned.shown = asked.clone();
        }
        let now = seniority::today();
        let (got, card) = (earned(&owned, now), shown(&owned, now));
        // Ce registre retient mon choix, et il y a de quoi choisir.
        let choice = got.len() > SHOWN && self.sparks.state.as_ref().is_some_and(|s| s.badges);
        ui.add_space(4.0);
        form::note(
            ui,
            &if choice {
                tf!(
                    "Sur ta carte : {} sur {}. Clique sur un badge gagné pour l'y mettre ou l'enlever.",
                    card.len(),
                    SHOWN
                )
            } else {
                tr("Ta carte montre les badges que tu as gagnés, six au plus.").to_string()
            },
        );
        let mut clicked = None;
        for family in families() {
            ui.add_space(6.0);
            let label = RichText::new(tr(&family.nom)).color(pal().dim).size(12.5);
            ui.label(label);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                for b in &family.badges {
                    let mine = got.contains(&b.n);
                    let sense = if mine && choice {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    let on = choice && card.contains(&b.n);
                    let r = one(ui, b, mine, sense);
                    if on {
                        mark(ui, r.rect);
                    }
                    if r.sense.senses_click() {
                        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
                        r.widget_info(|| {
                            let kind = egui::WidgetType::Checkbox;
                            egui::WidgetInfo::selected(kind, true, on, tr(&b.nom))
                        });
                        if r.clicked() {
                            clicked = Some(b.n);
                        }
                    }
                }
            });
        }
        if let Some(text) = seniority::next(day) {
            ui.add_space(6.0);
            ui.label(RichText::new(text).color(pal().dim).small());
        }
        ui.add_space(10.0);
        if let Some(n) = clicked {
            match toggled(&card, n) {
                Ok(list) => {
                    self.sparks.showing = Some(list.clone());
                    self.ask_sparks(Action::Show(list));
                }
                Err(why) => self.toast(tr(why), true),
            }
        }
    }
}

/// La carte une fois ce badge mis, ou enlevé.
fn toggled(card: &[u8], n: u8) -> Result<Vec<u8>, &'static str> {
    let mut list = card.to_vec();
    if let Some(at) = list.iter().position(|b| *b == n) {
        // Une liste vide voudrait dire que je n'ai rien choisi.
        if list.len() == 1 {
            return Err("Garde au moins un badge sur ta carte.");
        }
        list.remove(at);
    } else if list.len() < SHOWN {
        list.push(n);
    } else {
        return Err("Ta carte a déjà six badges : enlèves-en un d'abord.");
    }
    Ok(list)
}

/// La coche d'un badge montré sur ma carte.
fn mark(ui: &egui::Ui, badge: egui::Rect) {
    let p = pal();
    let at = badge.right_bottom() - egui::vec2(6.0, 6.0);
    ui.painter().circle_filled(at, 8.0, p.panel);
    ui.painter().circle_filled(at, 6.5, p.accent);
    super::icons::paint(ui.painter(), super::icons::CHECK, at, 10.0, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(badges: &[u8], shown: &[u8], alpha: bool) -> Unlocked {
        Unlocked {
            identity: String::new(),
            all: false,
            items: vec![],
            since: Some(20_811),
            alpha,
            badges: badges.to_vec(),
            shown: shown.to_vec(),
            wishes: vec![],
        }
    }

    fn on(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// Chaque badge a son numéro, sa place dans l'image et ses textes traduits.
    #[test]
    fn the_list_is_whole() {
        let all: Vec<&Badge> = families().iter().flat_map(|f| &f.badges).collect();
        let numbers: Vec<u8> = all.iter().map(|b| b.n).collect();
        assert_eq!(numbers, (1..=ALPHA).collect::<Vec<u8>>());
        assert!(ages().is_sorted_by(|a, b| a.mois < b.mois));
        let names = families().iter().map(|f| &f.nom);
        for text in names.chain(all.iter().flat_map(|b| [&b.nom, &b.but])) {
            assert!(super::super::i18n::en_for_tests(text), "{text}");
        }
        let bytes = include_bytes!("../../../../assets/badges.webp");
        let sheet = image::load_from_memory(bytes).unwrap();
        let rows = all.len().div_ceil(COLUMNS) * 3;
        let size = [COLUMNS, rows].map(|n| n as u32 * CELL as u32);
        assert_eq!([sheet.width(), sheet.height()], size);
    }

    /// Jusqu'à six, la carte montre tout, et seulement ce qui est gagné.
    #[test]
    fn a_card_shows_what_is_earned() {
        let day = on(2026, 12, 25);
        assert!(shown(&owned(&[], &[], false), day).is_empty());
        assert_eq!(shown(&owned(&[12], &[], true), day), [54, 12]);
        // Mon choix d'avant ne cache rien tant que tout tient.
        assert_eq!(shown(&owned(&[12, 13], &[13], true), day), [54, 13, 12]);
        // Un mois plus tard, l'ancienneté s'y ajoute.
        let later = on(2027, 1, 24);
        assert_eq!(shown(&owned(&[12], &[], true), later), [54, 2, 12, 1]);
        // Un badge que cette version ne connaît pas encore ne se montre pas.
        assert_eq!(shown(&owned(&[12, 99], &[], false), day), [12]);
    }

    /// Au-delà de six, c'est mon choix ; sans choix, un badge de chaque famille.
    #[test]
    fn past_six_the_choice_is_mine() {
        let day = on(2026, 12, 25);
        let many = [12, 13, 14, 19, 24, 30, 38, 51];
        let six = shown(&owned(&many, &[], true), day);
        assert_eq!(six, [54, 38, 30, 24, 19, 51]);
        let mine = owned(&many, &[14, 12, 53], true);
        // Le 53 n'est pas gagné.
        assert_eq!(shown(&mine, day), [14, 12]);
        assert_eq!(toggled(&[14, 12], 14), Ok(vec![12]));
        assert_eq!(toggled(&[14, 12], 54), Ok(vec![14, 12, 54]));
        assert!(toggled(&[14], 14).is_err());
        assert!(toggled(&six, 12).is_err());
        for why in [toggled(&[14], 14), toggled(&six, 12)] {
            assert!(super::super::i18n::en_for_tests(why.unwrap_err()));
        }
    }
}

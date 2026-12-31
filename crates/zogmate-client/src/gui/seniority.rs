//! L'ancienneté : « Membre depuis 2 ans », et les badges qu'elle débloque. Le
//! jour d'ouverture du compte est dans la preuve signée par le registre :
//! personne ne peut se vieillir. Les badges s'en déduisent, avec la même liste
//! que le client web (`assets/badges.json`).
//!
//! Un badge à part, dans `assets/badge-alpha.json`, va aux comptes du tout début :
//! c'est le registre qui dit lesquels.

use super::alerts::Go;
use super::cards::MONTHS;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, finder, form, icons};
use chrono::{DateTime, Datelike, Days, Months, NaiveDate};
use eframe::egui::{self, Color32, RichText};
use serde::Deserialize;
use std::sync::OnceLock;
use zogmate_registre::rules::DAY;

/// Ce que dit le badge des premiers.
const BEGINNING: &str = "Là depuis le tout début";

/// Un badge, et ce qu'il faut attendre pour l'avoir.
#[derive(Deserialize)]
struct Badge {
    nom: String,
    /// Mois d'attente. Zéro : une semaine.
    #[serde(default)]
    mois: u32,
    clair: String,
    sombre: String,
    /// Plus il est ancien, plus son bord a de pointes : quatre par carré.
    carres: u8,
}

/// Du plus récent au plus ancien.
fn badges() -> &'static [Badge] {
    static ALL: OnceLock<Vec<Badge>> = OnceLock::new();
    ALL.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/badges.json"))
            .expect("badges.json lisible")
    })
}

/// Celui des tout premiers comptes. Le temps ne le donne pas.
fn alpha() -> &'static Badge {
    static ONE: OnceLock<Badge> = OnceLock::new();
    ONE.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../assets/badge-alpha.json"))
            .expect("badge-alpha.json lisible")
    })
}

impl Badge {
    fn reached(&self, since: NaiveDate) -> NaiveDate {
        let day = if self.mois == 0 {
            since.checked_add_days(Days::new(7))
        } else {
            since.checked_add_months(Months::new(self.mois))
        };
        day.unwrap_or(NaiveDate::MAX)
    }

    fn wait(&self) -> String {
        match self.mois {
            0 => tr("Une semaine").to_string(),
            1 => tr("1 mois").to_string(),
            n @ 2..12 => tf!("{} mois", n),
            12 => tr("1 an").to_string(),
            n => tf!("{} ans", n / 12),
        }
    }
}

/// Le jour écrit dans la preuve, compté depuis 1970 (UTC).
fn date(day: u64) -> Option<NaiveDate> {
    let secs = i64::try_from(day.checked_mul(DAY)?).ok()?;
    DateTime::from_timestamp(secs, 0).map(|d| d.date_naive())
}

fn today() -> NaiveDate {
    date(zogmate_registre::now() / DAY).unwrap_or_default()
}

/// « 24 décembre 2026 ».
fn written(day: NaiveDate) -> String {
    let month = tr(MONTHS[day.month0() as usize]);
    tf!("{} {} {}", day.day(), month, day.year())
}

/// Combien de badges sont débloqués.
fn earned(since: NaiveDate, now: NaiveDate) -> usize {
    let got = badges().iter().take_while(|b| b.reached(since) <= now);
    got.count()
}

/// « Membre depuis 2 ans ».
fn member(since: NaiveDate, now: NaiveDate) -> String {
    let days = (now - since).num_days();
    let mut months = (now.year() - since.year()) * 12 + now.month() as i32 - since.month() as i32;
    // Le mois en cours ne compte qu'une fois son jour atteint.
    let whole = |n| since.checked_add_months(Months::new(n)).unwrap_or(now);
    if months > 0 && whole(months as u32) > now {
        months -= 1;
    }
    match (days, months) {
        (..=0, _) => tr("Membre depuis aujourd'hui").to_string(),
        (1, _) => tr("Membre depuis 1 jour").to_string(),
        (_, ..=0) => tf!("Membre depuis {} jours", days),
        (_, 1) => tr("Membre depuis 1 mois").to_string(),
        (_, 2..12) => tf!("Membre depuis {} mois", months),
        (_, 12..24) => tr("Membre depuis 1 an").to_string(),
        _ => tf!("Membre depuis {} ans", months / 12),
    }
}

/// Dessine un badge. `None` : celui qu'on n'a pas encore.
fn paint(painter: &egui::Painter, center: egui::Pos2, radius: f32, badge: Option<&Badge>) {
    let color = |text: &str| Color32::from_hex(text).unwrap_or(Color32::GRAY);
    let p = pal();
    let (light, dark, ink, squares) = match badge {
        Some(b) => (color(&b.clair), color(&b.sombre), Color32::WHITE, b.carres),
        None => (p.panel, p.hover, p.dim, 2),
    };
    let half = radius * std::f32::consts::FRAC_1_SQRT_2;
    for n in 0..squares {
        let turn = std::f32::consts::FRAC_PI_2 * f32::from(n) / f32::from(squares);
        let turn = egui::emath::Rot2::from_angle(turn);
        let corner = |x: f32, y: f32| center + turn * egui::vec2(x * half, y * half);
        let points = vec![
            corner(-1.0, -1.0),
            corner(1.0, -1.0),
            corner(1.0, 1.0),
            corner(-1.0, 1.0),
        ];
        let stroke = egui::Stroke::NONE;
        painter.add(egui::Shape::convex_polygon(points, dark, stroke));
    }
    painter.circle_filled(center, radius * 0.68, light);
    painter.circle_filled(center, radius * 0.58, dark);
    icons::paint(painter, icons::FIRE, center, radius * 0.86, ink);
}

/// Le badge le plus ancien de quelqu'un, et depuis quand il est là.
pub fn line(ui: &mut egui::Ui, day: u64) {
    let Some(since) = date(day) else { return };
    let now = today();
    let badge = earned(since, now)
        .checked_sub(1)
        .and_then(|n| badges().get(n));
    let first = member(since, now);
    let on = written(since);
    let second = match badge {
        Some(b) => format!("{} · {on}", word(&b.nom)),
        None => on,
    };
    row(ui, badge, &first, &second);
}

/// Le badge des premiers, pour qui l'a.
pub fn alpha_line(ui: &mut egui::Ui) {
    let badge = alpha();
    row(ui, Some(badge), word(&badge.nom), tr(BEGINNING));
}

/// Un badge, et deux lignes de texte à côté.
fn row(ui: &mut egui::Ui, badge: Option<&Badge>, first: &str, second: &str) {
    let p = pal();
    let size = egui::vec2(ui.available_width(), 40.0);
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    paint(
        ui.painter(),
        r.left_center() + egui::vec2(19.0, 0.0),
        18.0,
        badge,
    );
    let left = r.left() + 46.0;
    let room = r.right() - left;
    let text = |y, text: &str, font, ink| {
        let at = egui::pos2(left, r.top() + y);
        super::emoji::paint_line(ui, at, text, font, ink, room);
    };
    text(12.0, first, theme::bold_font(13.5), p.strong);
    text(29.0, second, egui::FontId::proportional(12.0), p.dim);
    let label = format!("{first}. {second}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label));
}

/// Le nom d'un badge dans la langue de l'interface.
fn word(name: &'static str) -> &'static str {
    tr(name)
}

impl App {
    /// Le jour d'ouverture du compte de quelqu'un, s'il est prouvé.
    pub(super) fn since(&self, identity: &str) -> Option<u64> {
        if identity == self.my_identity {
            return self.sparks.owned.as_ref()?.since;
        }
        self.view.as_ref()?.proofs.get(identity)?.1.since
    }

    /// Cette personne a-t-elle le badge des premiers, preuve à l'appui ?
    pub(super) fn alpha(&self, identity: &str) -> bool {
        if identity == self.my_identity {
            return self.sparks.owned.as_ref().is_some_and(|o| o.alpha);
        }
        let proofs = self.view.as_ref().map(|v| &v.proofs);
        proofs
            .and_then(|p| p.get(identity))
            .is_some_and(|p| p.1.alpha)
    }

    /// Annonce le badge des premiers, une seule fois. Un nouvel appareil le retient
    /// sans rien dire.
    pub(super) fn new_alpha(&mut self, got: bool) {
        if !got || self.settings.sparks_alpha_seen {
            return;
        }
        self.settings.sparks_alpha_seen = true;
        self.settings.save();
        if self.settings.sparks_receipt.is_some() {
            let text = tf!("Nouveau badge : {}. {}.", word(&alpha().nom), tr(BEGINNING));
            self.toast_to(text, false, Go::Settings(super::prefs::PROFILE));
        }
    }

    /// Annonce un badge qui vient de se débloquer. Un nouvel appareil retient ceux
    /// d'avant sans rien dire.
    pub(super) fn new_medal(&mut self, day: Option<u64>) {
        let Some(since) = day.and_then(date) else {
            return;
        };
        let now = today();
        let got = earned(since, now);
        let seen = std::mem::replace(&mut self.settings.sparks_medal_seen, got);
        if got == seen {
            return;
        }
        self.settings.save();
        let badge = got.checked_sub(1).and_then(|n| badges().get(n));
        let known = self.settings.sparks_receipt.is_some();
        if let Some(badge) = badge.filter(|_| got > seen && known) {
            let name = word(&badge.nom);
            let text = tf!("Nouveau badge : {}. {}.", name, member(since, now));
            self.toast_to(text, false, Go::Settings(super::prefs::PROFILE));
        }
    }

    /// Mon ancienneté, dans mon profil : mes badges, et le prochain.
    pub(super) fn ui_seniority(&self, ui: &mut egui::Ui) {
        let since = self.since(&self.my_identity);
        let none = self.settings.sparks_off || self.settings.sparks_receipt.is_none();
        // Compte ouvert, mais le registre ne dit pas encore depuis quand.
        if since.is_none() && !none {
            return;
        }
        finder::title(ui, tr("Ancienneté"));
        ui.label(super::bold(tr("Ancienneté"), 13.5));
        let Some((day, since)) = since.and_then(|day| Some((day, date(day)?))) else {
            form::note(
                ui,
                tr(
                    "Ta date de création et tes badges arrivent avec les Sparks : active-les dans Réglages, Sparks.",
                ),
            );
            ui.add_space(10.0);
            return;
        };
        line(ui, day);
        if self.alpha(&self.my_identity) {
            alpha_line(ui);
        }
        let got = earned(since, today());
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            for (n, badge) in badges().iter().enumerate() {
                let size = egui::Vec2::splat(36.0);
                let (r, response) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint(ui.painter(), r.center(), 16.0, (n < got).then_some(badge));
                let tip = format!("{} · {}", word(&badge.nom), badge.wait());
                response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, &tip));
                response.on_hover_text(tip);
            }
        });
        let next = match badges().get(got) {
            Some(b) => {
                let on = written(b.reached(since));
                tf!("Prochain badge : {}, le {}", word(&b.nom), on)
            }
            None => tr("Tu as tous les badges.").to_string(),
        };
        ui.label(RichText::new(next).color(pal().dim).small());
        ui.add_space(10.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn seniority_reads_well() {
        let since = on(2026, 12, 24);
        for (now, text) in [
            // Horloge en retard : jamais « depuis -1 jour ».
            (on(2026, 12, 23), "Membre depuis aujourd'hui"),
            (on(2026, 12, 24), "Membre depuis aujourd'hui"),
            (on(2026, 12, 25), "Membre depuis 1 jour"),
            (on(2027, 1, 23), "Membre depuis 30 jours"),
            (on(2027, 1, 24), "Membre depuis 1 mois"),
            (on(2027, 12, 23), "Membre depuis 11 mois"),
            (on(2027, 12, 24), "Membre depuis 1 an"),
            (on(2046, 12, 23), "Membre depuis 19 ans"),
            (on(2046, 12, 24), "Membre depuis 20 ans"),
        ] {
            assert_eq!(member(since, now), text, "{now}");
        }
        // Le 31 : le mois est compté au dernier jour d'un mois plus court.
        assert_eq!(
            member(on(2027, 1, 31), on(2027, 2, 28)),
            "Membre depuis 1 mois"
        );
        assert_eq!(date(20_811), Some(on(2026, 12, 24)));
        assert_eq!(date(u64::MAX), None);
    }

    #[test]
    fn badges_come_on_their_day() {
        let since = on(2026, 12, 24);
        for (now, count) in [
            (on(2026, 12, 23), 0),
            (on(2026, 12, 30), 0),
            (on(2026, 12, 31), 1),
            (on(2027, 1, 23), 1),
            (on(2027, 1, 24), 2),
            (on(2027, 12, 23), 4),
            (on(2027, 12, 24), 5),
            (on(2046, 12, 24), badges().len()),
        ] {
            assert_eq!(earned(since, now), count, "{now}");
        }
    }

    /// La liste est dans l'ordre, et chaque badge a un nom traduit et ses couleurs.
    #[test]
    fn the_list_is_whole() {
        assert!(badges().is_sorted_by(|a, b| a.mois < b.mois));
        for badge in badges().iter().chain([alpha()]) {
            assert!(
                super::super::i18n::en_for_tests(&badge.nom),
                "{}",
                badge.nom
            );
            for color in [&badge.clair, &badge.sombre] {
                assert!(Color32::from_hex(color).is_ok(), "{color}");
            }
        }
    }
}

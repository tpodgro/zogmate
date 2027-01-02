//! L'ancienneté : « Membre depuis 2 ans », et les badges qu'elle débloque. Le
//! jour d'ouverture du compte est dans la preuve signée par le registre :
//! personne ne peut se vieillir. Les badges eux-mêmes sont dans `badges`.

use super::App;
use super::alerts::Go;
use super::badges::{self, Badge, ages};
use super::cards::MONTHS;
use super::i18n::tr;
use super::theme::{self, pal};
use chrono::{DateTime, Datelike, Days, Months, NaiveDate};
use eframe::egui;
use zogmate_registre::rules::DAY;

impl Badge {
    fn reached(&self, since: NaiveDate) -> NaiveDate {
        let day = match self.mois {
            None | Some(0) => since.checked_add_days(Days::new(7)),
            Some(n) => since.checked_add_months(Months::new(n)),
        };
        day.unwrap_or(NaiveDate::MAX)
    }
}

/// Le jour écrit dans la preuve, compté depuis 1970 (UTC).
fn date(day: u64) -> Option<NaiveDate> {
    let secs = i64::try_from(day.checked_mul(DAY)?).ok()?;
    DateTime::from_timestamp(secs, 0).map(|d| d.date_naive())
}

pub fn today() -> NaiveDate {
    date(zogmate_registre::now() / DAY).unwrap_or_default()
}

/// « 24 décembre 2026 ».
fn written(day: NaiveDate) -> String {
    let month = tr(MONTHS[day.month0() as usize]);
    tf!("{} {} {}", day.day(), month, day.year())
}

/// Combien de badges d'ancienneté a un compte ouvert ce jour-là, signé par le registre.
pub fn earned(day: Option<u64>, now: NaiveDate) -> u8 {
    day.and_then(date)
        .map_or(0, |since| count(since, now) as u8)
}

fn count(since: NaiveDate, now: NaiveDate) -> usize {
    ages()
        .iter()
        .take_while(|b| b.reached(since) <= now)
        .count()
}

/// « Prochain badge : Bougie, le 24 janvier 2027 ». Rien : ils sont tous là.
pub fn next(day: u64) -> Option<String> {
    let since = date(day)?;
    let b = ages().get(count(since, today()))?;
    let on = written(b.reached(since));
    Some(tf!("Prochain badge : {}, le {}", tr(&b.nom), on))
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

/// Depuis quand je suis là, à côté de mon dernier badge d'ancienneté.
pub fn line(ui: &mut egui::Ui, day: u64) {
    let Some(since) = date(day) else { return };
    let now = today();
    let got = count(since, now);
    let badge = got.checked_sub(1).and_then(|n| ages().get(n));
    let (first, on) = (member(since, now), written(since));
    let second = match badge {
        Some(b) => format!("{} · {on}", tr(&b.nom)),
        None => on,
    };
    let p = pal();
    let size = egui::vec2(ui.available_width(), 40.0);
    let (r, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    let center = r.left_center() + egui::vec2(19.0, 0.0);
    badges::paint(ui, center, 36.0, badge.map_or(1, |b| b.n), badge.is_some());
    let left = r.left() + 46.0;
    let room = r.right() - left;
    let text = |y, text: &str, font, ink| {
        let at = egui::pos2(left, r.top() + y);
        super::emoji::paint_line(ui, at, text, font, ink, room);
    };
    text(12.0, &first, theme::bold_font(13.5), p.strong);
    text(29.0, &second, egui::FontId::proportional(12.0), p.dim);
    let label = format!("{first}. {second}");
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label));
}

impl App {
    /// Annonce le badge des premiers, une seule fois. Un nouvel appareil le retient
    /// sans rien dire.
    pub(super) fn new_alpha(&mut self, got: bool) {
        if !got || self.settings.sparks_alpha_seen {
            return;
        }
        self.settings.sparks_alpha_seen = true;
        self.settings.save();
        if self.settings.sparks_receipt.is_some() {
            let text = tf!(
                "Nouveau badge : {}. {}.",
                tr("Flamme Alpha"),
                tr("Là depuis le tout début")
            );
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
        let got = count(since, now);
        let seen = std::mem::replace(&mut self.settings.sparks_medal_seen, got);
        if got == seen {
            return;
        }
        self.settings.save();
        let badge = got.checked_sub(1).and_then(|n| ages().get(n));
        let known = self.settings.sparks_receipt.is_some();
        if let Some(badge) = badge.filter(|_| got > seen && known) {
            let name = tr(&badge.nom);
            let text = tf!("Nouveau badge : {}. {}.", name, member(since, now));
            self.toast_to(text, false, Go::Settings(super::prefs::PROFILE));
        }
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
            (on(2046, 12, 24), ages().len()),
        ] {
            assert_eq!(super::count(since, now), count, "{now}");
        }
    }
}

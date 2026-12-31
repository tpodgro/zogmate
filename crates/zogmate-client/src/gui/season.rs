//! La saison : des défis donnent des étoiles, et les étoiles des paliers, avec des
//! Sparks et des objets. Le registre compte et verse tout seul ; ici, on montre.

use super::i18n::tr;
use super::sparks::paint_coin;
use super::theme::{self, pal};
use super::{App, form, icons, look, motion, profile, skin};
use eframe::egui::{self, RichText};
use zogmate_proto::{pokes, voices};
use zogmate_registre::ledger::{Beyond, Reward, Season};
use zogmate_registre::rules::{self, Item, Weekly};

/// Une récompense de la saison : la plus petite largeur, et la hauteur.
const TILE: egui::Vec2 = egui::vec2(94.0, 116.0 + look::SECOND_LINE);
/// Espace entre deux récompenses.
const GAP: f32 = 8.0;

/// Le thème d'une saison. Ils se suivent toujours dans cet ordre.
fn name(season: u32) -> &'static str {
    match season % 4 {
        0 => tr("Saison d'hiver"),
        1 => tr("Saison de printemps"),
        2 => tr("Saison d'été"),
        _ => tr("Saison d'automne"),
    }
}

fn weekly_name(quest: Weekly) -> &'static str {
    match quest {
        Weekly::Days => tr("Venir en vocal trois jours différents"),
        Weekly::Shares => tr("Montrer ton écran deux jours différents"),
        Weekly::Challenges => tr("Réussir six défis du jour"),
        Weekly::Crowd => tr("Passer dix minutes en vocal à cinq"),
        Weekly::Blocks => tr("Passer quatre heures en vocal"),
        Weekly::Games => tr("Jouer ensemble deux jours différents"),
        Weekly::Weekend => tr("Venir en vocal samedi et dimanche"),
        Weekly::Perfect => tr("Réussir tous les défis d'un même jour"),
        Weekly::Unknown => tr("Un nouveau défi : mets Zogmate à jour"),
    }
}

/// Le nom d'un objet, quelle que soit sa famille. Vide : il est plus récent que
/// cette version.
fn item_name((family, n): Item) -> &'static str {
    match family {
        pokes::FAMILY => pokes::STYLES.get(usize::from(n)).map_or("", |s| s.0),
        voices::FAMILY => voices::sold(n).map_or("", |v| v.1),
        slot => skin::item_name(slot.into(), n),
    }
}

/// Ce que dit une récompense, en un ou deux mots.
fn reward_name(reward: &Reward) -> String {
    match reward.item.map(item_name) {
        None => tf!("{} Sparks", reward.amount),
        Some("") => tr("Un nouvel objet").to_string(),
        Some(name) => tr(name).to_string(),
    }
}

/// Ce que la saison m'a donné depuis `seen` : le numéro d'une saison et le dernier
/// palier annoncé. Rend les paliers à annoncer, et où on en est maintenant.
fn news(season: &Season, seen: (u32, u8)) -> (Vec<(u8, Reward)>, (u32, u8)) {
    let from = if seen.0 == season.n { seen.1 } else { 0 };
    let got = season.rewards.iter().filter(|r| r.got).cloned();
    // Après le dernier palier, des Sparks à chaque fois.
    let more = season.beyond.iter().flat_map(|b| {
        let reward = Reward {
            stars: 0,
            item: None,
            amount: b.amount,
            got: true,
        };
        std::iter::repeat_n(reward, b.got.into())
    });
    let got = (1..).zip(got.chain(more));
    let new: Vec<(u8, Reward)> = got.filter(|(tier, _)| *tier > from).collect();
    let last = new.last().map_or(from, |(tier, _)| *tier);
    (new, (season.n, last))
}

/// Les défis de la semaine qui viennent d'être payés, à annoncer.
pub fn new_weeklies(before: Option<&Season>, now: &Season) -> Vec<(u32, String)> {
    // Pas au changement de semaine : le défi d'avant n'est plus là.
    let waited = |quest| {
        let mut old = before.iter().flat_map(|s| &s.weekly);
        old.any(|(q, .., paid)| q == quest && !paid)
    };
    let new = now.weekly.iter().filter(|(q, .., paid)| *paid && waited(q));
    new.map(|(q, ..)| {
        (
            0,
            tf!(
                "Quête réussie : {} (+{} étoiles)",
                weekly_name(*q),
                rules::STARS_WEEKLY
            ),
        )
    })
    .collect()
}

impl App {
    /// Les paliers atteints, à annoncer avec les autres gains. Un objet n'apporte
    /// aucun Spark, et n'est pas équipé tout seul. `fresh` : cet appareil découvre
    /// mon compte, les anciens paliers se taisent.
    pub(super) fn new_tiers(&mut self, season: &Season, fresh: bool) -> Vec<(u32, String)> {
        let (new, seen) = news(season, self.settings.sparks_season_seen);
        if seen != self.settings.sparks_season_seen {
            self.settings.sparks_season_seen = seen;
            self.settings.save();
        }
        let new = new.into_iter().filter(|_| !fresh);
        new.map(|(tier, reward)| match reward.item {
            None => (reward.amount, tf!("palier {} de la saison", tier)),
            Some(_) => {
                let what = reward_name(&reward);
                (
                    0,
                    tf!("palier {} de la saison : « {} » est à toi", tier, what),
                )
            }
        })
        .collect()
    }

    /// La saison, sur la page Sparks : où j'en suis, les paliers, puis les défis de
    /// la semaine.
    pub(super) fn ui_season(&mut self, ui: &mut egui::Ui, season: &Season) {
        let left = season.ends.saturating_sub(zogmate_registre::now());
        let title = tf!(
            "{} · encore {}",
            name(season.n),
            profile::duration(left.max(60))
        );
        form::group(ui, &title, |ui| {
            ui.add_space(12.0);
            progress(ui, season);
            ui.add_space(12.0);
            self.ui_tiers(ui, season);
            ui.add_space(8.0);
            if let Some(b) = &season.beyond {
                let said = match b.got {
                    0 => tf!(
                        "Après le dernier palier, {} Sparks de plus toutes les {} étoiles, jusqu'à la fin de la saison.",
                        b.amount,
                        b.every
                    ),
                    n => tf!(
                        "Après le dernier palier, {} Sparks de plus toutes les {} étoiles. Déjà gagné : {} Sparks.",
                        b.amount,
                        b.every,
                        u32::from(n) * b.amount
                    ),
                };
                form::note(ui, &said);
                ui.add_space(8.0);
            }
        });
        let title = tr("Défis de la semaine");
        form::group(ui, title, |ui| {
            for (quest, done, goal, paid) in &season.weekly {
                let hint = if *paid || *goal < 2 {
                    String::new()
                } else if *quest == Weekly::Blocks {
                    tf!("{} demi-heures sur {}", done, goal)
                } else {
                    tf!("{} sur {}", done, goal)
                };
                stars(ui, weekly_name(*quest), &hint, rules::STARS_WEEKLY, *paid);
            }
        });
    }

    /// Les récompenses, portées par ma flamme quand c'est une tenue.
    fn ui_tiers(&mut self, ui: &mut egui::Ui, season: &Season) {
        let p = pal();
        let coin = self.coin();
        let (nick, key) = (&self.settings.nickname, &self.my_identity);
        // Deux rangées de six quand il y a la place, sinon des rangées égales.
        let room = ui.available_width() + GAP;
        let fits = |n: &f32| room / n - GAP >= TILE.x;
        let across = [6.0, 4.0, 3.0].into_iter().find(fits).unwrap_or(2.0);
        let tile = egui::vec2((room / across - GAP).floor(), TILE.y);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::splat(GAP);
            for (tier, reward) in (1_u8..).zip(&season.rewards) {
                let (rect, r) = ui.allocate_exact_size(tile, egui::Sense::hover());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let next =
                    !reward.got && reward.stars.saturating_sub(season.stars) <= rules::TIER_STARS;
                let fill = if r.hovered() { p.hover } else { p.raised };
                ui.painter().rect_filled(rect, 12.0, fill);
                if next {
                    let line = egui::Stroke::new(2.0_f32, theme::ORANGE);
                    (ui.painter()).rect_stroke(rect, 12.0, line, egui::StrokeKind::Inside);
                }
                let at = rect.center() - egui::vec2(0.0, 2.0 + look::SECOND_LINE / 2.0);
                match reward.item {
                    None => paint_coin(ui, &coin, at, 38.0),
                    Some((slot, n)) if usize::from(slot) < zogmate_proto::skin::SLOTS.len() => {
                        let worn =
                            zogmate_proto::skin::put_on(&self.settings.skin, slot.into(), n).0;
                        let face = look::Face {
                            look: Some(&self.settings.look),
                            key,
                            shape: self.settings.shape,
                            skin: &worn,
                        };
                        look::paint_badge(ui, at + egui::vec2(0.0, 4.0), 25.0, nick, face);
                    }
                    Some((pokes::FAMILY, _)) => {
                        icons::paint(ui.painter(), icons::POKE, at, 34.0, p.strong);
                    }
                    Some(_) => {
                        icons::paint(ui.painter(), icons::STAR, at, 34.0, p.strong);
                    }
                }
                // En haut, les étoiles qu'il demande, ou la coche.
                let top = rect.left_top() + egui::vec2(14.0, 14.0);
                if reward.got {
                    icons::paint(ui.painter(), icons::CHECK, top, 18.0, p.green);
                } else {
                    icons::paint(ui.painter(), icons::STAR, top, 14.0, p.dim);
                    let font = theme::bold_font(12.0);
                    let at = top + egui::vec2(10.0, 0.0);
                    let left = egui::Align2::LEFT_CENTER;
                    (ui.painter()).text(at, left, reward.stars, font, p.dim);
                }
                let name = reward_name(reward);
                let ink = if reward.got { p.dim } else { p.strong };
                let text = look::caption(ui, &name, ink, tile.x - 8.0);
                // Un nom court se tient au milieu des deux lignes.
                let spare = (look::SECOND_LINE + 15.0 - text.size().y) / 2.0;
                let at = rect.center_bottom() - egui::vec2(0.0, 22.0 + look::SECOND_LINE - spare);
                ui.painter().galley(at, text, ink);
                let mut said = tf!("Palier {} : {}", tier, name);
                match reward.item {
                    Some((pokes::FAMILY, _)) => {
                        said = format!("{said}\n{}", tr("Une animation de poke"));
                    }
                    Some((slot, n)) if zogmate_proto::skin::seasonal(slot.into(), n) => {
                        said = format!("{said}\n{}", tr("Ne se gagne que pendant cette saison"));
                    }
                    _ => {}
                }
                r.on_hover_text(said);
            }
        });
    }
}

/// Les étoiles du dernier palier reçu, et celles du suivant. Rien ensuite avec un
/// registre qui s'arrête au dernier.
fn between(season: &Season) -> (u32, Option<u32>) {
    let goal = season.rewards.iter().find(|r| !r.got).map(|r| r.stars);
    let from = season.rewards.iter().filter(|r| r.got).map(|r| r.stars);
    let from = from.max().unwrap_or(0);
    match (goal, season.beyond) {
        (None, Some(Beyond { every, got, .. })) => {
            let from = from + u32::from(got) * every;
            (from, Some(from + every))
        }
        _ => (from, goal),
    }
}

/// Mes étoiles, et le chemin jusqu'au palier suivant.
fn progress(ui: &mut egui::Ui, season: &Season) {
    let p = pal();
    let (from, goal) = between(season);
    let last = season.rewards.iter().all(|r| r.got);
    ui.horizontal(|ui| {
        let size = egui::Vec2::splat(24.0);
        let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        icons::paint(ui.painter(), icons::STAR, at.center(), 22.0, theme::ORANGE);
        ui.label(theme::bold(tf!("{} étoiles", season.stars), 16.0));
        let said = match goal {
            Some(goal) if last => tf!(
                "Tous les paliers sont à toi. Encore {} pour {} Sparks",
                goal.saturating_sub(season.stars),
                season.beyond.map_or(0, |b| b.amount)
            ),
            Some(goal) => tf!(
                "Encore {} pour le prochain palier",
                goal.saturating_sub(season.stars)
            ),
            None => tr("Tu as tout gagné cette saison").to_string(),
        };
        ui.label(RichText::new(said).color(p.text).size(14.0));
    });
    ui.add_space(8.0);
    let size = egui::vec2(ui.available_width(), 8.0);
    let (bar, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(bar, 4.0, p.raised);
    let part = goal.map_or(1.0, |goal| {
        season.stars.saturating_sub(from) as f32 / goal.saturating_sub(from).max(1) as f32
    });
    let part = if motion::calm() {
        part
    } else {
        ui.ctx()
            .animate_value_with_time(ui.id().with("saison"), part, 0.4)
    };
    if part > 0.0 {
        let width = (bar.width() * part.min(1.0)).max(8.0);
        let full = egui::Rect::from_min_size(bar.min, egui::vec2(width, 8.0));
        ui.painter().rect_filled(full, 4.0, theme::ORANGE);
    }
}

/// Une ligne qui rapporte des étoiles, cochée quand c'est reçu.
fn stars(ui: &mut egui::Ui, label: &str, hint: &str, amount: u32, done: bool) {
    let p = pal();
    form::slim(ui, label, hint, 130.0, |ui| {
        let size = egui::Vec2::splat(20.0);
        let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let (icon, color) = if done {
            (icons::CHECK, p.green)
        } else {
            (icons::STAR, theme::ORANGE)
        };
        icons::paint(ui.painter(), icon, at.center(), 18.0, color);
        let ink = if done { p.dim } else { p.strong };
        ui.label(theme::bold(format!("+{amount}"), 14.5).color(ink));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn season(n: u32, got: usize) -> Season {
        let reward = |i: usize| Reward {
            stars: (i as u32 + 1) * rules::TIER_STARS,
            item: None,
            amount: 20,
            got: i < got,
        };
        Season {
            n,
            ends: 0,
            stars: got as u32 * rules::TIER_STARS,
            weekly: vec![],
            rewards: (0..rules::TIERS).map(reward).collect(),
            beyond: None,
        }
    }

    #[test]
    fn the_season_goes_on_after_its_last_tier() {
        let mut s = season(0, 12);
        // Un registre d'avant s'arrête là.
        assert_eq!(between(&s), (180, None));
        let beyond = |got| {
            Some(Beyond {
                every: 15,
                amount: 30,
                got,
            })
        };
        (s.stars, s.beyond) = (187, beyond(0));
        assert_eq!(between(&s), (180, Some(195)));
        assert_eq!(news(&s, (0, 12)), (vec![], (0, 12)));
        (s.stars, s.beyond) = (212, beyond(2));
        assert_eq!(between(&s), (210, Some(225)));
        let (new, seen) = news(&s, (0, 12));
        let new: Vec<_> = new.iter().map(|(t, r)| (*t, r.amount)).collect();
        assert_eq!((new, seen), (vec![(13, 30), (14, 30)], (0, 14)));
        assert_eq!(news(&s, (0, 14)).0, vec![]);
        // Avant la fin, le palier suivant reste le but.
        let mut s = season(0, 3);
        s.beyond = beyond(0);
        assert_eq!(between(&s), (45, Some(60)));
    }

    #[test]
    fn a_tier_is_announced_once() {
        let tiers = |s: &Season, seen| {
            let (new, now) = news(s, seen);
            (new.iter().map(|(t, _)| *t).collect::<Vec<_>>(), now)
        };
        assert_eq!(tiers(&season(0, 0), (0, 0)), (vec![], (0, 0)));
        assert_eq!(tiers(&season(0, 2), (0, 0)), (vec![1, 2], (0, 2)));
        assert_eq!(tiers(&season(0, 3), (0, 2)), (vec![3], (0, 3)));
        assert_eq!(tiers(&season(0, 3), (0, 3)), (vec![], (0, 3)));
        // Une nouvelle saison recommence au premier palier.
        assert_eq!(tiers(&season(1, 1), (0, 12)), (vec![1], (1, 1)));
    }

    /// Et il n'est jamais coupé, même dans la case la plus étroite.
    #[test]
    fn every_reward_has_a_name() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for prize in (0..4).flat_map(rules::prizes) {
                    let rules::Prize::Item(item) = prize else {
                        continue;
                    };
                    let name = item_name(item);
                    assert!(!name.is_empty(), "{item:?}");
                    for said in [name, super::super::i18n::english_for_tests(name)] {
                        let text = look::caption(ui, said, egui::Color32::WHITE, TILE.x - 8.0);
                        assert!(!text.elided, "{said}");
                    }
                }
            });
        });
    }
}

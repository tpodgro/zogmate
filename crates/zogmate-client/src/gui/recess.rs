//! La pause d'une partie : le gérant la décide, un autre joueur la propose et on
//! vote. Tant qu'elle dure, un écran prend la place du jeu : personne n'étudie son
//! dessin ni ses cartes pendant ce temps.

use super::App;
use super::alerts::{Alert, Go};
use super::form::{self, Btn};
use super::games::Seats;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{icons, pace};
use eframe::egui::{self, Rect, RichText, vec2};
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;
use zogmate_proto::games::{Act, Ballot, Paused, Recess, Stage, Table};
use zogmate_proto::refuge::RefugePhase;
use zogmate_proto::wolves::WolfPhase;

/// Ses alertes, à côté de celles de la partie elle-même.
pub(super) const ALERT: u64 = 1;

#[derive(Default)]
pub(super) struct Halt {
    now: Recess,
    at: Option<Instant>,
    /// Celle d'avant, tant que la table qui suit n'est pas arrivée.
    before: Option<Recess>,
}

impl Halt {
    pub fn on(&self) -> bool {
        self.now.paused.is_some()
    }

    /// Le serveur dit où en est la pause, juste avant la table.
    pub fn hear(&mut self, now: Recess) {
        self.at = Some(Instant::now());
        let before = std::mem::replace(&mut self.now, now);
        self.before.get_or_insert(before);
    }

    fn age(&self) -> u32 {
        self.at.map_or(0, |at| at.elapsed().as_millis() as u32)
    }
}

/// Ce qui vient de changer, pour un joueur.
#[derive(Debug, PartialEq, Eq)]
enum News {
    /// On attend ma voix.
    Asked,
    Refused {
        pause: bool,
    },
    Paused,
    Resumed,
}

fn news(before: &Recess, now: &Recess) -> Option<News> {
    match (&before.paused, &now.paused) {
        (None, Some(_)) => return Some(News::Paused),
        (Some(_), None) => return Some(News::Resumed),
        _ => {}
    }
    match (&before.ballot, &now.ballot) {
        (None, Some(b)) => b.mine.is_none().then_some(News::Asked),
        (Some(b), None) => Some(News::Refused { pause: b.pause }),
        _ => None,
    }
}

fn running(t: &Table) -> bool {
    match &t.stage {
        Stage::Waiting | Stage::Over(_) => false,
        Stage::Refuge(r) => r.phase != RefugePhase::Over,
        Stage::Wolves(w) => w.phase != WolfPhase::Over,
        Stage::Draw(_) | Stage::Poker(_) => true,
    }
}

fn asks(b: &Ballot) -> String {
    if b.pause {
        tf!("{} propose une pause", b.by)
    } else {
        tf!("{} propose de reprendre la partie", b.by)
    }
}

fn paused_by(p: &Paused) -> String {
    if p.voted {
        tf!("Pause proposée par {}, et votée", p.by)
    } else {
        tf!("{} a mis la partie en pause", p.by)
    }
}

impl App {
    /// Prévient de ce que la pause a de nouveau, une fois la table arrivée.
    pub(super) fn tell_recess(&mut self) {
        let Some(before) = self.play.halt.before.take() else {
            return;
        };
        let now = self.play.halt.now.clone();
        if now.ballot.as_ref().is_none_or(|b| b.mine.is_some()) {
            self.drop_alerts(|(_, who)| who == ALERT);
        }
        let playing = self.play.table.as_deref();
        if !playing.is_some_and(|t| t.me.is_some() && running(t)) {
            return;
        }
        let (text, rings) = match news(&before, &now) {
            Some(News::Asked) => (now.ballot.as_ref().map(asks), true),
            Some(News::Paused) => (now.paused.as_ref().map(paused_by), false),
            Some(News::Resumed) => (Some(tr("La partie reprend").to_string()), true),
            Some(News::Refused { pause }) => {
                let text = if pause {
                    tr("La pause est refusée : la partie continue.")
                } else {
                    tr("La reprise est refusée : la pause continue.")
                };
                self.toast(text, false);
                return;
            }
            None => return,
        };
        if rings {
            self.controls.play(Sound::GameTurn);
        }
        if let Some(text) = text
            && !self.game_on_screen()
        {
            self.alert(Alert::new(Sound::GameTurn, ALERT, text).to(Go::Game));
        }
    }

    fn may_pause(&self, t: &Table) -> bool {
        let known = self.play.knows_pause;
        known && running(t) && (t.me.is_some() || self.my_identity == t.host)
    }

    /// Le bouton du bandeau. Vrai s'il est là.
    pub(super) fn ui_pause_button(&mut self, ui: &mut egui::Ui, t: &Table) -> bool {
        if !self.may_pause(t) || self.play.halt.on() {
            return false;
        }
        let host = self.my_identity == t.host;
        let tip = if host {
            tr("Mettre la partie en pause")
        } else {
            tr("Proposer une pause aux joueurs")
        };
        // Un vote à la fois ; le gérant, lui, peut trancher.
        let free = host || self.play.halt.now.ballot.is_none();
        let r = ui.add_enabled_ui(free, |ui| {
            icons::button_with(ui, icons::PAUSE, tip, 40.0, None, false)
        });
        if r.inner.clicked() {
            self.act(Act::Pause(true));
        }
        true
    }

    /// L'écran de pause, à la place du jeu.
    pub(super) fn ui_recess(&mut self, ui: &mut egui::Ui, room: Rect, t: &Table, seats: &Seats) {
        let Some(paused) = self.play.halt.now.paused.clone() else {
            return;
        };
        let p = pal();
        ui.painter().rect_filled(room, 0.0, p.chat);
        let height = 330.0_f32.min(room.height());
        let wide = (room.width() - 32.0).min(560.0);
        let middle = Rect::from_center_size(room.center(), vec2(wide, height));
        let column = egui::Layout::top_down(egui::Align::Center);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(middle).layout(column));
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 10.0;
        // Les flammes se reposent, toutes sur une ligne.
        let n = t.seats.len().max(1) as f32;
        let step = (wide / n).min(76.0);
        let (row, _) = ui.allocate_exact_size(vec2(step * n, 76.0), egui::Sense::hover());
        for i in 0..t.seats.len() {
            let at = row.left_center() + vec2(step * (i as f32 + 0.5), 6.0);
            seats.flame_as(ui, i, at, (step * 0.36).min(26.0), true);
            seats.spot(ui.painter(), i, at, (step * 0.36).min(26.0), false);
        }
        ui.label(
            RichText::new(tr("Partie en pause"))
                .font(theme::title_font(32.0))
                .color(p.strong),
        );
        let secs = (paused.since.saturating_add(self.play.halt.age())) / 1000;
        let clock = format!("{}:{:02}", secs / 60, secs % 60);
        ui.label(RichText::new(paused_by(&paused)).size(15.5).color(p.text));
        ui.label(RichText::new(tf!("Depuis {}", clock)).color(p.dim));
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        if !self.may_pause(t) {
            return;
        }
        ui.add_space(8.0);
        let host = self.my_identity == t.host;
        let label = if host {
            tr("Reprendre la partie")
        } else {
            tr("Proposer de reprendre")
        };
        let free = host || self.play.halt.now.ballot.is_none();
        let button = Btn::main(label).icon(icons::PLAY).big().enabled(free);
        if button.show(ui) {
            self.act(Act::Pause(false));
        }
        if !host {
            form::note(
                ui,
                tr("Le gérant peut aussi reprendre la partie quand il veut."),
            );
        }
    }

    /// Le vote en cours, par-dessus le jeu qui continue.
    pub(super) fn ui_ballot(&mut self, ui: &egui::Ui, room: Rect, t: &Table) {
        let Some(b) = self.play.halt.now.ballot.clone() else {
            return;
        };
        let p = pal();
        let left = b.left.saturating_sub(self.play.halt.age()).div_ceil(1000);
        let mut voice = None;
        egui::Area::new(egui::Id::new("vote-pause"))
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(room.center_top() + vec2(0.0, 12.0))
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::floating())
                    .corner_radius(20)
                    .inner_margin(egui::Margin::symmetric(18, 14))
                    .shadow(theme::shadow())
                    .show(ui, |ui| {
                        ui.set_width((room.width() - 60.0).clamp(180.0, 330.0));
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let title = theme::bold(asks(&b), 15.5).color(p.strong);
                        ui.add(egui::Label::new(title).wrap());
                        let count =
                            tf!("{} pour, {} contre, sur {} joueurs", b.yes, b.no, b.voters);
                        let line = format!("{count} · {left} s");
                        ui.label(RichText::new(line).size(13.5).color(p.dim));
                        match b.mine {
                            None if t.me.is_some() => {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if Btn::main(tr("Oui")).small().show(ui) {
                                        voice = Some(true);
                                    }
                                    if Btn::plain(tr("Non")).small().show(ui) {
                                        voice = Some(false);
                                    }
                                });
                            }
                            None => {}
                            Some(true) => form::note(ui, tr("Tu as voté oui.")),
                            Some(false) => form::note(ui, tr("Tu as voté non.")),
                        }
                    });
            });
        if let Some(yes) = voice {
            self.act(Act::Ballot(yes));
        }
        pace::animate(ui.ctx(), pace::REST);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ballot(pause: bool, mine: Option<bool>) -> Option<Ballot> {
        Some(Ballot {
            pause,
            by: "Ana".into(),
            yes: 1,
            no: 0,
            voters: 3,
            mine,
            left: 30_000,
        })
    }

    #[test]
    fn a_vote_says_how_it_ended() {
        let calm = Recess::default();
        let asked = Recess {
            ballot: ballot(true, None),
            ..Default::default()
        };
        let mine = Recess {
            ballot: ballot(true, Some(true)),
            ..Default::default()
        };
        let paused = Recess {
            paused: Some(Paused {
                by: "Ana".into(),
                voted: true,
                since: 0,
            }),
            ballot: None,
        };
        assert_eq!(news(&calm, &asked), Some(News::Asked));
        // Qui propose a déjà voté.
        assert_eq!(news(&calm, &mine), None);
        assert_eq!(news(&asked, &mine), None);
        assert_eq!(news(&mine, &calm), Some(News::Refused { pause: true }));
        assert_eq!(news(&mine, &paused), Some(News::Paused));
        assert_eq!(news(&paused, &calm), Some(News::Resumed));
    }
}

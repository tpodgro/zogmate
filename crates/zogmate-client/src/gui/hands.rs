//! L'historique des mains de poker : ce que la table a montré, coup après coup,
//! dans une petite fenêtre qui se lit comme un tchat.

use super::games::act_name;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, emoji, icons, parlor, poker};
use eframe::egui::{self, Color32, RichText, vec2};
use std::collections::VecDeque;
use zogmate_proto::games::{Card, HIDDEN, Move, PokerView, RANKS, Status};

/// Coups gardés.
const KEPT: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// Mes deux cartes.
    Mine(Vec<Card>),
    Did(String, Move),
    AllIn(String, u32),
    /// Les cartes qui viennent d'arriver sur la table.
    Board(usize, Vec<Card>),
    Shows(String, Vec<Card>, Option<u8>),
    Wins(String, u32),
}

pub struct Hand {
    pub number: u32,
    pub blinds: (u32, u32),
    pub lines: Vec<Line>,
}

#[derive(Default)]
pub struct Log(VecDeque<Hand>);

impl Log {
    /// Note ce qui a changé entre deux vues de la table.
    pub fn see(
        &mut self,
        before: Option<&PokerView>,
        now: &PokerView,
        me: Option<usize>,
        name: impl Fn(usize) -> String,
    ) {
        let before = before.filter(|b| b.number == now.number);
        // Une table qui repart recompte ses coups depuis le premier.
        let ended = |h: &Hand| h.lines.iter().any(|l| matches!(l, Line::Wins(..)));
        let same = |h: &Hand| h.number == now.number && (now.over || !ended(h));
        let known = self.0.back().is_some_and(same);
        if !known {
            self.0.push_back(Hand {
                number: now.number,
                blinds: now.blinds,
                lines: vec![],
            });
            if self.0.len() > KEPT {
                self.0.pop_front();
            }
        }
        let Some(hand) = self.0.back_mut() else {
            return;
        };
        let lines = &mut hand.lines;
        if !known {
            let mine = me.and_then(|i| now.hands.get(i));
            if let Some(h) = mine.filter(|h| !h.cards.is_empty()) {
                lines.push(Line::Mine(h.cards.clone()));
            }
        }
        let Some(before) = before else { return };
        let pairs = || before.hands.iter().zip(&now.hands).enumerate();
        for (i, (was, is)) in pairs() {
            let played = before.turn == Some(i as u8) && now.turn != before.turn;
            let folds = is.status == Status::Folded && was.status != Status::Folded;
            if is.status == Status::AllIn && was.status == Status::Playing {
                lines.push(Line::AllIn(name(i), was.bet + was.chips));
            } else if folds {
                lines.push(Line::Did(name(i), Move::Fold));
            } else if let Some(last) = is.last.filter(|_| played) {
                lines.push(Line::Did(name(i), last));
            }
        }
        if now.board.len() > before.board.len() {
            let new = now.board[before.board.len()..].to_vec();
            lines.push(Line::Board(now.board.len(), new));
        }
        for (i, (was, is)) in pairs() {
            let seen = |cards: &[Card]| cards.first().is_some_and(|c| *c != HIDDEN);
            let shows = if me == Some(i) {
                // Les miennes se voient toujours : elles ne comptent qu'à l'abattage.
                now.over && !before.over && !now.best.is_empty() && is.status != Status::Folded
            } else {
                seen(&is.cards) && !seen(&was.cards)
            };
            if shows && seen(&is.cards) {
                lines.push(Line::Shows(name(i), is.cards.clone(), is.rank));
            }
        }
        if now.over && !before.over {
            for (i, (_, is)) in pairs().filter(|(_, (_, is))| is.won > 0) {
                lines.push(Line::Wins(name(i), is.won));
            }
        }
    }
}

/// Des petites cartes à la suite du texte.
fn cards(ui: &mut egui::Ui, list: &[Card]) {
    let w = 19.0;
    for c in list {
        let size = vec2(w + 1.0, w * parlor::HIGH);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        parlor::held(ui.painter(), rect.center(), w, 0.0, *c, false);
    }
}

fn show(ui: &mut egui::Ui, line: &Line) {
    let p = pal();
    let said = |ui: &mut egui::Ui, who: &str, text: String, ink: Color32| {
        let font = theme::bold_font(14.0);
        let laid = emoji::fit(ui, who, &font, p.strong, 120.0);
        let size = vec2(laid.galley.size().x, 20.0);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        emoji::paint_line(ui, rect.left_center(), who, font, p.strong, 120.0);
        if !text.is_empty() {
            ui.label(RichText::new(text).size(14.0).color(ink));
        }
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 3.0);
        match line {
            Line::Mine(list) => {
                ui.label(RichText::new(tr("Tes cartes")).size(14.0).color(p.dim));
                cards(ui, list);
            }
            Line::Did(who, act) => {
                let ink = match act {
                    Move::Raise(_) => p.accent,
                    Move::Fold => p.dim,
                    _ => p.text,
                };
                said(ui, who, act_name(*act), ink);
            }
            Line::AllIn(who, n) => {
                said(ui, who, tf!("Tapis : {}", poker::amount(*n)), p.accent);
            }
            Line::Board(len, list) => {
                let street = match len {
                    3 => "Flop",
                    4 => "Turn",
                    _ => "River",
                };
                ui.label(theme::bold(street, 14.0).color(p.dim));
                cards(ui, list);
            }
            Line::Shows(who, list, rank) => {
                let rank = rank.and_then(|r| RANKS.get(usize::from(r)));
                said(ui, who, rank.map_or("", |r| tr(r)).to_string(), p.text);
                cards(ui, list);
            }
            Line::Wins(who, n) => {
                said(ui, who, tf!("gagne {}", poker::amount(*n)), p.green);
            }
        }
    });
}

impl App {
    /// La fenêtre de l'historique, à déplacer et à étirer par-dessus la table.
    pub(super) fn ui_hands(&mut self, ctx: &egui::Context, room: egui::Rect) {
        if !self.play.history {
            return;
        }
        let p = pal();
        // À l'étroit, la fenêtre laisse voir la table.
        let size = if room.width() < 760.0 {
            vec2(230.0, 180.0)
        } else {
            vec2(300.0, (room.height() * 0.62).clamp(180.0, 460.0))
        };
        let corner = room.right_top() + vec2(-size.x - 40.0, 12.0);
        let frame = egui::Frame::new()
            .fill(p.chat)
            .corner_radius(18)
            .shadow(theme::shadow())
            .inner_margin(14);
        egui::Window::new("historique-mains")
            .title_bar(false)
            .collapsible(false)
            .frame(frame)
            .min_size([230.0, 140.0])
            .default_rect(egui::Rect::from_min_size(corner, size))
            .constrain_to(room)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::title(tr("Historique des mains")));
                    let end = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(end, |ui| {
                        if icons::button(ui, icons::CLOSE, tr("Fermer")).clicked() {
                            self.play.history = false;
                        }
                    });
                });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 5.0;
                        let log = &self.play.log.0;
                        if log.is_empty() {
                            let text = tr("Les coups joués s'affichent ici.");
                            ui.label(RichText::new(text).color(p.dim).size(14.0));
                        }
                        for hand in log {
                            ui.add_space(8.0);
                            let (small, big) = hand.blinds;
                            let head = tf!("Main {}, blindes {} / {}", hand.number, small, big);
                            ui.label(theme::bold(&head, 13.0).color(p.dim));
                            for line in &hand.lines {
                                show(ui, line);
                            }
                        }
                    });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::games::Hand as Seat;

    fn seat(chips: u32, bet: u32, cards: [Card; 2]) -> Seat {
        Seat {
            chips,
            bet,
            status: Status::Playing,
            cards: cards.to_vec(),
            last: None,
            won: 0,
            rank: None,
            away: false,
        }
    }

    #[test]
    fn a_hand_is_told_line_by_line() {
        let mut v = PokerView {
            number: 7,
            button: 0,
            blinds: (10, 20),
            raise_in: 0,
            board: vec![],
            pot: 30,
            hands: vec![
                seat(990, 10, [1, 2]),
                seat(980, 20, [HIDDEN; 2]),
                seat(500, 0, [HIDDEN; 2]),
            ],
            turn: Some(0),
            call: 10,
            raise: (40, 1000),
            over: false,
            best: vec![],
        };
        let name = |i: usize| ["Ana", "Bob", "Zoe"][i].to_string();
        let mut log = Log::default();
        let mut step = |log: &mut Log, change: &dyn Fn(&mut PokerView)| {
            let was = v.clone();
            change(&mut v);
            log.see(Some(&was), &v, Some(0), name);
        };
        step(&mut log, &|_| {});
        // Une vue renvoyée sans que rien ne bouge n'ajoute rien.
        step(&mut log, &|_| {});
        step(&mut log, &|v| {
            (v.hands[0].last, v.turn) = (Some(Move::Raise(60)), Some(1));
        });
        step(&mut log, &|v| {
            v.hands[1].last = Some(Move::Call);
            v.turn = Some(2);
        });
        step(&mut log, &|v| {
            (v.hands[2].status, v.turn) = (Status::Folded, None);
        });
        step(&mut log, &|v| {
            v.board = vec![10, 20, 30];
            v.hands.iter_mut().for_each(|h| h.last = None);
            v.turn = Some(1);
        });
        step(&mut log, &|v| {
            (v.hands[1].status, v.over, v.turn) = (Status::Folded, true, None);
            v.hands[0].won = 120;
        });
        let who = |i| name(i);
        assert_eq!(log.0.len(), 1);
        assert_eq!(
            log.0[0].lines,
            [
                Line::Mine(vec![1, 2]),
                Line::Did(who(0), Move::Raise(60)),
                Line::Did(who(1), Move::Call),
                Line::Did(who(2), Move::Fold),
                Line::Board(3, vec![10, 20, 30]),
                Line::Did(who(1), Move::Fold),
                Line::Wins(who(0), 120),
            ]
        );
        // Une autre partie recompte depuis le premier coup.
        (v.over, v.hands[0].won, v.turn) = (false, 0, Some(0));
        log.see(None, &v, Some(0), name);
        assert_eq!(log.0.len(), 2);
    }
}

//! L'historique des mains de poker : chaque coup avec son heure, la table, la main
//! du gagnant à côté, la mienne, puis ce que chacun a fait, tour après tour.

use super::games::act_name;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, emoji, icons, parlor, poker};
use eframe::egui::{self, Color32, RichText, pos2, vec2};
use std::collections::VecDeque;
use zogmate_proto::games::{Card, HIDDEN, Move, PokerView, RANKS, Status};

/// Coups gardés.
const KEPT: usize = 100;
/// Largeur d'une carte en tête d'un coup, et dans ses lignes.
const WIDE: f32 = 32.0;
const SMALL: f32 = 19.0;

#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    Did(String, Move),
    AllIn(String, u32),
    /// Les cartes qui viennent d'arriver sur la table.
    Board(usize, Vec<Card>),
}

/// Le jeu de quelqu'un, une fois montré ou gagnant.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub name: String,
    pub mine: bool,
    /// Face cachée s'il a gagné sans montrer.
    pub cards: Vec<Card>,
    pub rank: Option<u8>,
    pub won: u32,
}

pub struct Hand {
    pub number: u32,
    pub blinds: (u32, u32),
    /// L'heure du début, ici.
    pub at: String,
    pub board: Vec<Card>,
    /// Les cinq cartes gagnantes.
    pub best: Vec<Card>,
    pub mine: Vec<Card>,
    pub rank: Option<u8>,
    /// Les gagnants, et ceux qui ont montré leurs cartes.
    pub shown: Vec<Shown>,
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
        let ended = |h: &Hand| h.shown.iter().any(|s| s.won > 0);
        let same = |h: &Hand| h.number == now.number && (now.over || !ended(h));
        if !self.0.back().is_some_and(same) {
            self.0.push_back(Hand {
                number: now.number,
                blinds: now.blinds,
                at: chrono::Local::now().format("%H:%M").to_string(),
                board: vec![],
                best: vec![],
                mine: vec![],
                rank: None,
                shown: vec![],
                lines: vec![],
            });
            if self.0.len() > KEPT {
                self.0.pop_front();
            }
        }
        let Some(hand) = self.0.back_mut() else {
            return;
        };
        hand.board.clone_from(&now.board);
        hand.best.clone_from(&now.best);
        if let Some(h) = me.and_then(|i| now.hands.get(i)) {
            hand.mine.clone_from(&h.cards);
            hand.rank = h.rank;
        }
        let seen = |cards: &[Card]| cards.first().is_some_and(|c| *c != HIDDEN);
        hand.shown = (now.hands.iter().enumerate())
            .filter(|(i, h)| h.won > 0 || me != Some(*i) && seen(&h.cards))
            .map(|(i, h)| Shown {
                name: name(i),
                mine: me == Some(i),
                cards: h.cards.clone(),
                rank: h.rank,
                won: h.won,
            })
            .collect();
        let Some(before) = before else { return };
        let lines = &mut hand.lines;
        for (i, (was, is)) in before.hands.iter().zip(&now.hands).enumerate() {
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
    }
}

fn rank_name(rank: Option<u8>) -> &'static str {
    rank.and_then(|r| RANKS.get(usize::from(r)))
        .map_or("", |r| tr(r))
}

/// Des petites cartes à la suite du texte.
fn cards(ui: &mut egui::Ui, list: &[Card]) {
    for c in list {
        let size = vec2(SMALL + 1.0, SMALL * parlor::HIGH);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if ui.is_rect_visible(rect) {
            parlor::held(ui.painter(), rect.center(), SMALL, 0.0, *c, false);
        }
    }
}

/// Le nom d'un tour, à la hauteur des cartes qui le suivent.
fn street(ui: &mut egui::Ui, name: &str) {
    let ink = pal().dim;
    let text = (ui.painter()).layout_no_wrap(name.into(), theme::bold_font(14.0), ink);
    let size = vec2(text.size().x + 2.0, SMALL * parlor::HIGH);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let at = pos2(rect.left(), rect.center().y - text.size().y / 2.0);
    ui.painter().galley(at, text, ink);
}

/// Quelqu'un, puis ce qu'il a fait.
fn said(ui: &mut egui::Ui, who: &str, text: &str, ink: Color32) {
    let strong = pal().strong;
    let font = theme::bold_font(14.0);
    let laid = emoji::fit(ui, who, &font, strong, 120.0);
    let text = (ui.painter()).layout_no_wrap(text.into(), egui::FontId::proportional(14.0), ink);
    let wide = laid.galley.size().x;
    // D'un bloc : un nom ne se sépare pas de son geste en fin de ligne.
    let size = vec2(wide + 5.0 + text.size().x + 9.0, SMALL * parlor::HIGH);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    emoji::paint_line(ui, rect.left_center(), who, font, strong, 120.0);
    let at = pos2(
        rect.left() + wide + 5.0,
        rect.center().y - text.size().y / 2.0,
    );
    ui.painter().galley(at, text, ink);
}

/// Des cartes, ce qu'elles sont au-dessus, et ce qu'elles valent dessous.
/// `room` : le nombre de places, dont les vides se voient.
fn group(
    ui: &mut egui::Ui,
    (head, won): (&str, u32),
    list: &[Card],
    (room, best): (usize, &[Card]),
    under: &str,
) {
    let p = pal();
    let font = theme::bold_font(13.5);
    let ink = if won > 0 { p.strong } else { p.dim };
    let name = emoji::fit(ui, head, &font, ink, 110.0).galley.size().x;
    let line = |text: String, font, ink| ui.painter().layout_no_wrap(text, font, ink);
    let gain = match won {
        0 => String::new(),
        n => tf!("gagne {}", poker::amount(n)),
    };
    let gain = line(gain, font.clone(), p.green);
    let under = line(under.into(), egui::FontId::proportional(13.0), p.text);
    let step = WIDE + 4.0;
    let high = WIDE * parlor::HIGH;
    let wide = (room as f32 * step)
        .max(name + 6.0 + gain.size().x)
        .max(under.size().x);
    let size = vec2(wide, 20.0 + high + 22.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let top = rect.left_top();
    emoji::paint_line(ui, top + vec2(0.0, 9.0), head, font, ink, 110.0);
    let painter = ui.painter();
    painter.galley(
        top + vec2(name + 6.0, 9.0 - gain.size().y / 2.0),
        gain,
        p.green,
    );
    for n in 0..room {
        let middle = top + vec2(step * n as f32 + WIDE / 2.0 + 1.0, 21.0 + high / 2.0);
        if let Some(c) = list.get(n) {
            parlor::held(painter, middle, WIDE, 0.0, *c, best.contains(c));
        } else {
            let free = egui::Rect::from_center_size(middle, vec2(WIDE - 1.0, high - 1.0));
            let edge = egui::Stroke::new(1.0_f32, p.dim.gamma_multiply(0.45));
            painter.rect_stroke(free, 5.0, edge, egui::StrokeKind::Inside);
        }
    }
    let low = top + vec2(0.0, 20.0 + high + 4.0);
    painter.galley(low, under, p.text);
}

fn show(ui: &mut egui::Ui, hand: &Hand) {
    let p = pal();
    ui.horizontal(|ui| {
        ui.label(theme::bold(&hand.at, 14.0));
        let (small, big) = hand.blinds;
        let head = tf!("Main {}, blindes {} / {}", hand.number, small, big);
        ui.label(theme::bold(&head, 13.0).color(p.dim));
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(18.0, 6.0);
        group(ui, (tr("Table"), 0), &hand.board, (5, &hand.best), "");
        let won = || hand.shown.iter().filter(|s| s.won > 0);
        for s in won() {
            let name = if s.mine { tr("Toi") } else { &s.name };
            let hidden = s.cards.first().is_none_or(|c| *c == HIDDEN);
            let under = if hidden {
                tr("Sans montrer")
            } else {
                rank_name(s.rank)
            };
            group(ui, (name, s.won), &s.cards, (2, &hand.best), under);
        }
        if !hand.mine.is_empty() && !won().any(|s| s.mine) {
            let under = rank_name(hand.rank);
            group(ui, (tr("Tes cartes"), 0), &hand.mine, (2, &[]), under);
        }
    });
    // Une ligne par tour : son nom, ses cartes, puis les gestes de chacun.
    let mut streets = hand.lines.as_slice();
    let mut first = true;
    while first || !streets.is_empty() {
        let (name, new, rest) = match streets {
            [Line::Board(len, new), rest @ ..] => {
                let name = match len {
                    3 => "Flop",
                    4 => "Turn",
                    _ => "River",
                };
                (name, new.as_slice(), rest)
            }
            _ => (tr("Préflop"), &[][..], streets),
        };
        first = false;
        let next = rest.iter().position(|l| matches!(l, Line::Board(..)));
        let (acts, rest) = rest.split_at(next.unwrap_or(rest.len()));
        streets = rest;
        if new.is_empty() && acts.is_empty() {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
            street(ui, name);
            cards(ui, new);
            for act in acts {
                match act {
                    Line::Did(who, act) => {
                        let ink = match act {
                            Move::Raise(_) => p.accent,
                            Move::Fold => p.dim,
                            _ => p.text,
                        };
                        said(ui, who, &act_name(*act), ink);
                    }
                    Line::AllIn(who, n) => {
                        said(ui, who, &tf!("Tapis : {}", poker::amount(*n)), p.accent);
                    }
                    Line::Board(..) => {}
                }
            }
        });
    }
    // Ceux qui ont montré sans gagner.
    if hand.shown.iter().any(|s| s.won == 0) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(5.0, 0.0);
            street(ui, tr("Abattage"));
            for s in hand.shown.iter().filter(|s| s.won == 0) {
                said(ui, &s.name, rank_name(s.rank), p.text);
                cards(ui, &s.cards);
            }
        });
    }
}

impl App {
    /// La fenêtre de l'historique, à déplacer et à étirer par-dessus la table.
    pub(super) fn ui_hands(&mut self, ctx: &egui::Context, room: egui::Rect) {
        if !self.play.history {
            self.play.followed = (None, 0);
            return;
        }
        // À l'ouverture et à chaque nouveau coup, on repart tout en bas.
        let last = self.play.log.0.back().map(|h| h.number);
        if self.play.followed.0 != last {
            // La fenêtre prend sa taille en quelques images.
            self.play.followed = (last, 4);
        }
        let down = self.play.followed.1 > 0;
        if down {
            self.play.followed.1 -= 1;
            ctx.request_repaint();
        }
        let p = pal();
        // Les boutons pour jouer, en bas, restent libres.
        let wide = (room.width() * 0.5).clamp(340.0, 520.0);
        let high = (room.height() - 150.0).clamp(180.0, 680.0);
        let size = vec2(wide.min(room.width() - 52.0), high);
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
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let log = &self.play.log.0;
                        if log.is_empty() {
                            let text = tr("Les coups joués s'affichent ici.");
                            ui.label(RichText::new(text).color(p.dim).size(14.0));
                        }
                        for hand in log {
                            egui::Frame::new()
                                .fill(p.panel)
                                .corner_radius(14)
                                .inner_margin(12)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    show(ui, hand);
                                });
                        }
                        if down {
                            let now = egui::style::ScrollAnimation::none();
                            ui.scroll_to_cursor_animation(Some(egui::Align::BOTTOM), now);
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
                Line::Did(who(0), Move::Raise(60)),
                Line::Did(who(1), Move::Call),
                Line::Did(who(2), Move::Fold),
                Line::Board(3, vec![10, 20, 30]),
                Line::Did(who(1), Move::Fold),
            ]
        );
        let hand = &log.0[0];
        assert_eq!((&hand.mine, &hand.board), (&vec![1, 2], &vec![10, 20, 30]));
        let winner = Shown {
            name: who(0),
            mine: true,
            cards: vec![1, 2],
            rank: None,
            won: 120,
        };
        assert_eq!(hand.shown, [winner]);
        // Une autre partie recompte depuis le premier coup.
        (v.over, v.hands[0].won, v.turn) = (false, 0, Some(0));
        log.see(None, &v, Some(0), name);
        assert_eq!(log.0.len(), 2);
    }

    #[test]
    fn the_winner_can_show_later() {
        let mut v = PokerView {
            number: 3,
            button: 0,
            blinds: (10, 20),
            raise_in: 0,
            board: vec![],
            pot: 30,
            hands: vec![seat(990, 10, [1, 2]), seat(980, 20, [HIDDEN; 2])],
            turn: Some(0),
            call: 10,
            raise: (40, 1000),
            over: false,
            best: vec![],
        };
        let name = |i: usize| ["Ana", "Bob"][i].to_string();
        let mut log = Log::default();
        log.see(None, &v, Some(0), name);
        assert!(log.0[0].shown.is_empty());
        let was = v.clone();
        (v.hands[0].status, v.over, v.turn) = (Status::Folded, true, None);
        v.hands[1].won = 30;
        log.see(Some(&was), &v, Some(0), name);
        assert_eq!(log.0[0].shown[0].cards, [HIDDEN; 2]);
        let was = v.clone();
        v.hands[1].cards = vec![7, 8];
        log.see(Some(&was), &v, Some(0), name);
        assert_eq!(log.0.len(), 1);
        assert_eq!(log.0[0].shown[0].cards, [7, 8]);
        assert_eq!(log.0[0].lines, [Line::Did(name(0), Move::Fold)]);
    }
}

//! La table de poker : les cartes, les jetons et mes actions.

use super::games::{Seats, act_name};
use super::i18n::tr;
use super::premove::{self, Premove, Wish};
use super::theme;
use super::{App, blaze, cash, emoji, form, fuse, lobby, motion, pace, parlor};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use form::Btn;
use parlor::{FELT, Spot, View};
use std::f32::consts::PI;
use zogmate_proto::games::{
    Act, HIDDEN, MAX_POKER, Move, PokerView, RANKS, ROOMS, Rebuy, Status, Table,
};

/// Ce qui porte un texte dans la salle.
const PLATE: Color32 = Color32::from_rgb(0x17, 0x10, 0x12);
/// Du milieu d'une flamme à son pied, en rayons.
pub(super) const FOOT: f32 = 0.98;
/// Combien les cartes posées se relèvent vers nous.
const TILT: f32 = 0.22;
/// Millisecondes au début de mon tour pendant lesquelles un clic ne compte pas.
const EARLY: u32 = 300;

/// Un nombre avec ses séparateurs.
pub fn amount(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// Un nombre dans une pastille sombre, centré ici.
fn pill(p: &egui::Painter, center: Pos2, n: u32, size: f32) {
    let text = p.layout_no_wrap(amount(n), theme::bold_font(size), Color32::WHITE);
    let rect = Rect::from_center_size(center, text.size() + vec2(size, size * 0.3));
    let dark = PLATE.gamma_multiply(0.82);
    p.rect_filled(rect, rect.height() / 2.0, dark);
    p.galley(center - text.size() / 2.0, text, Color32::WHITE);
}

/// Où se posent les cinq cartes de la table.
fn tableau(view: &View) -> Rect {
    let [w, gap, y] = view.room.board;
    let (wide, high) = (w * 2.5 + gap * 2.0, w * parlor::HIGH);
    let (sin, cos) = TILT.sin_cos();
    let top = [-wide, y + high * cos / 2.0, FELT + high * sin];
    let low = [wide, y - high * cos / 2.0, FELT];
    Rect::from_two_pos(view.at(top), view.at(low))
}

/// Une somme à écrire par-dessus tous les jetons : où, combien, à quelle taille.
type Sum = (Pos2, u32, f32);

/// Des jetons sur le tapis ; rend leur somme. `board` : des cartes sont posées.
fn bet(p: &egui::Painter, view: &View, at: Pos2, n: u32, (big, board): (bool, bool)) -> Sum {
    let unit = view.unit([0.0, 0.0, FELT]);
    let k = if big { 1.15 } else { 1.0 };
    let r = (unit * 0.19).clamp(6.5, 17.0) * k;
    let size = (unit * 0.2).clamp(11.5, 17.0) * k;
    if !big {
        parlor::stacks(p, at, r, n);
        let mut to = at + vec2(0.0, r * 0.75 + size * 0.75);
        let text = p.layout_no_wrap(amount(n), theme::bold_font(size), Color32::WHITE);
        let tag = Rect::from_center_size(to, vec2(text.size().x + size, size * 1.55));
        if board && tag.intersects(tableau(view)) {
            // Dessous, il cacherait une carte : au-dessus des jetons.
            to.y = at.y - r * (0.8 + 0.245 * 4.0) - size * 0.8;
        }
        return (to, n, size);
    }
    // Le pot écrit sa somme à côté : dessous, il y a les cartes.
    let text = p.layout_no_wrap(amount(n), theme::bold_font(size), Color32::WHITE);
    let half = (text.size().x + size) / 2.0;
    parlor::stacks(p, at - vec2(half + 2.0, 0.0), r, n);
    let chips = parlor::wide(n) * r;
    (at + vec2(chips + 2.0, -r * 0.2), n, size)
}

/// Un joueur, une fois sa place trouvée à l'écran.
#[derive(Clone, Copy)]
struct Chair {
    /// Son numéro dans la partie, et sa place dans la salle.
    seat: usize,
    place: usize,
    flame: Pos2,
    r: f32,
}

impl Chair {
    /// Assis de l'autre côté : la table cache ses pieds.
    fn far(self) -> bool {
        (3..=5).contains(&self.place)
    }
}

impl App {
    pub(super) fn ui_poker(
        &mut self,
        ui: &mut egui::Ui,
        v: &PokerView,
        seats: &Seats,
        table: &Table,
    ) {
        let all = ui.available_rect_before_wrap();
        let me = seats.me.filter(|i| v.hands.get(*i).is_some());
        // La relance prend sa propre ligne quand tout ne tient pas sur une seule.
        let narrow = all.width() < 780.0;
        // Un cashgame se rejoint en cours de route.
        let joins = me.is_none()
            && !self.play.far
            && self.play.felt.house.is_cash()
            && seats.all.len() < MAX_POKER;
        // Un tournoi aussi, tant qu'on peut s'y recaver : le serveur le dit.
        let enters = me.is_none() && !self.play.far && self.play.felt.rebuy == Rebuy::Open;
        let tall = parlor::is_tall(all.size());
        let foot = match me {
            Some(_) if narrow => 128.0,
            Some(_) => 84.0,
            None if joins || enters => 84.0,
            None => 10.0,
        };
        let p = ui.painter().with_clip_rect(all);
        let (which, files) = (self.play.room, parlor::files(self.play.room));
        let room = parlor::room(which, tall);
        // Sous les images de la salle, le temps qu'elles arrivent.
        p.rect_filled(all, 0.0, room.dusk);
        // Mes cartes et mes boutons gardent le bas ; la salle passe dessous.
        let keep = if tall { foot * 0.75 } else { foot * 0.25 };
        let view = View::cover(all.with_max_y(all.bottom() - keep), room);
        let ctx = ui.ctx().clone();
        let scene = parlor::scene(&ctx, files.ground(tall));
        let time = pace::clock(ui.ctx());
        let calm = motion::calm();
        let t = if calm { 0.0 } else { time };
        // Le feu éclaire toute la pièce, et vacille.
        let flicker = 0.62 + 0.12 * (t * 9.1).sin() * (t * 3.3).sin() + 0.08 * (t * 5.7).sin();
        let warm = Color32::WHITE.gamma_multiply(flicker);
        if let Some(s) = &scene {
            view.ground(&p, &s.ground, Color32::WHITE);
            let hearth = view.room.fire;
            lobby::chimney(&p, view.at(hearth), view.unit(hearth), 0.62, t);
            view.ground(&p, &s.glow, warm);
            // Après le feu : son éclat ne connaît pas les gradins, et y dessinerait ce
            // qu'ils cachent.
            if let Some(wood) = parlor::ground(&ctx, files.stands(tall)) {
                view.stands(&p, &wood, parlor::bleachers(tall));
            }
            for (n, at) in view.room.lights.iter().enumerate() {
                let beat = 0.30 + 0.10 * (t * 2.3 + n as f32 * 1.7).sin();
                let size = Vec2::splat(view.unit(*at) * 0.55);
                lobby::halo(&p, view.at(*at), size, view.room.halo, beat);
            }
            if !calm {
                pace::animate(&ctx, pace::REST);
            }
        }

        let n = v.hands.len();
        let others = n - usize::from(me.is_some());
        let first = me.map_or(0, |i| i + 1);
        let chairs: Vec<Chair> = (parlor::seating(others).iter().zip(0..others))
            .map(|(place, k)| {
                let at = view.room.places[*place].seat;
                let r = (view.unit(at) * 0.72).clamp(17.0, 90.0);
                Chair {
                    seat: (first + k) % n,
                    place: *place,
                    flame: view.at(at) - vec2(0.0, r * FOOT),
                    r,
                }
            })
            .collect();
        // Les spectateurs, derrière tous les joueurs.
        let turn = v.turn.map(usize::from);
        let toward = turn.and_then(|t| chairs.iter().find(|c| c.seat == t));
        let looks = toward.map_or(view.felt(view.room.pot), |c| c.flame);
        self.ui_bleachers(ui, &p, &view, tall, table, seats, looks);
        for c in chairs.iter().filter(|c| c.far()) {
            self.ui_flame(&p, &view, &chairs, *c, v, seats);
        }
        if let Some(s) = &scene {
            view.table(&p, &s.ground, Color32::WHITE);
            view.table(&p, &s.glow, warm);
        }
        if let Some(burning) = self.fuse(table) {
            fuse::paint(&p, &view, burning, (!calm).then_some(time));
            pace::animate(&ctx, if calm { pace::REST } else { pace::LIVELY });
        }
        for c in chairs.iter().filter(|c| !c.far()) {
            self.ui_flame(&p, &view, &chairs, *c, v, seats);
        }
        // Du fond vers l'avant : ce qui est plus près passe devant.
        for c in &chairs {
            self.ui_hand(ui, &p, &view, *c, v);
        }
        let mut sums = vec![self.ui_board(ui, &p, &view, v)];
        for (i, place) in (chairs.iter().map(|c| (c.seat, c.place))).chain(me.map(|i| (i, 0))) {
            sums.push(self.ui_bet(ui, &p, &view, (i, place), v));
        }
        for (at, n, size) in sums.into_iter().flatten() {
            pill(&p, at, n, size);
        }
        let plates: Vec<Rect> = (chairs.iter())
            .map(|c| self.ui_plate(ui, &p, *c, v, seats))
            .collect();
        for (c, plate) in chairs.iter().zip(plates) {
            let up = plate.height() * 0.33;
            let at = if c.far() {
                plate.center_top() - vec2(0.0, up)
            } else if tall {
                // Le voisin du dessus est trop près : on l'écrit à côté.
                c.flame
            } else {
                c.flame - vec2(0.0, c.r * 1.5)
            };
            // Sans cacher le voisin d'en face.
            let within = match c.place {
                3 => all.with_max_x(plate.right()),
                5 => all.with_min_x(plate.left()),
                0..=2 if tall => all.with_max_x(c.flame.x - c.r * 1.1),
                6.. if tall => all.with_min_x(c.flame.x + c.r * 1.1),
                _ => all,
            };
            self.ui_said(&p, at, within, c.seat, v);
        }
        if let Some(i) = me {
            // Le bas s'assombrit sous mes boutons.
            let low = view.image.bottom().min(all.bottom());
            let rise = low.min(all.bottom() - foot) - 70.0;
            let full = low < all.bottom();
            let shade = all.with_min_y(rise).with_max_y(low);
            dusk(&p, shade, view.room.dusk, full);
            self.ui_mine(ui, &p, &view, (all, foot), i, v, seats);
            let low = all.with_min_y(all.bottom() - foot);
            ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
                self.ui_moves(ui, i, v, seats, table, narrow);
            });
        } else if joins {
            let center = pos2(all.center().x, all.bottom() - 42.0);
            let low = Rect::from_center_size(center, vec2(220.0, 48.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
                if Btn::main(tr("Prendre place")).wide().show(ui) {
                    self.act(Act::Join);
                    self.play.caving = true;
                }
            });
        } else if enters {
            let center = pos2(all.center().x, all.bottom() - 42.0);
            let size = vec2((all.width() - 28.0).min(320.0), 48.0);
            let low = Rect::from_center_size(center, size);
            ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
                self.ui_enter(ui, table.setup.stake());
            });
        }
    }

    fn ui_board(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        view: &View,
        v: &PokerView,
    ) -> Option<Sum> {
        let [w, gap, y] = view.room.board;
        for (n, c) in v.board.iter().enumerate().take(5) {
            // Elle arrive du paquet, puis se pose.
            let id = ui.id().with(("tableau", v.number, n));
            let k = motion::appears(ui.ctx(), id, 0.38).map_or(1.0, motion::glide);
            let best = v.over && v.best.contains(c);
            let lift = if best { 0.16 } else { 0.0 };
            let to = [(n as f32 - 2.0) * (w + gap), y, FELT + lift];
            let at = flight(view.room.deck, to, k);
            parlor::laid(p, view, at, (w, (1.0 - k) * 0.9, TILT), *c, best);
        }
        let pot = view.felt(view.room.pot);
        (v.pot > 0 && !v.over).then(|| bet(p, view, pot, v.pot, (true, true)))
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_flame(
        &self,
        p: &egui::Painter,
        view: &View,
        chairs: &[Chair],
        c: Chair,
        v: &PokerView,
        seats: &Seats,
    ) {
        // À côté : au-dessus, il y a son nom ou ce qu'il vient de jouer.
        seats.spot(p, c.seat, c.flame, c.r, true);
        let hand = &v.hands[c.seat];
        let out = matches!(hand.status, Status::Folded | Status::Out);
        if v.over && hand.won > 0 {
            let size = Vec2::splat(c.r * 3.2);
            lobby::halo(p, c.flame, size, theme::HEART, 0.55);
        }
        let Some((form, color, mood, level)) = seats.sitter(c.seat, out || hand.away) else {
            return;
        };
        // Il regarde celui qui joue, ou le tapis quand c'est son tour.
        let turn = v.turn.map(usize::from).filter(|t| *t != c.seat);
        let toward = turn.and_then(|t| chairs.iter().find(|o| o.seat == t));
        let who = lobby::Sitter {
            form: &form,
            color,
            mood,
            level,
            looks: toward.map_or(view.felt(view.room.pot), |o| o.flame),
            fire: view.at(view.room.fire),
            seed: c.seat as u32 * 977 + 13,
        };
        let foot = c.flame + vec2(0.0, c.r * FOOT) + self.play.tosses.jolt(seats, c.seat) * c.r;
        let solid = self.settings.solid();
        self.lobby.sit(p, &who, foot, c.r / 0.42, solid);
    }

    /// Ses deux cartes, devant lui sur le tapis.
    fn ui_hand(&self, ui: &egui::Ui, p: &egui::Painter, view: &View, c: Chair, v: &PokerView) {
        let hand = &v.hands[c.seat];
        let out = matches!(hand.status, Status::Folded | Status::Out);
        // Éliminé à l'instant : ses cartes restent le temps de voir pourquoi.
        if out && !(v.over && hand.status == Status::Out) {
            return;
        }
        let shown = hand.cards.first().is_some_and(|c| *c != HIDDEN);
        let [x, y] = view.room.places[c.place].cards;
        let base = view.room.board[0];
        let w = if shown { base * 0.94 } else { base * 0.66 };
        for (n, face) in hand.cards.iter().enumerate() {
            let side = n as f32 * 2.0 - 1.0;
            let id = ui.id().with(("main", v.number, c.seat, n));
            let k = motion::appears(ui.ctx(), id, 0.36).map_or(1.0, motion::glide);
            let best = v.over && hand.won > 0 && v.best.contains(face);
            let part = if shown { 0.42 } else { 0.30 };
            let to = [x + side * w * part, y, FELT + n as f32 * 0.02];
            let lean = -side * 0.09 + (1.0 - k) * 1.2;
            let at = flight(view.room.deck, to, k);
            let tilt = if shown { 0.4 } else { TILT };
            parlor::laid(p, view, at, (w, lean, tilt), *face, best);
        }
    }

    /// Sa mise, ou son gain, et le bouton du donneur.
    fn ui_bet(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        view: &View,
        (i, place): (usize, usize),
        v: &PokerView,
    ) -> Option<Sum> {
        let hand = &v.hands[i];
        let place = &view.room.places[place];
        if usize::from(v.button) == i {
            let r = (view.unit([0.0, 0.0, FELT]) * 0.18).clamp(7.0, 16.0);
            parlor::chip(p, view.felt(place.button), r, parlor::DEALER);
        }
        // Les jetons glissent du joueur vers le tapis, ou du pot vers le gagnant.
        let slide = |key: u32, from: Pos2, to: Pos2| {
            let id = ui.id().with(("jetons", v.number, v.board.len(), i, key));
            let k = motion::appears(ui.ctx(), id, 0.34).map_or(1.0, motion::glide);
            from.lerp(to, k)
        };
        let spot = view.felt(place.bet);
        if hand.won > 0 {
            // Le gain rejoint son joueur, puis laisse voir les cartes.
            let id = ui.id().with(("gain", v.number, i));
            let k = motion::appears(ui.ctx(), id, 0.9)?;
            let (from, to) = (view.felt(view.room.pot), view.felt(place.cards));
            let at = from.lerp(to, motion::glide(k));
            Some(bet(p, view, at, hand.won, (true, true)))
        } else if hand.bet > 0 && !v.over {
            let at = slide(hand.bet, view.felt(place.cards), spot);
            Some(bet(p, view, at, hand.bet, (false, !v.board.is_empty())))
        } else {
            None
        }
    }

    /// Son nom et ses jetons. Rend le cadre qui les porte.
    fn ui_plate(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        c: Chair,
        v: &PokerView,
        seats: &Seats,
    ) -> Rect {
        let hand = &v.hands[c.seat];
        let out = matches!(hand.status, Status::Folded | Status::Out);
        let turn = v.turn == Some(c.seat as u8);
        let size = (c.r * 0.38).clamp(11.5, 15.0);
        // En face, il est au-dessus de la flamme : la table est dessous.
        let up = if c.far() { -1.0 } else { 1.0 };
        let gap = if c.far() { 1.45 } else { 1.02 };
        let shape = vec2(size * 7.4, size * 2.9);
        let edge = p.clip_rect().shrink(4.0);
        let mut center = c.flame + vec2(0.0, up * (c.r * gap + shape.y / 2.0));
        let half = shape.x / 2.0;
        center.x = center.x.clamp(edge.left() + half, edge.right() - half);
        center.y = center.y.max(edge.top() + shape.y / 2.0 + size * 1.9);
        let plate = Rect::from_center_size(center, shape);
        let (fill, ink) = if turn {
            (theme::HEART, theme::INK)
        } else {
            (PLATE.gamma_multiply(0.9), Color32::WHITE)
        };
        let faded = |c: Color32| {
            if out && !turn {
                c.gamma_multiply(0.55)
            } else {
                c
            }
        };
        p.rect_filled(plate, size, fill);
        let name = seats.name(c.seat);
        let font = theme::bold_font(size);
        let room = plate.width() - size;
        let wide = emoji::fit(ui, &name, &font, ink, room).galley.size().x;
        let start = pos2(center.x - wide / 2.0, plate.top() + size * 0.92);
        emoji::paint_line(ui, start, &name, font, faded(ink), room);
        let chips = match hand.status {
            Status::Out => self.out(c.seat),
            _ if hand.away => tr("Absent").to_string(),
            Status::AllIn if hand.chips == 0 => tr("Tapis").to_string(),
            _ => amount(hand.chips),
        };
        let ink = if turn { theme::INK } else { theme::HEART };
        let below = pos2(center.x, plate.bottom() - size * 0.86);
        let font = theme::bold_font(size);
        let middle = egui::Align2::CENTER_CENTER;
        p.text(below, middle, chips, font, faded(ink));
        plate
    }

    /// Ce que quelqu'un vient de faire, ou de gagner.
    fn ui_said(&self, p: &egui::Painter, at: Pos2, within: Rect, i: usize, v: &PokerView) {
        let hand = &v.hands[i];
        let quiet = PLATE.gamma_multiply(0.85);
        let (text, fill, ink) = if hand.won > 0 {
            let rank = hand.rank.filter(|_| !v.best.is_empty());
            let rank = rank.and_then(|r| RANKS.get(usize::from(r)));
            let won = format!("+{}", amount(hand.won));
            let text = rank.map_or(won.clone(), |r| format!("{}  {won}", tr(r)));
            (text, theme::HEART, theme::INK)
        } else if v.over && hand.rank.is_some() && hand.status != Status::Folded {
            let rank = hand.rank.and_then(|r| RANKS.get(usize::from(r)));
            let text = rank.map_or("", |r| tr(r)).to_string();
            (text, quiet, Color32::WHITE)
        } else if let Some(last) = hand.last.filter(|_| hand.status != Status::Out && !v.over) {
            match last {
                Move::Raise(_) => (act_name(last), theme::ORANGE, theme::INK),
                _ => (act_name(last), quiet, Color32::WHITE),
            }
        } else {
            return;
        };
        let text = p.layout_no_wrap(text, theme::bold_font(12.5), ink);
        let size = text.size() + vec2(18.0, 8.0);
        let edge = p.clip_rect().shrink(4.0);
        let half = size.x / 2.0;
        let x = at.x.min(within.right() - half).max(within.left() + half);
        let x = x.clamp(edge.left() + half, edge.right() - half);
        let rect = Rect::from_center_size(pos2(x, at.y), size);
        p.rect_filled(rect, rect.height() / 2.0, fill);
        p.galley(rect.center() - text.size() / 2.0, text, ink);
    }

    /// Mes deux cartes, en main, devant la table.
    #[allow(clippy::too_many_arguments)]
    fn ui_mine(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        view: &View,
        (all, foot): (Rect, f32),
        i: usize,
        v: &PokerView,
        seats: &Seats,
    ) {
        let hand = &v.hands[i];
        let w = (all.height() * 0.118).clamp(58.0, 96.0);
        let high = w * parlor::HIGH;
        let center = pos2(all.center().x, all.bottom() - foot - high / 2.0 + 2.0);
        let gone = hand.status == Status::Folded || hand.status == Status::Out && !v.over;
        for (n, c) in hand.cards.iter().enumerate() {
            let side = n as f32 * 2.0 - 1.0;
            let id = ui.id().with(("main", v.number, i, n));
            let k = motion::appears(ui.ctx(), id, 0.4).map_or(1.0, motion::glide);
            let best = v.over && hand.won > 0 && v.best.contains(c);
            let drop = if gone { w * 0.2 } else { 0.0 };
            let to = center + vec2(side * w * 0.47, drop);
            let size = w * (0.5 + 0.5 * k);
            let from = view.at(view.room.deck);
            let lean = side * 0.07 + (1.0 - k);
            parlor::held(p, from.lerp(to, k), size, lean, *c, best);
        }
        if hand.status == Status::Folded && !hand.cards.is_empty() {
            let under = center + vec2(0.0, w * 0.2);
            let dark = Rect::from_center_size(under, vec2(w * 2.12, high * 1.08));
            p.rect_filled(dark, w * 0.16, view.room.dusk.gamma_multiply(0.66));
        }
        let narrow = all.width() < 640.0;
        let r = w * if narrow { 0.38 } else { 0.46 };
        let down = if narrow { high / 2.0 - r } else { high * 0.12 };
        let at = center + vec2(-w * 1.05 - r - 12.0, down);
        seats.spot(p, i, at, r, false);
        if v.over && hand.won > 0 {
            lobby::halo(p, at, Vec2::splat(r * 3.2), theme::HEART, 0.55);
        }
        if let Some((form, color, mood, level)) = seats.sitter(i, hand.away) {
            let who = lobby::Sitter {
                form: &form,
                color,
                mood,
                level,
                looks: view.felt(view.room.pot),
                fire: view.at(view.room.fire),
                seed: 5,
            };
            let foot = at + vec2(0.0, r * FOOT) + self.play.tosses.jolt(seats, i) * r;
            let solid = self.settings.solid();
            self.lobby.sit(p, &who, foot, r / 0.42, solid);
        }
        // Mes jetons, et ce que valent mes cartes.
        let down = match (narrow, hand.rank) {
            (false, _) => high * 0.02,
            (true, None) => high / 2.0 - 16.0,
            (true, Some(_)) => high / 2.0 - 38.0,
        };
        let from = center + vec2(w * 1.05 + 10.0, down);
        let text = match hand.status {
            Status::Out => self.out(i),
            Status::AllIn if hand.chips == 0 => tr("Tapis").to_string(),
            _ => amount(hand.chips),
        };
        let chips = p.layout_no_wrap(text, theme::title_font(20.0), Color32::WHITE);
        let rank = hand.rank.and_then(|r| RANKS.get(usize::from(r)));
        let font = theme::bold_font(14.0);
        let rank = rank.map(|r| p.layout_no_wrap(tr(r).to_string(), font, theme::HEART));
        let wide = (chips.size().x + 34.0).max(rank.as_ref().map_or(0.0, |r| r.size().x));
        let tall = if rank.is_some() { 56.0 } else { 34.0 };
        let back = Rect::from_min_size(from - vec2(0.0, 18.0), vec2(wide + 24.0, tall));
        p.rect_filled(back, 14.0, PLATE.gamma_multiply(0.82));
        parlor::chip(p, from + vec2(23.0, 0.0), 12.0, 0);
        let half = vec2(0.0, chips.size().y / 2.0);
        p.galley(from + vec2(41.0, 0.0) - half, chips, Color32::WHITE);
        if let Some(rank) = rank {
            let at = from + vec2(12.0, 24.0);
            p.galley(at - vec2(0.0, rank.size().y / 2.0), rank, theme::HEART);
        }
        if hand.won > 0 {
            self.ui_said(p, center - vec2(0.0, high * 0.5 + 18.0), all, i, v);
        }
    }

    /// Ce qu'on écrit à la place des jetons de quelqu'un qui n'en a plus.
    fn out(&self, i: usize) -> String {
        let felt = &self.play.felt;
        let coming = felt.coming.get(i).is_some_and(|n| *n > 0);
        match (coming, felt.house.is_cash()) {
            (true, _) => tr("Prochain coup"),
            // Sa mise arrive.
            _ if felt.entries.get(i) == Some(&0) && !felt.house.is_cash() => tr("Arrive"),
            (false, true) => tr("Sans jetons"),
            (false, false) => tr("Éliminé"),
        }
        .to_string()
    }

    /// Mes boutons, quand c'est à moi.
    fn ui_moves(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        v: &PokerView,
        seats: &Seats,
        table: &Table,
        narrow: bool,
    ) {
        let hand = &v.hands[i];
        let all = ui.max_rect().shrink2(vec2(14.0, 0.0));
        let middle = |ui: &egui::Ui, text: &str| {
            let font = FontId::proportional(15.5);
            let at = pos2(all.center().x, all.bottom() - 42.0);
            let align = egui::Align2::CENTER_CENTER;
            ui.painter().text(at, align, text, font, theme::ON_SCENE);
        };
        if v.turn != Some(i as u8) {
            // Une relance choisie ne sert qu'à ce tour, jamais au suivant.
            self.play.raise = Default::default();
        }
        let low = |height: f32| {
            all.with_min_y(all.bottom() - 14.0 - height)
                .with_max_y(all.bottom() - 14.0)
        };
        let row = egui::Layout::left_to_right(egui::Align::Center);
        let centered = |ui: &mut egui::Ui, width: f32, rect: Rect| {
            let width = width.min(rect.width());
            let rect = Rect::from_center_size(rect.center(), vec2(width, rect.height()));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(row));
            ui.spacing_mut().item_spacing.x = 8.0;
            ui
        };
        let coming = self.play.felt.coming.get(i).is_some_and(|n| *n > 0);
        let cash = self.play.felt.house.is_cash();
        if self.play.felt.may_show {
            let mut ui = centered(ui, 190.0, low(48.0));
            if Btn::main(tr("Montrer ma main")).show(&mut ui) {
                self.act(Act::Show);
            }
            return;
        }
        if self.play.felt.leaving {
            middle(ui, tr("Tu quittes la table à la fin du coup."));
            return;
        }
        if hand.status == Status::Out {
            if coming {
                middle(ui, tr("Tu joues au prochain coup."));
            } else if cash {
                let mut ui = centered(ui, 200.0, low(48.0));
                if Btn::main(tr("Prendre des jetons")).show(&mut ui) {
                    self.play.caving = true;
                }
            } else if self.play.felt.rebuy != Rebuy::No {
                let mut ui = centered(ui, 270.0, low(48.0));
                self.ui_rebuy(&mut ui, table.setup.stake());
            } else {
                middle(ui, tr("Tu es éliminé. Tu peux regarder la suite."));
            }
            return;
        }
        if self.play.felt.last_call {
            middle(ui, tr("On attend une dernière recave avant de finir."));
            return;
        }
        if hand.away {
            let mut ui = centered(ui, 170.0, low(48.0));
            if Btn::main(tr("Je suis de retour")).show(&mut ui) {
                self.act(Act::Play(Move::Check));
            }
            return;
        }
        let offers = premove::offers(v, i);
        if !offers.is_empty() {
            self.ui_premoves(ui, i, v, offers, low(44.0), narrow);
            return;
        }
        if v.turn != Some(i as u8) {
            match v.turn {
                Some(t) => {
                    let name = seats.name(usize::from(t));
                    middle(ui, &tf!("C'est à {} de jouer", name));
                }
                None if cash && v.over && hand.chips < self.play.felt.house.caves().0 => {
                    let mut ui = centered(ui, 200.0, low(48.0));
                    if Btn::plain(tr("Ajouter des jetons")).show(&mut ui) {
                        self.play.caving = true;
                    }
                }
                None if hand.status == Status::Folded => middle(ui, tr("Tu t'es couché.")),
                None => {}
            }
            return;
        }
        let mut play = None;
        // Mon tour vient de tomber sous un clic qui visait un choix d'avance.
        let early = self.play.age() < EARLY;
        if self.play.confirm {
            let text = tr("Parole est gratuite : te coucher quand même ?");
            let mut room = low(48.0);
            let painter = ui.painter();
            let font = FontId::proportional(15.5);
            let line = painter.layout_no_wrap(text.to_string(), font, theme::ON_SCENE);
            let mut wide = 420.0;
            if narrow {
                let at = pos2(all.center().x, room.top() - 20.0) - line.size() / 2.0;
                painter.galley(at, line, theme::ON_SCENE);
            } else {
                // La question à gauche, les boutons à droite, le tout centré.
                let whole = line.size().x + 16.0 + wide;
                room = Rect::from_center_size(room.center(), vec2(whole, 48.0));
                let at = room.left_center() - vec2(0.0, line.size().y / 2.0);
                room.min.x += line.size().x + 16.0;
                painter.galley(at, line, theme::ON_SCENE);
                wide = room.width();
            }
            let mut ui = centered(ui, wide, room);
            ui.spacing_mut().item_spacing.x = 6.0;
            let part = (ui.available_width() - 12.0) / 3.0;
            let mut press = |button: Btn| {
                let size = vec2(part, 48.0);
                ui.allocate_ui(size, |ui| button.wide().show(ui)).inner
            };
            if press(Btn::plain(tr("Me coucher"))) {
                play = Some(Move::Fold);
            }
            if press(Btn::main(tr("Parole"))) {
                play = Some(Move::Check);
            }
            if press(Btn::plain(tr("Autre choix"))) && !early {
                self.play.confirm = false;
            }
            if let Some(play) = play.filter(|_| !early) {
                self.act(Act::Play(play));
            }
            return;
        }
        let (min, max) = v.raise;
        let step = v.blinds.1.max(1);
        // Un nouveau tour repart de la plus petite relance.
        let key = (v.number, v.board.len(), v.call, min);
        if self.play.raise.0 != key {
            self.play.raise = (key, min);
        }
        let raise = &mut self.play.raise.1;
        *raise = (*raise).clamp(min, max.max(min));
        let can_raise = max > 0;
        let slider = |ui: &mut egui::Ui, raise: &mut u32, width: f32| {
            ui.spacing_mut().slider_width = width;
            ui.visuals_mut().widgets.inactive.bg_fill = Color32::from_rgb(0x5a, 0x4a, 0x45);
            let pick = egui::Slider::new(raise, min..=max)
                .show_value(false)
                .trailing_fill(true);
            if blaze::slider(ui, pick).changed() && *raise != max {
                *raise = (*raise / step * step).clamp(min, max);
            }
            // Le montant se lit et s'écrit ici : rien d'autre ne change de largeur.
            cash::number(ui, raise, min, max);
            for (label, to) in [
                (tr("Pot"), v.pot + v.call * 2 + hand.bet),
                (tr("Tapis"), max),
            ] {
                if form::pill(ui, label, *raise == to.clamp(min, max)) {
                    *raise = to.clamp(min, max);
                }
            }
        };
        let row_rect = low(48.0);
        let call = match v.call {
            0 => tr("Parole").to_string(),
            n if n >= hand.chips => tf!("Suivre à tapis : {}", amount(n)),
            n => tf!("Suivre {}", amount(n)),
        };
        let more = match (*raise == max, v.call == 0 && hand.bet == 0) {
            (true, _) => tr("Tapis").to_string(),
            (false, true) => tr("Miser").to_string(),
            (false, false) => tr("Relancer").to_string(),
        };
        let wide = match (can_raise, narrow) {
            (true, false) => 740.0,
            (true, true) => 420.0,
            (false, _) => 270.0,
        };
        if can_raise && narrow {
            // Trois boutons sur toute la largeur, la relance plus large.
            let mut ui = centered(ui, wide, row_rect);
            ui.spacing_mut().item_spacing.x = 6.0;
            let room = ui.available_width() - 12.0;
            let buttons = [
                (Btn::plain(tr("Se coucher")), 0.28, Move::Fold),
                (
                    Btn::main(&call),
                    0.32,
                    if v.call == 0 { Move::Check } else { Move::Call },
                ),
                (Btn::plain(&more), 0.40, Move::Raise(*raise)),
            ];
            for (button, part, does) in buttons {
                let size = vec2(room * part, 48.0);
                let pressed = ui.allocate_ui(size, |ui| button.wide().show(ui)).inner;
                if pressed {
                    play = Some(does);
                }
            }
        } else {
            let mut ui = centered(ui, wide, row_rect);
            if Btn::plain(tr("Se coucher")).show(&mut ui) {
                play = Some(Move::Fold);
            }
            if Btn::main(&call).show(&mut ui) {
                play = Some(if v.call == 0 { Move::Check } else { Move::Call });
            }
            if can_raise {
                if Btn::plain(&more).show(&mut ui) {
                    play = Some(Move::Raise(*raise));
                }
                slider(&mut ui, raise, 100.0);
            }
        }
        if can_raise && narrow {
            let above = row_rect.translate(vec2(0.0, -54.0));
            let mut ui = centered(ui, 420.0, above);
            let room = (ui.available_width() - 260.0).clamp(60.0, 170.0);
            slider(&mut ui, raise, room);
        }
        if let Some(play) = play.filter(|_| !early) {
            self.act(Act::Play(play));
        }
    }

    /// Mon coup choisi d'avance, à cocher pendant que les autres jouent.
    fn ui_premoves(
        &mut self,
        ui: &mut egui::Ui,
        me: usize,
        v: &PokerView,
        offers: &[Wish],
        low: Rect,
        narrow: bool,
    ) {
        let hand = &v.hands[me];
        let label = |wish: Wish| match (wish, premove::owed(v, me)) {
            (Wish::Fold, _) => tr("Se coucher").to_string(),
            (Wish::Follow, 0) => tr("Parole").to_string(),
            (Wish::Follow, n) if n >= hand.chips => tf!("Suivre à tapis : {}", amount(n)),
            (Wish::Follow, n) => tf!("Suivre {}", amount(n)),
            (Wish::Any, _) => tr("Suivre toute mise").to_string(),
            (Wish::Raise, 0) if v.hands.iter().all(|h| h.bet == 0) => tr("Mise min").to_string(),
            (Wish::Raise, _) => tr("Relance min").to_string(),
        };
        let gap = 6.0;
        let ink = Color32::WHITE;
        let lines: Vec<_> = (offers.iter())
            .map(|w| {
                let font = theme::bold_font(14.5);
                (*w, ui.painter().layout_no_wrap(label(*w), font, ink))
            })
            .collect();
        // Sur une ligne, ou deux par deux quand c'est étroit.
        let columns = if narrow { 2 } else { lines.len() };
        let rows = lines.len().div_ceil(columns);
        for (row, group) in lines.chunks(columns).enumerate() {
            let wide = |x: f32| match narrow {
                true => (low.width().min(420.0) - gap) / 2.0,
                false => x + 56.0,
            };
            let widths: Vec<f32> = group.iter().map(|(_, g)| wide(g.size().x)).collect();
            let whole = widths.iter().sum::<f32>() + gap * (group.len() - 1) as f32;
            let mut x = low.center().x - whole / 2.0;
            let y = low.top() - (low.height() + gap) * (rows - 1 - row) as f32;
            for ((wish, line), width) in group.iter().zip(widths) {
                let rect = Rect::from_min_size(pos2(x, y), vec2(width, low.height()));
                x += width + gap;
                let on = self.play.premove.is_some_and(|w| w.wish == *wish);
                let id = ui.id().with(("choix d'avance", *wish as u8));
                let r = ui.interact(rect, id, egui::Sense::click());
                r.widget_info(|| {
                    let kind = egui::WidgetType::Checkbox;
                    egui::WidgetInfo::selected(kind, true, on, line.text())
                });
                let hot = r.hovered() || r.has_focus();
                let p = ui.painter();
                let edge = if on || hot {
                    theme::HEART
                } else {
                    theme::ON_SCENE
                };
                let edge = if on { edge } else { edge.gamma_multiply(0.6) };
                let around = egui::StrokeKind::Inside;
                p.rect_filled(rect, 14.0, PLATE.gamma_multiply(0.9));
                p.rect_stroke(rect, 14.0, Stroke::new(1.5_f32, edge), around);
                // La case, cochée ou non : ce n'est pas encore un coup joué.
                let tick = pos2(rect.left() + 24.0, rect.center().y);
                let tick = Rect::from_center_size(tick, Vec2::splat(18.0));
                if on {
                    p.rect_filled(tick, 5.0, theme::HEART);
                    let at = |x: f32, y: f32| tick.center() + vec2(x, y);
                    let check = vec![at(-4.5, 0.0), at(-1.5, 3.5), at(4.5, -3.5)];
                    p.add(egui::Shape::line(check, Stroke::new(2.4_f32, PLATE)));
                } else {
                    p.rect_stroke(tick, 5.0, Stroke::new(1.5_f32, theme::ON_SCENE), around);
                }
                let at = pos2(tick.right() + 8.0, rect.center().y - line.size().y / 2.0);
                p.galley(at, line.clone(), ink);
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    // Le même une seconde fois : je change d'avis.
                    self.play.premove = (!on).then(|| Premove::new(*wish, v, me));
                }
            }
        }
    }
}

/// Une carte en vol, du paquet à sa place : elle passe au-dessus de la table.
fn flight(from: Spot, to: Spot, k: f32) -> Spot {
    let mut at = [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * k);
    at[2] += (k * PI).sin() * 0.8;
    at
}

/// Un voile qui s'épaissit vers le bas.
fn dusk(p: &egui::Painter, rect: Rect, color: Color32, full: bool) {
    let mut mesh = egui::Mesh::default();
    let low = color.gamma_multiply(if full { 1.0 } else { 0.86 });
    for (at, color) in [
        (rect.left_top(), Color32::TRANSPARENT),
        (rect.right_top(), Color32::TRANSPARENT),
        (rect.left_bottom(), low),
        (rect.right_bottom(), low),
    ] {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(2, 1, 3);
    p.add(mesh);
}

/// Les salles au choix, chacune en petit avec son nom. Rend celle qu'on vient de
/// choisir.
pub fn ui_rooms(ui: &mut egui::Ui, now: u8) -> Option<u8> {
    const GAP: f32 = 8.0;
    let mut picked = None;
    let pal = theme::pal();
    let all = ui.available_width() + GAP;
    let per = (all / 108.0).floor().clamp(2.0, f32::from(ROOMS));
    let size = vec2(all / per - GAP - 0.1, 96.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(GAP);
        for which in 0..ROOMS {
            let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
            let (name, on) = (parlor::room_name(which), which == now);
            r.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name)
            });
            let hot = r.hovered() || r.has_focus();
            let p = ui.painter();
            let view = rect.with_max_y(rect.bottom() - 26.0);
            p.rect_filled(view, 12.0, parlor::room(which, false).dusk);
            let tint = Color32::from_gray(if on || hot { 255 } else { 205 });
            parlor::cover(p, view, 12.0, parlor::files(which).small, tint);
            let (width, edge) = match (on, hot) {
                (true, _) => (3.0_f32, theme::firm()),
                (_, true) => (2.0, pal.dim),
                _ => (1.0, pal.line),
            };
            let inside = egui::StrokeKind::Inside;
            p.rect_stroke(view, 12.0, Stroke::new(width, edge), inside);
            let ink = if on { pal.strong } else { pal.text };
            let at = pos2(rect.center().x, rect.bottom() - 11.0);
            p.text(at, Align2::CENTER_CENTER, name, theme::bold_font(13.0), ink);
            if r.clicked() && !on {
                picked = Some(which);
            }
        }
    });
    picked
}

/// Sur la carte du jeu : la salle, trois figures en éventail et des jetons.
pub fn art(p: &egui::Painter, rect: Rect, room: u8) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    let u = rect.height() / 150.0;
    p.rect_filled(rect, 20.0, parlor::room(room, false).dusk);
    parlor::backdrop(p, rect, 20.0, parlor::files(room).small);
    let at = rect.center() + vec2(0.0, 14.0 * u);
    // Le roi de cœur, la dame de trèfle et l'as de pique.
    for (x, y, angle, c) in [
        (-50.0, 8.0, -0.22, 45),
        (50.0, 8.0, 0.22, 43),
        (0.0, -4.0, 0.0, 48),
    ] {
        parlor::held(p, at + vec2(x, y) * u, 68.0 * u, angle, c, false);
    }
    for (x, n) in [(-122.0, 1660), (122.0, 780)] {
        parlor::stacks(p, at + vec2(x, 34.0) * u, 13.0 * u, n);
    }
}

/// Le nom des blindes et le temps avant la suite.
pub fn blinds(v: &PokerView, raise_in: u32) -> String {
    let secs = raise_in / 1000;
    let time = format!("{}:{:02}", secs / 60, secs % 60);
    let (small, big) = v.blinds;
    if raise_in == 0 {
        tf!(
            "Blindes {} / {}, elles montent au prochain coup",
            small,
            big
        )
    } else {
        tf!("Blindes {} / {}, elles montent dans {}", small, big, time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_read_well() {
        assert_eq!(amount(950), "950");
        assert_eq!(amount(12_500), "12\u{202f}500");
    }
}

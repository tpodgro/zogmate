//! La table de poker : les cartes, les jetons et mes actions.

use super::games::{Seats, act_name};
use super::i18n::tr;
use super::theme;
use super::{App, blaze, emoji, form, look, motion};
use eframe::egui::{self, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use form::Btn;
use std::f32::consts::{PI, TAU};
use zogmate_proto::games::{Act, Card, HIDDEN, Move, PokerView, RANKS, Status};

/// Le tapis, son liseré et le bois autour.
pub const FELT: Color32 = Color32::from_rgb(0x1f, 0x5a, 0x49);
const FELT_LINE: Color32 = Color32::from_rgb(0x2f, 0x78, 0x63);
const WOOD: Color32 = Color32::from_rgb(0x6b, 0x42, 0x2c);
const WOOD_DARK: Color32 = Color32::from_rgb(0x44, 0x29, 0x1c);
const PAPER: Color32 = Color32::from_rgb(0xff, 0xfa, 0xf3);
const RED: Color32 = Color32::from_rgb(0xd9, 0x26, 0x3a);

/// En dessous de cette largeur de tapis, noms et mises se serrent.
const TIGHT: f32 = 420.0;

const HEIGHTS: [&str; 13] = [
    "2", "3", "4", "5", "6", "7", "8", "9", "10", "V", "D", "R", "A",
];
const HEIGHTS_EN: [&str; 13] = [
    "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A",
];

fn height(card: Card) -> &'static str {
    let names = if super::i18n::lang() == super::i18n::Lang::En {
        HEIGHTS_EN
    } else {
        HEIGHTS
    };
    names[usize::from(card / 4).min(12)]
}

fn turned(center: Pos2, angle: f32, x: f32, y: f32) -> Pos2 {
    let (sin, cos) = angle.sin_cos();
    center + vec2(x * cos - y * sin, x * sin + y * cos)
}

/// Pique, cœur, carreau ou trèfle, haut de `size`.
fn suit(p: &egui::Painter, center: Pos2, size: f32, angle: f32, suit: u8, ink: Color32) {
    let at = |x: f32, y: f32| turned(center, angle, x * size, y * size);
    let shape = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| at(*x, *y)).collect();
        p.add(Shape::convex_polygon(points, ink, Stroke::NONE));
    };
    let round = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * size, ink);
    };
    match suit {
        1 => {
            round(-0.235, -0.17, 0.27);
            round(0.235, -0.17, 0.27);
            shape(&[(-0.44, 0.0), (0.0, -0.19), (0.44, 0.0), (0.0, 0.5)]);
        }
        2 => shape(&[(0.0, -0.52), (0.39, 0.0), (0.0, 0.52), (-0.39, 0.0)]),
        0 => {
            round(-0.225, 0.1, 0.245);
            round(0.225, 0.1, 0.245);
            shape(&[(-0.42, -0.05), (0.0, -0.52), (0.42, -0.05), (0.0, 0.16)]);
            shape(&[(0.0, 0.05), (0.17, 0.5), (-0.17, 0.5)]);
        }
        _ => {
            round(0.0, -0.26, 0.235);
            round(-0.255, 0.1, 0.235);
            round(0.255, 0.1, 0.235);
            round(0.0, 0.0, 0.14);
            shape(&[(0.0, 0.0), (0.17, 0.5), (-0.17, 0.5)]);
        }
    }
}

/// Un rectangle arrondi, tourné.
fn slab(
    p: &egui::Painter,
    center: Pos2,
    size: Vec2,
    radius: f32,
    angle: f32,
    fill: Color32,
    line: Stroke,
) {
    let mut points = vec![];
    let (w, h) = (size.x / 2.0 - radius, size.y / 2.0 - radius);
    for (n, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)]
        .into_iter()
        .enumerate()
    {
        for step in 0..=5 {
            let a = (n as f32 + step as f32 / 5.0) * PI / 2.0;
            points.push(turned(
                center,
                angle,
                sx * w + radius * a.cos(),
                sy * h + radius * a.sin(),
            ));
        }
    }
    p.add(Shape::convex_polygon(points, fill, line));
}

/// Une carte large de `w`, à l'endroit ou de dos.
pub fn card(p: &egui::Painter, center: Pos2, w: f32, angle: f32, card: Card, lit: bool) {
    let size = vec2(w, w * 1.42);
    let radius = w * 0.15;
    let shade = Color32::from_black_alpha(60);
    slab(
        p,
        center + vec2(0.0, w * 0.05),
        size,
        radius,
        angle,
        shade,
        Stroke::NONE,
    );
    if lit {
        let more = size + Vec2::splat(6.0);
        slab(
            p,
            center,
            more,
            radius + 3.0,
            angle,
            theme::HEART,
            Stroke::NONE,
        );
    }
    if card == HIDDEN {
        slab(p, center, size, radius, angle, PAPER, Stroke::NONE);
        let inner = size - Vec2::splat(w * 0.14);
        slab(
            p,
            center,
            inner,
            radius * 0.7,
            angle,
            theme::ORANGE,
            Stroke::NONE,
        );
        blaze::flame(
            p,
            center + vec2(0.0, w * 0.08),
            w * 0.2,
            1.0,
            0.0,
            theme::HEART,
        );
        return;
    }
    slab(p, center, size, radius, angle, PAPER, Stroke::NONE);
    let color = card % 4;
    let ink = if matches!(color, 1 | 2) {
        RED
    } else {
        theme::INK
    };
    let font = theme::title_font(w * 0.44);
    let text = p.layout_no_wrap(height(card).to_string(), font, ink);
    // En haut à gauche, la valeur ; le signe occupe le bas.
    let half = text.size() / 2.0;
    let spot = turned(
        center,
        angle,
        -w * 0.5 + w * 0.09 + half.x.max(w * 0.17),
        -w * 0.42,
    );
    let corner = turned(spot, angle, -half.x, -half.y);
    p.add(egui::epaint::TextShape::new(corner, text, ink).with_angle(angle));
    let at = turned(center, angle, w * 0.12, w * 0.24);
    suit(p, at, w * 0.6, angle, color, ink);
}

/// Un jeton de poker, vu de dessus.
pub fn chip(p: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    p.circle_filled(
        center + vec2(0.0, r * 0.14),
        r,
        Color32::from_black_alpha(70),
    );
    p.circle_filled(center, r, color);
    for n in 0..6 {
        let a = n as f32 / 6.0 * TAU;
        let to = |k: f32| center + vec2(a.cos(), a.sin()) * r * k;
        p.line_segment([to(0.7), to(0.98)], Stroke::new(r * 0.26, PAPER));
    }
    p.circle_stroke(center, r * 0.6, Stroke::new((r * 0.1).max(1.0), PAPER));
}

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

/// Des jetons et leur nombre, centrés ici.
fn stack(p: &egui::Painter, center: Pos2, n: u32, big: bool) {
    let (size, r) = if big { (18.0, 10.0) } else { (13.5, 7.5) };
    let text = p.layout_no_wrap(amount(n), theme::bold_font(size), Color32::WHITE);
    let width = text.size().x + r * 2.0 + 20.0;
    let rect = Rect::from_center_size(center, vec2(width, size + 11.0));
    p.rect_filled(rect, rect.height() / 2.0, Color32::from_black_alpha(110));
    chip(p, pos2(rect.left() + r + 5.0, center.y), r, theme::ORANGE);
    let at = pos2(
        rect.right() - text.size().x - 10.0,
        center.y - text.size().y / 2.0,
    );
    p.galley(at, text, Color32::WHITE);
}

/// Autour de la flamme de qui joue : le temps qui lui reste.
fn countdown(p: &egui::Painter, center: Pos2, r: f32, k: f32) {
    p.circle_stroke(
        center,
        r,
        Stroke::new(4.0_f32, Color32::from_black_alpha(90)),
    );
    let ink = if k < 0.25 {
        theme::DANGER
    } else {
        theme::HEART
    };
    super::games::arc(p, center, r, k, Stroke::new(4.0_f32, ink));
}

impl App {
    pub(super) fn ui_poker(&mut self, ui: &mut egui::Ui, v: &PokerView, seats: &Seats) {
        let all = ui.available_rect_before_wrap();
        let me = seats.me.filter(|i| v.hands.get(*i).is_some());
        let narrow = all.width() < 640.0;
        let foot = match me {
            Some(_) if narrow => 128.0,
            Some(_) => 84.0,
            None => 16.0,
        };
        let p = ui.painter().with_clip_rect(all);
        p.rect_filled(all, 0.0, theme::SCENE);
        // Les joueurs débordent du tapis : il leur faut de la place autour.
        let hand = if me.is_some() { 70.0 } else { 46.0 };
        let room = Rect::from_min_max(
            all.min + vec2(if narrow { 52.0 } else { 84.0 }, 66.0),
            all.max - vec2(if narrow { 52.0 } else { 84.0 }, foot + hand),
        );
        let high = room.height().clamp(150.0, 440.0);
        let size = vec2(room.width().min(high * 2.3).max(200.0), high);
        let table = Rect::from_center_size(room.center(), size);
        let round = high / 2.0;
        p.rect_filled(
            table.expand(17.0).translate(vec2(0.0, 7.0)),
            round + 17.0,
            Color32::from_black_alpha(80),
        );
        p.rect_filled(table.expand(17.0), round + 17.0, WOOD_DARK);
        p.rect_filled(
            table.expand(15.0).translate(vec2(0.0, -2.0)),
            round + 15.0,
            WOOD,
        );
        p.rect_filled(table, round, FELT);
        let line = Stroke::new(2.0_f32, FELT_LINE);
        let inner = table.shrink(high * 0.09);
        p.rect_stroke(inner, inner.height() / 2.0, line, egui::StrokeKind::Inside);
        self.ui_board(ui, &p, table, v);

        let n = v.hands.len();
        let first = me.unwrap_or(0);
        let left = self.play.left();
        for k in 0..n {
            let i = (first + k) % n;
            if Some(i) == me {
                continue;
            }
            let shift = if me.is_some() { 0.0 } else { 0.5 };
            let angle = PI / 2.0 + TAU * (k as f32 + shift) / n as f32;
            // Un rectangle arrondi écarte mieux les places qu'une ellipse.
            let soft = |v: f32| v.signum() * v.abs().powf(0.78);
            let half = table.size() / 2.0 + Vec2::splat(12.0);
            let at = table.center() + vec2(soft(angle.cos()) * half.x, soft(angle.sin()) * half.y);
            self.ui_seat(ui, &p, (at, table), i, v, seats, left);
        }
        if let Some(i) = me {
            self.ui_mine(ui, &p, table, i, v, seats, left);
            let low = all.with_min_y(all.bottom() - foot);
            ui.scope_builder(egui::UiBuilder::new().max_rect(low), |ui| {
                self.ui_moves(ui, i, v, seats, narrow);
            });
        }
    }

    fn ui_board(&self, ui: &egui::Ui, p: &egui::Painter, table: Rect, v: &PokerView) {
        let w = (table.width() * 0.105)
            .min(table.height() * 0.24)
            .clamp(30.0, 62.0);
        let gap = w * 0.16;
        let middle = table.center() + vec2(0.0, table.height() * 0.04);
        let spot = |n: usize| middle + vec2((n as f32 - 2.0) * (w + gap), 0.0);
        for n in 0..5 {
            let at = spot(n);
            let Some(c) = v.board.get(n) else {
                let empty = Rect::from_center_size(at, vec2(w, w * 1.42));
                let line = Stroke::new(1.5_f32, FELT_LINE);
                p.rect_stroke(empty, w * 0.15, line, egui::StrokeKind::Inside);
                continue;
            };
            // Elle arrive du paquet, puis se pose.
            let id = ui.id().with(("tableau", v.number, n));
            let k = motion::appears(ui.ctx(), id, 0.32).map_or(1.0, motion::glide);
            let best = v.over && v.best.contains(c);
            let lift = if best { -w * 0.14 } else { 0.0 };
            let from = table.center_top() - vec2(0.0, 10.0);
            card(
                p,
                from.lerp(at + vec2(0.0, lift), k),
                w,
                (1.0 - k) * 0.6,
                *c,
                best,
            );
        }
        if v.pot > 0 {
            // À l'étroit, il se glisse entre les cartes et le joueur du haut.
            let tight = table.width() < TIGHT;
            let up = if tight { 17.0 } else { 27.0 };
            stack(p, middle - vec2(0.0, w * 0.71 + up), v.pot, !tight);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_seat(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        (at, table): (Pos2, Rect),
        i: usize,
        v: &PokerView,
        seats: &Seats,
        left: f32,
    ) {
        let hand = &v.hands[i];
        let out = matches!(hand.status, Status::Folded | Status::Out);
        let r = 25.0;
        let turn = v.turn == Some(i as u8);
        // Ses cartes, derrière lui, du côté du tapis.
        let side = if at.x <= table.center().x + 1.0 {
            1.0
        } else {
            -1.0
        };
        let shown = hand.cards.first().is_some_and(|c| *c != HIDDEN);
        let w = if shown { 36.0 } else { 26.0 };
        // Éliminé à l'instant : ses cartes restent le temps de voir pourquoi.
        if !out || v.over && hand.status == Status::Out {
            for (n, c) in hand.cards.iter().enumerate() {
                let x = side * (r + 14.0 + n as f32 * w * 0.62);
                let id = ui.id().with(("main", v.number, i, n));
                let k = motion::appears(ui.ctx(), id, 0.30).map_or(1.0, motion::glide);
                let to = at + vec2(x, -8.0);
                let best = v.over && hand.won > 0 && v.best.contains(c);
                let lean = side * (n as f32 * 0.16 - 0.04);
                card(p, table.center().lerp(to, k), w, lean, *c, best);
            }
        }
        p.circle_filled(at, r + 5.0, theme::SCENE);
        if turn {
            countdown(p, at, r + 6.0, left);
        }
        seats.flame_as(ui, i, at, r, out || hand.away);
        // Son nom et ses jetons.
        let tight = table.width() < TIGHT;
        let wide = if tight { 86.0 } else { 104.0 };
        let plate = Rect::from_center_size(at + vec2(0.0, r + 20.0), vec2(wide, 38.0));
        let fill = if turn {
            theme::HEART
        } else {
            Color32::from_rgb(0x17, 0x13, 0x12)
        };
        let ink = if turn { theme::INK } else { Color32::WHITE };
        let faded = |c: Color32| {
            if out && !turn {
                c.gamma_multiply(0.55)
            } else {
                c
            }
        };
        p.rect_filled(plate, 13.0, fill);
        let name = seats.name(i);
        let font = theme::bold_font(13.0);
        let wide = emoji::fit(ui, &name, &font, ink, plate.width() - 14.0)
            .galley
            .size()
            .x;
        let start = pos2(plate.center().x - wide / 2.0, plate.top() + 11.5);
        emoji::paint_line(ui, start, &name, font, faded(ink), plate.width() - 14.0);
        let chips = match hand.status {
            Status::Out => tr("Éliminé").to_string(),
            _ if hand.away => tr("Absent").to_string(),
            Status::AllIn => tr("Tapis").to_string(),
            _ => amount(hand.chips),
        };
        let ink = if turn { theme::INK } else { theme::ON_SCENE };
        let below = plate.center_bottom() - vec2(0.0, 10.5);
        let font = FontId::proportional(13.0);
        p.text(below, egui::Align2::CENTER_CENTER, chips, font, faded(ink));
        self.ui_said(p, at - vec2(0.0, r + 15.0), i, v);
        let center = table.center();
        if hand.bet > 0 && !v.over {
            let to = if tight && at.y < center.y && (at.x - center.x).abs() < 60.0 {
                at + vec2(side * 76.0, 45.0)
            } else if tight && at.y < center.y {
                // Pas la place à côté du nom : la mise se range dessous.
                pos2(at.x + side * 16.0, plate.bottom() + 15.0)
            } else if tight {
                at + vec2(side * 58.0, 26.0)
            } else {
                at.lerp(center, 0.4) + vec2(0.0, 12.0)
            };
            stack(p, to, hand.bet, false);
        }
        if usize::from(v.button) == i {
            let to = if tight {
                at + vec2(-side * 25.0, -18.0)
            } else {
                at.lerp(center, 0.2) + vec2(-side * 24.0, 22.0)
            };
            button(p, to);
        }
    }

    /// Ce que quelqu'un vient de faire, ou de gagner.
    fn ui_said(&self, p: &egui::Painter, at: Pos2, i: usize, v: &PokerView) {
        let hand = &v.hands[i];
        let (text, fill, ink) = if hand.won > 0 {
            let rank = hand.rank.filter(|_| !v.best.is_empty());
            let rank = rank.and_then(|r| RANKS.get(usize::from(r)));
            let won = format!("+{}", amount(hand.won));
            let text = rank.map_or(won.clone(), |r| format!("{}  {won}", tr(r)));
            (text, theme::HEART, theme::INK)
        } else if v.over && hand.rank.is_some() && hand.status != Status::Folded {
            let rank = hand.rank.and_then(|r| RANKS.get(usize::from(r)));
            let text = rank.map_or("", |r| tr(r)).to_string();
            (text, Color32::from_black_alpha(150), Color32::WHITE)
        } else if let Some(last) = hand.last.filter(|_| hand.status != Status::Out && !v.over) {
            let fill = match last {
                Move::Raise(_) => theme::ORANGE,
                _ => Color32::from_black_alpha(150),
            };
            let ink = match last {
                Move::Raise(_) => theme::INK,
                _ => Color32::WHITE,
            };
            (act_name(last), fill, ink)
        } else {
            return;
        };
        let text = p.layout_no_wrap(text, theme::bold_font(12.5), ink);
        let rect = Rect::from_center_size(at, text.size() + vec2(18.0, 8.0));
        p.rect_filled(rect, rect.height() / 2.0, fill);
        p.galley(rect.center() - text.size() / 2.0, text, ink);
    }

    /// Mes deux cartes, en grand, au bord du tapis.
    #[allow(clippy::too_many_arguments)]
    fn ui_mine(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        table: Rect,
        i: usize,
        v: &PokerView,
        seats: &Seats,
        left: f32,
    ) {
        let hand = &v.hands[i];
        let w = 62.0;
        let center = table.center_bottom() + vec2(0.0, 12.0);
        let gone = hand.status == Status::Folded || hand.status == Status::Out && !v.over;
        for (n, c) in hand.cards.iter().enumerate() {
            let side = n as f32 * 2.0 - 1.0;
            let id = ui.id().with(("main", v.number, i, n));
            let k = motion::appears(ui.ctx(), id, 0.34).map_or(1.0, motion::glide);
            let best = v.over && hand.won > 0 && v.best.contains(c);
            let to = center + vec2(side * w * 0.44, if gone { 14.0 } else { 0.0 });
            card(p, table.center().lerp(to, k), w, side * 0.06, *c, best);
        }
        if hand.status == Status::Folded && !hand.cards.is_empty() {
            let dark = Rect::from_center_size(center + vec2(0.0, 14.0), vec2(w * 2.1, w * 1.62));
            p.rect_filled(dark, 12.0, theme::SCENE.gamma_multiply(0.62));
        }
        let at = center + vec2(-w - 46.0, 14.0);
        p.circle_filled(at, 31.0, theme::SCENE);
        if v.turn == Some(i as u8) {
            countdown(p, at, 32.0, left);
        }
        seats.flame_as(ui, i, at, 26.0, hand.away);
        // Mes jetons, et ce que valent mes cartes.
        let from = center + vec2(w + 18.0, -2.0);
        let line = egui::Align2::LEFT_CENTER;
        chip(p, from + vec2(9.0, 0.0), 9.0, theme::ORANGE);
        let text = match hand.status {
            Status::Out => tr("Éliminé").to_string(),
            Status::AllIn => tr("Tapis").to_string(),
            _ => amount(hand.chips),
        };
        p.text(
            from + vec2(25.0, 0.0),
            line,
            text,
            theme::title_font(19.0),
            Color32::WHITE,
        );
        if let Some(rank) = hand.rank.and_then(|r| RANKS.get(usize::from(r))) {
            let font = theme::bold_font(14.0);
            p.text(from + vec2(0.0, 23.0), line, tr(rank), font, theme::HEART);
        }
        if hand.bet > 0 && !v.over {
            stack(p, center - vec2(0.0, w * 0.71 + 17.0), hand.bet, false);
        } else if hand.won > 0 {
            self.ui_said(p, center - vec2(0.0, w * 0.71 + 22.0), i, v);
        }
        if usize::from(v.button) == i {
            button(p, center + vec2(-w - 6.0, -22.0));
        }
    }

    /// Mes boutons, quand c'est à moi.
    fn ui_moves(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        v: &PokerView,
        seats: &Seats,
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
        if hand.status == Status::Out {
            middle(ui, tr("Tu es éliminé. Tu peux regarder la suite."));
            return;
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
        if hand.away {
            let mut ui = centered(ui, 170.0, low(48.0));
            if Btn::main(tr("Je suis de retour")).show(&mut ui) {
                self.act(Act::Play(Move::Check));
            }
            return;
        }
        if v.turn != Some(i as u8) {
            match v.turn {
                Some(t) => {
                    let name = seats.name(usize::from(t));
                    middle(ui, &tf!("C'est à {} de jouer", name));
                }
                None if hand.status == Status::Folded => middle(ui, tr("Tu t'es couché.")),
                None => {}
            }
            return;
        }
        let mut play = None;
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
            (false, true) => tf!("Miser {}", amount(*raise)),
            (false, false) => tf!("Relancer à {}", amount(*raise)),
        };
        let wide = match (can_raise, narrow) {
            (true, false) => 640.0,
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
            let mut ui = centered(ui, 380.0, above);
            slider(&mut ui, raise, 190.0);
        }
        if let Some(play) = play {
            self.act(Act::Play(play));
        }
    }
}

/// Le bouton du donneur.
fn button(p: &egui::Painter, at: Pos2) {
    p.circle_filled(at + vec2(0.0, 1.5), 10.0, Color32::from_black_alpha(80));
    p.circle_filled(at, 10.0, PAPER);
    let font = theme::title_font(12.0);
    p.text(at, egui::Align2::CENTER_CENTER, "D", font, theme::INK);
}

/// Sur la carte du jeu : trois cartes en éventail et quelques jetons.
pub fn art(p: &egui::Painter, rect: Rect) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    p.rect_filled(rect, 20.0, FELT);
    let u = rect.height() / 150.0;
    let ring = Rect::from_center_size(
        rect.center() + vec2(0.0, 60.0 * u),
        vec2(rect.width() * 1.1, 230.0 * u),
    );
    p.rect_stroke(
        ring,
        115.0 * u,
        Stroke::new(2.0 * u, FELT_LINE),
        egui::StrokeKind::Inside,
    );
    let at = rect.center() + vec2(0.0, 10.0 * u);
    for (x, y, angle, c) in [
        (-44.0, 6.0, -0.24, 48),
        (0.0, -4.0, 0.0, 49),
        (44.0, 6.0, 0.24, 47),
    ] {
        card(p, at + vec2(x, y) * u, 58.0 * u, angle, c, false);
    }
    for (x, y, ink) in [
        (-104.0, 34.0, theme::ORANGE),
        (-88.0, 46.0, look::rgb(0xf2b84b)),
        (102.0, 38.0, look::rgb(0x7cc4ff)),
    ] {
        chip(p, at + vec2(x, y) * u, 13.0 * u, ink);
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
    fn cards_and_amounts_read_well() {
        assert_eq!((height(0), height(33)), ("2", "10"));
        assert_eq!(height(51), "A");
        assert_eq!(amount(950), "950");
        assert_eq!(amount(12_500), "12\u{202f}500");
    }
}

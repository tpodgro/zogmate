//! Les spectateurs d'une partie : ceux qui la regardent sans jouer, de son
//! canal ou d'un autre, s'assoient dans une tribune à part. Elle a sa section dans la salle d'attente,
//! puis une bande sous le jeu. Au poker, ils sont aussi dans la salle, sur des gradins.

use super::form::Btn;
use super::games::Seats;
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, emoji, icons, lobby, look, motion, parlor, poker};
use eframe::egui::{self, Pos2, Rect, Stroke, pos2, vec2};
use zogmate_client::styles;
use zogmate_proto::games::{Act, Kind, Table};
use zogmate_proto::{ClientId, ClientInfo};

/// Hauteur de la bande sous le jeu.
const BAND: f32 = 48.0;
/// Les places que toutes les salles ont sur leurs gradins.
pub const BENCH: usize = 12;
/// Une place de la tribune.
const PLACE: egui::Vec2 = vec2(84.0, 82.0);

/// Ce que je peux faire ici : m'asseoir, me lever, ou rien (je joue).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mine {
    Sit,
    Rise,
    Nothing,
}

/// Donne sa place à chacun sur les gradins. Qui était assis ne bouge pas ; les autres
/// prennent la première place libre, et ceux du fond en trop avancent dès qu'il y en a une.
pub fn settle(bench: &mut Vec<Option<ClientId>>, all: &[ClientId]) {
    bench.truncate(BENCH);
    for place in bench.iter_mut() {
        *place = place.filter(|id| all.contains(id));
    }
    for id in all {
        if bench.contains(&Some(*id)) {
            continue;
        }
        match bench.iter_mut().find(|place| place.is_none()) {
            Some(free) => *free = Some(*id),
            None => bench.push(Some(*id)),
        }
    }
}

/// `known` : le serveur connaît les places des spectateurs (protocole 44, et 47 d'un
/// autre canal).
fn mine(known: bool, plays: bool, stands: &[ClientId], me: ClientId) -> Mine {
    if !known || plays {
        Mine::Nothing
    } else if stands.contains(&me) {
        Mine::Rise
    } else {
        Mine::Sit
    }
}

/// Combien de flammes tiennent dans la bande. S'il en manque, la dernière place
/// sert à dire combien.
fn fitting(all: usize, room: f32, step: f32) -> usize {
    let places = (room / step).floor().max(0.0) as usize;
    if all <= places {
        all
    } else {
        places.saturating_sub(1)
    }
}

impl App {
    /// Un serveur d'avant n'a pas de tribune.
    fn has_stands(&self, seats: &Seats) -> bool {
        seats.view.protocol >= if self.play.far { 47 } else { 44 }
    }

    fn my_stand(&self, t: &Table, seats: &Seats) -> Mine {
        let known = self.has_stands(seats);
        mine(known, t.me.is_some(), &self.play.stands, seats.view.me)
    }

    fn onlookers<'a>(&self, seats: &Seats<'a>) -> Vec<&'a ClientInfo> {
        let who = |id: &ClientId| seats.view.clients.get(id);
        self.play.stands.iter().filter_map(who).collect()
    }

    /// La tribune de la salle d'attente.
    pub(super) fn ui_stands(&self, ui: &mut egui::Ui, t: &Table, seats: &Seats) {
        let (all, mine) = (self.onlookers(seats), self.my_stand(t, seats));
        // Toujours là, même vide : la page ne saute pas quand quelqu'un s'assoit ou se lève.
        if !self.has_stands(seats) {
            return;
        }
        let p = pal();
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(theme::title(tf!("Spectateurs ({})", all.len())));
            if mine == Mine::Rise {
                let right = egui::Layout::right_to_left(egui::Align::Center);
                ui.with_layout(right, |ui| {
                    if Btn::plain(tr("Se lever")).small().show(ui) {
                        self.act(Act::Watch(false));
                    }
                });
            }
        });
        let shown = (all.len() + usize::from(mine == Mine::Sit)).max(1);
        let wide = ui.available_width();
        let per = ((wide - 20.0) / PLACE.x).floor().max(1.0) as usize;
        let rows = shown.div_ceil(per);
        let high = 14.0 + rows as f32 * PLACE.y;
        let (rect, _) = ui.allocate_exact_size(vec2(wide, high), egui::Sense::hover());
        ui.painter().rect_filled(rect, 16.0, p.panel);
        if all.is_empty() && mine != Mine::Sit {
            let (middle, font) = (egui::Align2::CENTER_CENTER, theme::bold_font(13.5));
            let text = tr("Personne n'est assis");
            ui.painter().text(rect.center(), middle, text, font, p.dim);
            return;
        }
        for row in 0..rows {
            // Le banc, derrière les flammes d'un même rang.
            let y = rect.top() + 7.0 + row as f32 * PLACE.y;
            let plank = Rect::from_min_max(
                pos2(rect.left() + 10.0, y + 44.0),
                pos2(rect.right() - 10.0, y + 54.0),
            );
            ui.painter().rect_filled(plank, 5.0, p.raised);
            for i in 0..per.min(shown - row * per) {
                let from = pos2(rect.left() + 10.0 + i as f32 * PLACE.x, y);
                let place = Rect::from_min_size(from, PLACE);
                match all.get(row * per + i) {
                    Some(c) => sitting(ui, c, seats, place),
                    None => self.ui_free_place(ui, place),
                }
            }
        }
    }

    /// La place libre, pour qui regarde encore debout.
    fn ui_free_place(&self, ui: &mut egui::Ui, place: Rect) {
        let p = pal();
        let r = ui.interact(place, ui.id().with("gradin-libre"), egui::Sense::click());
        let ink = if r.hovered() || r.has_focus() {
            p.strong
        } else {
            p.dim
        };
        let at = place.center_top() + vec2(0.0, 28.0);
        ui.painter().circle_filled(at, 19.0, p.panel);
        ui.painter()
            .circle_stroke(at, 19.0, Stroke::new(1.5_f32, ink));
        icons::paint(ui.painter(), icons::ADD, at, 20.0, ink);
        let low = pos2(place.center().x, place.top() + 67.0);
        let font = theme::bold_font(12.5);
        ui.painter()
            .text(low, egui::Align2::CENTER_CENTER, tr("S'asseoir"), font, ink);
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.on_hover_text(tr("S'asseoir avec les spectateurs"))
            .clicked()
        {
            self.act(Act::Watch(true));
        }
    }

    /// Les spectateurs dans la salle de poker, assis sur les gradins. `looks` : ce qu'ils
    /// regardent. Une place libre se prend d'un clic.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ui_bleachers(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        view: &parlor::View,
        tall: bool,
        t: &Table,
        seats: &Seats,
        looks: Pos2,
    ) {
        let (plan, mine) = (parlor::bleachers(tall), self.my_stand(t, seats));
        let mut places: Vec<_> = (0..).map_while(|n| Some((n, plan.seat(n)?))).collect();
        // On s'assoit toujours à la première place libre : c'est elle qui s'éclaire.
        let bench = &self.play.bench;
        let free = bench.iter().position(Option::is_none);
        let next = plan.seat(free.unwrap_or(bench.len()));
        // Le rang du fond d'abord : celui de devant passe par-dessus.
        places.sort_by(|a, b| b.1[1].total_cmp(&a.1[1]));
        for (n, at) in places {
            let (foot, r) = (view.at(at), view.unit(at) * parlor::GUEST);
            let id = bench.get(n).copied().flatten();
            let Some(c) = id.and_then(|id| seats.view.clients.get(&id)) else {
                if mine == Mine::Sit {
                    let next =
                        next.map_or((foot, r), |at| (view.at(at), view.unit(at) * parlor::GUEST));
                    self.ui_free_cushion(ui, p, cushion(foot, r), cushion(next.0, next.1), n);
                }
                continue;
            };
            let key = ui.id().with(("sur les gradins", c.id));
            let born = motion::appears(ui.ctx(), key, motion::AMPLE);
            let k = born.map_or(1.0, motion::bounce).max(0.05);
            let (form, color, mood, level) = seats.guest(c);
            let who = lobby::Sitter {
                form: &form,
                color,
                mood,
                level,
                looks,
                fire: view.at(view.room.fire),
                seed: c.id.wrapping_mul(977) + 13,
            };
            let solid = self.settings.shows_solid();
            self.lobby.sit(p, &who, foot, r * k / 0.42, solid);
            let body =
                Rect::from_center_size(foot - vec2(0.0, r * poker::FOOT), vec2(2.0, 2.2) * r);
            ui.interact(body, key, egui::Sense::hover())
                .on_hover_text(&c.nickname);
        }
    }

    /// Un coussin libre des gradins. Sous la souris, la place que j'aurai s'éclaire.
    fn ui_free_cushion(&self, ui: &egui::Ui, p: &egui::Painter, zone: Rect, next: Rect, n: usize) {
        let r = ui.interact(zone, ui.id().with(("coussin", n)), egui::Sense::click());
        if r.hovered() || r.has_focus() {
            let line = Stroke::new(2.0_f32, theme::HEART);
            p.add(egui::epaint::EllipseShape::stroke(
                next.center(),
                next.size() * vec2(0.5, 0.42),
                line,
            ));
        }
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.on_hover_text(tr("S'asseoir avec les spectateurs"))
            .clicked()
        {
            self.act(Act::Watch(true));
        }
    }

    /// La bande des spectateurs, sous le jeu. Toujours là, même vide : le jeu garde sa
    /// taille quand quelqu'un s'assoit ou se lève.
    pub(super) fn ui_stands_band(&self, ui: &mut egui::Ui, t: &Table, seats: &Seats) {
        if !self.has_stands(seats) {
            return;
        }
        let (all, mine) = (self.onlookers(seats), self.my_stand(t, seats));
        let p = pal();
        let kind: Kind = t.setup.kind();
        let fill = look::rgb(styles::of(kind).color("strip", p.dark));
        egui::TopBottomPanel::bottom("gradins")
            .exact_height(BAND)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(fill))
            .show_inside(ui, |ui| {
                let rect = ui.max_rect();
                let y = rect.center().y;
                let edge = Stroke::new(2.0_f32, p.edge.unwrap_or(p.line));
                ui.painter().hline(rect.x_range(), rect.top() + 1.0, edge);
                let mut end = rect.right() - 12.0;
                if mine != Mine::Nothing {
                    let line = egui::Layout::right_to_left(egui::Align::Center);
                    let bar = rect.shrink2(vec2(12.0, 4.0));
                    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(line));
                    let (label, tip) = match mine {
                        Mine::Sit => (tr("S'asseoir"), tr("S'asseoir avec les spectateurs")),
                        _ => (tr("Se lever"), tr("Quitter les spectateurs")),
                    };
                    let r = Btn::plain(label).small().ui(&mut row).on_hover_text(tip);
                    if r.clicked() {
                        self.act(Act::Watch(mine == Mine::Sit));
                    }
                    end = r.rect.left() - 10.0;
                }
                let at = pos2(rect.left() + 26.0, y);
                icons::paint(ui.painter(), icons::EYE, at, 20.0, p.dim);
                let mut x = rect.left() + 44.0;
                let left = egui::Align2::LEFT_CENTER;
                let text = if all.is_empty() {
                    tr("Personne n'est assis").to_string()
                } else {
                    tf!("Spectateurs ({})", all.len())
                };
                let clip = ui.painter().with_clip_rect(rect.with_max_x(end));
                let said = clip.text(pos2(x, y), left, text, theme::bold_font(13.5), p.dim);
                x = said.right() + 24.0;
                let step = 36.0;
                let shown = fitting(all.len(), end - x + step / 2.0, step);
                for c in &all[..shown] {
                    let at = pos2(x, y);
                    seats.onlooker(ui, c, at, 15.0);
                    let zone = Rect::from_center_size(at, vec2(step, BAND));
                    ui.interact(zone, ui.id().with(("gradin", c.id)), egui::Sense::hover())
                        .on_hover_text(&c.nickname);
                    x += step;
                }
                if shown < all.len() && end - x > 0.0 {
                    let more = format!("+{}", all.len() - shown);
                    let at = pos2(x - 12.0, y);
                    clip.text(at, left, more, theme::bold_font(13.5), p.strong);
                }
            });
    }
}

/// Le coussin sous un pied, sur les gradins.
fn cushion(foot: Pos2, r: f32) -> Rect {
    Rect::from_center_size(foot, vec2(2.1, 1.4) * r)
}

/// Quelqu'un assis sur le banc, et son nom dessous.
fn sitting(ui: &mut egui::Ui, c: &ClientInfo, seats: &Seats, place: Rect) {
    let p = pal();
    let id = ui.id().with(("gradin", c.id));
    let born = motion::appears(ui.ctx(), id, motion::AMPLE);
    let k = born.map_or(1.0, motion::bounce).max(0.05);
    let at = place.center_top() + vec2(0.0, 28.0);
    seats.onlooker(ui, c, at, 21.0 * k);
    let font = theme::bold_font(12.5);
    let room = place.width() - 8.0;
    let laid = emoji::fit(ui, &c.nickname, &font, p.strong, room);
    let from = pos2(
        place.center().x - laid.galley.size().x / 2.0,
        place.top() + 67.0,
    );
    emoji::paint_line(ui, from, &c.nickname, font, p.strong, room);
    ui.interact(place, id, egui::Sense::hover())
        .on_hover_text(&c.nickname);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_onlookers_may_sit() {
        assert_eq!(mine(true, false, &[1, 2], 3), Mine::Sit);
        assert_eq!(mine(true, false, &[1, 3], 3), Mine::Rise);
        assert_eq!(mine(true, true, &[1], 3), Mine::Nothing);
        // Un serveur d'avant n'a pas de tribune.
        assert_eq!(mine(false, false, &[], 3), Mine::Nothing);
    }

    #[test]
    fn everyone_keeps_their_place_on_the_bleachers() {
        let mut bench = vec![];
        settle(&mut bench, &[7, 8, 9]);
        assert_eq!(bench, [Some(7), Some(8), Some(9)]);
        settle(&mut bench, &[7, 9]);
        assert_eq!(bench, [Some(7), None, Some(9)]);
        settle(&mut bench, &[7, 9, 4, 5]);
        assert_eq!(bench, [Some(7), Some(4), Some(9), Some(5)]);
        // En trop, on attend au fond ; la première place libérée est pour lui.
        let many: Vec<ClientId> = (1..=BENCH as ClientId + 1).collect();
        settle(&mut bench, &many);
        assert_eq!(bench.len(), BENCH + 1);
        let late = bench[BENCH].unwrap();
        let rest: Vec<_> = many.into_iter().filter(|id| *id != 1).collect();
        settle(&mut bench, &rest);
        assert_eq!(bench.len(), BENCH);
        assert!(bench.contains(&Some(late)));
    }

    #[test]
    fn a_full_band_keeps_room_for_the_count() {
        assert_eq!(fitting(3, 120.0, 36.0), 3);
        assert_eq!(fitting(4, 120.0, 36.0), 2);
        assert_eq!(fitting(2, 0.0, 36.0), 0);
    }
}

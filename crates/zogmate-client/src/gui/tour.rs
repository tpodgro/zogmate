//! La visite guidée : une bulle montre chaque partie du lobby. Elle part seule
//! pour qui vient de créer son serveur, et se propose aux autres.

use super::form::Btn;
use super::i18n::tr;
use super::look::Face;
use super::theme::{self, pal};
use super::{App, Dialog, Page};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Vec2, vec2};

/// Ce que montre une étape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Spot {
    Scene,
    Voice,
    Channels,
    Someone,
    Share,
    Side,
    Server,
    Invite,
}

/// Retient où se trouve une partie de l'interface, à chaque image.
pub(super) fn mark(ctx: &egui::Context, spot: Spot, rect: Rect) {
    let now = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("visite", spot)), (now, rect)));
}

fn spot(ctx: &egui::Context, spot: Spot) -> Option<Rect> {
    let now = ctx.cumulative_pass_nr();
    let known = ctx.data(|d| d.get_temp::<(u64, Rect)>(egui::Id::new(("visite", spot))));
    known.filter(|(at, _)| at + 1 >= now).map(|(_, rect)| rect)
}

pub(super) struct Tour {
    step: usize,
    /// Chez soi : deux étapes de plus, son serveur et l'invitation.
    owner: bool,
    hole: Option<Rect>,
}

/// Les étapes d'un invité, puis les deux de celui qui a créé le serveur.
fn steps(owner: bool) -> Vec<(Spot, &'static str, &'static str)> {
    let mut all = vec![
        (
            Spot::Scene,
            tr("Le lobby"),
            tr("Chaque flamme est une personne. Quand elle s'anime, elle parle."),
        ),
        (
            Spot::Voice,
            tr("Ta voix"),
            tr("Coupe ton micro ou le son d'un clic. Ta flamme bouge quand on t'entend."),
        ),
        (
            Spot::Channels,
            tr("Les canaux"),
            tr(
                "Chaque canal est une pièce. Clique pour y entrer : on s'entend entre personnes \
                 du même canal.",
            ),
        ),
        (
            Spot::Someone,
            tr("Les autres"),
            tr("Clique sur quelqu'un pour régler son volume, lui chuchoter ou lui écrire."),
        ),
        (
            Spot::Share,
            tr("Ton écran"),
            tr("Montre un jeu ou tout ton écran. La bande s'installe devant pour regarder."),
        ),
        (
            Spot::Side,
            tr("Le tchat"),
            tr(
                "Messages, membres et infos du canal sont ici. Ferme-le, une pastille compte les \
                 nouveaux messages.",
            ),
        ),
    ];
    if owner {
        all.push((
            Spot::Server,
            tr("Ton serveur"),
            tr("Change son nom, son image, ses canaux et qui peut faire quoi."),
        ));
        all.push((
            Spot::Invite,
            tr("Fais venir du monde"),
            tr("Copie l'invitation et envoie-la. Tes amis n'ont qu'à la coller."),
        ));
    }
    all
}

/// Où poser la bulle : à côté de ce qu'elle montre, toujours dans la fenêtre.
fn beside(hole: Rect, size: Vec2, screen: Rect) -> Pos2 {
    let gap = 18.0;
    let room = screen.shrink(12.0);
    let y = (hole.center().y - size.y / 2.0)
        .clamp(room.top(), (room.bottom() - size.y).max(room.top()));
    let x = (hole.center().x - size.x / 2.0)
        .clamp(room.left(), (room.right() - size.x).max(room.left()));
    if hole.right() + gap + size.x <= room.right() {
        Pos2::new(hole.right() + gap, y)
    } else if hole.left() - gap - size.x >= room.left() {
        Pos2::new(hole.left() - gap - size.x, y)
    } else if hole.bottom() + gap + size.y <= room.bottom() {
        Pos2::new(x, hole.bottom() + gap)
    } else if hole.top() - gap - size.y >= room.top() {
        Pos2::new(x, hole.top() - gap - size.y)
    } else {
        // Ce qu'on montre remplit l'écran : la bulle se pose dedans, en bas.
        Pos2::new(
            x,
            (hole.bottom() - size.y - 24.0).clamp(room.top(), room.bottom()),
        )
    }
}

/// Le fond de la bulle et son encre : les mêmes dans tous les thèmes.
const PAPER: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf6);
const TEXT: Color32 = Color32::from_rgb(0x2d, 0x2e, 0x34);
const QUIET: Color32 = Color32::from_rgb(0x5d, 0x5f, 0x69);

impl App {
    pub(super) fn start_tour(&mut self) {
        let owner = (self.view.as_ref()).is_some_and(|v| self.hosted_running(&v.address).is_some());
        self.page = Page::Server;
        self.tour_seen();
        self.tour = Some(Tour {
            step: 0,
            owner,
            hole: None,
        });
    }

    /// Rien d'autre n'attend une réponse : la visite peut se montrer.
    fn tour_ready(&self) -> bool {
        self.view.is_some()
            && self.page == Page::Server
            && self.lobby_open()
            && !self.stage_open()
            && !self.settings_open
            && !self.connecting
            && !self.in_call()
            && self.welcome.is_none()
            && self.calibrate.is_none()
            && self.rules_due.is_none()
            && matches!(self.dialog, Dialog::None)
    }

    pub(super) fn ui_tour(&mut self, ctx: &egui::Context) {
        if !self.tour_ready() {
            if self.view.is_none() {
                self.tour = None;
            }
            return;
        }
        if self.tour.is_some() {
            self.tour_step(ctx);
        } else if !self
            .trial
            .as_ref()
            .map_or(self.settings.toured, |t| t.toured)
        {
            let ours =
                (self.view.as_ref()).is_some_and(|v| self.hosted_running(&v.address).is_some());
            if ours {
                self.start_tour();
            } else {
                self.tour_offer(ctx);
            }
        }
    }

    /// La petite carte qui propose la visite à un invité.
    fn tour_offer(&mut self, ctx: &egui::Context) {
        let Some(scene) = spot(ctx, Spot::Scene) else {
            return;
        };
        let p = pal();
        let (mut go, mut later) = (false, false);
        egui::Area::new(egui::Id::new("visite-offre"))
            .pivot(egui::Align2::RIGHT_BOTTOM)
            .fixed_pos(scene.right_bottom() - vec2(16.0, 16.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(theme::floating())
                    .corner_radius(22)
                    .inner_margin(18)
                    .shadow(theme::shadow())
                    .show(ui, |ui| {
                        ui.set_width(300.0);
                        ui.horizontal(|ui| {
                            let size = Vec2::splat(44.0);
                            let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            let me = Face {
                                key: &self.my_identity,
                                shape: self.settings.shape,
                                skin: &self.settings.skin,
                                ..Default::default()
                            };
                            let nick = self.settings.nickname.trim();
                            super::paint_avatar(ui, at.center(), 22.0, nick, me);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.label(theme::bold(tr("Envie de faire le tour ?"), 16.0));
                                let hint = RichText::new(tr("Une minute, six étapes."));
                                ui.label(hint.color(p.dim).size(14.0));
                            });
                        });
                        super::form::ending(ui, |ui| {
                            go = Btn::main(tr("Faire la visite")).small().show(ui);
                            later = Btn::quiet(tr("Plus tard")).small().show(ui);
                        });
                    });
            });
        if go {
            self.start_tour();
        } else if later {
            self.tour_seen();
        }
    }

    fn tour_step(&mut self, ctx: &egui::Context) {
        let calm = self.settings.calm;
        let Some(tour) = &mut self.tour else { return };
        let all = steps(tour.owner);
        let last = tour.step + 1 == all.len();
        let (what, title, text) = all[tour.step];
        let screen = ctx.screen_rect();
        // Seul dans le lobby, « Les autres » montre la scène.
        let goal = spot(ctx, what)
            .or_else(|| spot(ctx, Spot::Scene))
            .unwrap_or(screen);
        let goal = goal.expand(6.0).intersect(screen.shrink(4.0));
        let hole = tour.hole.get_or_insert(goal);
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let part = if calm { 1.0 } else { 1.0 - (-dt * 14.0).exp() };
        *hole = Rect::from_min_max(
            hole.min + (goal.min - hole.min) * part,
            hole.max + (goal.max - hole.max) * part,
        );
        if (hole.min - goal.min).length() + (hole.max - goal.max).length() > 0.5 {
            ctx.request_repaint();
        } else {
            *hole = goal;
        }
        let hole = *hole;

        // Le voile, percé : rien d'autre ne se clique pendant la visite.
        egui::Area::new(egui::Id::new("visite-voile"))
            .fixed_pos(screen.min)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.allocate_rect(screen, egui::Sense::click_and_drag());
                let paint = ui.painter();
                paint.add(veil(screen, hole, 18.0));
                let ring = egui::Stroke::new(3.0_f32, theme::ORANGE);
                paint.rect_stroke(hole, 18.0, ring, egui::StrokeKind::Outside);
            });

        let id = egui::Id::new("visite-bulle");
        let size = ctx
            .data(|d| d.get_temp::<Vec2>(id))
            .unwrap_or(vec2(376.0, 190.0));
        let (mut skip, mut next, mut back) = (false, false, false);
        let r = egui::Area::new(id)
            .fixed_pos(beside(hole, size, screen))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(PAPER)
                    .corner_radius(20)
                    .inner_margin(18)
                    .shadow(theme::shadow())
                    .show(ui, |ui| {
                        ui.set_width(340.0);
                        ui.spacing_mut().item_spacing.y = 7.0;
                        let line = egui::Layout::right_to_left(egui::Align::Center);
                        ui.allocate_ui_with_layout(vec2(340.0, 24.0), line, |ui| {
                            let count = tf!("{} sur {}", tour.step + 1, all.len());
                            ui.label(RichText::new(count).color(QUIET).size(13.0));
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(theme::bold(title, 18.0).color(theme::INK));
                                },
                            );
                        });
                        let text = RichText::new(text).size(15.0).color(TEXT);
                        ui.add(egui::Label::new(text).wrap());
                        ui.add_space(4.0);
                        dots(ui, tour.step, all.len());
                        ui.add_space(4.0);
                        ui.allocate_ui_with_layout(vec2(340.0, 40.0), line, |ui| {
                            let label = match (last, tour.owner) {
                                (false, _) => tr("Suivant"),
                                (true, true) => tr("Copier l'invitation"),
                                (true, false) => tr("Terminer"),
                            };
                            next = pill(ui, label, theme::ORANGE).clicked();
                            if tour.step > 0 {
                                let gray = Color32::from_rgb(0xe3, 0xe3, 0xe8);
                                back = pill(ui, tr("Précédent"), gray).clicked();
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    let text = if last { tr("Fermer") } else { tr("Passer") };
                                    let text = RichText::new(text).size(14.0).color(QUIET);
                                    skip = ui
                                        .add(egui::Button::new(text).frame(false))
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked();
                                },
                            );
                        });
                    });
            });
        let now = r.response.rect.size();
        if now != size {
            ctx.data_mut(|d| d.insert_temp(id, now));
            ctx.request_repaint();
        }
        ctx.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            skip |= i.consume_key(none, egui::Key::Escape);
            next |=
                i.consume_key(none, egui::Key::ArrowRight) || i.consume_key(none, egui::Key::Enter);
            back |= i.consume_key(none, egui::Key::ArrowLeft);
        });
        let owner = tour.owner;
        if back {
            tour.step = tour.step.saturating_sub(1);
        } else if next && !last {
            tour.step += 1;
        } else if skip || next {
            self.tour = None;
            if next && owner {
                self.copy_invitation(ctx);
            }
        }
    }
}

/// L'ombre autour du trou : quatre bandes, et ce que ses coins ronds laissent.
/// Aucune partie n'en recouvre une autre, sinon elle serait plus sombre.
fn veil(screen: Rect, hole: Rect, round: f32) -> egui::Mesh {
    let shade = Color32::from_black_alpha(150);
    let mut mesh = egui::Mesh::default();
    let (min, max) = (hole.min, hole.max);
    for part in [
        Rect::from_min_max(screen.min, Pos2::new(screen.right(), min.y)),
        Rect::from_min_max(Pos2::new(screen.left(), max.y), screen.max),
        Rect::from_min_max(Pos2::new(screen.left(), min.y), Pos2::new(min.x, max.y)),
        Rect::from_min_max(Pos2::new(max.x, min.y), Pos2::new(screen.right(), max.y)),
    ] {
        mesh.add_colored_rect(part, shade);
    }
    let round = round.min(hole.width() / 2.0).min(hole.height() / 2.0);
    for (corner, side) in [
        (hole.left_top(), vec2(1.0, 1.0)),
        (hole.right_top(), vec2(-1.0, 1.0)),
        (hole.left_bottom(), vec2(1.0, -1.0)),
        (hole.right_bottom(), vec2(-1.0, -1.0)),
    ] {
        let first = mesh.vertices.len() as u32;
        mesh.colored_vertex(corner, shade);
        for i in 0..=8 {
            let (sin, cos) = (i as f32 / 8.0 * std::f32::consts::FRAC_PI_2).sin_cos();
            let at = vec2(1.0 - sin, 1.0 - cos) * round;
            mesh.colored_vertex(corner + at * side, shade);
            if i > 0 {
                mesh.add_triangle(first, first + i, first + i + 1);
            }
        }
    }
    mesh
}

fn pill(ui: &mut egui::Ui, label: &str, fill: Color32) -> egui::Response {
    let text = theme::bold(label, 15.0).color(theme::INK);
    let b = egui::Button::new(text)
        .fill(fill)
        .stroke(egui::Stroke::NONE)
        .corner_radius(20)
        .min_size(vec2(0.0, 40.0));
    ui.spacing_mut().button_padding.x = 16.0;
    ui.add(b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Où on en est : une braise par étape, celles qui sont faites sont allumées.
fn dots(ui: &mut egui::Ui, step: usize, count: usize) {
    let size = vec2(count as f32 * 12.0 + 14.0, 8.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut x = rect.left();
    for i in 0..count {
        let width = if i == step { 22.0 } else { 8.0 };
        let dot = Rect::from_min_size(Pos2::new(x, rect.top()), vec2(width, 8.0));
        let off = Color32::from_rgb(0xc9, 0xc9, 0xd2);
        let fill = if i <= step { theme::ORANGE } else { off };
        ui.painter().rect_filled(dot, 4.0, fill);
        x += width + 4.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La bulle ne sort jamais de la fenêtre, où que soit ce qu'elle montre.
    #[test]
    fn the_bubble_stays_inside() {
        let size = vec2(376.0, 190.0);
        for (w, h) in [(720.0, 480.0), (1280.0, 800.0), (2560.0, 1080.0)] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            for x in 0..10 {
                for y in 0..10 {
                    for side in [30.0, 200.0, 900.0] {
                        let at = Pos2::new(w * x as f32 / 10.0, h * y as f32 / 10.0);
                        let hole = Rect::from_min_size(at, Vec2::splat(side)).intersect(screen);
                        let bubble = Rect::from_min_size(beside(hole, size, screen), size);
                        assert!(
                            screen.contains_rect(bubble),
                            "{hole:?} {bubble:?} {screen:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn owners_see_two_more() {
        assert_eq!((steps(false).len(), steps(true).len()), (6, 8));
    }
}

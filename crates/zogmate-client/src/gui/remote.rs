//! La télécommande des partages : chaque personne qui partage est une chaîne.
//! On passe de l'une à l'autre d'un clic, et on en met jusqu'à quatre côte à
//! côte. Le son suit celle qu'on a choisie, sauf si on veut toutes les entendre.

use super::i18n::tr;
use super::icons;
use super::stage::{CAMERA, Layout, tile_rects};
use super::theme::{self, pal};
use super::{App, motion};
use eframe::egui::{self, Color32};
use std::collections::HashSet;
use zogmate_client::session::Command;
use zogmate_proto::ClientId;

/// Autant d'images à la fois, au plus.
pub const MOST: usize = 4;

const CHIP: f32 = 30.0;
const GAP: f32 = 6.0;
/// Largeur de l'écran du lobby où plusieurs images se voient bien.
const ROOMY: f32 = 640.0;

/// Ce qu'on peut regarder : le partage d'une personne.
#[derive(Clone)]
pub struct Station {
    pub tile: ClientId,
    pub name: String,
}

/// Les images à l'écran quand on demande celle de `to` : à la place de celle
/// qu'on a choisie, ou à côté des autres tant qu'il y a de la place.
fn tuned(wall: &[ClientId], chosen: Option<ClientId>, to: ClientId, beside: bool) -> Vec<ClientId> {
    let mut wall = wall.to_vec();
    if wall.contains(&to) {
        return wall;
    }
    if wall.is_empty() || beside && wall.len() < MOST {
        wall.push(to);
        return wall;
    }
    let at = wall.iter().position(|id| Some(*id) == chosen);
    let last = wall.len() - 1;
    wall[at.unwrap_or(last)] = to;
    wall
}

/// Les images à l'écran quand on en veut `count` : les premières chaînes
/// libres complètent, et celle qu'on a choisie reste toujours.
fn divided(
    wall: &[ClientId],
    chosen: Option<ClientId>,
    all: &[ClientId],
    count: usize,
) -> Vec<ClientId> {
    let mut wall = wall.to_vec();
    while wall.len() > count {
        let extra = wall.iter().rposition(|id| Some(*id) != chosen);
        wall.remove(extra.unwrap_or(wall.len() - 1));
    }
    for id in all {
        if wall.len() < count && !wall.contains(id) {
            wall.push(*id);
        }
    }
    wall
}

/// La chaîne d'après (ou d'avant) celle qu'on a choisie, sans celles qui sont
/// déjà à l'écran.
fn neighbour(
    wall: &[ClientId],
    chosen: Option<ClientId>,
    all: &[ClientId],
    back: bool,
) -> Option<ClientId> {
    let n = all.len();
    let from = all.iter().position(|id| Some(*id) == chosen)?;
    (1..n)
        .map(|step| all[(from + if back { n - step } else { step }) % n])
        .find(|id| !wall.contains(id))
}

/// Ce qu'on a demandé à la télécommande.
enum Press {
    Tune(ClientId, bool),
    Step(bool),
    Divide(usize),
    Sounds,
    Whole,
}

impl App {
    /// Les chaînes, toujours dans le même ordre : celles de mon canal, puis
    /// celles des autres canaux, et celles qu'on montre à tous d'un canal que je
    /// ne vois pas.
    pub(super) fn stations(&self) -> Vec<Station> {
        let Some(v) = &self.view else {
            return Vec::new();
        };
        let mine = v.my_channel();
        let mut all: Vec<_> = v.clients.values().filter(|c| c.id != v.me).collect();
        all.sort_by_key(|c| (c.channel != mine, c.nickname.to_lowercase(), c.id));
        let seen = all
            .iter()
            .filter(|c| v.watching.contains(&c.id) || c.sharing && v.may_watch(c))
            .map(|c| c.id);
        let may = v.may(zogmate_proto::rights::WATCH);
        let unseen = v.unseen_shares().filter(|_| may).map(|s| s.sharer);
        seen.chain(unseen)
            .map(|id| Station {
                tile: id,
                name: self.tile_name(id),
            })
            .collect()
    }

    /// L'image choisie : la prochaine chaîne prend sa place.
    pub(super) fn chosen(&self) -> Option<ClientId> {
        let wall = self.shares();
        let chosen = self.stage.chosen.filter(|id| wall.contains(id));
        chosen.or(wall.first().copied())
    }

    /// Choisit une image à l'écran : on entend son son.
    pub(super) fn choose(&mut self, tile: ClientId) {
        // La webcam d'un partage n'a pas de son : c'est lui qu'on choisit.
        let tile = tile & !CAMERA;
        self.stage.chosen = Some(tile);
    }

    /// Regarde cette chaîne, à la place de celle qu'on a choisie ou à côté.
    pub(super) fn tune(&mut self, tile: ClientId, beside: bool) {
        self.stage.restore();
        self.raise_stage();
        // Un partage coupé ne revient plus par-dessus ce qu'on vient de choisir.
        self.stage.missed.clear();
        let wall = tuned(&self.shares(), self.chosen(), tile, beside);
        self.set_wall(&wall);
        self.choose(tile);
        self.follow_choice();
    }

    /// Un partage montré seul, ou en plein écran, laisse sa place à celui
    /// qu'on vient de choisir.
    fn follow_choice(&mut self) {
        if self.stage.solo.is_some() {
            self.stage.solo = self.chosen();
        }
        if self.stage.fullscreen.is_some() {
            self.stage.fullscreen = self.chosen();
        }
    }

    /// Met `count` chaînes à l'écran.
    pub(super) fn divide(&mut self, count: usize) {
        self.stage.restore();
        self.raise_stage();
        let all: Vec<ClientId> = self.stations().iter().map(|s| s.tile).collect();
        let wall = divided(&self.shares(), self.chosen(), &all, count);
        self.set_wall(&wall);
        self.stage.solo = None;
        // Plusieurs images en plein écran, ou une seule : on y reste.
        if self.stage.fullscreen.is_some() && wall.len() > 1 {
            self.stage.fullscreen = None;
            self.stage.whole = true;
        }
    }

    /// Passe à la chaîne d'après, ou d'avant.
    fn step(&mut self, back: bool) {
        let all: Vec<ClientId> = self.stations().iter().map(|s| s.tile).collect();
        if let Some(to) = neighbour(&self.shares(), self.chosen(), &all, back) {
            self.tune(to, false);
        }
    }

    /// Remplace ce qu'on regarde, chaque image gardant sa place.
    fn set_wall(&mut self, wall: &[ClientId]) {
        let old = self.shares();
        for id in wall.iter().filter(|id| !old.contains(id)) {
            if self.view.as_mut().is_some_and(|v| v.watching.insert(*id)) {
                self.cmd(Command::Watch(*id));
            }
        }
        for id in old.iter().filter(|id| !wall.contains(id)) {
            self.unwatch(*id);
        }
        // Les webcams restent à côté de leur partage.
        let mut order = Vec::new();
        for id in wall {
            order.push(*id);
            let camera = *id | CAMERA;
            if self.stage.order.contains(&camera) {
                order.push(camera);
            }
        }
        self.stage.order = order;
        // Trop petit pour plusieurs images, l'écran du lobby laisse sa place au
        // centre.
        if old.len() < 2 && wall.len() > 1 {
            self.stage.raised = !self.whole && self.stage.scene_width < ROOMY;
        }
    }

    /// Ce stream se tait, parce qu'on en écoute un autre.
    pub(super) fn hushed(&self, tile: ClientId) -> bool {
        !audible(&self.shares(), self.chosen(), self.stage.all_sounds).contains(&tile)
    }

    /// À chaque image : dit au son quels streams on entend.
    pub(super) fn remote_tick(&mut self) {
        let wall = self.shares();
        if wall.len() < 2 {
            self.stage.raised = false;
            // Tous les entendre ne vaut que pour ce multiplex.
            self.stage.all_sounds = false;
        }
        let heard = audible(&wall, self.chosen(), self.stage.all_sounds);
        if let Ok(mut h) = self.controls.heard_shares.lock()
            && *h != heard
        {
            *h = heard;
        }
    }

    /// Page suivante et page précédente changent de chaîne. En plein écran,
    /// les chiffres aussi, comme sur une télécommande.
    pub(super) fn remote_keys(&mut self, ctx: &egui::Context) {
        if self.shares().is_empty() || self.stage.reduced() {
            return;
        }
        if ctx.memory(|m| m.focused().is_some()) || ctx.wants_keyboard_input() {
            return;
        }
        const DIGITS: [egui::Key; 9] = [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ];
        // Ailleurs qu'en plein écran, un chiffre peut servir à autre chose.
        let stations = if self.stage.is_full() {
            self.stations()
        } else {
            Vec::new()
        };
        let press = ctx.input(|i| {
            if i.modifiers.any() {
                return None;
            }
            if i.key_pressed(egui::Key::PageDown) {
                return Some(Press::Step(false));
            }
            if i.key_pressed(egui::Key::PageUp) {
                return Some(Press::Step(true));
            }
            let digit = DIGITS.iter().position(|k| i.key_pressed(*k))?;
            stations.get(digit).map(|s| Press::Tune(s.tile, false))
        });
        if let Some(press) = press {
            self.pressed(ctx, press);
        }
    }

    fn pressed(&mut self, ctx: &egui::Context, press: Press) {
        match press {
            Press::Tune(tile, beside) => self.tune(tile, beside),
            Press::Step(back) => self.step(back),
            Press::Divide(count) => self.divide(count),
            Press::Sounds => {
                self.stage.all_sounds = !self.stage.all_sounds;
            }
            Press::Whole => {
                self.stage.whole = !self.stage.whole;
                self.stage.fullscreen = None;
                let full = self.stage.whole || self.whole;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
            }
        }
        ctx.request_repaint();
    }

    /// Faut-il une télécommande ? Pas pour une seule chaîne.
    pub(super) fn has_remote(&self) -> bool {
        self.stations().len() > 1
    }

    /// Au-dessus d'une image : centrée en haut de `screen`, à la hauteur `top`.
    pub(super) fn ui_remote_over(&mut self, ui: &mut egui::Ui, screen: egui::Rect, top: f32) {
        let stations = self.stations();
        let room = screen.width() - 24.0;
        if stations.len() < 2 || room < 180.0 {
            return;
        }
        let chips = strip_width(ui, &stations);
        let wide = (chips + self.tools_width(room) + 24.0).min(room);
        let at = egui::pos2(screen.center().x - wide / 2.0, top);
        let bar = egui::Rect::from_min_size(at, egui::vec2(wide, 42.0));
        if bar.bottom() > screen.bottom() - 60.0 {
            return;
        }
        ui.painter()
            .rect_filled(bar, 21.0, theme::INK.gamma_multiply(0.92));
        self.ui_remote(ui, bar.shrink2(egui::vec2(8.0, 6.0)), true);
    }

    /// Place des boutons à droite des chaînes. Trop étroit, il ne reste qu'elles.
    fn tools_width(&self, room: f32) -> f32 {
        if room < 380.0 {
            0.0
        } else {
            4.0 * 34.0 + 2.0 * 32.0 + 14.0
        }
    }

    /// La télécommande : les chaînes, combien à la fois, et le son.
    pub(super) fn ui_remote(&mut self, ui: &mut egui::Ui, bar: egui::Rect, over: bool) {
        let stations = self.stations();
        let wall = self.shares();
        let chosen = self.chosen().filter(|_| wall.len() > 1);
        let mut press = None;
        let now = self.chosen();
        let seen = ui.id().with("chaine-vue");
        let moved = ui.data_mut(|d| {
            let old = d.get_temp::<Option<ClientId>>(seen);
            d.insert_temp(seen, now);
            old != Some(now)
        });
        let ink = over.then_some(Color32::WHITE);
        let right = egui::Layout::right_to_left(egui::Align::Center);
        let builder = egui::UiBuilder::new().max_rect(bar).layout(right);
        // Posée à part : elle ne déplace pas ce qui l'entoure.
        let mut inside = ui.new_child(builder);
        {
            let ui = &mut inside;
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.tools_width(bar.width() + 16.0) > 0.0 {
                let (icon, tip) = if self.stage.whole {
                    (icons::FULLSCREEN_EXIT, tr("Quitter le plein écran (Échap)"))
                } else {
                    (icons::FULLSCREEN, tr("Toutes les images en plein écran"))
                };
                if icons::button_with(ui, icon, tip, CHIP, ink, false).clicked() {
                    press = Some(Press::Whole);
                }
                let all = self.stage.all_sounds;
                let (icon, tip) = if all {
                    (
                        icons::VOLUME,
                        tr(
                            "Tu entends tous les streams. Clique pour n'entendre que celui que tu choisis",
                        ),
                    )
                } else {
                    (
                        icons::HEADSET,
                        tr("Tu n'entends que le stream choisi. Clique pour les entendre tous"),
                    )
                };
                if icons::button_with(ui, icon, tip, CHIP, ink, all && !over).clicked() {
                    press = Some(Press::Sounds);
                }
                ui.add_space(6.0);
                for count in (1..=MOST).rev() {
                    let can = count <= stations.len();
                    let on = count == wall.len();
                    if split_button(ui, count, can, on, over).clicked() && can {
                        press = Some(Press::Divide(count));
                    }
                }
                ui.add_space(6.0);
            }
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.with_layout(left, |ui| {
                let pick = Pick {
                    wall: &wall,
                    now,
                    chosen,
                    moved,
                };
                press = strip(ui, &stations, &pick, over).or(press.take());
            });
        }
        if let Some(press) = press {
            let ctx = ui.ctx().clone();
            self.pressed(&ctx, press);
        }
    }
}

/// Ce qui est à l'écran, vu des chaînes.
struct Pick<'a> {
    wall: &'a [ClientId],
    /// L'image choisie, et la même s'il y en a plusieurs à l'écran.
    now: Option<ClientId>,
    chosen: Option<ClientId>,
    /// On vient de la choisir.
    moved: bool,
}

/// Largeur de toutes les chaînes à la suite.
fn strip_width(ui: &egui::Ui, stations: &[Station]) -> f32 {
    let chips = stations.iter().enumerate();
    let wide = chips.map(|(i, s)| chip_text(ui, i, s, Color32::WHITE).size().x + 24.0 + GAP);
    (wide.sum::<f32>() - GAP).max(0.0)
}

/// Les chaînes à la suite. Quand elles ne tiennent pas toutes, une flèche de
/// chaque côté fait défiler vers celles qu'on ne voit pas.
fn strip(ui: &mut egui::Ui, stations: &[Station], pick: &Pick, over: bool) -> Option<Press> {
    let mut press = None;
    let tight = strip_width(ui, stations) > ui.available_width() + 0.5;
    let slot = egui::vec2(CHIP, CHIP);
    // Sa place est gardée même sans flèche : rien ne bouge au bout de la rangée.
    let before = tight.then(|| ui.allocate_exact_size(slot, egui::Sense::hover()).0);
    let after = if tight { CHIP + 4.0 } else { 0.0 };
    let room = (ui.available_width() - after).max(0.0);
    let push = ui.id().with("chaines-defile");
    let turn = ui.data_mut(|d| d.remove_temp::<f32>(push));
    let area = egui::ScrollArea::horizontal()
        .id_salt("chaines")
        .max_width(room)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            if let Some(turn) = turn {
                ui.scroll_with_delta(egui::vec2(-turn, 0.0));
            }
            for (i, s) in stations.iter().enumerate() {
                let on = pick.wall.contains(&s.tile);
                let r = chip(ui, i, s, on, pick.chosen == Some(s.tile), over);
                // Celle qu'on vient de choisir se voit toujours.
                if pick.moved && pick.now == Some(s.tile) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    let beside = ui.input(|i| i.modifiers.command);
                    press = Some(Press::Tune(s.tile, beside));
                }
                let full = pick.wall.len() >= MOST;
                if !on && !full && !pick.wall.is_empty() {
                    r.context_menu(|ui| {
                        let text = tr("Regarder à côté");
                        if icons::item(ui, icons::ADD, text).clicked() {
                            press = Some(Press::Tune(s.tile, true));
                            ui.close();
                        }
                    });
                }
            }
        });
    let Some(before) = before else {
        return press;
    };
    let after = ui.allocate_exact_size(slot, egui::Sense::hover()).0;
    let seen = area.inner_rect.width();
    let (back, next) = hidden(area.state.offset.x, area.content_size.x, seen);
    let ink = over.then_some(Color32::WHITE);
    let page = (seen * 0.8).max(CHIP);
    let sides = [
        (
            back,
            before,
            icons::BACK,
            tr("Voir les streams précédents"),
            -page,
        ),
        (
            next,
            after,
            icons::NEXT,
            tr("Voir les streams suivants"),
            page,
        ),
    ];
    for (_, rect, icon, tip, by) in sides.into_iter().filter(|side| side.0) {
        let builder = egui::UiBuilder::new().id_salt(icon).max_rect(rect);
        let ui = &mut ui.new_child(builder);
        if icons::button_with(ui, icon, tip, CHIP, ink, false).clicked() {
            ui.data_mut(|d| d.insert_temp(push, by));
            ui.ctx().request_repaint();
        }
    }
    press
}

/// Reste-t-il des chaînes cachées avant, et après, ce qu'on voit ?
fn hidden(offset: f32, content: f32, seen: f32) -> (bool, bool) {
    (offset > 1.0, content - seen - offset > 1.0)
}

/// Le numéro et le nom d'une chaîne.
fn chip_text(
    ui: &egui::Ui,
    index: usize,
    station: &Station,
    ink: Color32,
) -> std::sync::Arc<egui::Galley> {
    let format = |font_id| egui::TextFormat {
        font_id,
        color: ink,
        valign: egui::Align::Center,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    let number = (index + 1).to_string();
    job.append(&number, 0.0, format(theme::bold_font(13.0)));
    let name = format(egui::FontId::proportional(13.5));
    job.append(&station.name, 7.0, name);
    job.wrap = egui::text::TextWrapping::truncate_at_width(150.0);
    ui.painter().layout_job(job)
}

fn chip(
    ui: &mut egui::Ui,
    index: usize,
    station: &Station,
    on: bool,
    chosen: bool,
    over: bool,
) -> egui::Response {
    let p = pal();
    let ink = match (on, over) {
        (true, _) => theme::INK,
        (false, true) => Color32::WHITE,
        (false, false) => p.strong,
    };
    let text = chip_text(ui, index, station, ink);
    let size = egui::vec2(text.size().x + 24.0, CHIP);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let hot = motion::hover(ui, &r);
    let rest = match (on, over) {
        (true, _) => theme::ORANGE,
        (false, true) => Color32::from_gray(52),
        (false, false) => p.raised,
    };
    let lit = if on { Color32::WHITE } else { p.accent };
    let fill = theme::mix(rest, lit, hot * 0.25);
    ui.painter().rect_filled(rect, CHIP / 2.0, fill);
    if chosen {
        let color = if over { Color32::WHITE } else { p.strong };
        let ring = egui::Stroke::new(2.0_f32, color);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(rect, CHIP / 2.0, ring, inside);
    }
    let at = rect.center() - text.size() / 2.0;
    ui.painter().galley(at, text, ink);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, &station.name));
    let tip = if on {
        tr("À l'écran : clique pour l'entendre")
    } else {
        tr("Clic : regarder ce stream. Ctrl + clic : l'ajouter à côté")
    };
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(format!("{}\n{tip}", station.name))
}

/// Combien d'images à la fois, dessiné comme l'écran qu'on aura.
fn split_button(
    ui: &mut egui::Ui,
    count: usize,
    can: bool,
    on: bool,
    over: bool,
) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(32.0, CHIP), egui::Sense::click());
    let label = match count {
        1 => tr("Un seul stream").to_string(),
        n => tf!("{} streams à la fois", n),
    };
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, can, on, &label));
    let base = if over { Color32::WHITE } else { p.strong };
    let hot = if can { motion::hover(ui, &r) } else { 0.0 };
    let ink = match (on, can) {
        (true, _) => theme::ORANGE,
        (_, true) => theme::mix(base.gamma_multiply(0.65), base, hot),
        (_, false) => base.gamma_multiply(0.22),
    };
    let area = egui::Rect::from_center_size(rect.center(), egui::vec2(24.0, 15.0));
    for r in tile_rects(Layout::Grid, area, &vec![1.0; count], 0.5, 2.0) {
        ui.painter().rect_filled(r, 2.0, ink);
    }
    let tip = if can {
        label
    } else {
        tf!("Il faut {} streams en direct", count)
    };
    r.on_hover_text(tip)
}

/// Les streams qu'on entend parmi ceux à l'écran : celui qu'on a choisi, ou
/// tous si on l'a demandé.
fn audible(wall: &[ClientId], chosen: Option<ClientId>, all: bool) -> HashSet<ClientId> {
    let heard = wall.iter().copied();
    heard.filter(|id| all || Some(*id) == chosen).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_channel_takes_the_chosen_place() {
        assert_eq!(tuned(&[], None, 5, false), [5]);
        assert_eq!(tuned(&[1], Some(1), 5, false), [5]);
        assert_eq!(tuned(&[1, 2, 3], Some(2), 5, false), [1, 5, 3]);
        // Déjà à l'écran : rien ne bouge.
        assert_eq!(tuned(&[1, 2], Some(1), 2, false), [1, 2]);
    }

    #[test]
    fn beside_the_others_until_the_wall_is_full() {
        assert_eq!(tuned(&[1], Some(1), 5, true), [1, 5]);
        assert_eq!(tuned(&[1, 2, 3, 4], Some(3), 5, true), [1, 2, 5, 4]);
    }

    #[test]
    fn dividing_keeps_the_chosen_one() {
        let all = [1, 2, 3, 4, 5];
        assert_eq!(divided(&[3], Some(3), &all, 4), [3, 1, 2, 4]);
        assert_eq!(divided(&[3, 1, 2, 4], Some(2), &all, 1), [2]);
        assert_eq!(divided(&[3, 1, 2, 4], Some(3), &all, 2), [3, 1]);
        // Pas assez de chaînes : on montre ce qu'il y a.
        assert_eq!(divided(&[1], Some(1), &[1, 2], 4), [1, 2]);
    }

    #[test]
    fn stepping_skips_what_is_on_screen() {
        let all = [1, 2, 3, 4];
        assert_eq!(neighbour(&[1], Some(1), &all, false), Some(2));
        assert_eq!(neighbour(&[1], Some(1), &all, true), Some(4));
        assert_eq!(neighbour(&[1, 2], Some(1), &all, false), Some(3));
        assert_eq!(neighbour(&all, Some(1), &all, false), None);
    }

    #[test]
    fn only_the_chosen_stream_is_heard() {
        assert_eq!(audible(&[1, 2, 3], Some(3), false), HashSet::from([3]));
        assert_eq!(audible(&[1, 2], Some(1), true), HashSet::from([1, 2]));
        assert!(audible(&[], None, false).is_empty());
    }

    /// Dessine la rangée dans `width`, avec un clic à `click`, et rend les
    /// flèches affichées (avant, après) et leur place.
    fn arrows(ctx: &egui::Context, count: u32, width: f32, click: Option<egui::Pos2>) -> Arrows {
        let stations: Vec<Station> = (1..=count)
            .map(|tile| Station {
                tile,
                name: format!("Personne {tile}"),
            })
            .collect();
        let pick = Pick {
            wall: &[],
            now: None,
            chosen: None,
            moved: false,
        };
        let mut events = Vec::new();
        if let Some(at) = click {
            events.push(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        let time = ctx.input(|i| i.time) + 0.1;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1600.0, 100.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let bar = egui::Rect::from_min_size(ui.min_rect().min, egui::vec2(width, CHIP));
                let layout = egui::Layout::left_to_right(egui::Align::Center);
                let builder = egui::UiBuilder::new().max_rect(bar).layout(layout);
                strip(&mut ui.new_child(builder), &stations, &pick, false);
            });
        });
        let find = |icon: &str| {
            out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == icon => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
        };
        (find(icons::BACK), find(icons::NEXT))
    }

    type Arrows = (Option<egui::Pos2>, Option<egui::Pos2>);

    #[test]
    fn arrows_only_when_streams_are_hidden() {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        let settle = |count, width| {
            for _ in 0..20 {
                arrows(&ctx, count, width, None);
            }
            arrows(&ctx, count, width, None)
        };
        // Tout se voit : aucune flèche.
        assert_eq!(settle(2, 600.0), (None, None));
        // Trop de chaînes : on ne peut aller que vers la suite.
        let (back, next) = settle(8, 300.0);
        assert!(back.is_none() && next.is_some());
        // Un clic fait défiler, et la flèche du retour apparaît.
        arrows(&ctx, 8, 300.0, next);
        assert!(settle(8, 300.0).0.is_some());
        // Au bout, il ne reste que le retour.
        for _ in 0..8 {
            arrows(&ctx, 8, 300.0, next);
            settle(8, 300.0);
        }
        let (back, next) = settle(8, 300.0);
        assert!(back.is_some() && next.is_none());
        // La fenêtre s'élargit : elles s'en vont.
        assert_eq!(settle(8, 1500.0), (None, None));
    }
}

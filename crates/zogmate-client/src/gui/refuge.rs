//! « Qui a soufflé ? » : la nuit au refuge, vue d'en haut, puis la réunion autour
//! du feu. Mêmes proportions que `refuge.js`. Les corvées sont dans `chores`.

use super::chores::{self, Doing, Task};
use super::form::{self, Btn};
use super::games::Seats;
use super::i18n::tr;
use super::{App, blaze, emoji, icons, lobby, look, motion, murmur, pace, parlor, theme};
use crate::flame::Mood;
use eframe::egui::{self, Align2, Color32, FontId, Key, Mesh, Pos2, Rect, Stroke, pos2, vec2};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use zogmate_client::sounds::Sound;
use zogmate_proto::games::{Act, Setup, Table};
use zogmate_proto::refuge::{
    BREATH, DIM_SIGHT, Ending, KEEN_SIGHT, NOTICE, Place, REACH, RefugeAct, RefugePhase,
    RefugeView, SIGHT, SPEED, Spot, Steps, Trick, Voices,
};
use zogmate_server::games::chart::{Chart, Point, chart, far, pack, unpack};

/// Un pas s'envoie au plus toutes les 90 ms.
const PACE: Duration = Duration::from_millis(90);
const DARK: Color32 = Color32::from_rgb(0x14, 0x0c, 0x13);
const PLATE: Color32 = Color32::from_rgba_premultiplied(0x15, 0x0e, 0x12, 0xe4);
const GREEN: Color32 = Color32::from_rgb(0x7e, 0xd0, 0x69);
/// Sous cette largeur, on serre tout.
const NARROW: f32 = 640.0;
/// Corvées écrites dans la liste.
const LISTED: usize = 6;
/// Hauteur d'une flamme, en cases.
const TALL: f32 = 1.45;

/// La carte de cette partie.
pub fn place_of(setup: &Setup) -> Place {
    match setup {
        Setup::Refuge(s) => s.place,
        _ => Place::Refuge,
    }
}

pub fn place_name(place: Place) -> &'static str {
    match place {
        Place::Refuge => tr("Le refuge"),
        Place::Lighthouse => tr("Le phare"),
        Place::Station => tr("La gare de nuit"),
    }
}

/// Quelqu'un que je vois bouger.
struct Walker {
    at: Point,
    to: Point,
}

/// Ce que je sais de la nuit, entre deux nouvelles du serveur.
#[derive(Default)]
pub struct Night {
    place: Place,
    at: Point,
    leap: Option<u8>,
    /// Dernier pas envoyé.
    sent: Option<(Instant, Spot)>,
    /// Vers où je regarde, et si j'avance.
    heading: Point,
    moving: bool,
    others: HashMap<u8, Walker>,
    ashes: Vec<(u8, Point)>,
    doing: Option<Doing>,
    map: bool,
    /// Portée de ma lumière en ce moment.
    sight: f32,
    /// Combien de pas chacun a faits, pour les entendre un par un.
    steps: HashMap<u8, i64>,
    /// Ce que montraient le délai avant de souffler et la tempête, en secondes.
    waits: (u32, u32),
    /// Celui que je m'apprête à désigner. `Some(None)` : personne.
    choice: Option<Option<u8>>,
}

impl Night {
    /// La carte où l'on est.
    pub(super) fn set_place(&mut self, place: Place) {
        self.place = place;
    }

    fn chart(&self) -> &'static Chart {
        chart(self.place)
    }

    /// Pose la corvée en cours : elle se reprendra du début.
    pub(super) fn drop_chore(&mut self) {
        self.doing = None;
    }

    pub(super) fn at(&self) -> Point {
        self.at
    }

    /// Remplit-on quelque chose en ce moment ?
    pub(super) fn pours(&self) -> bool {
        self.doing.as_ref().is_some_and(|d| d.pours)
    }

    /// Les pas qui viennent de toucher le sol : qui, le combientième, et où.
    pub(super) fn steps(
        &mut self,
        me: Option<u8>,
        gone: &[u8],
        time: f32,
    ) -> Vec<(u8, i64, Point)> {
        let mine = me.filter(|_| self.moving).map(|m| (m, self.at));
        let walks = |w: &Walker| far(w.at, w.to) > 0.06;
        let others = self.others.iter().filter(|(_, w)| walks(w));
        let all: Vec<(u8, Point)> = (others.map(|(i, w)| (*i, w.at)).chain(mine))
            .filter(|(i, _)| !gone.contains(i))
            .collect();
        self.steps.retain(|i, _| all.iter().any(|a| a.0 == *i));
        let mut out = vec![];
        for (i, at) in all {
            let n = murmur::landings(time, i);
            // Le premier contact compte : on entend tout de suite qu'on avance.
            if self.steps.insert(i, n) != Some(n) {
                out.push((i, n, at));
            }
        }
        out
    }

    /// Le serveur dit où est chacun.
    pub fn follow(&mut self, steps: Steps) {
        if self.leap != Some(steps.leap) {
            self.leap = Some(steps.leap);
            self.at = unpack(steps.me);
            self.sent = None;
        }
        let mut before = std::mem::take(&mut self.others);
        for (i, spot) in steps.seen {
            let to = unpack(spot);
            let at = match before.remove(&i) {
                Some(w) if far(w.at, to) < 2.5 => w.at,
                _ => to,
            };
            self.others.insert(i, Walker { at, to });
        }
        let ashes = steps.ashes.into_iter();
        self.ashes = ashes.map(|(i, at)| (i, unpack(at))).collect();
    }

    /// Ce que cette nouvelle change, et le son qu'elle fait.
    pub fn turn(
        &mut self,
        now: &RefugeView,
        then: Option<&RefugeView>,
        me: Option<u8>,
    ) -> Option<Sound> {
        if then.is_none_or(|t| t.phase != now.phase) {
            self.doing = None;
            self.choice = None;
            self.map = false;
            return match now.phase {
                RefugePhase::Roles => Some(Sound::GameTurn),
                RefugePhase::Meeting => Some(Sound::GameNew),
                RefugePhase::Verdict => Some(Sound::GameFound),
                RefugePhase::Over => Some(Sound::GameOver),
                RefugePhase::Night => None,
            };
        }
        let then = then?;
        let gone = |v: &RefugeView| me.is_some_and(|m| v.gone.contains(&m));
        if gone(now) && !gone(then) {
            self.doing = None;
            return Some(Sound::GameOver);
        }
        (now.trouble.is_some() && then.trouble.is_none()).then_some(Sound::GameTurn)
    }
}

/// Où en est la partie, en quelques mots.
pub fn state(v: &RefugeView) -> String {
    match v.phase {
        RefugePhase::Roles => tr("La nuit tombe").to_string(),
        RefugePhase::Night => tf!("Corvées : {} sur {}", v.done, v.total),
        RefugePhase::Meeting => tr("Réunion autour du feu").to_string(),
        RefugePhase::Verdict => tr("Le vote est fini").to_string(),
        RefugePhase::Over => tr("La partie est finie").to_string(),
    }
}

/// Une fin, en deux mots.
pub fn ending(e: Ending) -> &'static str {
    match e {
        Ending::Chores => tr("Corvées finies"),
        Ending::Chased => tr("Souffleurs chassés"),
        Ending::Outnumbered => tr("Flammes trop peu nombreuses"),
        Ending::Storm => tr("Feu éteint par la tempête"),
    }
}

/// Qui entend qui, pendant la nuit.
pub fn voice_hint(voices: Voices) -> &'static str {
    match voices {
        Voices::Near => tr("On n'entend que les flammes proches de soi"),
        Voices::Meetings => tr("Silence jusqu'à la prochaine réunion"),
        Voices::Always => tr("Tout le monde s'entend, sauf les flammes éteintes"),
    }
}

/// Les règles, pour qui n'y a jamais joué.
pub fn ui_rules(ui: &mut egui::Ui, place: Place) {
    // La carte se charge pendant qu'on attend les joueurs.
    parlor::chart(ui.ctx(), place);
    parlor::things(ui.ctx());
    form::fold(ui, "règles-refuge", tr("Comment jouer"), |ui| {
        for text in [
            tr(
                "Les flammes gagnent en finissant toutes les corvées, ou en chassant tous les Souffleurs.",
            ),
            tr(
                "Les Souffleurs gagnent quand ils sont aussi nombreux que les flammes, ou si la tempête éteint le grand feu.",
            ),
            tr(
                "Tu trouves des cendres ? Signale-les : tout le monde se réunit, parle et vote. La cloche près du feu réunit aussi, une fois par personne.",
            ),
            tr("Une flamme éteinte finit ses corvées, mais les autres ne l'entendent plus."),
            tr(
                "On se déplace avec ZQSD, WASD ou les flèches, ou en gardant le clic appuyé. E pour agir, R pour signaler, M pour la carte.",
            ),
        ] {
            form::note(ui, text);
        }
    });
}

/// De la carte à l'écran.
#[derive(Clone, Copy)]
struct Lens {
    chart: &'static Chart,
    center: Pos2,
    at: Point,
    unit: f32,
}

impl Lens {
    fn see(&self, (x, y): Point) -> Pos2 {
        self.center + vec2(x - self.at.0, y - self.at.1) * self.unit
    }

    fn image(&self) -> Rect {
        let (w, h) = self.chart.size;
        Rect::from_min_max(self.see((0.0, 0.0)), self.see((w as f32, h as f32)))
    }
}

/// Ce qu'un bouton du refuge fait.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Deed {
    Do(Task),
    Hold(Option<u8>),
    Bell,
    Report(u8),
    Blow(u8),
    Flue(Option<u8>),
    Trick(Trick),
    Nothing,
}

struct Button {
    icon: &'static str,
    label: String,
    key: (Key, &'static str),
    deed: Deed,
    /// Secondes avant de pouvoir s'en servir.
    wait: u32,
    ink: Color32,
}

impl App {
    fn deed(&self, act: RefugeAct) {
        self.act(Act::Refuge(act));
    }

    pub(super) fn ui_refuge(
        &mut self,
        ui: &mut egui::Ui,
        t: &Table,
        v: &RefugeView,
        seats: &Seats,
    ) {
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, DARK);
        match v.phase {
            RefugePhase::Roles => self.ui_roles(ui, all, t, v, seats),
            RefugePhase::Night => self.ui_night(ui, all, v, seats),
            RefugePhase::Meeting | RefugePhase::Verdict => self.ui_meeting(ui, all, v, seats),
            RefugePhase::Over => self.ui_dawn(ui, all, t, v, seats),
        }
    }

    // -- La nuit ---------------------------------------------------------------

    fn ui_night(&mut self, ui: &mut egui::Ui, all: Rect, v: &RefugeView, seats: &Seats) {
        let ctx = ui.ctx().clone();
        pace::animate(&ctx, pace::LIVELY);
        let time = ui.input(|i| i.time);
        let dt = pace::dt(&ctx, 0.1);
        let me = seats.me;
        let ghost = me.is_some_and(|m| v.gone.contains(&(m as u8)));
        let blower = me.is_some_and(|m| v.blowers.contains(&(m as u8)));
        let ground = ui.interact(all, ui.id().with("refuge"), egui::Sense::click_and_drag());
        let lens = if me.is_some() {
            // Toute ma lumière tient dans le petit côté.
            let (w, h) = (all.width(), all.height());
            let unit = (w.min(h) / 13.5).max(w.max(h) / 24.0);
            Lens {
                chart: self.play.night.chart(),
                center: all.center(),
                at: self.play.night.at,
                unit,
            }
        } else {
            // Qui regarde voit tout le refuge.
            let (w, h) = self.play.night.chart().size;
            let unit = (all.width() / w as f32).min(all.height() / h as f32);
            Lens {
                chart: self.play.night.chart(),
                center: all.center(),
                at: (w as f32 / 2.0, h as f32 / 2.0),
                unit,
            }
        };
        if me.is_some() {
            self.walk(ui, &ground, lens, v, (ghost, dt));
        }
        let night = &mut self.play.night;
        for w in night.others.values_mut() {
            let k = 1.0 - (-dt * 14.0).exp();
            w.at.0 += (w.to.0 - w.at.0) * k;
            w.at.1 += (w.to.1 - w.at.1) * k;
        }
        let lens = Lens {
            at: if me.is_some() { night.at } else { lens.at },
            ..lens
        };
        let sight = match v.trouble {
            _ if blower => KEEN_SIGHT,
            Some(Trick::Gust) => DIM_SIGHT,
            _ => SIGHT,
        };
        night.sight = if night.sight == 0.0 {
            sight
        } else {
            egui::lerp(night.sight..=sight, 1.0 - (-dt * 5.0).exp())
        };
        let p = ui.painter().with_clip_rect(all);
        let calm = motion::calm();
        let tf = if calm { 0.0 } else { time as f32 };
        if let Some(image) = parlor::chart(&ctx, self.play.night.place) {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            p.image(image.id(), lens.image(), whole, Color32::WHITE);
        }
        // Le grand feu grandit avec les corvées.
        let part = f32::from(v.done) / f32::from(v.total.max(1));
        let strong = 0.28 + 0.5 * part;
        let fire = lens.see(self.play.night.chart().fire);
        let glow = vec2(5.4, 4.2) * lens.unit * (0.7 + 0.5 * part);
        lobby::halo(&p, fire, glow, theme::ORANGE, 0.35 + 0.2 * part);
        let low = fire + vec2(0.0, 0.15 * lens.unit);
        lobby::chimney(&p, low, lens.unit * 1.15, strong, tf);
        self.paint_marks(&p, lens, v, (me.is_some(), ghost), tf);
        for (i, at) in &self.play.night.ashes {
            ashes(&p, lens.see(*at), lens.unit, seats, usize::from(*i), tf);
        }
        if me.is_some() && !ghost {
            fog(&p, all, lens, self.play.night.sight);
        }
        self.paint_flames(ui, &p, lens, (v, seats, ghost), tf);
        if me.is_some() {
            self.paint_guides(&p, all, lens, v);
        }
        self.ui_alerts(&p, all, v, (ghost, blower));
        self.count_down(v, blower && !ghost);
        if me.is_none() {
            return;
        }
        self.ui_list(ui, all, v, blower);
        self.ui_doing(ui, all);
        self.ui_buttons(ui, all, v, seats, (ghost, blower));
        self.ui_map(ui, all, v, blower);
    }

    /// Mon souffle revient, et les dernières secondes de la tempête s'entendent.
    fn count_down(&mut self, v: &RefugeView, blower: bool) {
        let age = self.play.age();
        let secs = |ms: u32| ms.saturating_sub(age).div_ceil(1000);
        let storm = match v.trouble {
            Some(Trick::Storm) => secs(v.storm),
            _ => 0,
        };
        let now = (secs(v.breath), storm);
        let before = std::mem::replace(&mut self.play.night.waits, now);
        if blower && before.0 > 0 && now.0 == 0 {
            self.effects(&["pret"]);
        }
        if (1..=10).contains(&storm) && storm != before.1 {
            self.effects(&["tic"]);
        }
    }

    /// Mes pas : le clavier, ou le clic gardé vers où aller.
    fn walk(
        &mut self,
        ui: &egui::Ui,
        ground: &egui::Response,
        lens: Lens,
        v: &RefugeView,
        (ghost, dt): (bool, f32),
    ) {
        let typing = ui.ctx().wants_keyboard_input();
        let down = |keys: &[Key]| {
            !typing && ui.input(|i| !i.modifiers.command && keys.iter().any(|k| i.key_down(*k)))
        };
        let side = |a: bool, b: bool| f32::from(u8::from(b)) - f32::from(u8::from(a));
        let mut by = (
            side(
                down(&[Key::ArrowLeft, Key::A, Key::Q]),
                down(&[Key::ArrowRight, Key::D]),
            ),
            side(
                down(&[Key::ArrowUp, Key::W, Key::Z]),
                down(&[Key::ArrowDown, Key::S]),
            ),
        );
        if ground.is_pointer_button_down_on()
            && let Some(to) = ui.input(|i| i.pointer.interact_pos())
        {
            let to = (to - lens.center) / lens.unit;
            if to.length() > 0.25 {
                by = (to.x, to.y);
            }
        }
        let night = &mut self.play.night;
        let long = by.0.hypot(by.1);
        night.moving = long > 0.0 && v.flue.is_none() && night.leap.is_some();
        if night.moving {
            let step = SPEED * dt / long;
            night.heading = (by.0 / long, by.1 / long);
            let by = (by.0 * step, by.1 * step);
            night.at = if ghost {
                let (w, h) = night.chart().size;
                let x = (night.at.0 + by.0).clamp(0.5, w as f32 - 0.5);
                let y = (night.at.1 + by.1).clamp(0.5, h as f32 - 0.5);
                (x, y)
            } else {
                night.chart().slide(night.at, by)
            };
            night.doing = None;
        }
        let spot = pack(night.at);
        let due = night
            .sent
            .is_none_or(|(at, last)| last != spot && at.elapsed() >= PACE);
        if due && let Some(leap) = night.leap {
            night.sent = Some((Instant::now(), spot));
            self.deed(RefugeAct::Walk { at: spot, leap });
        }
    }

    /// Ce qui m'attend : corvées, cheminées, volets, lanternes et cloche.
    fn paint_marks(
        &self,
        p: &egui::Painter,
        lens: Lens,
        v: &RefugeView,
        (plays, ghost): (bool, bool),
        t: f32,
    ) {
        let beat = 0.5 + 0.5 * (t * 3.2).sin();
        let mark = |at: Point, ink: Color32, icon: &str| {
            let c = lens.see(at);
            let r = lens.unit * (0.42 + 0.05 * beat);
            let flat = vec2(r, r * 0.79) * 1.6;
            lobby::halo(p, c, flat, ink, 0.55);
            let up = c - vec2(0.0, lens.unit * (0.95 + 0.06 * beat));
            p.circle_filled(up, lens.unit * 0.3, ink);
            icons::paint(p, icon, up, lens.unit * 0.36, theme::INK);
        };
        if !plays {
            return;
        }
        for (n, done) in &v.chores {
            if !done {
                let c = &self.play.night.chart().chores[usize::from(*n)];
                mark((c.x, c.y), theme::HEART, icons::TOOL);
            }
        }
        if ghost {
            return;
        }
        match v.trouble {
            Some(Trick::Gust) => mark(self.play.night.chart().lantern, theme::DANGER, icons::SUN),
            Some(Trick::Storm) => {
                for (at, held) in self
                    .play
                    .night
                    .chart()
                    .shutters
                    .iter()
                    .zip([v.held.0, v.held.1])
                {
                    let ink = if held { GREEN } else { theme::DANGER };
                    mark(*at, ink, icons::BOLT);
                }
            }
            None => {}
        }
    }

    /// Les flammes, de la plus lointaine à la plus proche.
    fn paint_flames(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        lens: Lens,
        (v, seats, ghost): (&RefugeView, &Seats, bool),
        t: f32,
    ) {
        let night = &self.play.night;
        struct One {
            seat: usize,
            at: Point,
            heading: Point,
            moving: bool,
        }
        let mut list: Vec<One> = (night.others.iter())
            .map(|(i, w)| {
                let by = (w.to.0 - w.at.0, w.to.1 - w.at.1);
                One {
                    seat: usize::from(*i),
                    at: w.at,
                    heading: by,
                    moving: by.0.hypot(by.1) > 0.06,
                }
            })
            .collect();
        if let Some(me) = seats.me.filter(|_| night.leap.is_some()) {
            if let Some(n) = v.flue {
                // Deux yeux dans le noir du foyer.
                let f = &self.play.night.chart().flues[usize::from(n)];
                let c = lens.see((f.x, f.y.floor() - 0.2));
                for side in [-1.0, 1.0] {
                    let eye = c + vec2(side * 0.14, 0.0) * lens.unit;
                    p.circle_filled(eye, lens.unit * 0.07, theme::HEART);
                }
            } else {
                list.push(One {
                    seat: me,
                    at: night.at,
                    heading: night.heading,
                    moving: night.moving,
                });
            }
        }
        list.sort_by(|a, b| a.at.1.total_cmp(&b.at.1));
        let size = TALL * lens.unit;
        for one in list {
            let foot = lens.see(one.at);
            let seat = one.seat as u8;
            let hop = if one.moving && !motion::calm() {
                (t * 11.0 + one.seat as f32).sin().abs() * size * 0.07
            } else {
                0.0
            };
            let away = seats.all.get(one.seat).is_some_and(|s| !s.here);
            let Some((form, color, mood, level)) = seats.sitter(one.seat, away) else {
                continue;
            };
            let gone = v.gone.contains(&seat) || ghost && Some(one.seat) == seats.me;
            if gone {
                smoke(p, foot, size, color, t + one.seat as f32);
            } else {
                let ahead = vec2(one.heading.0, one.heading.1 * 0.7);
                let looks = if ahead.length() > 0.01 {
                    foot + ahead.normalized() * size * 3.0 - vec2(0.0, size * 0.4)
                } else {
                    foot + vec2(0.0, size * 2.0)
                };
                let who = lobby::Sitter {
                    form: &form,
                    color,
                    mood,
                    level,
                    looks,
                    fire: lens.see(self.play.night.chart().fire),
                    seed: one.seat as u32 * 977 + 13,
                };
                let foot = foot - vec2(0.0, hop);
                let solid = self.settings.solid();
                self.lobby.sit(p, &who, foot, size, solid);
            }
            let ink = if v.blowers.contains(&seat) {
                theme::DANGER
            } else {
                Color32::WHITE
            };
            let under = foot + vec2(0.0, lens.unit * 0.3);
            label(ui, p, under, &seats.name(one.seat), ink, lens.unit * 3.0);
        }
    }

    /// Des flèches au bord de l'écran vers ce qui m'attend plus loin.
    fn paint_guides(&self, p: &egui::Painter, all: Rect, lens: Lens, v: &RefugeView) {
        let edge = all.shrink2(vec2(30.0, 34.0));
        let point = |at: Point, ink: Color32, big: f32| {
            let c = lens.see(at);
            if edge.contains(c) {
                return;
            }
            let dir = c - edge.center();
            let k = (edge.width() / 2.0 / dir.x.abs()).min(edge.height() / 2.0 / dir.y.abs());
            let tip = edge.center() + dir * k;
            let d = dir.normalized() * big;
            let side = d.rot90() * 0.75;
            let shape = vec![tip + d, tip - d * 0.6 + side, tip - d * 0.6 - side];
            let line = Stroke::new(1.5_f32, DARK);
            p.add(egui::Shape::convex_polygon(shape, ink, line));
        };
        for (n, _) in v.chores.iter().filter(|c| !c.1) {
            let c = &self.play.night.chart().chores[usize::from(*n)];
            point((c.x, c.y), theme::HEART.gamma_multiply(0.75), 8.0);
        }
        match v.trouble {
            Some(Trick::Gust) => point(self.play.night.chart().lantern, theme::DANGER, 14.0),
            Some(Trick::Storm) => {
                for at in self.play.night.chart().shutters {
                    point(at, theme::DANGER, 14.0);
                }
            }
            None => {}
        }
    }

    /// Ce qu'il faut savoir tout de suite, en haut de l'écran : mon état, et ce que
    /// les Souffleurs ont déclenché.
    fn ui_alerts(&self, p: &egui::Painter, all: Rect, v: &RefugeView, me: (bool, bool)) {
        let (ghost, blower) = me;
        // Entre mes corvées et le bouton du plan ; à l'étroit, dessous.
        let (lane, mut top) = if all.width() < NARROW {
            (all, all.top() + 76.0)
        } else {
            let lane = all.with_min_x(all.left() + 260.0);
            (lane.with_max_x(all.right() - 56.0), all.top() + 27.0)
        };
        if ghost {
            let text =
                tr("Tu es éteint : finis tes corvées. Seules les flammes éteintes t'entendent.");
            let at = pos2(lane.center().x, top);
            top += note(p, at, lane, text, PLATE, Color32::WHITE) + 6.0;
        }
        let c = self.play.night.chart();
        let room = |at: Point| c.room(at).map_or("", |r| tr(&r.name));
        let text = match v.trouble {
            None => return,
            Some(Trick::Gust) if blower => {
                tr("Bourrasque : les flammes n'y voient plus rien").to_string()
            }
            Some(Trick::Gust) => {
                tf!("Bourrasque ! Rallume les lanternes : {}", room(c.lantern))
            }
            Some(Trick::Storm) => {
                let secs = v.storm.saturating_sub(self.play.age()).div_ceil(1000);
                tf!(
                    "Tempête ! Tenez les deux volets en même temps ({}, {}) : {} s",
                    room(c.shutters[0]),
                    room(c.shutters[1]),
                    secs
                )
            }
        };
        note(
            p,
            pos2(lane.center().x, top),
            lane,
            &text,
            theme::DANGER,
            theme::INK,
        );
    }

    /// Mes corvées, en haut à gauche.
    fn ui_list(&self, ui: &egui::Ui, all: Rect, v: &RefugeView, blower: bool) {
        let p = ui.painter().with_clip_rect(all);
        let narrow = all.width() < NARROW;
        let corner = all.min + vec2(14.0, 12.0);
        let bar = Rect::from_min_size(corner, vec2(if narrow { 150.0 } else { 236.0 }, 14.0));
        p.rect_filled(bar.expand(3.0), 10.0, PLATE);
        let part = f32::from(v.done) / f32::from(v.total.max(1));
        let id = ui.id().with("progrès");
        let part = ui.ctx().animate_value_with_time(id, part, 0.5);
        let full = bar.with_max_x(bar.left() + bar.width() * part.max(0.03));
        p.rect_filled(full, 7.0, theme::ORANGE);
        if narrow {
            let left = v.chores.iter().filter(|c| !c.1).count();
            let at = bar.left_bottom() + vec2(2.0, 16.0);
            let font = theme::bold_font(13.0);
            let text = tf!("Tes corvées : {}", left);
            p.text(at, Align2::LEFT_CENTER, text, font, Color32::WHITE);
            return;
        }
        let line = 21.0;
        let head = if blower {
            tr("Fais semblant, sans te faire voir :")
        } else {
            tr("Tes corvées :")
        };
        // Ce qui reste à faire d'abord ; le reste se compte.
        let mut list: Vec<(u8, bool)> = v.chores.clone();
        list.sort_by_key(|c| c.1);
        let more = list.iter().skip(LISTED).filter(|c| !c.1).count();
        list.truncate(LISTED);
        let rows = 1 + list.len() + usize::from(more > 0);
        let high = line * rows as f32 + 12.0;
        let top = bar.left_bottom() + vec2(-3.0, 9.0);
        let sheet = Rect::from_min_size(top, vec2(bar.width() + 6.0, high));
        p.rect_filled(sheet, 12.0, PLATE.gamma_multiply(0.86));
        let at = |n: usize| sheet.min + vec2(11.0, 6.0 + line * (n as f32 + 0.5));
        let ink = if blower { theme::DANGER } else { theme::HEART };
        let left = Align2::LEFT_CENTER;
        p.text(at(0), left, head, theme::bold_font(13.0), ink);
        if more > 0 {
            let font = FontId::proportional(13.0);
            let text = tf!("et {} autres", more);
            p.text(at(rows - 1), left, text, font, theme::ON_SCENE);
        }
        for (n, (chore, done)) in list.iter().enumerate() {
            let c = &self.play.night.chart().chores[usize::from(*chore)];
            let room = self
                .play
                .night
                .chart()
                .room((c.x, c.y))
                .map_or("", |r| tr(&r.name));
            let ink = if *done { GREEN } else { Color32::WHITE };
            let font = FontId::proportional(13.0);
            let text = format!("{} · {}", tr(&c.name), room);
            let laid = emoji::fit(ui, &text, &font, ink, sheet.width() - 40.0);
            let from = at(n + 1) - vec2(0.0, laid.galley.size().y / 2.0);
            p.galley(from, laid.galley.clone(), ink);
            if *done {
                let end = pos2(sheet.right() - 14.0, at(n + 1).y);
                icons::paint(&p, icons::CHECK, end, 15.0, GREEN);
            }
        }
    }

    /// La corvée en cours.
    fn ui_doing(&mut self, ui: &mut egui::Ui, all: Rect) {
        let Some(mut doing) = self.play.night.doing.take() else {
            return;
        };
        let k =
            ((all.width() - 64.0) / chores::BOARD.x).min((all.height() - 118.0) / chores::BOARD.y);
        let board = chores::BOARD * k.clamp(0.5, 1.3);
        let size = board + vec2(40.0, 94.0);
        let card = Rect::from_center_size(all.center(), size);
        // Le fond de la carte garde les clics pour elle.
        ui.interact(
            card,
            ui.id().with("carte-corvée"),
            egui::Sense::click_and_drag(),
        );
        let p = ui.painter().with_clip_rect(all);
        p.rect_filled(card.expand(3.0), 25.0, theme::HEART);
        p.rect_filled(card, 22.0, look::rgb(0x33222b));
        let x = card.left() + 22.0;
        let left = Align2::LEFT_CENTER;
        let title = pos2(x, card.top() + 28.0);
        p.text(
            title,
            left,
            doing.title(),
            theme::title_font(19.0),
            Color32::WHITE,
        );
        let hint = pos2(x, card.top() + 54.0);
        let soft = theme::ON_SCENE;
        p.text(hint, left, doing.hint(), FontId::proportional(13.5), soft);
        let corner = card.right_top() + vec2(-46.0, 8.0);
        let corner = Rect::from_min_size(corner, egui::Vec2::splat(38.0));
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(corner));
        let tip = tr("Fermer");
        let close = icons::button_with(&mut row, icons::CLOSE, tip, 36.0, Some(soft), false);
        let area = Rect::from_min_size(pos2(card.left() + 20.0, card.top() + 74.0), board);
        let done = doing.ui(ui, area);
        for name in std::mem::take(&mut doing.said) {
            self.effects(&[name]);
        }
        if done {
            match doing.task {
                Task::Chore(n) => self.deed(RefugeAct::Chore(n)),
                Task::Relight => self.deed(RefugeAct::Relight),
            }
        } else if !close.clicked() && !ui.input(|i| i.key_pressed(Key::Escape)) {
            self.play.night.doing = Some(doing);
        } else {
            self.effects(&["ferme"]);
        }
    }

    /// Ce que je peux faire ici et maintenant.
    fn buttons(&self, v: &RefugeView, seats: &Seats, ghost: bool, blower: bool) -> Vec<Button> {
        let night = &self.play.night;
        let near = |at: Point| far(night.at, at) <= REACH;
        let age = self.play.age();
        let secs = |ms: u32| ms.saturating_sub(age).div_ceil(1000);
        let mut out = vec![];
        let e = (Key::E, "E");
        if let Some(n) = v.flue {
            let all = &self.play.night.chart().flues;
            let net = all[usize::from(n)].net;
            out.push(Button {
                icon: icons::LEAVE,
                label: tr("Sortir").into(),
                key: (Key::C, "C"),
                deed: Deed::Flue(None),
                wait: 0,
                ink: theme::HEART,
            });
            let ways = all.iter().enumerate();
            let ways = ways.filter(|(i, f)| f.net == net && *i != usize::from(n));
            for ((i, f), key) in ways.zip([(Key::Num1, "1"), (Key::Num2, "2")]) {
                let room = self
                    .play
                    .night
                    .chart()
                    .room((f.x, f.y))
                    .map_or("", |r| tr(&r.name));
                out.push(Button {
                    icon: icons::HOME,
                    label: room.into(),
                    key,
                    deed: Deed::Flue(Some(i as u8)),
                    wait: 0,
                    ink: theme::DANGER,
                });
            }
            return out;
        }
        let shutter = self
            .play
            .night
            .chart()
            .shutters
            .iter()
            .position(|s| near(*s));
        let held = |n: usize| if n == 0 { v.held.0 } else { v.held.1 };
        // La corvée la plus proche.
        let chore = (v.chores.iter().filter(|c| !c.1))
            .map(|(n, _)| {
                let c = &self.play.night.chart().chores[usize::from(*n)];
                (*n, far(night.at, (c.x, c.y)))
            })
            .filter(|(_, d)| *d <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let storm = v.trouble == Some(Trick::Storm);
        let (icon, label, deed) = match (shutter, chore) {
            (Some(n), _) if storm && !ghost && held(n) => {
                (icons::BOLT, tr("Lâcher"), Deed::Hold(None))
            }
            (Some(n), _) if storm && !ghost => {
                (icons::BOLT, tr("Tenir le volet"), Deed::Hold(Some(n as u8)))
            }
            _ if v.trouble == Some(Trick::Gust)
                && !ghost
                && near(self.play.night.chart().lantern) =>
            {
                (icons::SUN, tr("Rallumer"), Deed::Do(Task::Relight))
            }
            (_, Some((n, _))) => (icons::TOOL, tr("Corvée"), Deed::Do(Task::Chore(n))),
            _ if v.bell && !storm && !ghost && near(self.play.night.chart().bell) => {
                (icons::MEGAPHONE, tr("Sonner"), Deed::Bell)
            }
            _ => (icons::TOOL, tr("Agir"), Deed::Nothing),
        };
        out.push(Button {
            icon,
            label: label.into(),
            key: e,
            deed,
            wait: 0,
            ink: theme::HEART,
        });
        if ghost {
            return out;
        }
        let ash = (night.ashes.iter())
            .find(|(_, at)| self.play.night.chart().sees(night.at, *at, NOTICE));
        out.push(Button {
            icon: icons::MEGAPHONE,
            label: tr("Signaler").into(),
            key: (Key::R, "R"),
            deed: ash.map_or(Deed::Nothing, |(i, _)| Deed::Report(*i)),
            wait: 0,
            ink: theme::ORANGE,
        });
        if !blower {
            return out;
        }
        let prey = (night.others.iter())
            .filter(|(i, _)| !v.blowers.contains(i) && !v.gone.contains(i))
            .filter(|(i, _)| usize::from(**i) < seats.all.len())
            .map(|(i, w)| (*i, far(night.at, w.at), w.at))
            .filter(|(_, _, at)| self.play.night.chart().sees(night.at, *at, BREATH))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        out.push(Button {
            icon: icons::SKULL,
            label: tr("Souffler").into(),
            key: (Key::F, "F"),
            deed: prey.map_or(Deed::Nothing, |(i, ..)| Deed::Blow(i)),
            wait: secs(v.breath),
            ink: theme::DANGER,
        });
        let flue = (self.play.night.chart().flues.iter()).position(|f| near((f.x, f.y)));
        out.push(Button {
            icon: icons::HOME,
            label: tr("Cheminée").into(),
            key: (Key::C, "C"),
            deed: flue.map_or(Deed::Nothing, |i| Deed::Flue(Some(i as u8))),
            wait: 0,
            ink: theme::DANGER,
        });
        for (trick, icon, label, key) in [
            (Trick::Gust, icons::SNOW, tr("Bourrasque"), (Key::Num1, "1")),
            (Trick::Storm, icons::BOLT, tr("Tempête"), (Key::Num2, "2")),
        ] {
            let free = v.trouble.is_none();
            out.push(Button {
                icon,
                label: label.into(),
                key,
                deed: if free {
                    Deed::Trick(trick)
                } else {
                    Deed::Nothing
                },
                wait: secs(v.trick),
                ink: theme::DANGER,
            });
        }
        out
    }

    fn ui_buttons(
        &mut self,
        ui: &mut egui::Ui,
        all: Rect,
        v: &RefugeView,
        seats: &Seats,
        (ghost, blower): (bool, bool),
    ) {
        if self.play.night.doing.is_some() {
            return;
        }
        let typing = ui.ctx().wants_keyboard_input();
        let buttons = self.buttons(v, seats, ghost, blower);
        let r = if all.width() < NARROW { 29.0 } else { 36.0 };
        let gap = r * 2.0 + 24.0;
        // À l'étroit, une deuxième rangée au-dessus.
        let per = (((all.width() - 20.0) / gap) as usize).max(1);
        let mut chosen = None;
        for (n, b) in buttons.iter().enumerate() {
            let (col, row) = ((n % per) as f32, (n / per) as f32);
            let c = all.right_bottom() - vec2(r + 20.0 + gap * col, r + 34.0 + (gap + 8.0) * row);
            let rect = Rect::from_center_size(c, egui::Vec2::splat(r * 2.0));
            let on = b.deed != Deed::Nothing && b.wait == 0;
            let id = ui.id().with(("geste", b.key.1));
            let response = ui.interact(rect, id, egui::Sense::click());
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, on, b.label.as_str())
            });
            let hot = motion::hover(ui, &response);
            let p = ui.painter().with_clip_rect(all);
            let fill = if on { b.ink } else { PLATE };
            let ink = if on {
                theme::INK
            } else {
                Color32::from_white_alpha(130)
            };
            p.circle_filled(c, r + 3.0, DARK.gamma_multiply(0.8));
            p.circle_filled(c, r * if on { 1.0 + 0.05 * hot } else { 1.0 }, fill);
            let middle = Align2::CENTER_CENTER;
            if b.wait > 0 {
                p.text(
                    c,
                    middle,
                    b.wait,
                    theme::title_font(r * 0.72),
                    Color32::WHITE,
                );
            } else {
                icons::paint(&p, b.icon, c, r * 0.94, ink);
            }
            // Sa touche, sur le bord.
            let key = c - vec2(r, r) * 0.72;
            p.circle_filled(key, 11.0, DARK);
            let font = theme::bold_font(12.5);
            p.text(key, middle, b.key.1, font.clone(), Color32::WHITE);
            let ink = Color32::WHITE.gamma_multiply(if on { 1.0 } else { 0.6 });
            let text = p.layout_no_wrap(b.label.clone(), font, ink);
            let at = c + vec2(0.0, r + 14.0);
            let x = (at.x - text.size().x / 2.0).min(all.right() - text.size().x - 8.0);
            let from = pos2(x, at.y - text.size().y / 2.0);
            let back = Rect::from_min_size(from, text.size()).expand2(vec2(6.0, 1.0));
            p.rect_filled(back, 8.0, PLATE.gamma_multiply(0.8));
            p.galley(from, text, ink);
            let key = !typing && ui.input(|i| i.key_pressed(b.key.0));
            if on && (response.clicked() || key) {
                chosen = Some(b.deed);
            } else if response.clicked() || key {
                self.effects(&["desole"]);
            }
        }
        match chosen {
            None | Some(Deed::Nothing) => {}
            Some(Deed::Do(task)) => {
                let now = ui.input(|i| i.time);
                self.play.night.doing = Some(Doing::new(task, self.play.night.place, now));
                self.play.night.map = false;
                self.effects(&["ouvre"]);
            }
            Some(Deed::Hold(n)) => self.deed(RefugeAct::Hold(n)),
            Some(Deed::Bell) => self.deed(RefugeAct::Bell),
            Some(Deed::Report(i)) => self.deed(RefugeAct::Report(i)),
            Some(Deed::Blow(i)) => self.deed(RefugeAct::Blow(i)),
            Some(Deed::Flue(n)) => self.deed(RefugeAct::Flue(n)),
            Some(Deed::Trick(t)) => self.deed(RefugeAct::Trick(t)),
        }
    }

    /// Le plan du refuge, par-dessus.
    fn ui_map(&mut self, ui: &mut egui::Ui, all: Rect, v: &RefugeView, blower: bool) {
        let typing = ui.ctx().wants_keyboard_input();
        let corner =
            Rect::from_center_size(all.right_top() + vec2(-32.0, 32.0), egui::Vec2::splat(40.0));
        ui.painter().circle_filled(corner.center(), 22.0, PLATE);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(corner));
        let tip = tr("Le plan (M)");
        let ink = Some(Color32::WHITE);
        let button = icons::button_with(&mut row, icons::PLACE, tip, 40.0, ink, false);
        let night = &mut self.play.night;
        if button.clicked() || !typing && ui.input(|i| i.key_pressed(Key::M)) {
            night.map = !night.map;
            self.effects(&["plan"]);
        }
        let night = &self.play.night;
        if !night.map || night.doing.is_some() {
            return;
        }
        let (w, h) = self.play.night.chart().size;
        let (w, h) = (w as f32, h as f32);
        let unit = ((all.width() - 40.0) / w).min((all.height() - 150.0) / h);
        let lens = Lens {
            chart: self.play.night.chart(),
            center: all.center() - vec2(0.0, 24.0),
            at: (w / 2.0, h / 2.0),
            unit,
        };
        let p = ui.painter().with_clip_rect(all);
        let sheet = lens.image();
        p.rect_filled(sheet.expand(6.0), 16.0, theme::HEART);
        if let Some(image) = parlor::chart(ui.ctx(), self.play.night.place) {
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            let shape = egui::epaint::RectShape::filled(sheet, 12.0, Color32::from_gray(150));
            p.add(shape.with_texture(image.id(), whole));
        }
        for r in &self.play.night.chart().rooms {
            let at = lens.see((r.x + r.w / 2.0, r.y + r.h - 0.9));
            let font = theme::bold_font((unit * 1.1).clamp(9.0, 16.0));
            p.text(at, Align2::CENTER_CENTER, tr(&r.name), font, Color32::WHITE);
        }
        let dot = |at: Point, r: f32, ink: Color32| {
            p.circle_filled(lens.see(at), r + 2.0, DARK);
            p.circle_filled(lens.see(at), r, ink);
        };
        for (n, _) in v.chores.iter().filter(|c| !c.1) {
            let c = &self.play.night.chart().chores[usize::from(*n)];
            dot((c.x, c.y), 6.0, theme::HEART);
        }
        if blower {
            for f in &self.play.night.chart().flues {
                let ink = [0x7cc4ff, 0xf08fc0, 0x7ed069][usize::from(f.net) % 3];
                dot((f.x, f.y), 4.0, look::rgb(ink));
            }
        }
        match v.trouble {
            Some(Trick::Gust) => dot(self.play.night.chart().lantern, 8.0, theme::DANGER),
            Some(Trick::Storm) => {
                for at in self.play.night.chart().shutters {
                    dot(at, 8.0, theme::DANGER);
                }
            }
            None => {}
        }
        dot(night.at, 8.0, Color32::WHITE);
        let text = if blower {
            tr("En blanc, toi. Les cheminées de même couleur communiquent.")
        } else {
            tr("En blanc, toi. En jaune, tes corvées.")
        };
        let under = pos2(all.center().x, sheet.bottom() + 26.0);
        note(&p, under, all, text, PLATE, Color32::WHITE);
    }

    // -- Autour du feu -----------------------------------------------------------

    /// Une grande flamme qui n'est pas à sa place dans la nuit.
    pub(super) fn pose(
        &self,
        p: &egui::Painter,
        seats: &Seats,
        i: usize,
        foot: Pos2,
        size: f32,
        cheer: bool,
    ) {
        let away = seats.all.get(i).is_some_and(|s| !s.here);
        let Some((form, color, mood, level)) = seats.sitter(i, away) else {
            return;
        };
        let (mood, level) = if cheer && mood != Mood::Away {
            (Mood::Talking, level.max(0.35))
        } else {
            (mood, level)
        };
        let who = lobby::Sitter {
            form: &form,
            color,
            mood,
            level,
            looks: foot + vec2(0.0, size * 2.0),
            fire: foot + vec2(0.0, size * 2.0),
            seed: i as u32 * 977 + 13,
        };
        let solid = self.settings.solid();
        self.lobby.sit(p, &who, foot, size, solid);
    }

    fn paint_dusk(&self, p: &egui::Painter, all: Rect) {
        if let Some(image) = parlor::chart(p.ctx(), self.play.night.place) {
            // La grande salle, derrière un voile.
            let lens = Lens {
                chart: self.play.night.chart(),
                center: all.center(),
                at: self.play.night.chart().fire,
                unit: (all.width() / 16.0).max(all.height() / 10.0),
            };
            let whole = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            p.image(image.id(), lens.image(), whole, Color32::from_gray(70));
        }
    }

    fn ui_roles(&self, ui: &egui::Ui, all: Rect, t: &Table, v: &RefugeView, seats: &Seats) {
        let p = ui.painter().with_clip_rect(all);
        self.paint_dusk(&p, all);
        pace::animate(ui.ctx(), pace::REST);
        let me = seats.me;
        let blower = me.is_some_and(|m| v.blowers.contains(&(m as u8)));
        let (title, text, ink) = match (me, blower) {
            (None, _) => (
                tr("La nuit tombe").to_string(),
                tr("Tu regardes cette partie.").to_string(),
                Color32::WHITE,
            ),
            (_, true) => (
                tr("Tu es Souffleur").to_string(),
                tr("Éteins les autres sans te faire voir. Les cheminées te cachent.").to_string(),
                theme::DANGER,
            ),
            _ => (
                tr("Tu es une flamme").to_string(),
                match v.count {
                    1 => tr("Un Souffleur se cache parmi vous. Fais tes corvées et ouvre l'œil.")
                        .to_string(),
                    n => tf!(
                        "{} Souffleurs se cachent parmi vous. Fais tes corvées et ouvre l'œil.",
                        n
                    ),
                },
                theme::HEART,
            ),
        };
        let k = motion::appears(ui.ctx(), ui.id().with("rôle"), 0.9).map_or(1.0, motion::glide);
        let middle = Align2::CENTER_CENTER;
        let size = (all.width() / 15.0).clamp(28.0, 58.0);
        let c = all.center();
        let high = pos2(c.x, all.top() + all.height() * 0.17);
        lobby::halo(&p, high, vec2(size * 7.0, size * 2.4), ink, 0.25 * k);
        p.text(
            high,
            middle,
            title,
            theme::title_font(size),
            ink.gamma_multiply(k),
        );
        let under = high + vec2(0.0, size * 0.95);
        note(&p, under, all, &text, PLATE, Color32::WHITE);
        if let Setup::Refuge(s) = &t.setup {
            let low = under + vec2(0.0, 58.0);
            let font = FontId::proportional(15.0);
            p.text(low, middle, voice_hint(s.voices), font, theme::ON_SCENE);
        }
        // Les Souffleurs se reconnaissent ; une flamme voit tout le monde.
        let who: Vec<usize> = if blower {
            v.blowers.iter().map(|i| usize::from(*i)).collect()
        } else {
            (0..seats.all.len()).collect()
        };
        let foot = all.top() + all.height() * 0.72;
        let tall = (all.height() * 0.27).min(all.width() / 5.0);
        self.ui_row(ui, &p, (all, foot, tall * k.max(0.05)), &who, seats, |_| {
            ink
        });
    }

    /// Des flammes côte à côte, avec leur nom.
    fn ui_row(
        &self,
        ui: &egui::Ui,
        p: &egui::Painter,
        (all, foot, tall): (Rect, f32, f32),
        who: &[usize],
        seats: &Seats,
        ink: impl Fn(usize) -> Color32,
    ) {
        let n = who.len().max(1) as f32;
        let step = ((all.width() - 40.0) / n).min(tall * 1.05);
        let tall = tall.min(step * 1.25);
        for (place, i) in who.iter().enumerate() {
            let x = all.center().x + (place as f32 - (n - 1.0) / 2.0) * step;
            self.pose(p, seats, *i, pos2(x, foot), tall, false);
            let name = seats.name(*i);
            label(ui, p, pos2(x, foot + 20.0), &name, ink(*i), step - 4.0);
        }
    }

    fn ui_meeting(&mut self, ui: &mut egui::Ui, all: Rect, v: &RefugeView, seats: &Seats) {
        let p = ui.painter().with_clip_rect(all);
        self.paint_dusk(&p, all);
        pace::animate(ui.ctx(), pace::REST);
        let name = |i: Option<u8>| i.map_or(String::new(), |i| seats.name(usize::from(i)));
        let me = seats.me.map(|m| m as u8);
        let verdict = v.phase == RefugePhase::Verdict;
        let title = match (verdict, v.chased, v.was_blower) {
            (true, None, _) => tr("Personne n'est chassé").to_string(),
            (true, who, Some(true)) => tf!("{} soufflait !", name(who)),
            (true, who, Some(false)) => tf!("{} ne soufflait pas…", name(who)),
            (true, who, None) => tf!("{} quitte le refuge", name(who)),
            _ => match v.found {
                Some(i) => tf!(
                    "{} a trouvé les cendres de {}",
                    name(v.caller),
                    name(Some(i))
                ),
                None => tf!("{} a sonné la cloche", name(v.caller)),
            },
        };
        let size = (all.width() / 26.0).clamp(19.0, 32.0);
        let font = theme::title_font(size);
        let laid = emoji::fit(ui, &title, &font, Color32::WHITE, all.width() - 40.0);
        let from = pos2(
            all.center().x - laid.galley.size().x / 2.0,
            all.top() + 14.0,
        );
        p.galley(from, laid.galley.clone(), Color32::WHITE);
        laid.paint(ui, from);
        let voted = me.is_some_and(|m| v.voted.contains(&m));
        let gone = me.is_none_or(|m| v.gone.contains(&m));
        let sub = if verdict {
            tr("Les voix de chacun sont sous les noms").to_string()
        } else if me.is_none() {
            tr("Tu regardes cette partie.").to_string()
        } else if gone {
            tr("Tu es éteint : tu écoutes, mais tu ne votes plus.").to_string()
        } else if voted {
            tr("Tu as voté. On attend les autres.").to_string()
        } else {
            tr("Qui a soufflé ? Parlez-en, puis choisis quelqu'un.").to_string()
        };
        let font = FontId::proportional(15.0);
        let at = pos2(all.center().x, from.y + laid.galley.size().y + 14.0);
        p.text(at, Align2::CENTER_CENTER, sub, font, theme::ON_SCENE);
        let may = !verdict && !voted && !gone;

        // Une carte par personne.
        let foot = if may { 76.0 } else { 20.0 };
        let area = Rect::from_min_max(
            pos2(all.left() + 16.0, at.y + 18.0),
            pos2(all.right() - 16.0, all.bottom() - foot),
        );
        let n = seats.all.len();
        let gap = 10.0;
        // Autant de colonnes qu'il faut pour des cartes les plus grandes possibles.
        let sized = |cols: usize| {
            let rows = n.div_ceil(cols) as f32;
            let w = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
            let h = (area.height() - gap * (rows - 1.0)) / rows;
            (w.min(230.0), h.min(190.0))
        };
        let good = |c: &usize| {
            let (w, h) = sized(*c);
            (w.min(h * 1.15) * 100.0) as i32
        };
        let cols = (1..=n.max(1)).max_by_key(good).unwrap_or(1);
        let (w, h) = sized(cols);
        let rows = n.div_ceil(cols);
        let high = rows as f32 * (h + gap) - gap;
        for i in 0..n {
            let seat = i as u8;
            let row = i / cols;
            let here = if row + 1 == rows {
                n - row * cols
            } else {
                cols
            };
            let wide = here as f32 * (w + gap) - gap;
            let corner = pos2(
                all.center().x - wide / 2.0 + (i % cols) as f32 * (w + gap),
                area.top() + (area.height() - high).max(0.0) / 2.0 + row as f32 * (h + gap),
            );
            let card = Rect::from_min_size(corner, vec2(w, h));
            let out = v.gone.contains(&seat) && v.chased != Some(seat);
            let picked = self.play.night.choice == Some(Some(seat));
            let sense = if may && !out {
                egui::Sense::click()
            } else {
                egui::Sense::hover()
            };
            let r = ui.interact(card, ui.id().with(("vote", i)), sense);
            let hot = if may && !out {
                motion::hover(ui, &r)
            } else {
                0.0
            };
            let fill = theme::mix(look::rgb(0x33222b), look::rgb(0x4d3340), hot);
            p.rect_filled(
                card,
                18.0,
                fill.gamma_multiply(if out { 0.55 } else { 0.96 }),
            );
            let chased = v.chased == Some(seat);
            if picked || chased {
                let line = Stroke::new(3.5_f32, theme::ORANGE);
                p.rect_stroke(card, 18.0, line, egui::StrokeKind::Inside);
            }
            let tall = (h - 52.0).min(w * 0.72);
            let ground = pos2(card.center().x, card.top() + 12.0 + tall);
            if out {
                ashes(
                    &p,
                    ground - vec2(0.0, tall * 0.2),
                    tall * 0.62,
                    seats,
                    i,
                    0.0,
                );
            } else {
                self.pose(&p, seats, i, ground, tall, false);
                let head = ground - vec2(0.0, tall * 0.45);
                seats.spot(&p, i, head, tall * 0.42, false);
            }
            let ink = match v.blowers.contains(&seat) {
                true => theme::DANGER,
                false if out => Color32::from_white_alpha(120),
                false => Color32::WHITE,
            };
            let font = theme::bold_font(14.0);
            let text = seats.name(i);
            let laid = emoji::fit(ui, &text, &font, ink, w - 16.0);
            let from = pos2(
                card.center().x - laid.galley.size().x / 2.0,
                card.bottom() - 37.0,
            );
            p.galley(from, laid.galley.clone(), ink);
            laid.paint(ui, from);
            let under = pos2(card.center().x, card.bottom() - 11.0);
            let small = FontId::proportional(12.5);
            let middle = Align2::CENTER_CENTER;
            if verdict {
                // Qui a voté pour cette personne.
                let by: Vec<usize> = (v.ballots.iter())
                    .filter(|b| b.1 == Some(seat))
                    .map(|b| usize::from(b.0))
                    .collect();
                let step = ((w - 24.0) / by.len().max(1) as f32).min(21.0);
                for (k, i) in by.iter().enumerate() {
                    let x = under.x + (k as f32 - (by.len() as f32 - 1.0) / 2.0) * step;
                    seats.flame_as(ui, *i, pos2(x, under.y - 1.0), 8.5, false);
                }
            } else if out {
                p.text(under, middle, tr("Éteint"), small, theme::ON_SCENE);
            } else if v.voted.contains(&seat) {
                p.text(under, middle, tr("A voté"), small, GREEN);
            }
            if v.caller == Some(seat) && !verdict {
                let at = card.right_top() + vec2(-18.0, 18.0);
                icons::paint(&p, icons::MEGAPHONE, at, 17.0, theme::HEART);
            }
            if r.clicked() {
                self.effects(&["choix"]);
                self.play.night.choice = Some(Some(seat));
            }
        }
        if !may {
            return;
        }
        let low = Rect::from_center_size(
            pos2(all.center().x, all.bottom() - 38.0),
            vec2((all.width() - 28.0).min(470.0), 48.0),
        );
        let row = egui::Layout::left_to_right(egui::Align::Center);
        let mut row = ui.new_child(egui::UiBuilder::new().max_rect(low).layout(row));
        row.spacing_mut().item_spacing.x = 10.0;
        let side = |ui: &mut egui::Ui, part: f32, b: Btn| {
            let size = vec2((low.width() - 10.0) * part, 48.0);
            ui.allocate_ui(size, |ui| b.wide().show(ui)).inner
        };
        let choice = self.play.night.choice.flatten();
        let text = match choice {
            Some(i) => tf!("Chasser {}", seats.name(usize::from(i))),
            None => tr("Choisis quelqu'un").to_string(),
        };
        if side(&mut row, 0.62, Btn::main(&text).enabled(choice.is_some())) {
            self.deed(RefugeAct::Vote(choice));
        }
        if side(&mut row, 0.38, Btn::plain(tr("Ne chasser personne"))) {
            self.deed(RefugeAct::Vote(None));
        }
    }

    // -- Le matin ------------------------------------------------------------------

    fn ui_dawn(&mut self, ui: &mut egui::Ui, all: Rect, t: &Table, v: &RefugeView, seats: &Seats) {
        let p = ui.painter().with_clip_rect(all);
        self.paint_dusk(&p, all);
        pace::animate(ui.ctx(), pace::REST);
        let Some(ending) = v.ending else { return };
        let won = ending.flames_won();
        let (title, ink) = if won {
            (tr("Les flammes gagnent !"), theme::HEART)
        } else {
            (tr("Les Souffleurs gagnent !"), theme::DANGER)
        };
        let why = match ending {
            Ending::Chores => {
                tr("Toutes les corvées sont faites : le grand feu tiendra jusqu'au matin.")
            }
            Ending::Chased => tr("Plus aucun Souffleur dans le refuge."),
            Ending::Outnumbered => tr("Il ne reste plus assez de flammes pour leur résister."),
            Ending::Storm => tr("Personne n'a tenu les volets : la tempête a éteint le grand feu."),
        };
        let pot = self.pot_text(t, &[]).unwrap_or_default();
        let why = format!("{why} {pot}");
        let why = why.trim_end();
        let size = (all.width() / 20.0).clamp(24.0, 46.0);
        let at = pos2(all.center().x, all.top() + 24.0 + size * 0.6);
        let middle = Align2::CENTER_CENTER;
        lobby::halo(&p, at, vec2(size * 7.0, size * 2.0), ink, 0.25);
        p.text(at, middle, title, theme::title_font(size), ink);
        let under = at + vec2(0.0, size * 1.12);
        note(&p, under, all, why, PLATE, Color32::WHITE);
        let blows = |i: &usize| v.blowers.contains(&(*i as u8));
        let blowers: Vec<usize> = (0..seats.all.len()).filter(blows).collect();
        let flames: Vec<usize> = (0..seats.all.len()).filter(|i| !blows(i)).collect();
        // Les gagnants devant, plus grands.
        let room = all.bottom() - 86.0 - under.y - 30.0;
        let mut rows = [
            (blowers, tr("Souffleurs"), theme::DANGER),
            (flames, tr("Flammes"), theme::HEART),
        ];
        if won {
            rows.reverse();
        }
        let mut top = under.y + 34.0;
        for (n, (who, name, ink)) in rows.into_iter().enumerate() {
            let part = room * if n == 0 { 0.56 } else { 0.44 };
            p.text(
                pos2(all.center().x, top),
                middle,
                name,
                theme::bold_font(15.0),
                ink,
            );
            let tall = (part - 62.0).max(30.0);
            let foot = top + 14.0 + tall;
            self.ui_row(ui, &p, (all, foot, tall), &who, seats, |i| {
                if v.gone.contains(&(i as u8)) {
                    Color32::from_white_alpha(130)
                } else {
                    Color32::WHITE
                }
            });
            top += part;
        }
        let host = self.hosts(t);
        let low = pos2(all.center().x, all.bottom() - 40.0);
        if host {
            let low = Rect::from_center_size(low, vec2(300.0, 48.0));
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(low));
            if Btn::main(tr("Rejouer"))
                .icon(icons::REFRESH)
                .wide()
                .show(&mut row)
            {
                self.act(Act::Again);
            }
        } else {
            let text = tr("Le gérant de la partie peut en relancer une.");
            p.text(
                low,
                middle,
                text,
                FontId::proportional(15.0),
                Color32::WHITE,
            );
        }
    }
}

/// Un texte dans sa pastille, gardé dans la zone. Rend la hauteur prise.
pub(super) fn note(
    p: &egui::Painter,
    at: Pos2,
    all: Rect,
    text: &str,
    fill: Color32,
    ink: Color32,
) -> f32 {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        theme::bold_font(14.5),
        ink,
        (all.width() - 60.0).min(620.0),
    );
    job.halign = egui::Align::Center;
    let galley = p.layout_job(job);
    let size = galley.size();
    let rect = Rect::from_center_size(at, size + vec2(26.0, 12.0));
    let rect = rect.translate(vec2(0.0, (size.y - 18.0).max(0.0) / 2.0));
    p.rect_filled(rect, 14.0, fill);
    p.galley(pos2(rect.center().x, rect.top() + 6.0), galley, ink);
    rect.height()
}

/// Le nom de quelqu'un, sous ses pieds.
fn label(ui: &egui::Ui, p: &egui::Painter, at: Pos2, name: &str, ink: Color32, room: f32) {
    let font = theme::bold_font(12.5);
    let laid = emoji::fit(ui, name, &font, ink, room.max(24.0));
    let size = laid.galley.size();
    let rect = Rect::from_center_size(at, size + vec2(12.0, 3.0));
    p.rect_filled(rect, rect.height() / 2.0, PLATE.gamma_multiply(0.85));
    let from = at - size / 2.0;
    p.galley(from, laid.galley.clone(), ink);
    laid.paint_clipped(ui, from, p.clip_rect());
}

/// Une flamme éteinte : une volute pâle, avec ses yeux.
fn smoke(p: &egui::Painter, foot: Pos2, size: f32, color: Color32, t: f32) {
    let sway = if motion::calm() { 0.0 } else { (t * 1.7).sin() };
    let center = foot - vec2(0.0, size * (0.5 + 0.05 * sway));
    let pale = theme::mix(color, Color32::from_rgb(0xdd, 0xe4, 0xf2), 0.65);
    blaze::flame(
        p,
        center,
        size * 0.36,
        1.0,
        sway * 0.3,
        pale.gamma_multiply(0.42),
    );
    for side in [-1.0, 1.0] {
        let eye = center + vec2(side * size * 0.12, size * 0.06);
        p.circle_filled(eye, size * 0.045, theme::INK.gamma_multiply(0.7));
    }
}

/// Ce qui reste de quelqu'un : un tas de cendres, et des braises à sa couleur.
pub(super) fn ashes(p: &egui::Painter, at: Pos2, unit: f32, seats: &Seats, i: usize, t: f32) {
    let color = seats.sitter(i, false).map_or(theme::ORANGE, |s| s.1);
    let heap = [
        (0.0, 0.0, 0.34, 0x4a434c),
        (-0.3, 0.07, 0.2, 0x37313a),
        (0.3, 0.08, 0.22, 0x37313a),
        (0.05, -0.14, 0.22, 0x6b626d),
    ];
    for (x, y, r, ink) in heap {
        p.circle_filled(at + vec2(x, y) * unit, r * unit, look::rgb(ink));
    }
    for (x, y, r) in [(-0.16, 0.02, 0.08), (0.12, -0.08, 0.1), (0.24, 0.1, 0.06)] {
        p.circle_filled(at + vec2(x, y) * unit, r * unit, color);
    }
    if motion::calm() || t == 0.0 {
        return;
    }
    for n in 0..3 {
        let k = (t * 0.45 + n as f32 / 3.0).fract();
        let x = ((t + n as f32 * 2.0) * 1.6).sin() * 0.12;
        let puff = at + vec2(x, -0.2 - k * 0.9) * unit;
        let grey = Color32::from_white_alpha((70.0 * (1.0 - k)) as u8);
        p.circle_filled(puff, (0.08 + 0.14 * k) * unit, grey);
    }
}

/// La nuit autour de moi : elle s'arrête où porte ma lumière, et derrière les murs.
fn fog(p: &egui::Painter, all: Rect, lens: Lens, sight: f32) {
    let c = lens.chart;
    let at = lens.at;
    let mut angles: Vec<f32> = (0..160).map(|n| n as f32 / 160.0 * TAU).collect();
    for (x, y) in c.corners(at, sight) {
        let a = (y - at.1).atan2(x - at.0).rem_euclid(TAU);
        angles.extend([a - 0.0006, a, a + 0.0006]);
    }
    angles.sort_by(f32::total_cmp);
    let edge = (all.width() + all.height()) / lens.unit;
    let dark = |k: f32| DARK.gamma_multiply(0.93 * k.clamp(0.0, 1.0));
    let soft = |d: f32| {
        let k = ((d / sight - 0.55) / 0.45).clamp(0.0, 1.0);
        k * k * (3.0 - 2.0 * k)
    };
    let mut mesh = Mesh::default();
    const RINGS: u32 = 6;
    for a in &angles {
        let dir = (a.cos(), a.sin());
        let (free, above) = c.ray(at, dir, sight);
        // La façade d'un mur se voit d'en bas.
        let more = if above {
            (1.02 / dir.1.abs().max(0.12)).min(sight)
        } else {
            0.12
        };
        let end = (free + more).min(sight.max(free));
        let rings = [
            (end * 0.5, soft(end * 0.5)),
            (end * 0.75, soft(end * 0.75)),
            (end * 0.9, soft(end * 0.9)),
            (end, soft(end)),
            (end + 0.22, 1.0),
            (edge.max(end + 1.0), 1.0),
        ];
        for (d, k) in rings {
            let spot = lens.see((at.0 + dir.0 * d, at.1 + dir.1 * d));
            mesh.colored_vertex(spot, dark(k));
        }
    }
    let n = angles.len() as u32;
    for i in 0..n {
        let j = (i + 1) % n;
        for r in 0..RINGS - 1 {
            let (a, b) = (i * RINGS + r, j * RINGS + r);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    }
    p.add(mesh);
}

/// Sur la carte du jeu : la grande salle, trois flammes, et celle qui souffle.
pub fn art(p: &egui::Painter, rect: Rect, place: Place) {
    let p = &p.with_clip_rect(rect.intersect(p.clip_rect()));
    let u = rect.height() / 150.0;
    p.rect_filled(rect, 20.0, DARK);
    let small = match place {
        Place::Refuge => "refuge-mini.webp",
        Place::Lighthouse => "phare-mini.webp",
        Place::Station => "gare-mini.webp",
    };
    parlor::backdrop(p, rect, 20.0, small);
    let at = |x: f32, y: f32| rect.center() + vec2(x, y) * u;
    let eyes = |c: Pos2, r: f32, ink: Color32| {
        for side in [-1.0, 1.0] {
            p.circle_filled(c + vec2(side * r * 0.36, r * 0.12), r * 0.14, ink);
        }
    };
    for (x, y, ink) in [
        (-74.0, 18.0, 0xf2b84b),
        (-34.0, 34.0, 0x2f9c86),
        (32.0, 32.0, 0x7cc4ff),
    ] {
        let c = at(x, y);
        blaze::flame(p, c, 19.0 * u, 1.0, 0.0, look::rgb(ink));
        eyes(c, 19.0 * u, theme::INK);
    }
    // Celle-là se cache dans l'ombre.
    let c = at(80.0, 14.0);
    lobby::halo(p, c, vec2(44.0, 40.0) * u, DARK, 0.9);
    blaze::flame(p, c, 23.0 * u, 1.0, 0.12, look::rgb(0x2a1a2e));
    eyes(c, 23.0 * u, theme::DANGER);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::en_for_tests as known;

    /// Les noms de la carte viennent d'un fichier : ils se traduisent aussi.
    #[test]
    fn the_chart_is_translated() {
        let mut missing: Vec<&str> = vec![];
        for c in Place::ALL.map(chart) {
            let rooms = c.rooms.iter().map(|r| r.name.as_str());
            let chores = c.chores.iter().map(|c| c.name.as_str());
            missing.extend(rooms.chain(chores).filter(|n| !known(n)));
        }
        assert!(missing.is_empty(), "sans anglais : {missing:#?}");
    }
}

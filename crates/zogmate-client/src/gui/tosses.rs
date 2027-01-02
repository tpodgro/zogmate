//! Lancer un objet sur un joueur : il vole d'une flamme à l'autre, puis s'écrase,
//! rebondit ou se renverse. `web/tosses.js` fait la même chose.
//!
//! Les flammes se trouvent comme pour les réactions (`Seats::spot`).

use super::cheers::{self, Spot};
use super::games::Seats;
use super::i18n::tr;
use super::settings::Blocked;
use super::theme::{self, pal};
use super::{ServerView, emoji, icons, motion, pace};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};
use zogmate_proto::games::{Felt, Stage, THROW_EVERY, THROWS, Table};
use zogmate_proto::refuge::RefugePhase;
use zogmate_proto::wolves::WolfPhase;

const EVERY: Duration = Duration::from_millis(THROW_EVERY);
/// Le vol, puis ce qui suit l'arrivée, en secondes.
const FLIGHT: f32 = 0.7;
const AFTER: f32 = 1.9;
/// Objets à l'écran au plus : les plus anciens s'en vont.
const MOST: usize = 16;
const PER_ROW: usize = 6;

/// Ce qui arrive quand l'objet touche.
#[derive(Clone, Copy, PartialEq)]
enum Crash {
    /// S'écrase et coule : sa couleur, et celle de son cœur.
    Splat(u32, u32),
    /// Reste sur la tête, puis glisse.
    Slip,
    /// Rebondit et tombe.
    Bounce,
    /// Se renverse au-dessus de la flamme.
    Pour,
    Boom,
    /// Un cadeau : il reste là, et ceci s'en échappe.
    Gift(&'static str),
}

fn crash(item: &str) -> Crash {
    match item {
        "🍌" => Crash::Slip,
        "🍅" => Crash::Splat(0xe23b2e, 0xb3211c),
        "🥚" => Crash::Splat(0xfff6e0, 0xffc233),
        "🥧" => Crash::Splat(0xffeccb, 0xd99a55),
        "💩" => Crash::Splat(0x7a4a2b, 0x5a3420),
        "🪣" => Crash::Pour,
        "💣" => Crash::Boom,
        "🌹" => Crash::Gift("🌸"),
        "💋" => Crash::Gift("💖"),
        "🍺" => Crash::Gift("✨"),
        _ => Crash::Bounce,
    }
}

impl Crash {
    /// Son bruitage, dans `styles.json`.
    fn sound(self) -> &'static str {
        match self {
            Crash::Splat(..) => "splash",
            Crash::Slip | Crash::Bounce => "choc",
            Crash::Pour => "eau",
            Crash::Boom => "boum",
            Crash::Gift(_) => "tendre",
        }
    }

    /// Où il touche, en rayons depuis le milieu de la flamme.
    fn hits(self) -> Vec2 {
        match self {
            Crash::Slip => vec2(0.0, -0.85),
            Crash::Pour => vec2(0.0, -1.3),
            _ => vec2(0.0, -0.1),
        }
    }
}

struct Toss {
    /// Qui lance et qui reçoit, par identité.
    from: String,
    to: String,
    item: String,
    at: Instant,
    landed: bool,
}

#[derive(Default)]
pub struct Tosses {
    live: Vec<Toss>,
    /// Mon dernier objet.
    sent: Option<Instant>,
    /// Celui que je tiens, le temps de choisir sur qui.
    held: Option<&'static str>,
}

/// Ce qu'on choisit sur la flamme d'un joueur.
pub enum Aimed {
    Throw(usize, &'static str),
    /// Ignorer ses objets, ou les revoir.
    Ignore(usize),
}

/// Peut-on lancer ici, en ce moment ? Comme pour une réaction, sauf qui a perdu.
pub fn allowed(v: &ServerView, t: &Table, felt: &Felt) -> bool {
    let plays = t.me.is_some_and(|me| !t.lost(felt, me.into()));
    v.protocol >= 45 && plays && cheers::allowed(v) && cheers::fair(t)
}

/// La ligne d'un menu qui ignore les objets de quelqu'un. Vrai si cliquée.
pub fn ignore_item(ui: &mut egui::Ui, on: bool) -> bool {
    icons::check(ui, icons::BLOCK, tr("Ignorer ses objets"), on)
        .on_hover_text(tr(
            "Pendant les jeux, tu ne verras ni n'entendras plus ce que cette personne lance",
        ))
        .clicked()
}

/// Ceux que je peux viser : qui a perdu ne pourrait pas répondre.
fn targets(t: &Table, felt: &Felt) -> Vec<usize> {
    let gone = |i: usize| match &t.stage {
        Stage::Refuge(r) => r.phase != RefugePhase::Over && r.gone.contains(&(i as u8)),
        Stage::Wolves(w) => w.phase != WolfPhase::Over && w.dead.contains(&(i as u8)),
        _ => false,
    };
    let me = t.me.map(usize::from);
    let all = t.seats.iter().enumerate();
    all.filter(|(i, s)| s.here && Some(*i) != me && !gone(*i) && !t.lost(felt, *i))
        .map(|(i, _)| i)
        .collect()
}

impl Tosses {
    pub fn hear(&mut self, from: String, to: String, item: String) {
        if self.live.len() >= MOST {
            self.live.remove(0);
        }
        self.live.push(Toss {
            from,
            to,
            item,
            at: Instant::now(),
            landed: false,
        });
    }

    /// Je viens de lancer : le délai repart.
    pub fn sent(&mut self) {
        self.sent = Some(Instant::now());
        self.held = None;
    }

    fn grid(&self, ui: &mut egui::Ui) -> Option<&'static str> {
        let wait = self.sent.map(|at| at.elapsed()).filter(|t| *t < EVERY);
        if let Some(since) = wait {
            let left = (EVERY - since).as_secs_f32().ceil();
            let text = tf!("Prochain objet dans {} s", left);
            ui.label(egui::RichText::new(text).size(13.0).color(pal().dim));
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let mut chosen = None;
        ui.add_enabled_ui(wait.is_none(), |ui| {
            for row in THROWS.chunks(PER_ROW) {
                ui.horizontal(|ui| {
                    for e in row {
                        if emoji::emoji_button(ui, e, 30.0, tr("Lancer cet objet")) {
                            chosen = Some(*e);
                        }
                    }
                });
            }
        });
        chosen
    }

    /// Sous les réactions : un objet, puis sur qui. À deux, la cible est toute trouvée.
    pub fn menu(
        &mut self,
        ui: &mut egui::Ui,
        t: &Table,
        felt: &Felt,
    ) -> Option<(usize, &'static str)> {
        let all = targets(t, felt);
        if all.is_empty() {
            return None;
        }
        ui.add_space(6.0);
        let title = |ui: &mut egui::Ui, text: &str| {
            ui.label(egui::RichText::new(text).size(13.0).color(pal().dim));
        };
        title(ui, tr("Lancer un objet"));
        if let Some(item) = self.grid(ui) {
            if let [only] = all[..] {
                return Some((only, item));
            }
            self.held = Some(item);
        }
        let item = self.held?;
        ui.add_space(4.0);
        let ask = format!("{item} {}", tr("Sur qui ?"));
        emoji::paragraph(ui, &ask, 13.0, pal().dim);
        let mut chosen = None;
        for i in all {
            if person(ui, &t.seats[i].name) {
                chosen = Some((i, item));
            }
        }
        chosen
    }

    /// Le menu s'est fermé : je ne tiens plus rien.
    pub fn drop_held(&mut self) {
        self.held = None;
    }

    /// Un clic sur la flamme d'un joueur propose les objets, si je `may` lancer ; un
    /// clic droit, d'ignorer les siens.
    pub fn aim(
        &mut self,
        ui: &egui::Ui,
        t: &Table,
        felt: &Felt,
        seats: &Seats,
        may: bool,
        blocked: &BTreeMap<String, Blocked>,
    ) -> Option<Aimed> {
        let all = if may { targets(t, felt) } else { vec![] };
        let me = t.me.map(usize::from);
        let someone = |i: usize| Some(i) != me && t.seats.get(i).is_some_and(|s| !s.robot());
        let mut chosen = None;
        for spot in seats
            .spots
            .borrow()
            .iter()
            .filter(|s| all.contains(&s.seat) || someone(s.seat))
        {
            let rect = Rect::from_center_size(spot.center, Vec2::splat(spot.r * 2.0));
            let id = ui.id().with(("viser", spot.seat));
            let r = ui.interact(rect, id, egui::Sense::click());
            let name = seats.name(spot.seat);
            if someone(spot.seat) {
                let on = blocked.get(&t.seats[spot.seat].identity);
                let on = on.is_some_and(|b| b.tosses);
                egui::Popup::context_menu(&r)
                    .id(id.with("ignorer"))
                    .show(|ui| {
                        emoji::title(ui, &name, 14.5);
                        if ignore_item(ui, on) {
                            chosen = Some(Aimed::Ignore(spot.seat));
                            ui.close();
                        }
                    });
            }
            if !all.contains(&spot.seat) {
                continue;
            }
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hovered() {
                let ink = Color32::WHITE.gamma_multiply(0.45);
                let ring = Stroke::new(2.0_f32, ink);
                ui.painter().circle_stroke(spot.center, spot.r * 1.12, ring);
            }
            egui::Popup::menu(&r).show(|ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(2.0);
                if let Some(item) = self.grid(ui) {
                    chosen = Some(Aimed::Throw(spot.seat, item));
                    ui.close();
                }
            });
            r.on_hover_text(tf!("Lancer un objet sur {}", name));
        }
        chosen
    }

    /// De combien la flamme de cette place recule sous le choc, en rayons.
    pub fn jolt(&self, seats: &Seats, seat: usize) -> Vec2 {
        let Some(who) = seats.all.get(seat).filter(|_| !motion::calm()) else {
            return Vec2::ZERO;
        };
        let hits = self.live.iter().filter(|t| t.to == who.identity);
        hits.filter(|t| !matches!(crash(&t.item), Crash::Gift(_)))
            .map(|t| t.at.elapsed().as_secs_f32() - FLIGHT)
            .filter(|age| (0.0..0.8).contains(age))
            .map(|age| vec2((age * 34.0).sin() * 0.24, 0.06) * (-age * 6.0).exp())
            .fold(Vec2::ZERO, |a, b| a + b)
    }

    /// Peint les objets. Rend les lignes prises en haut du jeu, et les bruitages de
    /// ceux qui viennent de toucher.
    pub fn show(&mut self, ui: &egui::Ui, area: Rect, seats: &Seats) -> (f32, Vec<&'static str>) {
        let whole = Duration::from_secs_f32(FLIGHT + AFTER);
        self.live.retain(|t| t.at.elapsed() < whole);
        let (mut line, mut sounds) = (0.0, vec![]);
        if self.live.is_empty() {
            return (line, sounds);
        }
        let calm = motion::calm();
        let spots = seats.spots.borrow();
        let seat_of = |who: &str| seats.all.iter().position(|s| s.identity == who);
        let spot_of = |seat: usize| spots.iter().find(|s| s.seat == seat);
        let p = ui.painter().with_clip_rect(area);
        for toss in &mut self.live {
            let (Some(from), Some(to)) = (seat_of(&toss.from), seat_of(&toss.to)) else {
                continue;
            };
            let age = toss.at.elapsed().as_secs_f32();
            let kind = crash(&toss.item);
            if !toss.landed && (calm || age >= FLIGHT) {
                toss.landed = true;
                sounds.push(kind.sound());
            }
            let Some(spot) = spot_of(to) else {
                // Sa flamme n'est pas à l'écran : on dit qui lance quoi sur qui.
                let text = format!("{} → {}", seats.name(from), seats.name(to));
                cheers::named(ui, area, line, &text, &toss.item, 1.0);
                line += 1.0;
                continue;
            };
            let side = (spot.r * 1.35).clamp(28.0, 76.0);
            let hit = spot.center + kind.hits() * spot.r;
            if calm {
                let still = (hit, side, 0.0);
                emoji::paint_turned(&p, &toss.item, still, Color32::WHITE);
                continue;
            }
            let start = spot_of(from).map_or(pos2(area.center().x, area.top()), |s| s.center);
            let way = if hit.x < start.x { -1.0 } else { 1.0 };
            if age < FLIGHT {
                let k = age / FLIGHT;
                let high = (start.distance(hit) * 0.3).clamp(30.0, 140.0);
                let at = start.lerp(hit, k) - vec2(0.0, (k * PI).sin() * high);
                let size = side * (0.6 + 0.4 * k);
                let turn = (k - 1.0) * TAU * way;
                emoji::paint_turned(&p, &toss.item, (at, size, turn), Color32::WHITE);
            } else {
                land(&p, &toss.item, kind, spot, (hit, side, way), age - FLIGHT);
            }
        }
        if calm {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        } else {
            pace::animate(ui.ctx(), pace::LIVELY);
        }
        (line, sounds)
    }
}

/// Un joueur à viser, sur sa ligne. Vrai si cliqué.
fn person(ui: &mut egui::Ui, name: &str) -> bool {
    let shape = vec2(ui.available_width(), 32.0);
    let (rect, r) = ui.allocate_exact_size(shape, egui::Sense::click());
    if r.hovered() {
        ui.painter().rect_filled(rect, 8.0, pal().hover);
    }
    let from = rect.left_center() + vec2(8.0, 0.0);
    let font = egui::FontId::proportional(15.0);
    emoji::paint_line(ui, from, name, font, pal().strong, rect.width() - 16.0);
    r.clicked()
}

/// De 0 à 1 entre ces deux instants.
fn part(t: f32, from: f32, to: f32) -> f32 {
    ((t - from) / (to - from)).clamp(0.0, 1.0)
}

/// Un nombre de 0 à 1 qui a l'air tiré au hasard, toujours le même pour `n`.
fn chance(n: usize) -> f32 {
    ((n as f32 * 12.9898 + 4.1).sin() * 43758.547).rem_euclid(1.0)
}

/// Ce qu'on voit `t` secondes après le choc.
fn land(
    p: &egui::Painter,
    item: &str,
    kind: Crash,
    spot: &Spot,
    (hit, side, way): (Pos2, f32, f32),
    t: f32,
) {
    let (c, r) = (spot.center, spot.r);
    let white = Color32::WHITE;
    // Tout s'en va en rapetissant.
    let leaves = 1.0 - part(t, AFTER - 0.35, AFTER).powi(2);
    let dot = |at: Pos2, r: f32, ink: Color32| {
        if r > 0.3 {
            p.circle_filled(at, r, ink);
        }
    };
    match kind {
        Crash::Splat(main, heart) => {
            let (main, heart) = (super::look::rgb(main), super::look::rgb(heart));
            let grown = motion::bounce(t / 0.2).max(0.0) * leaves;
            for n in 0..9 {
                // Les éclaboussures.
                let k = part(t, 0.0, 0.5);
                let away = Vec2::angled(TAU * (n as f32 + chance(n)) / 9.0);
                let far = r * (0.6 + 0.9 * chance(n + 20)) * motion::glide(k);
                let at = hit + away * far + vec2(0.0, r * 0.9 * k * k);
                dot(at, r * 0.13 * (1.0 - k), main);
            }
            for n in 0..4 {
                // Les coulures.
                let x = (n as f32 - 1.5) * r * 0.27;
                let long = r * (0.35 + 0.55 * chance(n + 7)) * motion::glide(part(t, 0.15, 1.5));
                let (from, wide) = (hit + vec2(x, r * 0.2), r * 0.13 * grown);
                let to = from + vec2(0.0, (r * 0.15 + long) * grown);
                p.line_segment([from, to], Stroke::new(wide * 1.7, main));
                dot(to, wide, main);
            }
            for n in 0..8 {
                let away = Vec2::angled(TAU * n as f32 / 8.0 + 0.3);
                let size = r * (0.16 + 0.13 * chance(n + 40));
                dot(hit + away * r * 0.42 * grown, size * grown, main);
            }
            dot(hit, r * 0.47 * grown, main);
            dot(hit + vec2(r * 0.05, r * 0.03), r * 0.24 * grown, heart);
            let shine = white.gamma_multiply(0.55);
            dot(hit - vec2(r * 0.2, r * 0.24), r * 0.07 * grown, shine);
        }
        Crash::Slip => {
            knock(p, hit, r, t);
            let sway = (t * 9.0).sin() * 0.3 * (-t * 2.5).exp();
            let u = part(t, 1.1, AFTER).powi(2);
            let at = hit + vec2(way * r * 1.2 * u, r * 1.9 * u);
            let turn = sway + way * u * 2.2;
            emoji::paint_turned(p, item, (at, side * leaves, turn), white);
        }
        Crash::Bounce => {
            knock(p, hit, r, t);
            let gone = 1.0 - part(t, 0.7, 1.0);
            if gone > 0.0 {
                let fall = vec2(-way * r * 2.0 * t, r * (-3.4 * t + 5.2 * t * t));
                let turn = -way * t * 9.0;
                emoji::paint_turned(p, item, (hit + fall, side * gone, turn), white);
            }
        }
        Crash::Pour => {
            let blue = Color32::from_rgb(0x4d, 0xb4, 0xf5);
            for n in 0..22 {
                let k = (t - 0.12 - n as f32 * 0.045) / 0.45;
                if (0.0..1.0).contains(&k) {
                    let x = way * r * 0.2 + (chance(n) - 0.5) * r * (0.5 + k);
                    let at = hit + vec2(x, r * (0.25 + 2.0 * k * k));
                    dot(at, r * (0.09 + 0.1 * chance(n + 9)), blue);
                }
            }
            for n in 0..7 {
                // La vapeur.
                let k = (t - 0.5 - n as f32 * 0.09) / 0.8;
                if (0.0..1.0).contains(&k) {
                    let x = (chance(n + 60) - 0.5) * r * 1.5;
                    let at = c + vec2(x, -r * (0.2 + 1.3 * k));
                    let ink = white.gamma_multiply(0.4 * (1.0 - k));
                    dot(at, r * (0.14 + 0.26 * k), ink);
                }
            }
            let gone = 1.0 - part(t, 1.2, 1.5);
            let turn = way * 2.5 * motion::glide(t / 0.3);
            emoji::paint_turned(p, item, (hit, side * gone, turn), white);
        }
        Crash::Boom => {
            for n in 0..9 {
                let k = motion::glide(t / 1.3);
                let away = Vec2::angled(TAU * (n as f32 + 0.6 * chance(n)) / 9.0);
                let at = c + away * r * (0.3 + 0.95 * k) - vec2(0.0, r * 0.6 * part(t, 0.0, 1.6));
                let ink = Color32::from_gray(70 + (60.0 * chance(n + 3)) as u8);
                let ink = ink.gamma_multiply(0.75 * (1.0 - part(t, 0.4, 1.6)));
                dot(at, r * (0.25 + 0.25 * k), ink);
            }
            let flash = 1.0 - part(t, 0.0, 0.22);
            let light = Color32::from_rgb(0xff, 0xe0, 0x8a).gamma_multiply(0.8 * flash);
            dot(c, r * (1.0 + 0.9 * (1.0 - flash)), light);
            let gone = 1.0 - part(t, 0.4, 0.65);
            let size = r * 2.3 * motion::bounce(t / 0.2).max(0.0) * gone;
            emoji::paint_turned(p, "💥", (c, size, 0.0), white);
        }
        Crash::Gift(spark) => {
            let beat = 1.0 + 0.09 * (t * 9.0).sin().max(0.0);
            let size = side * 0.92 * beat * leaves;
            emoji::paint_turned(p, item, (hit, size, 0.0), white);
            for n in 0..6 {
                let k = (t - n as f32 * 0.16) / 0.95;
                if (0.0..1.0).contains(&k) {
                    let x = (n as f32 - 2.5) * 0.36 + 0.12 * (k * 7.0 + n as f32).sin();
                    let at = c + vec2(r * x, -r * (0.35 + 1.3 * k));
                    let size = side * 0.42 * (k * PI).sin();
                    emoji::paint_turned(p, spark, (at, size, 0.0), white);
                }
            }
        }
    }
}

/// Les traits d'un choc.
fn knock(p: &egui::Painter, at: Pos2, r: f32, t: f32) {
    let k = part(t, 0.0, 0.3);
    if k < 1.0 {
        let line = Stroke::new(r * 0.1 * (1.0 - k), theme::HEART);
        for n in 0..7 {
            let away = Vec2::angled(TAU * n as f32 / 7.0 - PI / 2.0);
            let from = r * (0.5 + 0.5 * k);
            p.line_segment([at + away * from, at + away * (from + r * 0.3)], line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_object_is_drawn_and_heard() {
        for e in THROWS {
            assert_eq!(emoji::find(e).len(), 1, "{e} n'est pas sur la planche");
            let sound = crash(e).sound();
            for kind in [
                zogmate_proto::games::Kind::Draw,
                zogmate_proto::games::Kind::Poker,
                zogmate_proto::games::Kind::Refuge,
            ] {
                assert!(
                    zogmate_client::styles::of(kind).render(sound).is_some(),
                    "{sound}"
                );
            }
            if let Crash::Gift(spark) = crash(e) {
                assert_eq!(emoji::find(spark).len(), 1, "{spark}");
            }
        }
        assert_eq!(emoji::find("💥").len(), 1);
    }

    #[test]
    fn a_crowd_of_objects_stays_small() {
        let mut tosses = Tosses::default();
        for _ in 0..MOST * 2 {
            tosses.hear("ana".into(), "bob".into(), "🍌".into());
        }
        assert_eq!(tosses.live.len(), MOST);
    }
}

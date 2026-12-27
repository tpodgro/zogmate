//! Les deux décors de Gribouille : l'atelier où l'on choisit son mot, et le podium
//! de la fin, que le poker partage. L'image est préparée d'avance ; les flammes, les
//! mots et les confettis se posent dessus.

use super::games::Seats;
use super::{App, lobby, motion, parlor, theme};
use crate::flame::Mood;
use eframe::egui::{self, Align2, Color32, Mesh, Pos2, Rect, Shape, Stroke};
use egui::{Vec2, pos2, vec2};
use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};
use zogmate_server::scenes;

const PLUM: Color32 = Color32::from_rgb(0x24, 0x10, 0x19);
/// La peinture de chaque feuille.
const PAINTS: [Color32; 3] = [
    theme::ORANGE,
    Color32::from_rgb(0xf2, 0xb8, 0x4b),
    Color32::from_rgb(0x2f, 0x9c, 0x86),
];
const PAPERS: [Color32; 6] = [
    PAINTS[0],
    PAINTS[1],
    PAINTS[2],
    Color32::from_rgb(0x7c, 0xc4, 0xff),
    Color32::from_rgb(0xf0, 0x8f, 0xc0),
    Color32::from_rgb(0xff, 0xf3, 0xdf),
];

/// Un point de l'image, de 0 à 1.
type Spot = [f32; 2];

/// Ce qu'une image dit d'elle-même.
#[derive(serde::Deserialize)]
struct Plan {
    #[serde(rename = "taille")]
    size: Spot,
    #[serde(rename = "ampoules")]
    bulbs: Vec<Spot>,
    /// Le dessus des marches, la première d'abord, et une unité de la scène.
    #[serde(rename = "marches", default)]
    steps: Vec<[f32; 3]>,
    /// Les coins des feuilles, depuis celui en haut à gauche.
    #[serde(rename = "feuilles", default)]
    sheets: Vec<[Spot; 4]>,
    /// Où se tient celui qui dessine.
    #[serde(rename = "place", default)]
    stand: [f32; 3],
}

fn plan(name: &str) -> Plan {
    let plan = scenes::game(name).expect("plan du décor");
    serde_json::from_slice(plan).expect("plan du décor")
}

fn atelier() -> &'static Plan {
    static PLAN: OnceLock<Plan> = OnceLock::new();
    PLAN.get_or_init(|| plan("atelier.json"))
}

fn podium() -> &'static Plan {
    static PLAN: OnceLock<Plan> = OnceLock::new();
    PLAN.get_or_init(|| plan("podium.json"))
}

/// Les noms s'écrivent au pied des marches.
const NAMES: f32 = 0.772;

/// Le podium entre le titre et ce qui est écrit dessous, sans couper les gagnants.
fn podium_rect(area: Rect) -> Rect {
    let [w, h] = podium().size;
    let ratio = w / h;
    let (w, h) = (area.width(), area.height());
    let high = h
        .max(w / ratio)
        .min(w / 0.5 / ratio)
        .min((h - 216.0).max(150.0) / 0.5)
        .min((h - 146.0).max(150.0) / NAMES);
    let top = (h - 146.0 - high * NAMES).min(0.0);
    let size = vec2(high * ratio, high);
    Rect::from_min_size(area.min + vec2((w - size.x) / 2.0, top), size)
}

/// L'atelier : à l'étroit, on s'approche des trois feuilles.
fn atelier_rect(area: Rect) -> Rect {
    let [w, h] = atelier().size;
    let ratio = w / h;
    let near = egui::lerp(1.27..=1.0, ((area.width() - 420.0) / 240.0).clamp(0.0, 1.0));
    let wide = area.width().max(area.height() * ratio) * near;
    let size = vec2(wide, wide / ratio);
    Rect::from_min_size(area.min + vec2((area.width() - size.x) / 2.0, 0.0), size)
}

fn at(image: Rect, spot: Spot) -> Pos2 {
    image.lerp_inside(Vec2::from(spot))
}

/// Un point d'une feuille : vers la droite et vers le bas, de 0 à 1.
fn on_sheet(image: Rect, corners: &[Spot; 4], u: f32, v: f32) -> Pos2 {
    let [a, b, c, d] = corners.map(|c| at(image, c));
    a.lerp(b, u).lerp(d.lerp(c, u), v)
}

/// Un dégradé, du fond plein vers rien.
fn fade(p: &egui::Painter, rect: Rect, from: egui::Direction) {
    use egui::Direction::*;
    let clear = Color32::TRANSPARENT;
    let mut mesh = Mesh::default();
    for (corner, lit) in [
        (rect.left_top(), matches!(from, LeftToRight | TopDown)),
        (rect.right_top(), matches!(from, RightToLeft | TopDown)),
        (rect.right_bottom(), matches!(from, RightToLeft | BottomUp)),
        (rect.left_bottom(), matches!(from, LeftToRight | BottomUp)),
    ] {
        mesh.colored_vertex(corner, if lit { PLUM } else { clear });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(mesh);
}

/// L'image, sa lumière qui vacille et ses ampoules. Rien tant qu'elle se prépare.
fn paint(
    p: &egui::Painter,
    (area, round): (Rect, f32),
    image: Rect,
    (scene, plan): (Option<&parlor::Scene>, &Plan),
    t: f32,
) {
    p.rect_filled(area, round, PLUM);
    let Some(scene) = scene else { return };
    let seen = area.intersect(image);
    let uv = Rect::from_min_max(
        ((seen.min - image.min) / image.size()).to_pos2(),
        ((seen.max - image.min) / image.size()).to_pos2(),
    );
    let warm = 0.45 + 0.12 * (t * 7.3).sin() * (t * 2.9).sin();
    for (texture, tint) in [
        (&scene.ground, Color32::WHITE),
        (&scene.glow, Color32::WHITE.gamma_multiply(warm)),
    ] {
        let shape = egui::epaint::RectShape::filled(seen, round, tint);
        p.add(shape.with_texture(texture.id(), uv));
    }
    let gold = Color32::from_rgb(0xff, 0xc0, 0x70);
    for (n, bulb) in plan.bulbs.iter().enumerate() {
        let beat = 0.35 + 0.3 * (t * 3.1 - n as f32 * 0.9).sin().max(0.0);
        let size = Vec2::splat(image.width() * 0.019);
        lobby::halo(p, at(image, *bulb), size, gold, beat);
    }
    // Là où l'image s'arrête avant la zone, elle se fond dans le noir.
    let soft = image.width() * 0.08;
    if image.left() > area.left() + 0.5 {
        let left = area.with_min_x(image.left() - 1.0);
        fade(
            p,
            left.with_max_x(image.left() + soft),
            egui::Direction::LeftToRight,
        );
        let right = area.with_max_x(image.right() + 1.0);
        fade(
            p,
            right.with_min_x(image.right() - soft),
            egui::Direction::RightToLeft,
        );
    }
    if image.bottom() < area.bottom() - 0.5 {
        let low = area.with_max_y(image.bottom() + 1.0);
        fade(
            p,
            low.with_min_y(image.bottom() - soft),
            egui::Direction::BottomUp,
        );
    }
}

/// Le temps du décor, arrêté en mode calme.
fn clock(ui: &egui::Ui) -> f32 {
    if motion::calm() {
        return 0.0;
    }
    lobby::animate(ui.ctx(), lobby::REST);
    ui.input(|i| i.time) as f32
}

/// Un mot sur une feuille : le plus grand possible, sans le couper.
fn written(p: &egui::Painter, word: &str, room: Vec2) -> Arc<egui::Galley> {
    let lay = |size: f32| {
        let mut job = egui::text::LayoutJob::simple(
            word.to_owned(),
            theme::bold_font(size),
            theme::INK,
            room.x,
        );
        job.halign = egui::Align::Center;
        p.layout_job(job)
    };
    let mut size = (room.x * 0.19).clamp(13.0, 34.0).round();
    while size > 9.0 {
        let font = theme::bold_font(size);
        let whole = word.split_whitespace().all(|part| {
            let one = p.layout_no_wrap(part.to_owned(), font.clone(), theme::INK);
            one.size().x <= room.x
        });
        if whole && lay(size).size().y <= room.y {
            break;
        }
        size -= 1.0;
    }
    lay(size)
}

impl App {
    /// Une flamme en volume, posée là.
    fn stand(
        &self,
        p: &egui::Painter,
        seats: &Seats,
        i: usize,
        (foot, size): (Pos2, f32),
        looks: Pos2,
        cheer: Option<f32>,
    ) {
        let r = size * 0.42;
        seats.spot(p, i, foot - vec2(0.0, r), r, false);
        let away = seats.all.get(i).is_some_and(|s| !s.here);
        let Some((form, color, mood, level)) = seats.sitter(i, away) else {
            return;
        };
        let (mood, level) = match cheer {
            Some(level) if mood != Mood::Away => (Mood::Talking, level),
            _ => (mood, level),
        };
        let who = lobby::Sitter {
            form: &form,
            color,
            mood,
            level,
            looks,
            fire: foot + vec2(0.0, size * 2.0),
            seed: i as u32 * 977 + 13,
        };
        self.lobby
            .sit(p, &who, foot, size, self.settings.solid_flames);
    }

    /// Le podium, ses trois gagnants et leurs noms. `lines` : ce qui s'écrit sous
    /// chaque nom.
    pub(super) fn ui_podium(
        &self,
        ui: &egui::Ui,
        area: Rect,
        (table, order): (&str, &[usize]),
        seats: &Seats,
        lines: impl Fn(usize) -> Option<String>,
    ) {
        let (plan, image) = (podium(), podium_rect(area));
        let p = ui.painter().with_clip_rect(area);
        let t = clock(ui);
        let scene = parlor::scene(ui.ctx(), "podium");
        paint(&p, (area, 0.0), image, (scene.as_deref(), plan), t);
        // L'arrivée se joue une fois l'image prête.
        const ARRIVAL: f32 = 1.2;
        let id = ui.id().with(("arrivée", table));
        let age = match scene {
            None => 0.0,
            Some(_) => motion::appears(ui.ctx(), id, ARRIVAL).map_or(9.0, |k| k * ARRIVAL),
        };
        let unit = plan.steps[0][2] * image.width();
        let light = Vec2::splat(unit * 3.2);
        lobby::halo(&p, at(image, [0.5, 0.42]), light, theme::HEART, 0.4);
        let middle = pos2(area.center().x, area.bottom() + area.height());
        for n in [2, 1, 0] {
            let Some(seat) = order.get(n) else { continue };
            // Le troisième arrive d'abord, le premier en dernier.
            let k = ((age - 0.25 * (2 - n) as f32) / 0.55).clamp(0.0, 1.0);
            if k <= 0.0 {
                continue;
            }
            let first = n == 0 && !motion::calm() && k >= 1.0;
            let hop = if first {
                (t * 3.4).sin().abs() * unit * 0.16
            } else {
                0.0
            };
            let [x, y, _] = plan.steps[n];
            let foot = at(image, [x, y]) - vec2(0.0, (1.0 - k * k) * unit * 5.0 + hop);
            let (looks, cheer) = match n {
                0 => (middle, Some(0.3 + 0.25 * (t * 5.0).sin())),
                _ => (at(image, [0.5, 0.36]), None),
            };
            let size = unit * [3.7, 3.0, 2.75][n];
            self.stand(&p, seats, *seat, (foot, size), looks, cheer);
        }
        if !motion::calm() {
            confetti(&p, area, unit, t);
        }
        // Le titre et les boutons se détachent du décor.
        let high = area.top() + 84.0;
        fade(&p, area.with_max_y(high), egui::Direction::TopDown);
        let low = area.bottom() - 130.0;
        fade(&p, area.with_min_y(low), egui::Direction::BottomUp);
        let wide = ((plan.steps[2][0] - plan.steps[1][0]) * image.width() / 2.0 - 6.0).min(190.0);
        for (n, seat) in order.iter().take(3).enumerate() {
            let line = lines(*seat);
            let high = if line.is_some() { 48.0 } else { 32.0 };
            let half = wide / 2.0;
            let mut center = at(image, [plan.steps[n][0], NAMES]);
            center.y += high / 2.0;
            center.x = center.x.clamp(area.left() + half, area.right() - half);
            let plate = Rect::from_center_size(center, vec2(wide, high));
            let dark = Color32::from_rgba_unmultiplied(0x17, 0x10, 0x12, 224);
            p.rect_filled(plate, 14.0, dark);
            let (font, white) = (theme::bold_font(15.0), Color32::WHITE);
            let name = seats.name(*seat);
            let room = wide - 20.0;
            let laid = super::emoji::fit(ui, &name, &font, white, room);
            let up = if line.is_some() { 9.0 } else { 0.0 };
            let from = center - vec2(laid.galley.size().x / 2.0, up);
            super::emoji::paint_line(ui, from, &name, font, white, room);
            if let Some(line) = line {
                let font = theme::bold_font(13.5);
                let under = center + vec2(0.0, 11.0);
                p.text(under, Align2::CENTER_CENTER, line, font, theme::HEART);
            }
        }
    }

    /// L'atelier. Avec des mots, chacun est sur sa feuille : renvoie celui choisi.
    /// Sans mots, `artist` réfléchit.
    pub(super) fn ui_atelier(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        (artist, seats): (usize, &Seats),
        words: Option<&[String]>,
        title: &str,
    ) -> Option<u8> {
        let (plan, image) = (atelier(), atelier_rect(rect));
        let p = ui.painter().with_clip_rect(rect);
        let t = clock(ui);
        let scene = parlor::scene(ui.ctx(), "atelier");
        paint(&p, (rect, 18.0), image, (scene.as_deref(), plan), t);
        let mut looks = match words {
            Some(_) => at(image, [0.5, 0.3]),
            None => at(image, [0.5 + 0.3 * (t * 0.9).sin(), 0.33]),
        };
        let mut picked = None;
        for (n, sheet) in plan.sheets.iter().enumerate() {
            let on = |u, v| on_sheet(image, sheet, u, v);
            let middle = on(0.5, 0.5);
            let Some(words) = words else {
                let font = theme::title_font(image.width() * 0.1);
                let galley = p.layout_no_wrap("?".into(), font, PAINTS[n]);
                let lean = (t * 2.0 + n as f32 * 2.0).sin() * 0.08;
                tilted(&p, galley, middle, lean, PAINTS[n]);
                continue;
            };
            let Some(word) = words.get(n) else { continue };
            let slope = on(1.0, 0.0) - on(0.0, 0.0);
            let area = Rect::from_points(&[on(0.0, 0.0), on(1.0, 0.0), on(1.0, 1.0), on(0.0, 1.0)]);
            let r = ui.interact(area, ui.id().with(("mot", n)), egui::Sense::click());
            r.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, word.as_str())
            });
            let over = r.hovered() || r.has_focus();
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            let k = motion::toward(ui.ctx(), r.id.with("peinture"), over, 0.2);
            if over {
                looks = middle;
            }
            if k > 0.0 {
                // La peinture monte depuis le bas de la feuille.
                let top = egui::lerp(0.9..=0.15, motion::glide(k));
                let mut mesh = Mesh::default();
                const STEPS: u32 = 24;
                for i in 0..=STEPS {
                    let u = i as f32 / STEPS as f32;
                    let wave = 0.018 * (i as f32 * 0.8 + t * 4.0 + n as f32).sin();
                    mesh.colored_vertex(on(u, top + wave), PAINTS[n]);
                    mesh.colored_vertex(on(u, 1.0), PAINTS[n]);
                }
                for i in 0..STEPS * 2 {
                    mesh.add_triangle(i, i + 1, i + 2);
                }
                p.add(mesh);
            }
            let high = (on(0.0, 1.0) - on(0.0, 0.0)).length();
            let galley = written(&p, word, vec2(slope.length() * 0.88, high * 0.66));
            tilted(&p, galley, middle, slope.angle(), theme::INK);
            if r.clicked() {
                picked = Some(n as u8);
            }
        }
        let [x, y, unit] = plan.stand;
        let size = unit * image.width() * 3.9;
        let foot = at(image, [x, y]);
        self.stand(&p, seats, artist, (foot, size), looks, None);
        // Le titre, dans sa pastille.
        let size = (rect.width() / 26.0).clamp(15.5, 23.0);
        let font = theme::title_font(size);
        let laid = super::emoji::fit(ui, title, &font, Color32::WHITE, rect.width() - 60.0);
        let half = laid.galley.size() / 2.0;
        let down = (rect.height() * 0.02).clamp(6.0, 14.0) + half.y + 6.0;
        let center = rect.center_top() + vec2(0.0, down);
        let plate = Rect::from_center_size(center, half * 2.0 + vec2(36.0, 12.0));
        p.rect_filled(plate, plate.height() / 2.0, PLUM.gamma_multiply(0.86));
        p.galley(center - half, laid.galley.clone(), Color32::WHITE);
        laid.paint(ui, center - half);
        picked
    }
}

/// Un texte penché, centré ici.
fn tilted(p: &egui::Painter, galley: Arc<egui::Galley>, center: Pos2, angle: f32, ink: Color32) {
    let from = center - galley.rect.center().to_vec2();
    let text = egui::epaint::TextShape::new(from, galley, ink);
    p.add(text.with_angle_and_anchor(angle, Align2::CENTER_CENTER));
}

/// Des confettis qui tombent sans fin.
fn confetti(p: &egui::Painter, area: Rect, unit: f32, t: f32) {
    let size = (unit * 0.13).clamp(4.0, 9.0);
    for i in 0..45 {
        let n = i as f32;
        let (a, b) = ((n * 0.61803).fract(), (n * 0.41421).fract());
        let fall = (t * (0.07 + b * 0.07) + a * 7.0 + b).fract();
        let x = (b * 7.3 + a).fract() * area.width() + (t * 1.3 + n).sin() * 14.0;
        let at = area.min + vec2(x, fall * (area.height() + 40.0) - 20.0);
        let turn = egui::emath::Rot2::from_angle((t * (1.0 + b * 2.0) + n) % TAU);
        let flat = (t * (2.0 + a * 3.0) + n).cos();
        let corner = |x: f32, y: f32| at + turn * (vec2(x, y * 0.66 * flat) * size / 2.0);
        let paper = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let paper = paper.map(|(x, y)| corner(x, y)).to_vec();
        let color = PAPERS[i % PAPERS.len()];
        p.add(Shape::convex_polygon(paper, color, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREAS: [Vec2; 6] = [
        vec2(1160.0, 740.0),
        vec2(1900.0, 760.0),
        vec2(980.0, 780.0),
        vec2(760.0, 700.0),
        vec2(640.0, 760.0),
        vec2(380.0, 560.0),
    ];

    #[test]
    fn the_winners_stay_in_sight() {
        for size in AREAS {
            let area = Rect::from_min_size(pos2(40.0, 90.0), size);
            let image = podium_rect(area);
            assert_eq!(podium().steps.len(), 3);
            for (n, [x, y, unit]) in podium().steps.iter().enumerate() {
                let foot = at(image, [*x, *y]);
                let unit = unit * image.width();
                let head = foot - vec2(0.0, unit * [3.7, 3.0, 2.75][n]);
                assert!(area.contains(head) && area.contains(foot), "{size:?} {n}");
                assert!(area.contains(foot + vec2(unit * 1.2, 0.0)), "{size:?} {n}");
                assert!(area.contains(foot - vec2(unit * 1.2, 0.0)), "{size:?} {n}");
                // Le nom ne passe pas sous les boutons.
                let name = at(image, [*x, NAMES]);
                assert!(name.y + 48.0 < area.bottom() - 88.0, "{size:?} {n}");
            }
        }
    }

    #[test]
    fn the_three_words_stay_in_sight() {
        assert_eq!(atelier().sheets.len(), 3);
        for size in [vec2(860.0, 645.0), vec2(520.0, 390.0), vec2(356.0, 267.0)] {
            let area = Rect::from_min_size(pos2(40.0, 90.0), size);
            let image = atelier_rect(area);
            for corner in atelier().sheets.iter().flatten() {
                assert!(area.contains(at(image, *corner)), "{size:?} {corner:?}");
            }
        }
    }
}

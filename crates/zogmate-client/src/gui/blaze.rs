//! Le feu dans les éléments de l'interface : le bord d'un aplat qui monte, qui
//! glisse ou qui s'allume a le contour d'une flamme, le temps du mouvement. Au
//! repos, il ne reste qu'une forme simple : rien ne brûle en continu.

use super::{motion, pace, theme};
use eframe::egui::{
    self, Color32, Id, Mesh, Painter, Pos2, Rect, Response, Shape, Stroke, Vec2, layers::ShapeIdx,
    pos2, vec2,
};
use std::f32::consts::{PI, TAU};

/// Le contour d'un bouton qui prend, puis qui retombe.
const RISE: f32 = 0.32;
const SINK: f32 = 0.24;
/// La flambée d'un clic.
const FLARE: f32 = 0.42;

/// Des mèches côte à côte, de 0 à 1, rondes comme celles de la mascotte. `s` avance
/// d'une mèche par unité ; elles sont inégales et ne battent pas ensemble. `thin` :
/// à 1 elles se touchent, au-delà elles se détachent.
fn tongues(s: f32, seed: f32, t: f32, thin: f32) -> f32 {
    let one = |i: f32| {
        let rough = |k: f32| ((i + seed) * k).sin() * 0.5 + 0.5;
        let tip = i + 0.5 + 0.22 * (rough(91.7) - 0.5) + 0.06 * (t * 9.0 + i * 2.1).sin();
        let tall = 0.42 + 0.58 * rough(47.3);
        let wide = 0.62 + 0.18 * rough(23.9);
        let far = ((s - tip).abs() / wide).min(1.0);
        tall * (0.5 + 0.5 * (PI * far).cos()).powf(1.35 * thin)
    };
    let i = s.floor();
    // Entre deux mèches, le creux est rond lui aussi.
    let sum = |p: f32| {
        [i - 1.0, i, i + 1.0]
            .map(|i| one(i).powf(p))
            .iter()
            .sum::<f32>()
    };
    sum(5.0).powf(0.2).min(1.0)
}

/// Une colonne d'aplat : son bas, son haut, et de combien sa pointe s'incline.
struct Column {
    low: f32,
    high: f32,
    bend: f32,
}

/// D'où part le feu, et vers où.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    fn flat(self) -> bool {
        matches!(self, Way::Left | Way::Right)
    }

    /// Le point à `s` le long du bord de départ, et à `h` de lui.
    fn at(self, rect: Rect, s: f32, h: f32) -> Pos2 {
        match self {
            Way::Up => pos2(rect.left() + s, rect.bottom() - h),
            Way::Down => pos2(rect.left() + s, rect.top() + h),
            Way::Right => pos2(rect.left() + h, rect.top() + s),
            Way::Left => pos2(rect.right() - h, rect.top() + s),
        }
    }

    fn size(self, rect: Rect) -> (f32, f32) {
        match self.flat() {
            true => (rect.height(), rect.width()),
            false => (rect.width(), rect.height()),
        }
    }
}

/// Une bande lissée, une colonne à la fois.
fn strip(
    painter: &Painter,
    rect: Rect,
    way: Way,
    color: Color32,
    column: impl Fn(f32) -> Column,
) -> Shape {
    let soft = 0.5 / painter.ctx().pixels_per_point();
    let (long, _) = way.size(rect);
    let count = (long / 0.8).ceil().max(2.0) as u32;
    let columns: Vec<(Pos2, Pos2, f32)> = (0..=count)
        .map(|i| {
            // Plus de colonnes dans les coins.
            let s = long * (0.5 - 0.5 * (PI * i as f32 / count as f32).cos());
            let c = column(s);
            let high = c.high.max(c.low);
            let seen = ((high - c.low) / (2.0 * soft)).min(1.0);
            let top = way.at(rect, (s + c.bend).clamp(0.0, long), high);
            (way.at(rect, s, c.low), top, seen)
        })
        .collect();
    let mut mesh = Mesh::default();
    let up = way.at(rect, 0.0, 1.0) - way.at(rect, 0.0, 0.0);
    for (i, &(low, high, seen)) in columns.iter().enumerate() {
        // Le lissage suit la pente : un bord raide est aussi net qu'un bord plat.
        let before = columns[i.saturating_sub(1)];
        let after = columns[(i + 1).min(columns.len() - 1)];
        let outward = |slope: Vec2, up: Vec2| {
            let out = slope.normalized().rot90();
            if out.dot(up) < 0.0 { -out } else { out }
        };
        let out = outward(after.1 - before.1, up);
        let down = outward(after.0 - before.0, -up);
        let color = color.gamma_multiply(seen);
        mesh.colored_vertex(low + down * soft, Color32::TRANSPARENT);
        mesh.colored_vertex(low - down * soft, color);
        mesh.colored_vertex(high - out * soft, color);
        mesh.colored_vertex(high + out * soft, Color32::TRANSPARENT);
        if i > 0 {
            let at = i as u32 * 4;
            for j in at..at + 3 {
                mesh.add_triangle(j - 4, j, j - 3);
                mesh.add_triangle(j, j + 1, j - 3);
            }
        }
    }
    mesh.into()
}

/// De combien un coin arrondi rentre, à `s` du début d'un bord.
fn inset(s: f32, long: f32, radius: f32) -> f32 {
    let into = radius - s.min(long - s);
    if into <= 0.0 {
        return 0.0;
    }
    radius - (radius * radius - into * into).max(0.0).sqrt()
}

/// La largeur d'une mèche sur ce bord : assez large pour rester une forme, et non
/// un bord dentelé.
fn pitch(long: f32, deep: f32) -> f32 {
    long / (long / (deep * 0.85).clamp(26.0, 70.0)).max(1.6)
}

/// Un aplat arrondi, rempli de 0 à 1 par un feu parti de `from` (le long du bord,
/// de 0 à 1).
struct Fill {
    rect: Rect,
    radius: f32,
    way: Way,
    from: f32,
    seed: f32,
}

impl Fill {
    fn new(rect: Rect, radius: f32, way: Way, from: f32, seed: f32) -> Self {
        let radius = radius.min(rect.size().min_elem() / 2.0);
        Self {
            rect,
            radius,
            way,
            from,
            seed,
        }
    }

    fn shape(&self, painter: &Painter, k: f32, color: Color32) -> Shape {
        if k >= 1.0 {
            return Shape::rect_filled(self.rect, self.radius, color);
        }
        if k <= 0.0 {
            return Shape::Noop;
        }
        let (long, deep) = self.way.size(self.rect);
        let step = pitch(long, deep);
        let lick = (deep * 0.4).clamp(3.0, 14.0) * (PI * k).sin().powf(0.7);
        // Ce qui est loin du départ prend plus tard.
        let spread = 0.45 * (long / 90.0).min(1.0);
        strip(painter, self.rect, self.way, color, |s| {
            let late = spread * (s / long - self.from).abs();
            let k = ((k - late) / (1.0 - spread)).clamp(0.0, 1.0);
            let edge = |s| inset(s, long, self.radius);
            let fire = tongues(s / step, self.seed, k, 1.0) * (k * 6.0).min(1.0);
            let high = k * (deep + 1.0) + fire * lick;
            let bend = curl(fire, lick, step);
            Column {
                low: edge(s),
                high: high.min(deep - edge((s + bend).clamp(0.0, long))),
                bend,
            }
        })
    }
}

/// La pointe d'une mèche s'enroule du même côté que ses voisines.
fn curl(fire: f32, lick: f32, step: f32) -> f32 {
    fire.powf(1.7) * (lick * 0.62).min(step * 0.42)
}

fn seed_of(id: Id) -> f32 {
    (id.value() % 97) as f32
}

/// Une mèche du contour d'un bouton, et la bosse d'où elle sort. Elles restent basses :
/// un frémissement du bord, pas un brasier.
struct Lock {
    /// Sa place par rapport à la souris.
    place: f32,
    tall: f32,
    left: f32,
    right: f32,
    /// De combien sa pointe s'enroule.
    curl: f32,
    hill: f32,
    wide: f32,
}

const LOCKS: [Lock; 3] = [
    Lock {
        place: 0.0,
        tall: 5.0,
        left: 20.0,
        right: 15.0,
        curl: 2.2,
        hill: 2.0,
        wide: 30.0,
    },
    Lock {
        place: 32.0,
        tall: 1.5,
        left: 15.0,
        right: 13.0,
        curl: 0.5,
        hill: 0.8,
        wide: 18.0,
    },
    Lock {
        place: -36.0,
        tall: 1.0,
        left: 17.0,
        right: 14.0,
        curl: 0.3,
        hill: 0.6,
        wide: 20.0,
    },
];

/// Le bord du haut d'un bouton, soulevé près de `heat` : de combien il monte à `s`,
/// et de combien il penche. `u` : la taille des mèches.
fn lifted(s: f32, heat: f32, u: f32, t: f32) -> (f32, f32) {
    let (mut up, mut bend) = (0.0, 0.0_f32);
    for (i, l) in LOCKS.iter().enumerate() {
        let i = i as f32;
        let beat = u * (0.86 + 0.14 * (t * (3.1 + 0.6 * i) + i * 2.3).sin());
        let d = s - (heat + l.place * u + (t * 1.7 + l.place).sin() * 1.2 * u);
        up += l.hill * beat * (-(d / (l.wide * u)).powi(2)).exp();
        let far = d.abs() / (if d < 0.0 { l.left } else { l.right } * u * 1.25);
        if far >= 1.0 {
            continue;
        }
        // La pointe est ronde, comme celle de la mascotte.
        let far = ((far * far + 0.012).sqrt() - 0.11) / 0.896;
        let f = (1.0 - far.clamp(0.0, 1.0)).powf(1.6);
        up += l.tall * beat * f;
        bend = bend.max(l.curl * u * f.powf(2.2) * (1.0 + 0.35 * (t * 2.3 + l.place).sin()));
    }
    (up, bend)
}

/// Le fond d'un bouton. Au repos, `rest` et un simple rectangle arrondi ; survolé,
/// `over`, et c'est son contour qui se déforme : il monte en flamme vers la souris
/// et la suit. Un clic le fait flamber. Renvoie où en est le survol, de 0 à 1.
pub fn body(
    ui: &egui::Ui,
    r: &Response,
    (rect, radius): (Rect, f32),
    colors: (Color32, Color32),
) -> f32 {
    let at = ui.painter().add(Shape::Noop);
    under(ui, at, r, (rect, radius), colors)
}

/// Comme [`body`], dans une place gardée sous un bouton d'egui.
pub fn under(
    ui: &egui::Ui,
    at: ShapeIdx,
    r: &Response,
    (rect, radius): (Rect, f32),
    (rest, over): (Color32, Color32),
) -> f32 {
    let on = ui.is_enabled() && (r.hovered() || r.is_pointer_button_down_on());
    let secs = if on { RISE } else { SINK };
    let k = motion::toward(ui.ctx(), r.id.with("feu"), on, secs);
    let tint = (k * 1.6).min(1.0);
    let color = match rest == Color32::TRANSPARENT {
        true => over.gamma_multiply(tint),
        false if tint <= 0.0 => rest,
        false => theme::mix(rest, over, tint),
    };
    let flare = r.id.with("flambee");
    if r.clicked() {
        motion::kick(ui.ctx(), flare);
    }
    if k <= 0.0 || motion::calm() {
        ui.painter()
            .set(at, Shape::rect_filled(rect, radius, color));
        return k;
    }
    let flare = motion::since(ui.ctx(), flare, FLARE).map_or(0.0, |q| (PI * q).sin());
    let grown = k * k * (3.0 - 2.0 * k) + 0.1 * (PI * k).sin() + 0.35 * flare;
    let (long, deep) = (rect.width(), rect.height());
    let radius = radius.min(long.min(deep) / 2.0);

    // Le feu suit la souris, avec un peu de retard.
    let (id, dt) = (r.id.with("foyer"), pace::dt(ui.ctx(), 0.05));
    let known: Option<(f32, f32)> = ui.data(|d| d.get_temp(id));
    let t = known.map_or(0.0, |(_, t)| t);
    let mouse = ui.ctx().pointer_hover_pos().filter(|_| on);
    let mouse = mouse.map(|m| m.x - rect.left());
    let last = known.map(|(heat, _)| heat);
    let last = last.filter(|_| k > 0.1 || !on).or(mouse);
    let last = last.unwrap_or(long / 2.0);
    let heat = last + (mouse.unwrap_or(last) - last) * (1.0 - (-14.0 * dt).exp());
    // Une souris oubliée sur un bouton ne fait pas travailler la machine : la flamme
    // ralentit, puis se pose.
    let idle = ui.input(|i| i.pointer.time_since_last_movement());
    let awake = (3.0 - idle).clamp(0.0, 1.0);
    ui.data_mut(|d| d.insert_temp(id, (heat, (t + dt * awake) % 3600.0)));
    let still = k >= 1.0 && flare == 0.0 && (heat - last).abs() < 0.2;
    if !still || awake > 0.0 {
        let every = if still { pace::REST } else { pace::LIVELY };
        pace::animate(ui.ctx(), every);
    }

    let edge = (radius * 0.9).min(long / 2.0);
    let heat = heat.clamp(edge, long - edge);
    let u = (deep / 38.0).clamp(0.85, 1.15) * (0.48 + long / 200.0).min(0.8);
    let shape = strip(ui.painter(), rect, Way::Up, color, |s| {
        let low = inset(s, long, radius);
        // Rien ne dépasse sur les côtés : la place du bouton reste la sienne.
        let q = (s.min(long - s) / (radius * 0.75).max(1.0)).clamp(0.0, 1.0);
        let side = q * q * (3.0 - 2.0 * q) * grown;
        let (up, bend) = lifted(s, heat, u, t);
        let wave = 0.4 * u * (1.0 + (s / 19.0 + t * 2.4).sin());
        Column {
            low,
            high: deep - low + (up + wave) * side,
            bend: bend * side,
        }
    });
    ui.painter().set(at, shape);
    k
}

/// Le survol de ce qui n'est pas un bouton isolé : une case, une carte, une ligne.
pub fn hover(ui: &egui::Ui, r: &Response, rect: Rect, radius: f32, color: Color32) -> f32 {
    let k = motion::hover(ui, r);
    ui.painter()
        .rect_filled(rect, radius, color.gamma_multiply(k));
    k
}

/// Un curseur dont la poignée devient une flamme quand on la tire : sa pointe
/// traîne derrière.
pub fn slider(ui: &mut egui::Ui, slider: egui::Slider<'_>) -> Response {
    let from = ui.painter().add(Shape::Noop);
    // egui préfère les nombres ronds sous la souris : le curseur sauterait de 5 en 5.
    let r = ui.add(slider.smart_aim(false));
    if r.drag_started() {
        // Les flèches prennent le relais, un pas à la fois.
        r.request_focus();
    }
    let held = motion::toward(ui.ctx(), r.id.with("tenu"), r.dragged(), motion::NORMAL);
    if held <= 0.0 {
        return r;
    }
    let speed = ui.input(|i| i.pointer.velocity().x).clamp(-500.0, 500.0) / 500.0;
    let speed = if r.dragged() { speed } else { 0.0 };
    if speed.abs() > 0.01 {
        // La souris s'arrête sans prévenir : il faut revenir voir pour se redresser.
        ui.ctx().request_repaint();
    }
    let lean = (ui.ctx()).animate_value_with_time(r.id.with("vitesse"), speed, 0.15);
    let handle = ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        let mut found = None;
        for i in from.0..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(i), |s| {
                if let Shape::Circle(c) = &mut s.shape {
                    found = Some((c.center, c.radius));
                    c.stroke = egui::Stroke::NONE;
                }
            });
        }
        found
    });
    if let Some((center, radius)) = handle {
        let tip = vec2(-lean * 6.0, -6.0) * held;
        drop(
            ui.painter(),
            center,
            radius,
            tip,
            theme::ORANGE.gamma_multiply(held),
        );
    }
    r
}

/// Le fond de ce qui est choisi. Il glisse d'un choix à l'autre en laissant une
/// traînée de feu derrière lui, puis redevient un simple rectangle arrondi.
pub fn chosen(
    ui: &egui::Ui,
    back: ShapeIdx,
    (id, key): (Id, impl std::hash::Hash),
    (to, radius): (Rect, f32),
    color: Color32,
) {
    let (at, from, k) = motion::sliding(ui, id, key, to);
    let body = Shape::rect_filled(at, radius, color);
    let gone = to.center() - from.center();
    let lick = (gone.length() * 0.3).min(11.0) * (1.0 - k).powf(0.8) * (k * 7.0).min(1.0);
    if k >= 1.0 || lick < 0.5 {
        ui.painter().set(back, body);
        return;
    }
    let way = match (gone.x.abs() > gone.y.abs(), gone.x > 0.0, gone.y > 0.0) {
        (true, true, _) => Way::Left,
        (true, false, _) => Way::Right,
        (false, _, true) => Way::Up,
        (false, _, false) => Way::Down,
    };
    let (long, deep) = way.size(at);
    // Trois ou quatre mèches, pas plus : on doit les voir passer.
    let (step, seed) = ((long / 3.4).max(15.0), seed_of(id));
    let radius = radius.min(at.size().min_elem() / 2.0);
    let tail = strip(ui.painter(), at, way, color, |s| {
        let taper = (s.min(long - s) / (radius + 1.0)).min(1.0);
        let fire = tongues(s / step, seed, k, 2.6) * taper.sqrt();
        Column {
            low: deep * 0.5,
            high: deep - inset(s, long, radius) + fire * lick,
            bend: curl(fire, lick * 1.3, step) * taper,
        }
    });
    ui.painter().set(back, Shape::Vec(vec![body, tail]));
}

/// Une petite flamme : un rond dont un côté s'étire en pointe vers `tip`.
pub fn drop(painter: &Painter, center: Pos2, radius: f32, tip: Vec2, color: Color32) {
    let long = tip.length();
    if long < 0.3 {
        painter.circle_filled(center, radius, color);
        return;
    }
    const N: u32 = 56;
    let soft = 0.5 / painter.ctx().pixels_per_point();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for i in 0..N {
        let a = (i as f32 / N as f32 - 0.5) * TAU;
        // Le dos est plus long que le creux : elle penche, comme les mèches.
        let far = if a < 0.0 { -a / 1.35 } else { a / 0.85 };
        let far = (far * far + 0.004).sqrt() - 0.05;
        let out = radius + long * (1.0 - far.clamp(0.0, 1.0)).powf(2.4);
        let way = Vec2::angled(tip.angle() + a);
        mesh.colored_vertex(center + way * (out - soft), color);
        mesh.colored_vertex(center + way * (out + soft), Color32::TRANSPARENT);
        let (here, next) = (1 + 2 * i, 1 + 2 * ((i + 1) % N));
        mesh.add_triangle(0, here, next);
        mesh.add_triangle(here, here + 1, next);
        mesh.add_triangle(here + 1, next + 1, next);
    }
    painter.add(mesh);
}

/// Une flamme à deux langues, autour d'un corps de rayon 1 : sept courbes, chacune
/// par ses deux poignées et sa fin. La première part du bas.
const FLAME: [[(f32, f32); 3]; 7] = [
    [(0.58, 1.0), (0.98, 0.6), (0.98, 0.08)],
    [(0.98, -0.3), (0.86, -0.56), (0.66, -0.84)],
    [(0.62, -0.66), (0.52, -0.54), (0.34, -0.5)],
    [(0.36, -0.92), (0.1, -1.3), (-0.3, -1.5)],
    [(-0.2, -1.08), (-0.52, -0.82), (-0.74, -0.5)],
    [(-0.9, -0.27), (-0.98, -0.12), (-0.98, 0.1)],
    [(-0.98, 0.6), (-0.58, 1.0), (0.0, 1.0)],
];
/// Le même tracé, refermé en rond : `FLAME` en sort point par point.
const EMBER: [[(f32, f32); 3]; 7] = [
    [(0.521, 1.0), (0.954, 0.6), (0.997, 0.081)],
    [(1.024, -0.253), (0.882, -0.579), (0.618, -0.786)],
    [(0.6, -0.8), (0.581, -0.814), (0.562, -0.827)],
    [(0.34, -0.978), (0.067, -1.033), (-0.196, -0.981)],
    [(-0.454, -0.929), (-0.681, -0.778), (-0.829, -0.56)],
    [(-0.96, -0.366), (-1.019, -0.132), (-0.995, 0.102)],
    [(-0.943, 0.612), (-0.513, 1.0), (0.0, 1.0)],
];

/// Une braise ronde (`k` à 0) qui devient flamme (à 1). `lean` penche ce qui dépasse
/// du corps.
pub fn flame(painter: &Painter, center: Pos2, radius: f32, k: f32, lean: f32, color: Color32) {
    let place = |curve: usize, i: usize| {
        let (x, y) = EMBER[curve][i];
        let (to_x, to_y) = FLAME[curve][i];
        let (x, y) = (x + (to_x - x) * k, y + (to_y - y) * k);
        vec2(x - lean * (-y).max(0.0), y) * radius
    };
    closed(painter, center, FLAME.len(), place, color);
}

/// Un rond dont le haut se hérisse de trois petites mèches, autour d'un corps de rayon 1.
const LICKS: [[(f32, f32); 3]; 8] = [
    [(0.55, 1.0), (1.0, 0.55), (1.0, 0.0)],
    [(1.0, -0.42), (0.84, -0.8), (0.56, -1.12)],
    [(0.54, -1.0), (0.5, -0.88), (0.38, -0.88)],
    [(0.32, -1.1), (0.1, -1.32), (-0.2, -1.44)],
    [(-0.18, -1.2), (-0.3, -0.92), (-0.48, -0.86)],
    [(-0.6, -0.84), (-0.74, -0.86), (-0.86, -0.96)],
    [(-0.84, -0.72), (-1.0, -0.42), (-1.0, 0.0)],
    [(-1.0, 0.55), (-0.55, 1.0), (0.0, 1.0)],
];

/// Les trois mèches, de droite à gauche : de combien elles bougent, combien de fois par
/// tour, et leur retard. Des tours entiers : la danse se répète sans à-coup.
const DANCE: [(f32, f32, f32); 3] = [(0.2, 3.0, 0.0), (0.3, 2.0, 0.35), (0.2, 3.0, 0.6)];
/// La durée d'un tour, en secondes.
pub const TURN: f32 = 2.4;

/// De combien ce point de `LICKS` suit sa mèche.
fn follows(curve: usize, i: usize) -> f32 {
    match (curve, i) {
        (1 | 3 | 5, 2) => 1.0,
        (2 | 4 | 6, 0) => 0.6,
        (1 | 3 | 5, 1) => 0.6,
        _ => 0.0,
    }
}

/// Où une mèche pousse sa pointe, à `turn` (de 0 à 1) de la danse.
fn dance(tongue: usize, turn: f32) -> Vec2 {
    let (far, times, late) = DANCE[tongue];
    let wave = |times: f32, late: f32| (TAU * (turn * times + late)).sin();
    let up = 0.7 * wave(times, late) + 0.3 * wave(times + 1.0, late * 2.0);
    vec2(0.6 * wave(times, late - 0.2), -up) * far
}

/// Comme [`flame`], en plus discret : à 1, le rond reste un rond, avec ses mèches.
/// `beat` : où en est leur danse ; `None`, elles se tiennent droites. `bell.js` a la même.
pub fn licks(
    painter: &Painter,
    (center, radius): (Pos2, f32),
    (k, lean): (f32, f32),
    beat: Option<f32>,
    color: Color32,
) {
    let angle = |(x, y): (f32, f32)| f32::atan2(y, x);
    let place = |curve: usize, i: usize| {
        // Le même bout de contour, sur le cercle.
        let from = angle(LICKS[(curve + 7) % 8][2]);
        let turn = (from - angle(LICKS[curve][2])).rem_euclid(TAU);
        let arm = 4.0 / 3.0 * (turn / 4.0).tan();
        let (start, end) = (Vec2::angled(from), Vec2::angled(from - turn));
        let round = match i {
            0 => start + vec2(start.y, -start.x) * arm,
            1 => end - vec2(end.y, -end.x) * arm,
            _ => end,
        };
        let mut p = round + (Vec2::from(LICKS[curve][i]) - round) * k;
        if let Some(beat) = beat.filter(|_| (1..7).contains(&curve)) {
            p += dance((curve - 1) / 2, beat) * (follows(curve, i) * k);
        }
        let up = (-p.y).max(0.0);
        vec2(p.x - lean * up * up, p.y) * radius
    };
    closed(painter, center, LICKS.len(), place, color);
}

/// Peint un contour fermé de `count` courbes. `place` : les deux poignées et la fin de
/// chacune, depuis `center`, d'où l'on doit voir tout le contour.
fn closed(
    painter: &Painter,
    center: Pos2,
    count: usize,
    place: impl Fn(usize, usize) -> Vec2,
    color: Color32,
) {
    const N: usize = 10;
    let mut points = Vec::with_capacity(count * N);
    for curve in 0..count {
        let start = place((curve + count - 1) % count, 2);
        let [a, b, end] = [0, 1, 2].map(|i| place(curve, i));
        for i in 0..N {
            let t = i as f32 / N as f32;
            let u = 1.0 - t;
            points.push(
                start * (u * u * u)
                    + a * (3.0 * u * u * t)
                    + b * (3.0 * u * t * t)
                    + end * (t * t * t),
            );
        }
    }
    let soft = 0.5 / painter.ctx().pixels_per_point();
    let count = points.len();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for (i, p) in points.iter().enumerate() {
        let along = points[(i + 1) % count] - points[(i + count - 1) % count];
        let out = -along.normalized().rot90() * soft;
        mesh.colored_vertex(center + *p - out, color);
        mesh.colored_vertex(center + *p + out, Color32::TRANSPARENT);
        let (here, next) = (1 + 2 * i as u32, 1 + 2 * ((i + 1) % count) as u32);
        mesh.add_triangle(0, here, next);
        mesh.add_triangle(here, here + 1, next);
        mesh.add_triangle(here + 1, next + 1, next);
    }
    painter.add(mesh);
}

/// Le tour d'un rectangle arrondi, point par point, à partir du coin haut gauche.
fn outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(rect.size().min_elem() / 2.0);
    let inner = rect.shrink(radius);
    let corners = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
    ];
    let mut points: Vec<Pos2> = Vec::new();
    for (i, c) in corners.into_iter().enumerate() {
        for j in 0..=8 {
            let a = PI + (i as f32 + j as f32 / 8.0) * PI / 2.0;
            let next = c + Vec2::angled(a) * radius;
            if let Some(last) = points.last().copied() {
                let gap = (next - last).length();
                for n in 1..(gap / 3.0).ceil() as usize {
                    points.push(last.lerp(next, n as f32 / (gap / 3.0).ceil()));
                }
            }
            points.push(next);
        }
    }
    // Le dernier côté, jusqu'au départ.
    let (last, first) = (points[points.len() - 1], points[0]);
    let gap = ((first - last).length() / 3.0).ceil();
    points.extend((1..gap as usize).map(|n| last.lerp(first, n as f32 / gap)));
    points
}

/// Un contour qui s'allume au point `from` et court des deux côtés, comme une
/// mèche, jusqu'à se refermer.
fn ring(painter: &Painter, rect: Rect, radius: f32, from: Pos2, k: f32, line: Stroke) {
    let rect = rect.shrink(line.width / 2.0);
    if k >= 1.0 {
        painter.rect_stroke(rect, radius, line, egui::StrokeKind::Middle);
        return;
    }
    let points = outline(rect, radius);
    let count = points.len() as i32;
    let near = |i: &i32| (points[*i as usize] - from).length_sq();
    let start = (0..count).min_by(|a, b| near(a).total_cmp(&near(b)));
    let start = start.unwrap_or(0);
    let half = (k * count as f32 / 2.0).round() as i32;
    let at = |i: i32| points[(start + i).rem_euclid(count) as usize];
    painter.add(Shape::line((-half..=half).map(at).collect(), line));
    // Une petite flamme court sur chaque bout, penchée par sa course.
    let small = (k * 8.0).min(1.0) * ((1.0 - k) * 4.0).min(1.0);
    for side in [-1, 1] {
        let (head, behind) = (at(half * side), at((half - 3) * side));
        let back = (behind - head).normalized();
        let tip = (vec2(0.0, -7.0) + back * 6.0) * small;
        drop(painter, head, 2.3 * small, tip, line.color);
    }
}

#[derive(Clone, Copy)]
struct Lit {
    id: Id,
    from: Pos2,
}

/// Le cadre à allumer quand ce champ, dessiné sans le sien, prend le clavier.
/// `None` : il n'en a pas.
pub fn frame_of(ctx: &egui::Context, field: Id, frame: Option<(Rect, u8)>) {
    ctx.data_mut(|d| d.insert_temp(field.with("cadre"), frame));
}

/// Le champ où l'on écrit s'allume depuis l'endroit du clic. À appeler une fois par
/// image, quand tout est peint.
pub fn focus(ctx: &egui::Context) {
    const SPAN: f32 = 0.34;
    let name = Id::new("champ-allume");
    let field = ctx.memory(|m| m.focused());
    let field = field.filter(|id| egui::TextEdit::load_state(ctx, *id).is_some());
    let before: Option<Lit> = ctx.data(|d| d.get_temp(name));
    let Some((id, r)) = field.and_then(|id| Some((id, ctx.read_response(id)?))) else {
        ctx.data_mut(|d| d.remove::<Lit>(name));
        return;
    };
    let own: Option<Option<(Rect, u8)>> = ctx.data(|d| d.get_temp(id.with("cadre")));
    let radius = ctx.style().visuals.widgets.inactive.corner_radius.nw;
    let Some((rect, radius)) = own.unwrap_or(Some((r.rect, radius))) else {
        return;
    };
    let lit = before.filter(|l| l.id == id).unwrap_or_else(|| {
        motion::kick(ctx, name);
        // Au clavier, le feu part de là où l'on va écrire.
        let click = ctx.input(|i| i.pointer.any_down() || i.pointer.any_released());
        let click = ctx
            .pointer_interact_pos()
            .filter(|p| click && rect.contains(*p));
        let from = click.map_or(rect.left_center(), |p| pos2(p.x, rect.bottom()));
        Lit { id, from }
    });
    ctx.data_mut(|d| d.insert_temp(name, lit));
    let k = motion::since(ctx, name, SPAN).map_or(1.0, |k| k * k * (3.0 - 2.0 * k));
    // Un champ à demi défilé garde son cadre dans la page.
    let seen = if own.is_some() { rect } else { r.interact_rect };
    let painter = ctx
        .layer_painter(r.layer_id)
        .with_clip_rect(seen.expand(12.0));
    let line = Stroke::new(2.0_f32, theme::pal().accent);
    ring(&painter, rect, f32::from(radius), lit.from, k, line);
}

/// Le contour d'une carte qu'on vient de choisir.
pub fn picked(ui: &egui::Ui, r: &Response, radius: f32, on: bool, line: Stroke) {
    let turned = motion::changed(ui.ctx(), r.id.with("choisie"), on, 0.40);
    if on {
        let from = r.interact_pointer_pos().or(ui.ctx().pointer_latest_pos());
        let from = from.unwrap_or(r.rect.left_center());
        let k = turned.map_or(1.0, motion::glide);
        ring(ui.painter(), r.rect, radius, from, k, line);
    }
}

/// Une barre qui avance : son front brûle tant qu'elle avance.
pub fn bar(ui: &mut egui::Ui, id: impl std::hash::Hash, part: f32, height: f32) -> Response {
    let size = vec2(ui.available_width(), height);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
    let radius = height / 2.0;
    ui.painter().rect_filled(rect, radius, theme::pal().raised);
    let id = Id::new(id);
    let part = part.clamp(0.0, 1.0);
    let shown = match motion::calm() {
        true => part,
        false => ui.ctx().animate_value_with_time(id, part, motion::NORMAL),
    };
    let moving = shown > 0.0 && shown < 1.0 && !motion::calm();
    let lick = if moving { 5.0 } else { 0.0 };
    let wide = (rect.width() * shown).max(height.min(rect.width() * shown * 8.0));
    let t = shown * 40.0;
    let fill = strip(ui.painter(), rect, Way::Right, theme::ORANGE, |s| {
        let edge = inset(s, height, radius);
        // Une seule langue : la barre est mince.
        let tip = (1.0 - ((s / height - 0.45) * 2.0).abs()).max(0.0).powf(1.4);
        let far = wide - edge + lick * tip * (0.75 + 0.25 * (t * 3.0).sin());
        Column {
            low: edge,
            high: far.min(rect.width() - edge),
            bend: 0.0,
        }
    });
    ui.painter().add(fill);
    r
}

/// Remplit `rect` de gauche à droite, un feu en tête. `k` : où il en est.
pub fn across(painter: &Painter, rect: Rect, radius: f32, k: f32, color: Color32) {
    let fill = Fill::new(rect, radius, Way::Right, 0.5, 5.0);
    painter.add(fill.shape(painter, k, color));
}

/// Un fond de survol unique pour toutes les lignes d'un menu : il passe de l'une à
/// l'autre. À appeler avant de peindre la ligne, puis [`chosen`].
pub fn shared(ui: &egui::Ui) -> ShapeIdx {
    let id = Id::new(("fond-menu", ui.layer_id()));
    let pass = ui.ctx().cumulative_pass_nr();
    let known: Option<(u64, usize)> = ui.data(|d| d.get_temp(id));
    if let Some((_, at)) = known.filter(|(p, _)| *p == pass) {
        return ShapeIdx(at);
    }
    let idx = ui.painter().add(Shape::Noop);
    ui.data_mut(|d| d.insert_temp(id, (pass, idx.0)));
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    /// La danse se referme : aucune mèche ne saute d'un tour à l'autre.
    #[test]
    fn a_dance_closes_on_itself() {
        for tongue in 0..DANCE.len() {
            assert!((dance(tongue, 0.0) - dance(tongue, 1.0)).length() < 1e-4);
        }
    }

    /// Une langue ne sort jamais de sa hauteur, et le bord n'a pas de marche.
    #[test]
    fn tongues_are_smooth_and_bounded() {
        for seed in [0.0, 13.0, 71.0] {
            let mut last = tongues(0.0, seed, 0.3, 2.6);
            for i in 1..4000 {
                let now = tongues(i as f32 / 400.0, seed, 0.3, 2.6);
                assert!((0.0..=1.05).contains(&now), "{now}");
                assert!((now - last).abs() < 0.03, "{last} {now}");
                last = now;
            }
        }
    }

    #[test]
    fn an_outline_goes_all_the_way_round() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 44.0));
        let points = outline(rect, 12.0);
        for i in 0..points.len() {
            let gap = points[(i + 1) % points.len()] - points[i];
            assert!(gap.length() < 4.0, "{i} : {}", gap.length());
            assert!(rect.expand(0.1).contains(points[i]));
        }
    }
}

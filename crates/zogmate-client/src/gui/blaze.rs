//! Le feu dans les éléments de l'interface : le bord d'un aplat qui monte, qui
//! glisse ou qui s'allume a le contour d'une flamme, le temps du mouvement. Au
//! repos, il ne reste qu'une forme simple : rien ne brûle en continu.

use super::{motion, theme};
use eframe::egui::{
    self, Color32, Id, Mesh, Painter, Pos2, Rect, Response, Shape, Stroke, Vec2, layers::ShapeIdx,
    pos2, vec2,
};
use std::f32::consts::{PI, TAU};

/// L'embrasement d'un fond, plus lent que le survol : on voit la forme.
const RISE: f32 = 0.30;
const SINK: f32 = 0.20;
/// Un souffle, après un clic.
const BREATH: f32 = 0.42;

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

/// Une bande lissée, une colonne à la fois. `foot` et `head` : la couleur du bas et
/// celle du haut.
fn strip(
    painter: &Painter,
    rect: Rect,
    way: Way,
    (foot, head): (Color32, Color32),
    column: impl Fn(f32) -> Column,
) -> Shape {
    let soft = 0.5 / painter.ctx().pixels_per_point();
    let (long, _) = way.size(rect);
    let count = (long / 1.1).ceil().max(2.0) as u32;
    let columns: Vec<(Pos2, Pos2, f32)> = (0..=count)
        .map(|i| {
            let s = long * i as f32 / count as f32;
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
        let before = columns[i.saturating_sub(1)].1;
        let after = columns[(i + 1).min(columns.len() - 1)].1;
        let slope = (after - before).normalized().rot90();
        let out = if slope.dot(up) < 0.0 { -slope } else { slope };
        let (foot, head) = (foot.gamma_multiply(seen), head.gamma_multiply(seen));
        mesh.colored_vertex(low - up * soft, Color32::TRANSPARENT);
        mesh.colored_vertex(low + up * soft, foot);
        mesh.colored_vertex(high - out * soft, head);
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
        self.burning(painter, k, (color, color))
    }

    fn burning(&self, painter: &Painter, k: f32, colors: (Color32, Color32)) -> Shape {
        if k <= 0.0 {
            return Shape::Noop;
        }
        let (long, deep) = self.way.size(self.rect);
        let step = pitch(long, deep);
        let lick = (deep * 0.75).clamp(6.0, 34.0) * (PI * k).sin().powf(0.7);
        // Ce qui est loin du départ prend plus tard.
        let spread = 0.45 * (long / 90.0).min(1.0);
        strip(painter, self.rect, self.way, colors, |s| {
            let late = spread * (s / long - self.from).abs();
            let k = ((k - late) / (1.0 - spread)).clamp(0.0, 1.0);
            let edge = |s| inset(s, long, self.radius);
            let fire = tongues(s / step, self.seed, k, 1.0) * (k * 6.0).min(1.0);
            let high = k * (deep + 1.0) + fire * lick;
            // Une bande transparente ne se replie pas sur elle-même : on le verrait.
            let calm = if colors.1.is_opaque() { 1.0 } else { 0.45 };
            let bend = curl(fire, lick, step) * calm;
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

/// Où la souris est entrée, le long du bord bas, de 0 à 1.
fn entry(ui: &egui::Ui, r: &Response, rect: Rect, on: bool) -> f32 {
    let (id, inside) = (r.id.with("foyer"), r.id.with("dedans"));
    let was = ui.data(|d| d.get_temp::<bool>(inside)).unwrap_or(false);
    if on != was {
        ui.data_mut(|d| d.insert_temp(inside, on));
    }
    let pointer = ui.ctx().pointer_hover_pos().filter(|_| on && !was);
    if let Some(at) = pointer {
        let from = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
        ui.data_mut(|d| d.insert_temp(id, from));
        return from;
    }
    ui.data(|d| d.get_temp(id)).unwrap_or(0.5)
}

fn rise(ui: &egui::Ui, r: &Response, rect: Rect, radius: f32, color: Color32) -> (Shape, f32) {
    let on = ui.is_enabled() && (r.hovered() || r.is_pointer_button_down_on());
    let secs = if on { RISE } else { SINK };
    let k = motion::toward(ui.ctx(), r.id.with("feu"), on, secs);
    let from = entry(ui, r, rect, on);
    let fill = Fill::new(rect, radius, Way::Up, from, seed_of(r.id));
    (fill.shape(ui.painter(), k, color), k)
}

/// Le survol d'une commande : `color` prend sous la souris et monte. Renvoie où
/// il en est, de 0 à 1, pour ce qui change avec lui.
pub fn hover(ui: &egui::Ui, r: &Response, rect: Rect, radius: f32, color: Color32) -> f32 {
    let (shape, k) = rise(ui, r, rect, radius, color);
    ui.painter().add(shape);
    k
}

/// Comme [`hover`], dans une place gardée sous un bouton d'egui.
pub fn under(ui: &egui::Ui, at: ShapeIdx, r: &Response, radius: f32, color: Color32) {
    ui.painter().set(at, rise(ui, r, r.rect, radius, color).0);
}

/// Un curseur dont la poignée devient une flamme quand on la tire : sa pointe
/// traîne derrière.
pub fn slider(ui: &mut egui::Ui, slider: egui::Slider<'_>) -> Response {
    let from = ui.painter().add(Shape::Noop);
    let r = ui.add(slider);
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
        let tip = vec2(-lean * 9.0, -9.0) * held;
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

/// Le clic a compté : un souffle clair traverse la commande, une fois.
pub fn breath(ui: &egui::Ui, r: &Response, rect: Rect, radius: f32) {
    let id = r.id.with("souffle");
    if r.clicked() {
        motion::kick(ui.ctx(), id);
    }
    let Some(k) = motion::since(ui.ctx(), id, BREATH) else {
        return;
    };
    let from = ui.data(|d| d.get_temp(r.id.with("foyer"))).unwrap_or(0.5);
    let light = theme::pal()
        .strong
        .gamma_multiply(0.22 * (1.0 - k).powf(0.8));
    let fill = Fill::new(rect, radius, Way::Up, from, seed_of(id));
    let k = (k * 1.05).min(0.999);
    let foot = light.gamma_multiply(0.15);
    ui.painter()
        .add(fill.burning(ui.painter(), k, (foot, light)));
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
    let lick = (gone.length() * 0.6).min(26.0) * (1.0 - k).powf(0.8) * (k * 7.0).min(1.0);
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
    let tail = strip(ui.painter(), at, way, (color, color), |s| {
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
    const N: usize = 10;
    let place = |curve: usize, i: usize| {
        let (x, y) = EMBER[curve][i];
        let (to_x, to_y) = FLAME[curve][i];
        let (x, y) = (x + (to_x - x) * k, y + (to_y - y) * k);
        vec2(x - lean * (-y).max(0.0), y) * radius
    };
    let mut points = Vec::with_capacity(7 * N);
    for curve in 0..7 {
        let start = place((curve + 6) % 7, 2);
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
    let lick = if moving { 8.0 } else { 0.0 };
    let wide = (rect.width() * shown).max(height.min(rect.width() * shown * 8.0));
    let t = shown * 40.0;
    let ink = (theme::ORANGE, theme::ORANGE);
    let fill = strip(ui.painter(), rect, Way::Right, ink, |s| {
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

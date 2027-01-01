//! La peau d'une flamme en volume, et ce qu'on y pose : un tatouage en suit les creux et
//! s'arrête à son bord. Mêmes règles que `scene.js` du client web.

use super::flame::{BODY, CX, Volume};
use eframe::egui::{Pos2, pos2};
use std::f32::consts::PI;

/// Combien de hauteurs, et de points de large, sont mesurés.
const ROWS: usize = 40;
const COLUMNS: usize = 16;

/// La peau à une hauteur : son milieu, sa demi-largeur, puis sa profondeur devant et
/// derrière. Les points se resserrent vers les bords, là où elle tourne le plus vite.
#[derive(Clone)]
struct Row {
    mid: f32,
    half: f32,
    front: [f32; COLUMNS + 1],
    rear: [f32; COLUMNS + 1],
}

/// La peau d'une flamme au repos, mesurée une fois pour toutes. Même surface que
/// `flamme.glsl`.
pub struct Hull {
    rows: Vec<Row>,
    /// La même, aux pentes adoucies : un dessin du visage y garde sa forme sur les côtés et
    /// sous la bouche. Seuls ses bords s'écartent de la vraie, et la vue les arrête à ceux
    /// de la flamme.
    soft: Vec<Row>,
    low: f32,
    high: f32,
    wide: f32,
    tall: f32,
    /// Son bord du bas, de la hauteur la plus large au pied : milieu, demi-largeur, hauteur.
    foot: Vec<[f32; 3]>,
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Où est une colonne, de -1 à 1.
fn column(i: usize) -> f32 {
    ((i as f32 / COLUMNS as f32 - 0.5) * PI).sin()
}

/// Une mèche : son pied, ce qui la courbe, son axe et ses rayons.
struct Strand {
    root: [f32; 3],
    m: [f32; 3],
    n: [f32; 3],
    axis: [f32; 3],
    long: f32,
    thick: f32,
    thin: f32,
}

impl Strand {
    fn distance(&self, at: [f32; 3]) -> f32 {
        let q: [f32; 3] = std::array::from_fn(|i| at[i] - self.root[i]);
        let mut t = (dot(q, self.axis) / self.long).clamp(0.0, 1.0);
        let off = |t: f32| -> [f32; 3] {
            std::array::from_fn(|i| 2.0 * self.m[i] * t + self.n[i] * t * t - q[i])
        };
        for _ in 0..3 {
            let e = off(t);
            let d = std::array::from_fn(|i| 2.0 * (self.m[i] + self.n[i] * t));
            t = (t - dot(e, d) / (dot(d, d) + (2.0 * dot(e, self.n)).abs() + 1e-4)).clamp(0.0, 1.0);
        }
        let (e, s) = (off(t), 1.0 - t * t);
        (dot(e, e).sqrt() - self.thin - (self.thick - self.thin) * s * lerp(s, 1.0, 0.35)) * 0.8
    }
}

fn joined(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

impl Hull {
    /// `v` : la flamme au repos, de face. `level` : sous cette hauteur, la peau adoucie ne
    /// rentre presque plus.
    pub fn new(v: &Volume, level: f32) -> Self {
        let strands: Vec<Strand> = (0..v.count)
            .filter(|&i| v.roots[i][3] >= 0.02)
            .map(|i| {
                let three = |p: [f32; 4]| [p[0], p[1], p[2]];
                let (a, b, c) = (three(v.roots[i]), three(v.bends[i]), three(v.tips[i]));
                let m: [f32; 3] = std::array::from_fn(|j| b[j] - a[j]);
                let axis: [f32; 3] = std::array::from_fn(|j| c[j] - a[j]);
                Strand {
                    root: a,
                    m,
                    n: std::array::from_fn(|j| c[j] - b[j] - m[j]),
                    axis,
                    long: dot(axis, axis),
                    thick: v.bends[i][3],
                    thin: v.tips[i][3],
                }
            })
            .collect();
        let body = v.body;
        let map = |at: [f32; 3]| {
            let over = |by: &dyn Fn(f32) -> f32| {
                let p: [f32; 3] = std::array::from_fn(|i| at[i] / by(body[i]));
                dot(p, p).sqrt()
            };
            let (near, far) = (over(&|b| b), over(&|b| b * b));
            let mut d = near * (near - 1.0) / far.max(1e-3);
            for s in &strands {
                d = joined(d, s.distance(at), 0.24);
            }
            let floor = v.floor - at[1];
            let h = (0.22 - (d - floor).abs()).max(0.0) / 0.22;
            d.max(floor) + h * h * 0.055
        };
        // Un rayon, de face ou de dos : la profondeur de la peau, ou rien s'il passe à côté.
        let ray = |x: f32, y: f32, way: f32| {
            let mut z = 1.4;
            for _ in 0..28 {
                let d = map([x, y, z * way]);
                if d < 0.008 {
                    return Some(z * way);
                }
                z -= d;
                if z <= -1.2 {
                    break;
                }
            }
            None
        };
        let (low, high) = (v.floor + 0.012, v.around[3] - 0.16);
        // Le bord, en venant de `from`.
        let edge = |from: f32, y: f32| {
            let step = -0.08 * from.signum();
            let mut x = from;
            while ray(x, y, 1.0).is_none() {
                x += step;
                if x.abs() > from.abs() + 0.01 {
                    return None;
                }
            }
            let mut out = x - step;
            for _ in 0..5 {
                let half = (x + out) / 2.0;
                if ray(half, y, 1.0).is_none() {
                    out = half;
                } else {
                    x = half;
                }
            }
            Some(x)
        };
        let mut rows: Vec<Row> = Vec::with_capacity(ROWS + 1);
        for j in 0..=ROWS {
            let y = lerp(low, high, j as f32 / ROWS as f32);
            let row = match (edge(v.around[0], y), edge(v.around[2], y)) {
                (Some(left), Some(right)) => {
                    let (mid, half) = ((left + right) / 2.0, ((right - left) / 2.0).max(0.01));
                    let at = |way: f32| {
                        std::array::from_fn(|i| {
                            ray(mid + half * 0.998 * column(i), y, way).unwrap_or(0.0)
                        })
                    };
                    let (mut front, mut rear): ([f32; COLUMNS + 1], [f32; COLUMNS + 1]) =
                        (at(1.0), at(-1.0));
                    // Sur les côtés, le devant rejoint le dos : aucun joint ne s'ouvre entre
                    // un motif et sa suite.
                    for i in [0, COLUMNS] {
                        let seam = (front[i] + rear[i]) / 2.0;
                        (front[i], rear[i]) = (seam, seam);
                    }
                    Row {
                        mid,
                        half,
                        front,
                        rear,
                    }
                }
                _ => rows.last().cloned().unwrap_or(Row {
                    mid: 0.0,
                    half: 0.01,
                    front: [0.0; COLUMNS + 1],
                    rear: [0.0; COLUMNS + 1],
                }),
            };
            rows.push(row);
        }
        // Tout en bas, le pied s'arrondit et un rayon passe à côté : il n'y a plus de peau.
        let bare = rows.iter().take_while(|r| r.half <= 0.01).count();
        let widest = (bare..rows.len() / 2).max_by(|&a, &b| rows[a].half.total_cmp(&rows[b].half));
        let height = |j: usize| lerp(low, high, j as f32 / ROWS as f32);
        let foot = (bare..=widest.unwrap_or(bare)).rev();
        let foot = foot
            .map(|j| [rows[j].mid, rows[j].half, height(j)])
            .collect();
        let level = ((level - low) / (high - low)).clamp(0.0, 1.0) * ROWS as f32;
        let (from, k) = (level.floor() as usize, level.fract());
        let next = &rows[(from + 1).min(ROWS)];
        let soft = rows.iter().enumerate().map(|(j, row)| {
            let eased = |of: &dyn Fn(&Row) -> [f32; COLUMNS + 1], way: f32| {
                let mut out = of(row).map(|z| z * way);
                if (j as f32) < level {
                    let (a, b) = (of(&rows[from]), of(next));
                    for (i, z) in out.iter_mut().enumerate() {
                        *z = lerp(lerp(a[i], b[i], k) * way, *z, 0.15);
                    }
                }
                let down =
                    |i: usize, near: usize| 1.15 * row.half * (column(i) - column(near)).abs();
                for i in COLUMNS / 2 + 1..=COLUMNS {
                    out[i] = out[i].max(out[i - 1] - down(i, i - 1));
                }
                for i in (0..COLUMNS / 2).rev() {
                    out[i] = out[i].max(out[i + 1] - down(i, i + 1));
                }
                out.map(|z| z * way)
            };
            Row {
                front: eased(&|r| r.front, 1.0),
                rear: eased(&|r| r.rear, -1.0),
                ..*row
            }
        });
        Self {
            soft: soft.collect(),
            rows,
            low,
            high,
            wide: body[0],
            tall: body[1],
            foot,
        }
    }
}

/// Une forme tournée, prête à peindre. `open` : un trait coupé, à ne pas refermer.
#[derive(Clone, Default, Debug)]
pub struct Line {
    pub points: Vec<Pos2>,
    pub open: bool,
    /// Ce qu'elle a d'effacé, de 0 à 1 : vue par la tranche, au bord de la flamme, il n'en
    /// resterait qu'un filet.
    pub faded: f32,
}

/// Ce que s'efface une forme dont on ne voit que cette largeur.
fn faded(shown: f32) -> f32 {
    1.0 - ((shown - 0.012) / 0.05).clamp(0.0, 1.0)
}

impl Line {
    pub fn whole(points: Vec<Pos2>) -> Self {
        Self {
            points,
            ..Default::default()
        }
    }

    /// `from`, ses points avant de tourner. Large à l'origine, et vue par la tranche : elle
    /// s'efface.
    pub fn thinned(&mut self, from: &[Pos2]) {
        let wide = |all: &[Pos2]| {
            let (a, b) = all
                .iter()
                .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
            (b - a).max(0.0)
        };
        let own = wide(from);
        if own > 14.0 {
            self.faded = 1.0 - ((wide(&self.points) / own - 0.05) / 0.11).clamp(0.0, 1.0);
        }
    }
}

/// Une peau à cet instant, vue sous un angle.
pub struct Hide<'a> {
    hull: &'a Hull,
    /// Hauteur du milieu du corps, dans le repère du dessin.
    middle: f32,
    /// Ce que le corps gagne en largeur et en hauteur.
    across: f32,
    up: f32,
    sin: f32,
    cos: f32,
    /// Ses bords, à chaque hauteur.
    edges: Vec<[f32; 2]>,
}

/// Un point de la peau : sa place, la pente autour, et sa hauteur.
struct Spot {
    /// De -1 à 1, d'un bord à l'autre.
    e: f32,
    x: f32,
    z: f32,
    slide: f32,
    sink: f32,
    row: usize,
    k: f32,
}

/// Ce qu'on pose : un trait de cette épaisseur, fermé ou non ; ou une forme pleine.
#[derive(Clone, Copy)]
pub struct Ink {
    pub width: f32,
    pub closed: bool,
}

impl<'a> Hide<'a> {
    pub fn new(hull: &'a Hull, middle: f32, body: [f32; 2], yaw: f32) -> Self {
        let (sin, cos) = yaw.sin_cos();
        let edges = hull.rows.iter().map(|row| {
            let mut out = [9.0f32, -9.0f32];
            for i in 0..=COLUMNS {
                let x = (row.mid + row.half * column(i)) * cos;
                for z in [row.front[i], row.rear[i]] {
                    out = [out[0].min(x + z * sin), out[1].max(x + z * sin)];
                }
            }
            out
        });
        Self {
            edges: edges.collect(),
            hull,
            middle,
            across: body[0] / hull.wide,
            up: body[1] / hull.tall,
            sin,
            cos,
        }
    }

    /// `rear` : dans le dos, vu de dos.
    fn spot(&self, p: Pos2, rear: bool, rows: &[Row]) -> Spot {
        let Hull { low, high, .. } = self.hull;
        let y = (self.middle - p.y) / BODY / self.up;
        let r = ((y - low) / (high - low)).clamp(0.0, 0.99999) * ROWS as f32;
        let (j, k) = (r.floor() as usize, r.fract());
        let (a, b) = (&rows[j], &rows[j + 1]);
        let way = if rear { -1.0 } else { 1.0 };
        let mid = lerp(a.mid, b.mid, k) * way;
        let half = lerp(a.half, b.half, k);
        let e = (((p.x - CX) / BODY / self.across - mid) / half).clamp(-1.0, 1.0);
        let g = (e.asin() / PI + 0.5) * COLUMNS as f32;
        let i = (g.floor() as usize).min(COLUMNS - 1);
        let deep = |row: &Row, i: usize| match rear {
            false => row.front[i],
            true => -row.rear[COLUMNS - i],
        };
        let at = |i: usize| lerp(deep(a, i), deep(b, i), k);
        let (from, to) = (at(i), at(i + 1));
        Spot {
            e,
            x: mid + half * e,
            z: lerp(from, to, g - i as f32),
            slide: (1.0 - e * e).max(0.0).sqrt() * half * PI / COLUMNS as f32,
            sink: to - from,
            row: j,
            k,
        }
    }

    /// Le pied est plus rond que le dessin : ce qui en dépasse vers le bas va au plus près
    /// sur son bord, au lieu de se pincer vers le milieu.
    fn footed(&self, p: Pos2, rear: bool) -> Pos2 {
        let way = if rear { -1.0 } else { 1.0 };
        let foot = &self.hull.foot;
        let (Some(first), Some(last)) = (foot.first(), foot.last()) else {
            return p;
        };
        let at = pos2(
            (p.x - CX) / BODY / self.across,
            (self.middle - p.y) / BODY / self.up,
        );
        if at.y >= first[2] {
            return p;
        }
        let side = if at.x < first[0] * way { -1.0 } else { 1.0 };
        let edge = |r: &[f32; 3]| pos2(r[0] * way + side * r[1], r[2]);
        let inside = foot.windows(2).any(|r| {
            let (a, b) = (edge(&r[0]), edge(&r[1]));
            (b.y..=a.y).contains(&at.y) && {
                let x = lerp(b.x, a.x, (at.y - b.y) / (a.y - b.y));
                (x - at.x) * side >= 0.0
            }
        });
        if inside {
            return p;
        }
        // Le dessous est plat, puis le bord remonte.
        let mut best = pos2(last[0] * way, last[2]);
        let mut far = f32::MAX;
        let ends = std::iter::once((best, edge(last)));
        for (a, b) in ends.chain(foot.windows(2).map(|r| (edge(&r[0]), edge(&r[1])))) {
            let along = b - a;
            let k = (at - a).dot(along) / along.length_sq().max(1e-9);
            let on = a + along * k.clamp(0.0, 1.0);
            if on.distance_sq(at) < far {
                (best, far) = (on, on.distance_sq(at));
            }
        }
        pos2(
            CX + best.x * self.across * BODY,
            self.middle - best.y * self.up * BODY,
        )
    }

    /// Ses bords à la hauteur `y` du dessin.
    pub fn sides(&self, y: f32) -> [f32; 2] {
        let at = self.spot(pos2(CX, y), false, &self.hull.rows);
        let edge = |i: usize| lerp(self.edges[at.row][i], self.edges[at.row + 1][i], at.k);
        [0, 1].map(|i| CX + edge(i) * self.across * BODY)
    }

    /// La profondeur de la vraie peau en ce point du devant, en rayons de flamme.
    pub fn depth(&self, p: Pos2) -> f32 {
        self.spot(p, false, &self.hull.rows).z * self.across
    }

    /// Celle du visage, aux pentes adoucies.
    pub fn face(&self, p: Pos2) -> f32 {
        self.spot(p, false, &self.hull.soft).z * self.across
    }

    /// Pose une forme sur la peau, devant ou dans le dos. Un trait s'arrête au bord ; un
    /// aplat le longe. `real` : sur la vraie peau, ou sur l'adoucie.
    pub fn lay(&self, points: &[Pos2], rear: bool, ink: Ink, real: bool) -> Vec<Line> {
        let rows = if real {
            &self.hull.rows
        } else {
            &self.hull.soft
        };
        let way = if rear { -1.0 } else { 1.0 };
        let (s, c) = (self.sin * way, self.cos * way);
        let line = ink.width > 0.0;
        let thin = ink.width / 2.0 / BODY / self.across;
        let mut shown = 0.0f32;
        let put = |p: Pos2| {
            let p = self.footed(p, rear);
            let at = self.spot(p, rear, rows);
            let on = at.slide * c + at.sink * s > 1e-3;
            let edge = |i: usize| lerp(self.edges[at.row][i], self.edges[at.row + 1][i], at.k);
            // Trop large pour tenir, un trait passe au milieu.
            let slim = thin.min((edge(1) - edge(0)).max(0.0) / 2.0);
            let (left, right) = (edge(0) + slim, edge(1) - slim);
            let x = at.x * c + at.z * s;
            // Passé de l'autre côté, il s'arrête au bord par où il est sorti.
            let out = if s.abs() < 0.06 && c > 0.0 {
                at.e >= 0.0
            } else {
                s >= 0.0
            };
            let x = match (on, out) {
                (true, _) => x.max(left).min(right),
                (_, true) => right,
                _ => left,
            };
            let inner = if on { (x - left).min(right - x) } else { 0.0 };
            shown = shown.max(inner);
            (pos2(CX + x * self.across * BODY, p.y), on, inner)
        };
        let all: Vec<_> = dense(points, line, ink.closed)
            .into_iter()
            .map(put)
            .collect();
        if !line {
            // Pas de filet au bord.
            let points = all.into_iter().map(|p| p.0).collect();
            return (shown > 0.012)
                .then(|| Line {
                    points,
                    faded: faded(shown),
                    ..Default::default()
                })
                .into_iter()
                .collect();
        }
        all.split(|p| !p.1)
            .filter(|run| run.len() > 1 && run.iter().any(|p| p.2 > 0.02))
            .map(|run| Line {
                points: run.iter().map(|p| p.0).collect(),
                open: true,
                faded: faded(run.iter().map(|p| p.2).fold(0.0, f32::max)),
            })
            .collect()
    }

    /// La hauteur du dessin où la flamme touche le sol.
    pub fn foot(&self) -> f32 {
        let low = self.hull.foot.last();
        low.map_or(f32::MAX, |f| self.middle - f[2] * self.up * BODY)
    }

    /// Un petit motif garde sa forme : il suit la peau par `middle`, à peine tassé sur les
    /// côtés.
    pub fn pin(&self, points: &[Pos2], middle: Pos2, rear: bool) -> Option<Line> {
        let way = if rear { -1.0 } else { 1.0 };
        let (s, c) = (self.sin * way, self.cos * way);
        let own = self.footed(middle, rear);
        let at = self.spot(own, rear, &self.hull.rows);
        let face = (at.slide * c + at.sink * s) / at.slide.hypot(at.sink).max(1e-6);
        let x = CX + (at.x * c + at.z * s) * self.across * BODY;
        let low = self.foot();
        let held = |p: Pos2| {
            let [left, right] = self.sides(p.y);
            pos2(p.x.clamp(left.min(right), left.max(right)), p.y)
        };
        let heart = held(pos2(x, own.y.min(low)));
        let put = |p: &Pos2| {
            let y = (p.y + own.y - middle.y).min(low);
            let p = pos2(x + (p.x - middle.x) * (face * 1.25).min(1.0), y);
            if held(p) == p {
                return p;
            }
            // Passé le bord, il se resserre vers son milieu au lieu de s'étaler le long.
            let (mut on, mut off) = (0.0, 1.0);
            for _ in 0..7 {
                let k = (on + off) / 2.0;
                let q = heart.lerp(p, k);
                if held(q) == q { on = k } else { off = k }
            }
            held(heart.lerp(p, on))
        };
        (face > 0.12).then(|| Line::whole(points.iter().map(put).collect()))
    }
}

/// Des points serrés : une longue ligne droite doit pouvoir suivre une surface ronde.
/// Un trait fermé repasse par son départ.
pub fn dense(points: &[Pos2], line: bool, closed: bool) -> Vec<Pos2> {
    const STEP: f32 = 13.0;
    let mut out = Vec::with_capacity(points.len() * 2);
    let around = !line || closed;
    for (i, a) in points.iter().enumerate() {
        out.push(*a);
        let next = match points.get(i + 1) {
            Some(next) => next,
            None if around => &points[0],
            None => break,
        };
        let cuts = ((a.distance(*next) / STEP) as usize).min(30);
        out.extend((1..=cuts).map(|k| a.lerp(*next, k as f32 / (cuts + 1) as f32)));
    }
    if line && closed {
        out.extend(points.first());
    }
    out
}

/// Garde d'une forme ce qui est devant le milieu de la flamme, ou derrière. Ses points ont
/// une profondeur. Un trait coupé peut donner plusieurs morceaux.
pub fn halves(points: &[(Pos2, f32)], line: bool, rear: bool) -> Vec<Line> {
    let deep = |p: &(Pos2, f32)| if rear { 0.02 - p.1 } else { p.1 + 0.02 };
    let cut = |a: &(Pos2, f32), b: &(Pos2, f32)| a.0.lerp(b.0, deep(a) / (deep(a) - deep(b)));
    if points.iter().all(|p| deep(p) < 0.045) {
        return Vec::new();
    }
    let mut out = vec![Line {
        points: Vec::new(),
        open: line,
        faded: 0.0,
    }];
    let last = points.len() - 1;
    for (i, p) in points.iter().enumerate() {
        let on = deep(p) >= 0.0;
        let before = match i {
            0 if line => None,
            0 => Some(&points[last]),
            _ => Some(&points[i - 1]),
        };
        if let Some(before) = before.filter(|b| (deep(b) >= 0.0) != on) {
            if line && on {
                out.push(Line {
                    points: Vec::new(),
                    open: true,
                    faded: 0.0,
                });
            }
            let at = cut(before, p);
            if let Some(run) = out.last_mut() {
                run.points.push(at);
            }
        }
        if on && let Some(run) = out.last_mut() {
            run.points.push(p.0);
        }
    }
    out.retain(|run| run.points.len() > 1);
    out
}

//! Un nombre fait de feu : à chaque seconde, la flamme enfle et prend la forme du
//! suivant. Même dessin que `paintBlazing` dans `poker.js`.

use super::lobby;
use eframe::egui::epaint::Mesh;
use eframe::egui::{self, Color32, Pos2, Vec2, vec2};
use std::cell::RefCell;
use std::collections::HashMap;
use std::f32::consts::PI;
use std::rc::Rc;

/// La demi-largeur d'un trait, pour un chiffre haut de 1.
const EMBER: f32 = 0.1;
/// Les cases où l'on calcule le feu, leur côté, et le haut de la première rangée.
const WIDE: usize = 78;
const HIGH: usize = 84;
const CELL: f32 = 0.021;
const TOP: f32 = -0.62;

const RED: [f32; 3] = [240.0, 62.0, 28.0];
const AMBER: [f32; 3] = [255.0, 143.0, 48.0];
const PALE: [f32; 3] = [255.0, 236.0, 170.0];

enum Bit {
    Point(f32, f32),
    /// Un arc : son centre, ses rayons, et d'un angle à l'autre en degrés.
    Arc([f32; 4], f32, f32),
}
use Bit::{Arc, Point};

/// Le trait de chaque chiffre, haut de 1 et centré.
fn strokes(digit: u8) -> Vec<Vec<Bit>> {
    match digit {
        0 => vec![vec![Arc([0.0, 0.5, 0.2, 0.4], 0.0, 360.0)]],
        1 => vec![vec![Point(-0.17, 0.25), Point(0.04, 0.1), Point(0.04, 0.9)]],
        2 => vec![vec![
            Arc([0.0, 0.31, 0.2, 0.21], -170.0, 35.0),
            Point(-0.2, 0.9),
            Point(0.22, 0.9),
        ]],
        3 => vec![
            vec![Arc([-0.02, 0.29, 0.19, 0.19], -150.0, 90.0)],
            vec![Arc([-0.02, 0.69, 0.22, 0.21], -90.0, 150.0)],
        ],
        4 => vec![vec![
            Point(0.1, 0.9),
            Point(0.1, 0.1),
            Point(-0.23, 0.66),
            Point(0.24, 0.66),
        ]],
        5 => vec![vec![
            Point(0.18, 0.1),
            Point(-0.15, 0.1),
            Point(-0.17, 0.46),
            Arc([0.0, 0.65, 0.21, 0.25], -115.0, 145.0),
        ]],
        6 => vec![
            vec![Arc([0.0, 0.67, 0.2, 0.23], 0.0, 360.0)],
            vec![Point(0.12, 0.1), Point(-0.1, 0.34), Point(-0.2, 0.66)],
        ],
        7 => vec![vec![Point(-0.2, 0.1), Point(0.21, 0.1), Point(-0.06, 0.9)]],
        8 => vec![
            vec![Arc([0.0, 0.29, 0.17, 0.19], 0.0, 360.0)],
            vec![Arc([0.0, 0.69, 0.21, 0.21], 0.0, 360.0)],
        ],
        _ => vec![
            vec![Arc([0.0, 0.33, 0.2, 0.23], 0.0, 360.0)],
            vec![Point(-0.12, 0.9), Point(0.1, 0.66), Point(0.2, 0.34)],
        ],
    }
}

/// Où se trouve une case, dans le repère du chiffre.
fn place(col: usize, row: usize) -> Vec2 {
    let x = (col as f32 - (WIDE - 1) as f32 / 2.0) * CELL;
    vec2(x, TOP + row as f32 * CELL)
}

/// À quelle distance du trait de ce nombre se trouve chaque case.
fn shape(n: u32) -> Rc<Vec<f32>> {
    thread_local! {
        static SHAPES: RefCell<HashMap<u32, Rc<Vec<f32>>>> = RefCell::default();
    }
    SHAPES.with_borrow_mut(|all| all.entry(n).or_insert_with(|| Rc::new(measure(n))).clone())
}

fn measure(n: u32) -> Vec<f32> {
    let text = n.to_string();
    let mut lines: Vec<Vec<Vec2>> = Vec::new();
    for (i, digit) in text.bytes().enumerate() {
        let aside = vec2((i as f32 - (text.len() - 1) as f32 / 2.0) * 0.56, 0.0);
        for stroke in strokes(digit - b'0') {
            let mut line = Vec::new();
            for bit in stroke {
                match bit {
                    Point(x, y) => line.push(vec2(x, y) + aside),
                    Arc([x, y, rx, ry], from, to) => line.extend((0..=18).map(|k| {
                        let a = (from + (to - from) * k as f32 / 18.0).to_radians();
                        vec2(x + rx * a.cos(), y + ry * a.sin()) + aside
                    })),
                }
            }
            lines.push(line);
        }
    }
    let far = |at: Vec2| {
        let pairs = lines.iter().flat_map(|l| l.windows(2));
        pairs.fold(9.0_f32, |best, w| {
            let (to, d) = (at - w[0], w[1] - w[0]);
            let k = (to.dot(d) / d.length_sq().max(1e-9)).clamp(0.0, 1.0);
            best.min((to - d * k).length())
        })
    };
    let cells = (0..WIDE * HIGH).map(|k| far(place(k % WIDE, k / WIDE)));
    cells.collect()
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

fn soft(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}

/// Un bruit doux, de 0 à 1.
fn noise(x: f32, y: f32) -> f32 {
    let hash = |i: f32, j: f32| {
        let v = (i * 127.1 + j * 311.7).sin() * 43_758.547;
        v - v.floor()
    };
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (soft(x - i), soft(y - j));
    let up = mix(hash(i, j), hash(i + 1.0, j), u);
    mix(up, mix(hash(i, j + 1.0), hash(i + 1.0, j + 1.0), u), v)
}

/// Lit une forme entre ses cases.
fn read(shape: &[f32], col: f32, row: f32) -> f32 {
    let c = col.clamp(0.0, WIDE as f32 - 1.001);
    let r = row.clamp(0.0, HIGH as f32 - 1.001);
    let (a, b) = (c.fract(), r.fract());
    let m = r as usize * WIDE + c as usize;
    let up = mix(shape[m], shape[m + 1], a);
    mix(up, mix(shape[m + WIDE], shape[m + WIDE + 1], a), b)
}

/// Les millisecondes qui restent, en secondes de feu, centrées ici. Sans temps, le
/// décor est calme : le nombre change d'un coup.
pub fn paint(
    p: &egui::Painter,
    at: Pos2,
    along: Vec2,
    high: f32,
    (left, from): (u32, u32),
    time: Option<f32>,
) {
    let t = time.unwrap_or(0.6);
    let secs = left.div_ceil(1000);
    let first = secs * 1000 >= from;
    let turn = if first || time.is_none() {
        1.0
    } else {
        ((secs * 1000 - left) as f32 / 480.0).min(1.0)
    };
    let k = soft(turn);
    let now = shape(secs);
    let old = shape(if first { secs } else { secs + 1 });
    let swell = (PI * k).sin();
    let heat = 1.0 - left as f32 / from as f32;
    let birth = time.map_or(1.0, |_| (from.saturating_sub(left) as f32 / 400.0).min(1.0));
    let thick = EMBER * (0.25 + 0.75 * birth) + 0.022 * swell;
    let wild = 0.024 + 0.012 * heat + 0.03 * swell;
    let reach = 0.042 + 0.02 * heat + 0.012 * swell;
    let far = |col: f32, row: f32| {
        let to = read(&now, col, row);
        if k >= 1.0 {
            to
        } else {
            mix(read(&old, col, row), to, k)
        }
    };
    let color = |col: usize, row: usize| {
        let (x, y) = (col as f32, row as f32);
        let Vec2 { x: u, y: v } = place(col, row);
        let sway =
            (v * 7.0 + t * 8.0 + u * 3.0).sin() * 0.6 + (v * 15.0 + t * 13.0 - u * 6.0).sin() * 0.4;
        let sway = sway * wild / CELL;
        let lick = noise(u * 11.0 + 40.0, v * 4.0 + t * 4.2);
        let body = thick - far(x + sway, y);
        // Ce qui brûle plus bas monte jusqu'ici, en s'amincissant ; moins dans le chiffre,
        // qui reste lisible.
        let cost = (0.004 + 0.022 * lick) * (1.0 + 1.6 * (v * 4.0).clamp(0.0, 1.0));
        let hot = (1..=10).fold(body, |hot, n| {
            let n = n as f32;
            let below = far(x + sway * (1.0 + n * 0.4), y + n * reach / CELL);
            hot.max(thick - n * cost - below)
        });
        if hot <= 0.0 {
            return Color32::TRANSPARENT;
        }
        let solid = (hot / 0.018).min(1.0);
        let amber = ((body.max(hot - 0.03) - 0.012) / 0.035).clamp(0.0, 1.0);
        let shade = 0.02 + 0.045 * lick + 0.022 * (1.0 - v).clamp(0.0, 1.0);
        let core = ((body - shade) / 0.04).clamp(0.0, 1.0);
        let part = |n: usize| (mix(mix(RED[n], AMBER[n], amber), PALE[n], core) * solid) as u8;
        Color32::from_rgba_premultiplied(part(0), part(1), part(2), (255.0 * solid) as u8)
    };

    let shine = 0.26 + 0.16 * heat + 0.12 * swell + 0.04 * (t * 9.0).sin();
    let light = at - vec2(0.0, high * 0.1);
    lobby::halo(p, light, vec2(1.3, 1.05) * high, AMBER_GLOW, shine * birth);

    let mut mesh = Mesh::default();
    for row in 0..HIGH {
        for col in 0..WIDE {
            let to = place(col, row) * high;
            let pos = at + along * to.x + vec2(0.0, to.y - 0.62 * high);
            mesh.colored_vertex(pos, color(col, row));
        }
    }
    let lit = |i: usize| mesh.vertices[i].color != Color32::TRANSPARENT;
    let corners = |k: usize| [k, k + 1, k + WIDE, k + WIDE + 1];
    let cells = (0..WIDE * (HIGH - 1)).filter(|k| k % WIDE < WIDE - 1);
    let burning: Vec<usize> = cells.filter(|k| corners(*k).into_iter().any(lit)).collect();
    for k in burning {
        let [a, b, c, d] = corners(k).map(|i| i as u32);
        mesh.add_triangle(a, b, c);
        mesh.add_triangle(b, c, d);
    }
    p.add(mesh);
}

const AMBER_GLOW: Color32 = Color32::from_rgb(0xff, 0x7a, 0x34);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_keeps_its_strokes_inside() {
        for n in 0..=15 {
            let far = measure(n);
            assert!(far.iter().any(|d| *d < CELL), "{n}");
            // Le feu ne se coupe pas net sur les côtés ni en bas.
            let edge = (0..WIDE * HIGH).filter(|k| {
                let col = k % WIDE;
                col == 0 || col == WIDE - 1 || k / WIDE == HIGH - 1
            });
            assert!(edge.into_iter().all(|k| far[k] > EMBER + 0.03), "{n}");
        }
    }
}

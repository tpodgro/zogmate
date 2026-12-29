//! Les cartes de « Qui a soufflé ? » : où l'on marche, ce que les murs cachent, où sont les
//! corvées et les cheminées. `tools/gen-refuge.py` les écrit avec leur image. Le
//! serveur y vérifie les pas de chacun, l'application y trace la lumière.

use std::collections::{HashMap, VecDeque};
use std::sync::OnceLock;
use zogmate_proto::refuge::{GIRTH, Place, Spot};

pub type Point = (f32, f32);

#[derive(serde::Deserialize)]
pub struct Room {
    #[serde(rename = "nom")]
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Le bruit des pas, et ce qu'on y entend.
    #[serde(rename = "pas")]
    pub floor: String,
    #[serde(rename = "fond")]
    pub hum: Option<String>,
}

/// Le mini-jeu d'une corvée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize)]
pub enum Gesture {
    /// Toucher au bon moment.
    #[serde(rename = "Viser")]
    Aim,
    /// Refaire une suite de mémoire.
    #[serde(rename = "Retenir")]
    Recall,
    /// Passer partout.
    #[serde(rename = "Frotter")]
    Scrub,
    /// Tenir des aiguilles dans le vert.
    #[serde(rename = "Regler")]
    Tune,
    /// Remplir sans déborder.
    #[serde(rename = "Remplir")]
    Fill,
    /// Mettre chaque chose dans sa caisse.
    #[serde(rename = "Ranger")]
    Sort,
    /// Relier des étoiles, comme sur le modèle.
    #[serde(rename = "Relier")]
    Link,
    /// Recouvrir une onde.
    #[serde(rename = "Onde")]
    Wave,
    /// Relier des fils.
    #[serde(rename = "Brancher")]
    Wire,
    /// Amener l'eau à la sortie.
    #[serde(rename = "Tuyaux")]
    Pipe,
    /// Attraper ce qui vole.
    #[serde(rename = "Attraper")]
    Catch,
    /// Tourner un cadran jusqu'à trois nombres.
    #[serde(rename = "Crocheter")]
    Crack,
    /// Équilibrer une balance.
    #[serde(rename = "Peser")]
    Weigh,
    /// Remettre des morceaux en ordre.
    #[serde(rename = "Assembler")]
    Mend,
    /// Retrouver les paires.
    #[serde(rename = "Paires")]
    Pairs,
    /// Mettre une horloge à l'heure.
    #[serde(rename = "Horloge")]
    Clock,
    /// Suivre une ligne.
    #[serde(rename = "Suivre")]
    Trace,
    /// Tourner une manivelle à la bonne vitesse.
    #[serde(rename = "Mouliner")]
    Crank,
    /// Retaper des signes.
    #[serde(rename = "Composer")]
    Code,
    /// Garder une cible au milieu.
    #[serde(rename = "Pointer")]
    Track,
    /// Tout allumer, quand chaque lanterne change ses voisines.
    #[serde(rename = "Allumer")]
    Light,
}

#[derive(serde::Deserialize)]
pub struct Chore {
    #[serde(rename = "geste")]
    pub gesture: Gesture,
    #[serde(rename = "nom")]
    pub name: String,
    pub x: f32,
    pub y: f32,
    /// Ce qu'on y voit, quand le même geste sert à plusieurs corvées.
    #[serde(default, rename = "decor")]
    pub look: String,
}

#[derive(serde::Deserialize)]
pub struct Flue {
    pub x: f32,
    pub y: f32,
    /// On passe d'une cheminée à une autre du même conduit.
    #[serde(rename = "reseau")]
    pub net: u8,
}

#[derive(serde::Deserialize)]
pub struct Chart {
    #[serde(rename = "taille")]
    pub size: (usize, usize),
    #[serde(rename = "cases")]
    cells: Vec<String>,
    #[serde(rename = "pieces")]
    pub rooms: Vec<Room>,
    #[serde(rename = "corvees")]
    pub chores: Vec<Chore>,
    #[serde(rename = "cheminees")]
    pub flues: Vec<Flue>,
    #[serde(rename = "volets")]
    pub shutters: [Point; 2],
    #[serde(rename = "lanterne")]
    pub lantern: Point,
    #[serde(rename = "cloche")]
    pub bell: Point,
    #[serde(rename = "feu")]
    pub fire: Point,
}

pub fn chart(place: Place) -> &'static Chart {
    static CHARTS: [OnceLock<Chart>; 3] = [const { OnceLock::new() }; 3];
    CHARTS[place as usize].get_or_init(|| {
        let plan = crate::scenes::game(&format!("{}.json", place.file())).expect("une carte");
        serde_json::from_slice(plan).expect("une carte")
    })
}

pub fn far(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// En centièmes de case, comme sur le réseau.
pub fn pack(p: Point) -> Spot {
    let one = |v: f32| (v * 100.0).round().clamp(0.0, f32::from(u16::MAX)) as u16;
    (one(p.0), one(p.1))
}

pub fn unpack(s: Spot) -> Point {
    (f32::from(s.0) / 100.0, f32::from(s.1) / 100.0)
}

impl Chart {
    fn cell(&self, x: i32, y: i32) -> u8 {
        let row = usize::try_from(y).ok().and_then(|y| self.cells.get(y));
        let cell = row.and_then(|r| r.as_bytes().get(usize::try_from(x).ok()?));
        cell.copied().unwrap_or(b'#')
    }

    pub fn wall(&self, x: i32, y: i32) -> bool {
        self.cell(x, y) == b'#'
    }

    /// Une flamme de cette demi-largeur tient-elle ici ?
    pub fn stands(&self, (x, y): Point, girth: f32) -> bool {
        let span = |v: f32| (v - girth).floor() as i32..=(v + girth).floor() as i32;
        span(y).all(|cy| {
            span(x).all(|cx| {
                if self.cell(cx, cy) == b'.' {
                    return true;
                }
                // Le point de la case le plus proche : les coins sont ronds.
                let near = (
                    x.clamp(cx as f32, cx as f32 + 1.0),
                    y.clamp(cy as f32, cy as f32 + 1.0),
                );
                far(near, (x, y)) >= girth
            })
        })
    }

    /// Avance en glissant le long de ce qui bloque.
    pub fn slide(&self, from: Point, by: Point) -> Point {
        let steps = (by.0.hypot(by.1) / 0.1).ceil().max(1.0);
        let (dx, dy) = (by.0 / steps, by.1 / steps);
        let mut at = from;
        for _ in 0..steps as u32 {
            // Tout droit, puis d'un côté ou de l'autre. Contre un coin, on le
            // contourne.
            let long = dx.hypot(dy);
            let tries = [
                (dx, dy),
                (dx, 0.0),
                (0.0, dy),
                (dx * 0.5, long * 0.7),
                (dx * 0.5, -long * 0.7),
                (long * 0.7, dy * 0.5),
                (-long * 0.7, dy * 0.5),
            ];
            let straight = dx.abs() < 1e-4 || dy.abs() < 1e-4;
            let open = tries.iter().enumerate().find(|(n, (x, y))| {
                let along = match n {
                    0 => true,
                    1 => dx.abs() > 1e-4,
                    2 => dy.abs() > 1e-4,
                    3 | 4 => straight && dx.abs() > 1e-4,
                    _ => straight && dy.abs() > 1e-4,
                };
                along && self.stands((at.0 + x, at.1 + y), GIRTH)
            });
            let Some((_, (x, y))) = open else { break };
            at = (at.0 + x, at.1 + y);
        }
        at
    }

    /// Longueur libre dans cette direction avant un mur, jusqu'à `most`, et si ce
    /// mur est au-dessus : on en voit alors la façade.
    pub fn ray(&self, (x, y): Point, (dx, dy): Point, most: f32) -> (f32, bool) {
        let (mut cx, mut cy) = (x.floor() as i32, y.floor() as i32);
        let axis = |v: f32, d: f32| {
            if d.abs() < 1e-6 {
                return (0, f32::INFINITY, f32::INFINITY);
            }
            let next = if d > 0.0 {
                v.floor() + 1.0 - v
            } else {
                v - v.floor()
            };
            (d.signum() as i32, next / d.abs(), 1.0 / d.abs())
        };
        let (sx, mut tx, step_x) = axis(x, dx);
        let (sy, mut ty, step_y) = axis(y, dy);
        loop {
            let t = tx.min(ty);
            if t >= most {
                return (most, false);
            }
            let side = tx < ty;
            if side {
                cx += sx;
                tx += step_x;
            } else {
                cy += sy;
                ty += step_y;
            }
            if self.wall(cx, cy) {
                return (t, !side && sy < 0);
            }
        }
    }

    /// Voit-on `b` depuis `a`, à cette distance au plus ?
    pub fn sees(&self, a: Point, b: Point, most: f32) -> bool {
        let long = far(a, b);
        if long > most {
            return false;
        }
        long < 0.01
            || self
                .ray(a, ((b.0 - a.0) / long, (b.1 - a.1) / long), long)
                .0
                >= long
    }

    /// Les coins de mur autour de ce point : la lumière y tourne.
    pub fn corners(&self, (x, y): Point, most: f32) -> Vec<Point> {
        let span = |v: f32| (v - most).ceil() as i32..=(v + most).floor() as i32;
        let mut out = vec![];
        for cy in span(y) {
            for cx in span(x) {
                let around = [(cx - 1, cy - 1), (cx, cy - 1), (cx - 1, cy), (cx, cy)];
                let walls = around.iter().filter(|(x, y)| self.wall(*x, *y)).count();
                if walls == 1 || walls == 3 {
                    out.push((cx as f32, cy as f32));
                }
            }
        }
        out
    }

    /// Le nom de la pièce où l'on est.
    pub fn room(&self, (x, y): Point) -> Option<&Room> {
        let inside = |r: &&Room| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        self.rooms.iter().find(inside)
    }

    /// Le chemin le plus court pour une flamme, de case en case. Vide s'il n'y en a
    /// pas.
    pub fn way(&self, from: Point, to: Point) -> Vec<Point> {
        let cell = |p: Point| (p.0.floor() as i32, p.1.floor() as i32);
        let mid = |k: (i32, i32)| (k.0 as f32 + 0.5, k.1 as f32 + 0.5);
        let (start, end) = (cell(from), cell(to));
        let mut came = HashMap::from([(start, start)]);
        let mut todo = VecDeque::from([start]);
        while let Some(at) = todo.pop_front() {
            if at == end {
                break;
            }
            for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let next = (at.0 + x, at.1 + y);
                if self.stands(mid(next), GIRTH) && !came.contains_key(&next) {
                    came.insert(next, at);
                    todo.push_back(next);
                }
            }
        }
        if !came.contains_key(&end) {
            return vec![];
        }
        let mut out = vec![];
        let mut at = end;
        while let Some(before) = came.get(&at).filter(|b| **b != at) {
            out.push(mid(at));
            at = *before;
        }
        // D'abord le milieu de sa case : de là, aucun coin ne dépasse.
        out.push(mid(start));
        out.reverse();
        out
    }

    /// Les places autour du grand feu.
    pub fn ring(&self, n: usize, of: usize) -> Point {
        let a = (n as f32 + 0.5) / of.max(1) as f32 * std::f32::consts::TAU;
        (self.fire.0 + 3.4 * a.sin(), self.fire.1 - 2.7 * a.cos())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::refuge::{MAX_FLAMES, REACH};

    /// Tous les endroits où l'on peut aller depuis le grand feu.
    fn reached(c: &Chart) -> Vec<Point> {
        let mut seen = std::collections::HashSet::new();
        let start = c.ring(0, 12);
        let key = |p: Point| ((p.0 * 2.0).round() as i32, (p.1 * 2.0).round() as i32);
        let mut todo = vec![key(start)];
        while let Some(k) = todo.pop() {
            let p = (k.0 as f32 / 2.0, k.1 as f32 / 2.0);
            if !c.stands(p, GIRTH) || !seen.insert(k) {
                continue;
            }
            for (x, y) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                todo.push((k.0 + x, k.1 + y));
            }
        }
        seen.into_iter()
            .map(|k| (k.0 as f32 / 2.0, k.1 as f32 / 2.0))
            .collect()
    }

    #[test]
    fn everything_can_be_reached() {
        for place in Place::ALL {
            let c = chart(place);
            assert_eq!(c.cells.len(), c.size.1);
            assert!(c.cells.iter().all(|r| r.len() == c.size.0));
            let all = reached(c);
            let spots = (c.chores.iter().map(|s| (s.x, s.y)))
                .chain(c.flues.iter().map(|s| (s.x, s.y)))
                .chain(c.shutters)
                .chain([c.lantern, c.bell]);
            for spot in spots {
                let near = |p: &&Point| far(**p, spot) < REACH * 0.7 && c.sees(**p, spot, 9.0);
                assert!(all.iter().any(|p| near(&p)), "{place:?} {spot:?}");
            }
            for room in &c.rooms {
                let inside = |p: &&Point| c.room(**p).is_some_and(|r| r.name == room.name);
                assert!(all.iter().any(|p| inside(&p)), "{}", room.name);
            }
            for of in 1..=MAX_FLAMES {
                assert!((0..of).all(|n| c.stands(c.ring(n, of), GIRTH)), "{of}");
            }
            for net in 0..3 {
                assert_eq!(c.flues.iter().filter(|f| f.net == net).count(), 3);
            }
        }
    }

    /// Une corvée ne ressemble pas à la suivante : sur une carte, aucun mini-jeu ne
    /// revient sous le même habit.
    #[test]
    fn chores_do_not_repeat() {
        for place in Place::ALL {
            let mut seen = std::collections::HashSet::new();
            for c in &chart(place).chores {
                assert!(seen.insert((c.gesture, &c.look)), "{place:?} {}", c.name);
                assert_ne!(c.gesture, Gesture::Light);
            }
        }
        // Les versions d'avant les cartes ne connaissent que ces dix-huit places.
        assert_eq!(chart(Place::Refuge).chores.len(), 18);
    }

    #[test]
    fn walls_stop_eyes_and_feet() {
        let c = chart(Place::Refuge);
        let hall = c.ring(0, 12);
        // Du dortoir à la grande salle, le mur cache tout, sauf par le couloir.
        assert!(!c.sees(hall, (20.0, 8.0), 50.0));
        assert!(c.sees((24.0, 8.0), (24.0, 14.5), 50.0));
        let mut at = (18.0, 17.0);
        for _ in 0..200 {
            at = c.slide(at, (-0.15, -0.1));
            assert!(c.stands(at, GIRTH * 0.99));
        }
        assert!(
            c.room(at).is_some_and(|r| r.name == "Grande salle"),
            "{at:?}"
        );
        // On glisse contre un mur pour trouver la porte.
        let mut at = (31.0, 17.6);
        for _ in 0..60 {
            at = c.slide(at, (0.15, 0.02));
        }
        assert!(at.0 > 34.0, "{at:?}");
    }
}

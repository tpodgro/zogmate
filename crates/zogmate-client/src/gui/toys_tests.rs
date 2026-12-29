//! Un joueur soigneux finit chaque mini-jeu ; personne au plateau, aucun ne se finit.

use super::*;
use crate::theme;
use eframe::egui::{self, Rect, vec2};

/// Ce que ferait un bon joueur.
enum Want {
    Wait,
    Hover(P),
    Click(P),
    /// Appuyer là où l'on est.
    Tap,
    /// Appuyer là, et garder.
    Grab(P),
    Drag(P),
}

/// La souris va à cette vitesse, et souffle un peu entre deux clics.
const FAST: f32 = 900.0;
const BREATHER: f32 = 0.12;
const FRAME: f32 = 1.0 / 60.0;

#[derive(Default)]
struct Mouse {
    at: P,
    down: bool,
    rest: f32,
}

impl Mouse {
    fn go(&mut self, to: P) -> bool {
        let far = apart(self.at, to);
        let step = FAST * FRAME;
        if far <= step {
            self.at = to;
            return true;
        }
        self.at.0 += (to.0 - self.at.0) * step / far;
        self.at.1 += (to.1 - self.at.1) * step / far;
        false
    }

    fn follow(&mut self, want: Want) -> Hand {
        let before = self.at;
        let was = self.down;
        self.rest -= FRAME;
        let ready = self.rest <= 0.0 && !was;
        self.down = match want {
            Want::Wait => false,
            Want::Hover(to) => {
                self.go(to);
                false
            }
            Want::Tap => ready,
            Want::Click(to) => self.go(to) && ready,
            Want::Grab(to) => was || self.go(to) && ready,
            Want::Drag(to) => {
                self.go(to);
                was
            }
        };
        if was && !self.down {
            self.rest = BREATHER;
        }
        Hand {
            at: Some(self.at),
            down: self.down,
            pressed: self.down && !was,
            moved: apart(before, self.at),
        }
    }
}

/// Sous-ensemble des `n` premiers qui convient.
fn subset(n: usize, good: impl Fn(&[bool]) -> bool) -> Vec<bool> {
    (0..1 << n)
        .map(|m| (0..n).map(|i| m >> i & 1 == 1).collect::<Vec<bool>>())
        .find(|s| good(s))
        .expect("une solution")
}

/// Le chemin de l'eau : pour chaque tuyau, les deux côtés qu'il doit ouvrir.
fn course(g: &Pipe, at: (i32, i32), by: u8, path: &mut Vec<(usize, [u8; 2])>) -> bool {
    let (x, y) = at;
    if (x, y, by) == (COLS as i32, g.to as i32, 2) {
        return true;
    }
    if x < 0 || y < 0 || x >= COLS as i32 || y >= ROWS as i32 {
        return false;
    }
    let i = y as usize * COLS + x as usize;
    if path.iter().any(|p| p.0 == i) {
        return false;
    }
    let ways: &[u8] = if g.cells[i].bend { &[1, 3] } else { &[2] };
    for way in ways {
        let on = (by + way) % 4;
        let (dx, dy) = SIDES[usize::from(on)];
        path.push((i, [by, on]));
        if course(g, (x + dx, y + dy), (on + 2) % 4, path) {
            return true;
        }
        path.pop();
    }
    false
}

fn round(center: P, r: f32, a: f32) -> P {
    (center.0 + a.cos() * r, center.1 + a.sin() * r)
}

fn guide(toy: &Toy, look: &str, m: &Mouse, t: f32) -> Want {
    let angle = |c: P| (m.at.1 - c.1).atan2(m.at.0 - c.0);
    match toy {
        Toy::Aim(g) => {
            let (k, low, wide) = g.now(t);
            let good = k > low + 0.02 && k < low + wide - 0.02 && t - g.swing > 0.2;
            if good { Want::Tap } else { Want::Wait }
        }
        Toy::Recall(g) => match g.order.get(g.done) {
            Some(n) if g.mine(t) => Want::Click((64.0 + 88.0 * *n as f32, 130.0)),
            _ => Want::Wait,
        },
        Toy::Scrub(g) => {
            let near = (g.spots.iter().filter(|s| s.dirt > 0.0))
                .min_by(|a, b| apart(a.at, m.at).total_cmp(&apart(b.at, m.at)));
            let Some(spot) = near else {
                return Want::Wait;
            };
            let wiggle = (t * 40.0).sin() * 18.0;
            let to = (spot.at.0 + wiggle, spot.at.1);
            if m.down {
                Want::Drag(to)
            } else {
                Want::Grab(to)
            }
        }
        Toy::Tune(g) => {
            let x = |n: usize| 96.0 + 144.0 * n as f32;
            let on = (0..3).find(|n| m.down && (m.at.0 - x(*n)).abs() < 50.0);
            if let Some(n) = on.filter(|n| g.at[*n] < g.goal[*n] + 0.07) {
                return Want::Drag((x(n), 236.0));
            }
            if m.down {
                return Want::Wait;
            }
            let low = (0..3)
                .min_by(|a, b| (g.at[*a] - g.goal[*a]).total_cmp(&(g.at[*b] - g.goal[*b])))
                .unwrap();
            if g.at[low] > g.goal[low] + 0.03 {
                return Want::Hover((x(low), 236.0));
            }
            Want::Grab((x(low), 236.0))
        }
        Toy::Fill(g) => {
            let Some(n) = (0..3).find(|n| !g.ok[*n]) else {
                return Want::Wait;
            };
            if g.full[n] >= g.goal[n] - 0.01 {
                return Want::Wait;
            }
            Want::Grab((96.0 + 144.0 * n as f32, 200.0))
        }
        Toy::Sort(g) => match g.held {
            Some(i) => {
                let to = (crate_x(g.list[i].n / 3), 256.0);
                if apart(m.at, to) < 2.0 {
                    Want::Wait
                } else {
                    Want::Drag(to)
                }
            }
            None => match g.list.iter().find(|o| !o.put) {
                Some(o) => Want::Grab(o.at),
                None => Want::Wait,
            },
        },
        Toy::Link(g) if m.down => Want::Drag(g.stars[g.next.min(g.stars.len() - 1)]),
        Toy::Link(g) => Want::Grab(g.stars[g.next - 1]),
        Toy::Wave(g) => {
            let off = |n: usize| g.goal[n] - g.now[n];
            if let Some(n) = g.held {
                if off(n).abs() < SLACK[n] * 0.4 {
                    return Want::Wait;
                }
                let by = (off(n) * 260.0).clamp(-6.0, 6.0);
                return Want::Drag((m.at.0 + by, m.at.1));
            }
            match (0..3).find(|n| off(*n).abs() >= SLACK[*n] * 0.5) {
                Some(n) => Want::Grab((96.0 + 144.0 * n as f32, 236.0)),
                None => Want::Wait,
            }
        }
        Toy::Wire(g) => {
            if let Some(i) = g.held {
                let to = g.right.iter().position(|n| *n == g.left[i]).unwrap();
                let to = (430.0, plug(to));
                return if apart(m.at, to) < 2.0 {
                    Want::Wait
                } else {
                    Want::Drag(to)
                };
            }
            match (0..5).find(|i| !g.done.contains(&g.left[*i])) {
                Some(i) => Want::Grab((60.0, plug(i))),
                None => Want::Wait,
            }
        }
        Toy::Pipe(g) => {
            let mut path = vec![];
            assert!(course(g, (0, g.from as i32), 2, &mut path), "sans issue");
            let wrong = path.iter().find(|(i, want)| {
                let now = g.cells[*i].opens();
                !want.iter().all(|d| now.contains(d))
            });
            match wrong {
                Some((i, _)) => Want::Click(cell(i % COLS, i / COLS)),
                None => Want::Wait,
            }
        }
        Toy::Catch(g) => {
            let clear = |p: P| (g.bugs.iter().filter(|b| b.bad)).all(|b| apart(b.at(t), p) > 34.0);
            let near = (g.bugs.iter().filter(|b| !b.bad && t - b.born > 0.4))
                .map(|b| b.at(t + FRAME))
                .filter(|p| clear(*p))
                .min_by(|a, b| apart(*a, m.at).total_cmp(&apart(*b, m.at)));
            near.map_or(Want::Wait, Want::Click)
        }
        Toy::Crack(g) => {
            let Some(goal) = g.code.get(g.next) else {
                return Want::Wait;
            };
            let now = (-g.turn / TAU * 60.0).rem_euclid(60.0);
            let off = (*goal as f32 - now + 30.0).rem_euclid(60.0) - 30.0;
            if !m.down {
                return Want::Grab(round(DIAL, 90.0, 0.3));
            }
            let by = (-off / 60.0 * TAU / 0.6).clamp(-0.12, 0.12);
            Want::Drag(round(DIAL, 90.0, angle(DIAL) + by))
        }
        Toy::Weigh(g) => {
            let sum = |s: &[bool]| (0..6).filter(|i| s[*i]).map(|i| WEIGHTS[i]).sum::<i32>();
            let best = subset(6, |s| sum(s) == g.load);
            match (0..6).find(|i| best[*i] && !g.on[*i]) {
                Some(i) => Want::Click((tray(i), 276.0)),
                None => Want::Wait,
            }
        }
        Toy::Mend(g) => {
            let Some(to) = (0..9).find(|i| g.order[*i] != *i) else {
                return Want::Wait;
            };
            match g.held {
                Some(_) if apart(m.at, tile(to)) < 2.0 => Want::Wait,
                Some(_) => Want::Drag(tile(to)),
                None => Want::Grab(tile(g.order.iter().position(|n| *n == to).unwrap())),
            }
        }
        Toy::Pairs(g) => {
            if t < 1.6 || g.open.len() == 2 {
                return Want::Wait;
            }
            let free = |i: &usize| !g.found.contains(i) && !g.open.contains(i);
            let same = |i: &usize| g.open.first().is_none_or(|o| g.cards[*o] == g.cards[*i]);
            match (0..10).filter(free).find(same) {
                Some(i) => Want::Click(card(i)),
                None => Want::Wait,
            }
        }
        Toy::Clock(g) => {
            let aims = g.aims();
            let off = |n: usize| veer(g.hands[n], aims[n]).abs();
            match g.held {
                Some(n) if off(n) < 0.03 => Want::Wait,
                Some(n) => Want::Drag(tip(aims[n], LONG[n])),
                None if off(0) > 0.1 => Want::Grab(tip(g.hands[0], LONG[0] * 0.4)),
                None if off(1) > 0.05 => Want::Grab(tip(g.hands[1], LONG[1])),
                None => Want::Wait,
            }
        }
        Toy::Trace(g) if m.down => Want::Drag(g.at((g.k + 0.012).min(1.0))),
        Toy::Trace(g) => Want::Grab(g.at(g.k)),
        Toy::Crank(_) if m.down => {
            let by = Crank::goal(t) * TAU * FRAME;
            Want::Drag(round(HUB, 80.0, angle(HUB) + by))
        }
        Toy::Crank(_) => Want::Grab(round(HUB, 80.0, 0.0)),
        Toy::Code(g) => match g.code.get(g.done) {
            Some(n) if t > g.until => Want::Click(key(g.keys.iter().position(|k| k == n).unwrap())),
            _ => Want::Wait,
        },
        Toy::Track(g) => Want::Hover(g.target(!matches!(look, "bateau" | "train"), -0.14)),
        Toy::Light(g) => {
            let best = subset(5, |s| {
                let mut l = Light { on: g.on };
                (0..5).filter(|i| s[*i]).for_each(|i| l.flip(i));
                l.on == [true; 5]
            });
            match best.iter().position(|on| *on) {
                Some(n) => Want::Click((64.0 + 88.0 * n as f32, 150.0)),
                None => Want::Wait,
            }
        }
    }
}

/// Joue une partie. Rend sa durée et ses erreurs, ou rien si elle ne finit pas.
fn play(
    ctx: &egui::Context,
    (gesture, look): (Gesture, &str),
    seed: u32,
    awake: bool,
) -> Option<(f32, u32)> {
    let mut dice = Dice(seed);
    let mut toy = Toy::new(gesture, &mut dice);
    let mut mouse = Mouse {
        at: (240.0, 160.0),
        ..Default::default()
    };
    let (mut said, mut pours, mut missed) = (vec![], false, 0);
    let mut out = None;
    // Plusieurs images d'un coup : l'affichage n'est pas ce qu'on regarde ici.
    for chunk in 0..30 {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let p = ctx.layer_painter(egui::LayerId::background());
            for n in 0..60 {
                if out.is_some() {
                    return;
                }
                let t = (chunk * 60 + n) as f32 * FRAME;
                let h = if awake {
                    let want = guide(&toy, look, &mouse, t);
                    mouse.follow(want)
                } else {
                    Hand::default()
                };
                let going = toy.turn(&mut Turn {
                    e: Easel {
                        p: &p,
                        area: Rect::from_min_size(egui::Pos2::ZERO, vec2(WIDE, HIGH)),
                    },
                    h,
                    t,
                    dt: FRAME,
                    dice: &mut dice,
                    said: &mut said,
                    pours: &mut pours,
                    look,
                    place: Place::Refuge,
                });
                match going {
                    Going::On => {}
                    Going::Missed => missed += 1,
                    Going::Done => out = Some((t, missed)),
                }
            }
        });
        if out.is_some() {
            break;
        }
    }
    let style = zogmate_client::styles::of(zogmate_proto::games::Kind::Refuge);
    for name in said {
        assert!(style.has(name), "{gesture:?} : pas de son « {name} »");
    }
    out
}

fn table() -> egui::Context {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    ctx
}

/// Chaque mini-jeu des trois cartes, avec ses habits.
fn all() -> Vec<(Gesture, &'static str)> {
    let mut all = vec![(Gesture::Light, "")];
    for c in Place::ALL.map(chart) {
        for one in &c.chores {
            let one = (one.gesture, one.look.as_str());
            if !all.contains(&one) {
                all.push(one);
            }
        }
    }
    all
}

#[test]
fn a_careful_player_finishes_them_all() {
    let ctx = table();
    let mut bad = vec![];
    for (gesture, look) in all() {
        let runs: Vec<_> = (0..6)
            .map(|n| play(&ctx, (gesture, look), 77 + n * 991, true))
            .collect();
        let done: Vec<_> = runs.iter().flatten().collect();
        let time = done.iter().map(|r| r.0).sum::<f32>() / done.len().max(1) as f32;
        let missed: u32 = done.iter().map(|r| r.1).sum();
        println!("{gesture:?} {look} : {time:.1} s, {missed} erreurs");
        // Ni une corvée sans fin, ni un geste d'une seconde.
        if done.len() < runs.len() || !(0.4..=20.0).contains(&time) || missed > 3 {
            bad.push((gesture, look, runs));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn nothing_ends_by_itself() {
    let ctx = table();
    for (gesture, look) in all() {
        assert_eq!(
            play(&ctx, (gesture, look), 5, false),
            None,
            "{gesture:?} {look}"
        );
    }
}

//! Ce qu'on entend du refuge sans que rien ne se passe à la table : le vent, le feu,
//! la pièce où l'on est, et les pas de ceux qu'on voit. `web/murmur.js` fait la même
//! chose. Les évènements sont dans `cues`.

use super::App;
use super::refuge::place_of;
use std::f32::consts::PI;
use zogmate_proto::games::{Kind, Stage};
use zogmate_proto::refuge::{Place, RefugePhase, RefugeView, Trick};
use zogmate_server::games::chart::{Point, Room, chart, far};

/// Un fond, et sa force.
type Bed<'a> = (&'a str, f32);

/// Mes pas, et ceux des autres juste à côté de moi.
const MINE: f32 = 0.55;
const THEIRS: f32 = 0.4;
/// D'où l'on n'entend plus marcher.
const EARS: f32 = 8.0;

/// De 1, tout près, à 0.
fn fades(distance: f32, near: f32, away: f32) -> f32 {
    (1.0 - (distance - near) / (away - near)).clamp(0.0, 1.0)
}

/// Distance d'une pièce : zéro dedans.
fn outside(r: &Room, (x, y): Point) -> f32 {
    let dx = (r.x - x).max(x - r.x - r.w).max(0.0);
    let dy = (r.y - y).max(y - r.y - r.h).max(0.0);
    dx.hypot(dy)
}

/// Les fonds de cette vue. `at` : où je suis ; personne, je regarde de haut.
fn beds(v: &RefugeView, place: Place, at: Option<Point>, ghost: bool) -> Vec<Bed<'static>> {
    let c = chart(place);
    let mut out: Vec<Bed> = match v.phase {
        RefugePhase::Roles => return vec![("nuit", 1.0), ("feu", 0.5)],
        RefugePhase::Meeting | RefugePhase::Verdict => {
            return vec![("reunion", 0.8), ("feu", 0.6)];
        }
        RefugePhase::Over => return vec![("nuit", 0.5), ("feu", 0.9)],
        RefugePhase::Night => vec![],
    };
    // Le feu grandit avec les corvées.
    let part = f32::from(v.done) / f32::from(v.total.max(1));
    let near = at.map_or(0.5, |at| fades(far(at, c.fire), 2.0, 13.0));
    out.push(("feu", near * near * (0.65 + 0.35 * part)));
    for r in &c.rooms {
        if let (Some(at), Some(name)) = (at, &r.hum) {
            let level = fades(outside(r, at), 0.0, 4.0).powi(2);
            // Deux pièces peuvent faire le même bruit : la plus proche compte.
            match out.iter_mut().find(|b| b.0 == name) {
                Some(b) => b.1 = b.1.max(level),
                None => out.push((name, level)),
            }
        }
    }
    match v.trouble {
        Some(Trick::Storm) => out.push(("tempete_fond", 1.0)),
        Some(Trick::Gust) => out.extend([("bourrasque_fond", 1.0), ("nuit", 0.4)]),
        None => out.push(("nuit", 1.0)),
    }
    // Éteint, ou caché dans un conduit, le monde s'éloigne.
    let part = match (ghost, v.flue) {
        (true, _) => 0.45,
        (_, Some(_)) => 0.4,
        _ => 1.0,
    };
    out.iter_mut().for_each(|b| b.1 *= part);
    if ghost {
        out.push(("fantome", 1.0));
    }
    out
}

/// Le bruit d'un pas ici. Un sur quatre, à tour de rôle.
fn footstep(place: Place, at: Point, n: i64) -> &'static str {
    let floor = match chart(place).room(at).map(|r| r.floor.as_str()) {
        Some("terre") => 2,
        Some("pierre") => 1,
        _ => 0,
    };
    const ALL: [[&str; 4]; 3] = [
        ["pas_bois1", "pas_bois2", "pas_bois3", "pas_bois4"],
        ["pas_pierre1", "pas_pierre2", "pas_pierre3", "pas_pierre4"],
        ["pas_terre1", "pas_terre2", "pas_terre3", "pas_terre4"],
    ];
    ALL[floor][n.rem_euclid(4) as usize]
}

/// Combien de fois cette flamme a touché le sol : le même rebond qu'à l'écran.
pub(super) fn landings(time: f32, seat: u8) -> i64 {
    ((time * 11.0 + f32::from(seat)) / PI).floor() as i64
}

impl App {
    /// À chaque image : ce qui s'entend du refuge en ce moment.
    pub(super) fn murmur(&mut self, time: f64) {
        let here = self.at_table();
        let t = self.play.table.as_deref();
        let Some(t) = t.filter(|t| here && t.setup.kind() == Kind::Refuge) else {
            return self.controls.set_beds(&[]);
        };
        self.controls.prepare_effects(Kind::Refuge);
        if self.play.halt.on() {
            return self.controls.set_beds(&[("nuit", 0.5)]);
        }
        let v = match &t.stage {
            Stage::Refuge(v) => v,
            _ => return self.controls.set_beds(&[("nuit", 0.6), ("feu", 0.7)]),
        };
        let night = &self.play.night;
        let place = place_of(&t.setup);
        let ghost = t.me.is_some_and(|m| v.gone.contains(&m));
        let at = t.me.map(|_| night.at());
        let mut all = beds(v, place, at, ghost);
        if night.pours() {
            all.push(("remplit", 1.0));
        }
        self.controls.set_beds(&all);
        let Some(at) = at.filter(|_| v.phase == RefugePhase::Night) else {
            return;
        };
        let steps = self.play.night.steps(t.me, &v.gone, time as f32);
        for (seat, n, spot) in steps {
            let level = match Some(seat) == t.me {
                true => MINE,
                false => THEIRS * fades(far(at, spot), 1.0, EARS),
            };
            if level > 0.02 {
                let step = footstep(place, spot, n + i64::from(seat));
                self.controls.play_effects_at(Kind::Refuge, &[step], level);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::styles;

    fn view() -> RefugeView {
        RefugeView {
            phase: RefugePhase::Night,
            blowers: vec![],
            count: 1,
            gone: vec![],
            chores: vec![],
            done: 0,
            total: 10,
            caller: None,
            found: None,
            voted: vec![],
            ballots: vec![],
            chased: None,
            was_blower: None,
            breath: 0,
            trick: 0,
            trouble: None,
            storm: 0,
            held: (false, false),
            bell: true,
            flue: None,
            ending: None,
        }
    }

    #[test]
    fn every_bed_and_step_is_on_the_tape() {
        let style = styles::of(Kind::Refuge);
        let mut v = view();
        for phase in [
            RefugePhase::Roles,
            RefugePhase::Night,
            RefugePhase::Meeting,
            RefugePhase::Over,
        ] {
            for trouble in [None, Some(Trick::Gust), Some(Trick::Storm)] {
                (v.phase, v.trouble) = (phase, trouble);
                for place in Place::ALL {
                    for (name, level) in beds(&v, place, Some(chart(place).fire), true) {
                        assert!(style.has(name) && (0.0..=1.0).contains(&level), "{name}");
                    }
                }
            }
        }
        assert!(style.has("remplit"));
        let all = Place::ALL.map(|p| chart(p).rooms.iter().map(move |r| (p, r)));
        let mut steps: Vec<&str> = (all.into_iter().flatten())
            .flat_map(|(p, r)| (0..4).map(move |n| footstep(p, (r.x + 1.0, r.y + 1.0), n)))
            .collect();
        steps.sort();
        steps.dedup();
        assert_eq!(steps.len(), 12);
        assert!(steps.iter().all(|s| style.has(s)));
    }

    #[test]
    fn a_room_is_heard_from_inside_and_the_fire_from_nearby() {
        let level = |at, name| {
            let all = beds(&view(), Place::Refuge, Some(at), false);
            all.iter().find(|b| b.0 == name).map_or(0.0, |b| b.1)
        };
        let kitchen = (40.0, 6.0);
        assert_eq!(level(kitchen, "cuisine"), 1.0);
        assert_eq!(level(kitchen, "serre"), 0.0);
        assert_eq!(level(kitchen, "feu"), 0.0);
        assert!(level((25.0, 19.0), "feu") > 0.6);
        assert_eq!(level((25.0, 19.0), "cuisine"), 0.0);
    }

    /// Un pas tous les trois dixièmes de seconde environ, quel que soit l'écran.
    #[test]
    fn steps_keep_time() {
        for rate in [30, 60, 240] {
            let count = (0..rate * 10)
                .map(|n| landings(n as f32 / rate as f32, 3))
                .collect::<std::collections::HashSet<_>>()
                .len();
            assert!((34..=37).contains(&count), "{rate} : {count}");
        }
    }
}

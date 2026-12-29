//! Les robots du mode test : de quoi essayer un jeu tout seul. Ils ne trichent pas :
//! chacun ne se sert que de ce que sa place voit, et passe par les mêmes règles
//! qu'une personne.

use super::below;
use super::chart::{Point, chart, far, pack, unpack};
use super::refuge::Refuge;
use super::wolves::Wolves;
use std::time::{Duration, Instant};
use zogmate_proto::refuge::{
    BREATH, GIRTH, NOTICE, Place, REACH, RefugeAct, RefugePhase, RefugeView, SPEED, Steps, Trick,
};
use zogmate_proto::wolves::{WolfPhase, robot};

/// Leurs noms, assez pour remplir une table.
pub const NAMES: [&str; 11] = [
    "Cendre",
    "Tison",
    "Suie",
    "Bûche",
    "Mèche",
    "Fumée",
    "Brindille",
    "Escarbille",
    "Allumette",
    "Bougie",
    "Lampion",
];

/// Ils vont un peu moins vite qu'une personne : on peut les suivre.
const GAIT: f32 = SPEED * 0.8;

/// Une attente au hasard, en secondes.
fn soon(from: usize, to: usize) -> Duration {
    Duration::from_millis((from * 1000 + below((to - from) * 1000 + 1)) as u64)
}

/// Un robot du village, dans « Loup-garou ».
#[derive(Default)]
pub struct Neighbor {
    /// Ce qu'il va faire, et quand : le moment de la partie, puis son heure.
    plan: Option<(WolfPhase, u8, Instant)>,
}

impl Neighbor {
    /// Joue un instant à cette place. Vrai si la table a changé.
    pub fn play(&mut self, game: &mut Wolves, i: usize, seats: usize, now: Instant) -> bool {
        let v = game.view(Some(i));
        if !v.may {
            self.plan = None;
            return false;
        }
        let at = match self.plan {
            Some((phase, day, at)) if (phase, day) == (v.phase, v.day) => at,
            _ => {
                let wait = match v.phase {
                    WolfPhase::Roles => soon(1, 4),
                    // Le temps de parler un peu.
                    WolfPhase::Debate => soon(20, 45),
                    WolfPhase::Election | WolfPhase::Vote => soon(3, 10),
                    _ => soon(3, 7),
                };
                now + wait
            }
        };
        self.plan = Some((v.phase, v.day, at));
        if now < at {
            return false;
        }
        // Un Loup-garou peut encore changer d'avis, un peu plus tard.
        self.plan = Some((v.phase, v.day, now + soon(1, 3)));
        robot(&v, i as u8, seats, below).is_some_and(|act| game.act(i, act, now))
    }
}

/// Un robot qui passe la nuit au refuge.
#[derive(Default)]
pub struct Lodger {
    place: Place,
    last: Option<Instant>,
    path: Vec<Point>,
    /// La corvée où il va, puis jusqu'à quand il y reste.
    chore: Option<u8>,
    busy: Option<Instant>,
    /// Quand il votera, réagira à ce tour, et jouera le sien.
    votes: Option<Instant>,
    reacts: Option<Instant>,
    schemes: Option<Instant>,
    /// Les cendres déjà vues, et qui se tenait à côté.
    known: Vec<u8>,
    suspect: Option<u8>,
    /// Les cendres qu'il va signaler : il ne les oublie pas au premier coin de mur.
    found: Option<Point>,
}

impl Lodger {
    /// Joue un instant à cette place. Vrai si la table a changé.
    pub fn play(&mut self, game: &mut Refuge, i: usize, now: Instant) -> bool {
        let passed = self.last.map_or(Duration::ZERO, |l| now - l);
        self.last = Some(now);
        self.place = game.place();
        let v = game.view(Some(i), now);
        let act = match v.phase {
            RefugePhase::Night => {
                self.votes = None;
                let Some(steps) = game.steps(Some(i)) else {
                    return false;
                };
                self.night(&v, &steps, i as u8, now, passed.as_secs_f32().min(0.25))
            }
            RefugePhase::Meeting => self.vote(&v, i as u8, now),
            _ => None,
        };
        if v.phase != RefugePhase::Night {
            // Chacun repart d'autour du feu.
            self.path.clear();
            (self.chore, self.busy, self.reacts, self.schemes) = (None, None, None, None);
            self.known.clear();
            self.found = None;
        }
        act.is_some_and(|act| game.act(i, act, now) == Ok(true))
    }

    fn vote(&mut self, v: &RefugeView, me: u8, now: Instant) -> Option<RefugeAct> {
        if v.gone.contains(&me) || v.voted.contains(&me) {
            return None;
        }
        // Le temps de parler un peu.
        if now < *self.votes.get_or_insert_with(|| now + soon(4, 14)) {
            return None;
        }
        let suspect = self.suspect.take().filter(|s| !v.gone.contains(s));
        Some(RefugeAct::Vote(suspect))
    }

    fn night(
        &mut self,
        v: &RefugeView,
        steps: &Steps,
        me: u8,
        now: Instant,
        dt: f32,
    ) -> Option<RefugeAct> {
        let at = unpack(steps.me);
        let blower = v.blowers.contains(&me);
        let alive = !v.gone.contains(&me);
        let c = chart(self.place);
        if alive && blower {
            if let Some(act) = self.scheme(v, now) {
                return Some(act);
            }
            if let Some(act) = self.hunt(v, steps, at) {
                return Some(act);
            }
        } else if alive {
            self.watch(steps);
            let near = |(_, p): &&(u8, _)| c.sees(at, unpack(*p), NOTICE);
            if let Some((who, _)) = steps.ashes.iter().find(near) {
                return Some(RefugeAct::Report(*who));
            }
            self.found = (steps.ashes.first().map(|(_, p)| unpack(*p)))
                .or(self.found)
                .filter(|p| far(at, *p) > 0.5);
            if let Some(p) = self.found {
                self.go(at, p);
            } else if let Some(done) = self.help(v, at, now) {
                return done;
            }
        }
        if self.path.is_empty()
            && let Some(act) = self.toil(v, at, now, blower)
        {
            return Some(act);
        }
        self.walk(at, steps.leap, dt)
    }

    /// Retient qui se tenait près de cendres qu'il vient de découvrir.
    fn watch(&mut self, steps: &Steps) {
        for (who, p) in &steps.ashes {
            if self.known.contains(who) {
                continue;
            }
            self.known.push(*who);
            let beside = |s: &&(u8, _)| far(unpack(s.1), unpack(*p)) < 3.0;
            let one = steps.seen.iter().find(beside);
            self.suspect = one.map(|s| s.0).or(self.suspect);
        }
    }

    /// Répare ce qu'un Souffleur a déclenché, après un moment. `Some` : il s'en
    /// occupe déjà sur place.
    fn help(&mut self, v: &RefugeView, at: Point, now: Instant) -> Option<Option<RefugeAct>> {
        let Some(trouble) = v.trouble else {
            self.reacts = None;
            return None;
        };
        if now < *self.reacts.get_or_insert_with(|| now + soon(4, 10)) {
            return None;
        }
        let c = chart(self.place);
        let (to, act) = match trouble {
            Trick::Gust => (c.lantern, RefugeAct::Relight),
            Trick::Storm => {
                let [left, right] = c.shutters;
                // Celui où il est, sinon celui que personne ne tient, sinon le plus proche.
                let n = match v.held {
                    _ if far(at, left) <= REACH => 0,
                    _ if far(at, right) <= REACH => 1,
                    (true, false) => 1,
                    (false, true) => 0,
                    _ => usize::from(far(at, right) < far(at, left)),
                };
                (c.shutters[n], RefugeAct::Hold(Some(n as u8)))
            }
        };
        (self.chore, self.busy) = (None, None);
        if far(at, to) <= REACH {
            self.path.clear();
            return Some(Some(act));
        }
        self.go(at, to);
        None
    }

    /// Un Souffleur joue un tour de temps en temps.
    fn scheme(&mut self, v: &RefugeView, now: Instant) -> Option<RefugeAct> {
        if v.trouble.is_some() || v.trick > 0 {
            return None;
        }
        if now < *self.schemes.get_or_insert_with(|| now + soon(15, 45)) {
            return None;
        }
        self.schemes = None;
        let trick = [Trick::Gust, Trick::Storm][below(2)];
        Some(RefugeAct::Trick(trick))
    }

    /// Un Souffleur suit une flamme isolée, et l'éteint.
    fn hunt(&mut self, v: &RefugeView, steps: &Steps, at: Point) -> Option<RefugeAct> {
        if v.breath > 0 {
            return None;
        }
        let mut prey = (steps.seen.iter()).filter(|(i, _)| !v.blowers.contains(i));
        let (who, p) = prey.next()?;
        // Un témoin suffirait à le trahir.
        if prey.next().is_some() {
            return None;
        }
        let to = unpack(*p);
        if chart(self.place).sees(at, to, BREATH) {
            self.path.clear();
            self.chore = None;
            return Some(RefugeAct::Blow(*who));
        }
        self.go(at, to);
        None
    }

    /// Va à une corvée, y reste un moment, et la finit. Un Souffleur fait semblant.
    fn toil(&mut self, v: &RefugeView, at: Point, now: Instant, blower: bool) -> Option<RefugeAct> {
        let c = chart(self.place);
        let place = |n: u8| {
            let spot = &c.chores[usize::from(n)];
            (spot.x, spot.y)
        };
        if let Some(n) = self.chore.filter(|n| far(at, place(*n)) <= REACH) {
            if now < *self.busy.get_or_insert_with(|| now + soon(8, 16)) {
                return None;
            }
            (self.chore, self.busy) = (None, None);
            return (!blower).then_some(RefugeAct::Chore(n));
        }
        let left: Vec<u8> = v.chores.iter().filter(|c| !c.1).map(|c| c.0).collect();
        // Les siennes finies, il se promène.
        let next = if left.is_empty() {
            below(c.chores.len()) as u8
        } else {
            left[below(left.len())]
        };
        (self.chore, self.busy) = (Some(next), None);
        self.go(at, place(next));
        None
    }

    fn go(&mut self, from: Point, to: Point) {
        let cell = |p: Point| (p.0.floor(), p.1.floor());
        if self.path.last().map(|p| cell(*p)) != Some(cell(to)) {
            self.busy = None;
            let c = chart(self.place);
            self.path = c.way(from, to);
            // Le milieu de sa case ne sert que s'il faut contourner un coin : sinon,
            // changer souvent de but ferait piétiner.
            if let Some(next) = self.path.get(1) {
                let (x, y) = (next.0 - from.0, next.1 - from.1);
                let at = |n: u8| f32::from(n) / 10.0;
                let clear = |n: u8| c.stands((from.0 + x * at(n), from.1 + y * at(n)), GIRTH);
                if (0..=10).all(clear) {
                    self.path.remove(0);
                }
            }
        }
    }

    fn walk(&mut self, from: Point, leap: u8, dt: f32) -> Option<RefugeAct> {
        let mut at = from;
        let mut left = GAIT * dt;
        while left > 0.0
            && let Some(to) = self.path.first().copied()
        {
            let long = far(at, to);
            if long <= left {
                at = to;
                self.path.remove(0);
                left -= long;
            } else {
                let k = left / long;
                at = (at.0 + (to.0 - at.0) * k, at.1 + (to.1 - at.1) * k);
                left = 0.0;
            }
        }
        (at != from).then(|| RefugeAct::Walk { at: pack(at), leap })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::refuge::{Ending, RefugeSetup, RefugeTest};

    const BEAT: Duration = Duration::from_millis(80);

    /// Une partie jouée par des robots seulement, sauf les places `still`.
    fn run(game: &mut Refuge, still: &[usize], now: &mut Instant, most: Duration) {
        let end = *now + most;
        let players = game.players();
        let mut all: Vec<Lodger> = (0..players).map(|_| Lodger::default()).collect();
        while *now < end && !game.over() {
            *now += BEAT;
            for (i, r) in all.iter_mut().enumerate() {
                if !still.contains(&i) {
                    r.play(game, i, *now);
                }
            }
            game.tick(*now, &vec![true; players]);
        }
    }

    /// Des robots seuls vont au bout de leurs parties, et finissent des corvées.
    #[test]
    fn robots_finish_their_games() {
        let mut chores = 0;
        for _ in 0..12 {
            let mut now = Instant::now();
            let mut game = Refuge::new(RefugeSetup::default(), 7, now);
            run(&mut game, &[], &mut now, Duration::from_secs(1200));
            assert!(game.over());
            chores += game.view(None, now).done;
        }
        assert!(chores > 12, "{chores}");
    }

    /// À quatre comme à douze, on a le temps de faire ses corvées et de se méfier.
    /// Une partie de robots, qui ne se parlent pas, est la plus courte qui soit.
    #[test]
    fn games_last() {
        for players in [4, 7, 12] {
            let time = |_| {
                let start = Instant::now();
                let mut now = start;
                let mut game = Refuge::new(RefugeSetup::default(), players, now);
                run(&mut game, &[], &mut now, Duration::from_secs(3600));
                assert!(game.over());
                (now - start).as_secs()
            };
            let mut times: Vec<u64> = (0..7).map(time).collect();
            times.sort();
            assert!(times[3] >= 180, "{players} : {times:?}");
        }
    }

    /// Chaque corvée a un chemin depuis le feu.
    #[test]
    fn robots_reach_every_chore() {
        for c in Place::ALL.map(chart) {
            let spots = (c.chores.iter().map(|s| (s.x, s.y)))
                .chain(c.shutters)
                .chain([c.lantern]);
            for to in spots {
                let way = c.way(c.ring(0, 7), to);
                assert!(way.last().is_some_and(|p| far(*p, to) <= REACH), "{to:?}");
            }
        }
    }

    /// Ils réparent ce qui se déclenche, sans personne pour les aider.
    #[test]
    fn robots_calm_the_storm() {
        for trick in [Trick::Gust, Trick::Storm] {
            let mut now = Instant::now();
            let mut game = Refuge::new(RefugeSetup::default(), 7, now);
            let blowers: Vec<usize> = (0..7)
                .filter(|i| !game.view(Some(*i), now).blowers.is_empty())
                .collect();
            now += Duration::from_secs(8);
            game.tick(now, &[true; 7]);
            assert!(game.test(0, RefugeTest::Trick(trick), &[true; 7], now));
            run(&mut game, &blowers, &mut now, Duration::from_secs(44));
            let v = game.view(None, now);
            assert_eq!(v.trouble, None, "{trick:?}");
            assert_ne!(v.ending, Some(Ending::Storm));
        }
    }
}

//! « Qui a soufflé ? » : les rôles, les corvées, les souffles, les réunions et les
//! votes. Le temps est donné par l'appelant : rien ici n'attend.

use super::chart::{Point, chart, far, pack, unpack};
use super::shuffle;
use std::time::{Duration, Instant};
use zogmate_proto::refuge::{
    BREATH, DIM_SIGHT, EARSHOT, Ending, GIRTH, KEEN_SIGHT, NOTICE, Place, REACH, RefugeAct,
    RefugePhase, RefugeSetup, RefugeTest, RefugeView, SIGHT, SPEED, Spot, Steps, Trick, Voices,
};

const ROLES: Duration = Duration::from_secs(7);
const VERDICT: Duration = Duration::from_secs(8);
/// Avant de quitter la réunion quand tout le monde a voté.
const LAST_WORDS: Duration = Duration::from_millis(1500);
/// La tempête éteint le grand feu au bout de ce temps.
const STORM: Duration = Duration::from_secs(45);
/// Entre deux tours des Souffleurs, et au début de chaque nuit.
const TRICK: Duration = Duration::from_secs(30);
const FIRST_TRICK: Duration = Duration::from_secs(15);
/// Une corvée ne se finit pas plus vite.
const CHORE: Duration = Duration::from_millis(1200);
/// Ce que la connexion peut faire perdre, en cases : une position arrive en retard.
const LAG: f32 = 0.7;
/// Avance qu'on garde quand les pas arrivent par paquets : une connexion qui se tait
/// une seconde ne ramène personne en arrière.
const STRIDE: f32 = 6.0;

struct Flame {
    blower: bool,
    alive: bool,
    /// A quitté la partie.
    left: bool,
    at: Point,
    leap: u8,
    /// Cases qu'il peut encore parcourir, et depuis quand elles reviennent.
    stride: f32,
    walked: Instant,
    /// Peut souffler à partir de là.
    ready: Instant,
    chores: Vec<(u8, bool)>,
    chore_at: Instant,
    bell: bool,
    flue: Option<u8>,
    holds: Option<u8>,
    vote: Option<Option<u8>>,
}

pub struct Refuge {
    pub setup: RefugeSetup,
    pub phase: RefugePhase,
    flames: Vec<Flame>,
    count: u8,
    ashes: Vec<(usize, Point)>,
    /// Éteints que tout le monde connaît.
    told: Vec<u8>,
    /// Fin de cette phase, et sa durée.
    pub until: Option<(Instant, Duration)>,
    caller: Option<u8>,
    found: Option<u8>,
    chased: Option<u8>,
    trick: Instant,
    trouble: Option<Trick>,
    storm: Instant,
    ending: Option<Ending>,
}

fn millis(end: Instant, now: Instant) -> u32 {
    let left = end.saturating_duration_since(now).as_millis();
    left.min(u128::from(u32::MAX)) as u32
}

impl Refuge {
    pub fn new(mut setup: RefugeSetup, players: usize, now: Instant) -> Self {
        setup.chores = setup.chores_each();
        setup.breath = setup.breath_for(players);
        let count = setup.blowers_for(players);
        let mut order: Vec<usize> = (0..players).collect();
        shuffle(&mut order);
        let blowers = &order[..count];
        let spots = chart(setup.place).chores.len();
        let flame = |i: usize| {
            let mut all: Vec<u8> = (0..spots as u8).collect();
            shuffle(&mut all);
            all.truncate(setup.chores.into());
            Flame {
                blower: blowers.contains(&i),
                alive: true,
                left: false,
                at: chart(setup.place).ring(i, players),
                leap: 1,
                stride: STRIDE,
                walked: now,
                ready: now,
                chores: all.into_iter().map(|c| (c, false)).collect(),
                chore_at: now,
                bell: true,
                flue: None,
                holds: None,
                vote: None,
            }
        };
        Self {
            flames: (0..players).map(flame).collect(),
            phase: RefugePhase::Roles,
            count: count as u8,
            ashes: vec![],
            told: vec![],
            until: Some((now + ROLES, ROLES)),
            caller: None,
            found: None,
            chased: None,
            trick: now,
            trouble: None,
            storm: now,
            ending: None,
            setup,
        }
    }

    pub fn place(&self) -> Place {
        self.setup.place
    }

    pub fn players(&self) -> usize {
        self.flames.len()
    }

    /// Un émoji vu de tous trahirait qui est là, ou qui est éteint : on ne réagit
    /// qu'en réunion, entre vivants, ou une fois la partie finie.
    pub fn may_cheer(&self, i: usize) -> bool {
        match self.phase {
            RefugePhase::Roles | RefugePhase::Night => false,
            RefugePhase::Meeting | RefugePhase::Verdict => self.flames[i].alive,
            RefugePhase::Over => true,
        }
    }

    pub fn over(&self) -> bool {
        self.phase == RefugePhase::Over
    }

    fn wait(&mut self, now: Instant, time: Duration) {
        self.until = Some((now + time, time));
    }

    /// La partie sort d'une pause : tout ce qui attendait attend d'autant plus.
    pub fn shift(&mut self, time: Duration) {
        if let Some((end, _)) = &mut self.until {
            *end += time;
        }
        self.trick += time;
        self.storm += time;
        for f in &mut self.flames {
            f.walked += time;
            f.ready += time;
            f.chore_at += time;
        }
    }

    fn night(&mut self, now: Instant) {
        self.phase = RefugePhase::Night;
        self.until = None;
        self.trick = now + FIRST_TRICK;
        // Au début comme après une réunion, chacun a le temps de s'éloigner.
        let breath = Duration::from_secs(self.setup.breath.into());
        for f in &mut self.flames {
            f.ready = now + breath;
            f.vote = None;
        }
    }

    /// Tout le monde autour du feu.
    fn gather(&mut self, now: Instant) {
        let of = self.flames.len();
        for (i, f) in self.flames.iter_mut().enumerate() {
            f.at = chart(self.setup.place).ring(i, of);
            f.leap = f.leap.wrapping_add(1);
            (f.stride, f.walked) = (STRIDE, now);
            (f.flue, f.holds, f.vote) = (None, None, None);
        }
    }

    fn meet(&mut self, caller: usize, found: Option<u8>, now: Instant) {
        self.phase = RefugePhase::Meeting;
        self.caller = Some(caller as u8);
        self.found = found;
        self.chased = None;
        self.trouble = None;
        self.ashes.clear();
        self.tell_all();
        self.gather(now);
        self.wait(now, Duration::from_secs(self.setup.talk.into()));
    }

    fn tell_all(&mut self) {
        let gone = |(i, f): (usize, &Flame)| (!f.alive).then_some(i as u8);
        self.told = self.flames.iter().enumerate().filter_map(gone).collect();
    }

    fn end(&mut self, why: Ending) {
        self.phase = RefugePhase::Over;
        self.ending = Some(why);
        self.until = None;
        self.trouble = None;
        self.tell_all();
    }

    /// Le camp qui a gagné, éteints compris, sans ceux qui sont partis.
    pub fn winners(&self) -> Vec<usize> {
        let Some(ending) = self.ending else {
            return vec![];
        };
        let won = |f: &Flame| !f.left && f.blower != ending.flames_won();
        let all = self.flames.iter().enumerate();
        all.filter(|(_, f)| won(f)).map(|(i, _)| i).collect()
    }

    /// La partie est-elle gagnée ?
    fn check(&mut self) -> bool {
        if self.over() {
            return true;
        }
        let alive = |blower: bool| {
            let one = |f: &&Flame| f.alive && f.blower == blower;
            self.flames.iter().filter(one).count()
        };
        let (blowers, others) = (alive(true), alive(false));
        let (done, total) = self.progress();
        if blowers == 0 {
            self.end(Ending::Chased);
        } else if blowers >= others {
            self.end(Ending::Outnumbered);
        } else if done >= total {
            self.end(Ending::Chores);
        }
        self.over()
    }

    /// Corvées faites et à faire. Celles de qui est parti ne comptent plus.
    fn progress(&self) -> (u16, u16) {
        let mut sum = (0, 0);
        for f in self.flames.iter().filter(|f| !f.blower) {
            let done = f.chores.iter().filter(|c| c.1).count() as u16;
            sum.0 += done;
            sum.1 += if f.left { done } else { f.chores.len() as u16 };
        }
        sum
    }

    /// Le résultat du vote. À égalité, personne n'est chassé.
    fn count_votes(&mut self, now: Instant) {
        let mut tally = vec![0; self.flames.len()];
        let mut nobody = 0;
        for vote in self.flames.iter().filter_map(|f| f.vote) {
            match vote {
                Some(i) => tally[usize::from(i)] += 1,
                None => nobody += 1,
            }
        }
        let most = tally.iter().copied().max().unwrap_or(0);
        let mut first = (0..tally.len()).filter(|i| tally[*i] == most);
        let one = first.next();
        self.chased = match first.next() {
            None if most > nobody => one.map(|i| i as u8),
            _ => None,
        };
        if let Some(i) = self.chased {
            self.flames[usize::from(i)].alive = false;
            self.tell_all();
        }
        self.phase = RefugePhase::Verdict;
        self.wait(now, VERDICT);
    }

    /// Le temps passe. Vrai si quelque chose a changé.
    pub fn tick(&mut self, now: Instant, here: &[bool]) -> bool {
        let there = |i: usize| here.get(i).copied().unwrap_or(false);
        let mut moved = false;
        for (i, f) in self.flames.iter_mut().enumerate() {
            if f.holds.is_some() && !there(i) {
                f.holds = None;
                moved = true;
            }
        }
        if self.phase == RefugePhase::Night && self.trouble == Some(Trick::Storm) {
            if now >= self.storm {
                self.end(Ending::Storm);
                return true;
            }
            if self.held() == (true, true) {
                self.calm(now);
                return true;
            }
        }
        if self.phase == RefugePhase::Meeting {
            let voted = |(i, f): (usize, &Flame)| !f.alive || !there(i) || f.vote.is_some();
            let end = now + LAST_WORDS;
            if self.flames.iter().enumerate().all(voted)
                && self.until.is_some_and(|(at, _)| at > end)
            {
                self.wait(now, LAST_WORDS);
                moved = true;
            }
        }
        if self.until.is_none_or(|(end, _)| now < end) {
            return moved;
        }
        match self.phase {
            RefugePhase::Roles => self.night(now),
            RefugePhase::Meeting => self.count_votes(now),
            RefugePhase::Verdict => {
                if !self.check() {
                    self.gather(now);
                    self.night(now);
                }
            }
            RefugePhase::Night | RefugePhase::Over => self.until = None,
        }
        true
    }

    /// Le calme revient après un tour des Souffleurs.
    fn calm(&mut self, now: Instant) {
        self.trouble = None;
        self.trick = now + TRICK;
        for f in &mut self.flames {
            f.holds = None;
        }
    }

    fn held(&self) -> (bool, bool) {
        let holds = |n: u8| self.flames.iter().any(|f| f.holds == Some(n));
        (holds(0), holds(1))
    }

    /// Quelqu'un quitte la partie pour de bon.
    pub fn leave(&mut self, i: usize) {
        let f = &mut self.flames[i];
        (f.alive, f.left, f.holds, f.flue) = (false, true, None, None);
        if !self.told.contains(&(i as u8)) {
            self.told.push(i as u8);
        }
        // Pendant un verdict, la suite le dira.
        if self.phase != RefugePhase::Verdict {
            self.check();
        }
    }

    fn walk(&mut self, i: usize, at: Spot, leap: u8, now: Instant) {
        let f = &mut self.flames[i];
        // Un pas parti avant qu'on le déplace, ou caché dans une cheminée.
        if leap != f.leap || f.flue.is_some() || self.phase != RefugePhase::Night {
            return;
        }
        let passed = now.saturating_duration_since(f.walked).as_secs_f32();
        f.walked = now;
        f.stride = (f.stride + passed * SPEED * 1.12).min(STRIDE);
        let to = unpack(at);
        let long = far(f.at, to);
        let steps = (long / 0.2).ceil().max(1.0) as u32;
        let clear = (1..=steps).all(|n| {
            let k = n as f32 / steps as f32;
            let p = (f.at.0 + (to.0 - f.at.0) * k, f.at.1 + (to.1 - f.at.1) * k);
            // Une fois éteint, on traverse les murs. Un coin se coupe un peu entre
            // deux envois.
            !f.alive || chart(self.setup.place).stands(p, GIRTH * 0.6)
        });
        let (w, h) = chart(self.setup.place).size;
        let inside = to.0 < w as f32 && to.1 < h as f32;
        if long > f.stride || !clear || !inside {
            f.leap = f.leap.wrapping_add(1);
            return;
        }
        f.stride -= long;
        f.at = to;
        if let Some(n) = f.holds
            && far(to, chart(self.setup.place).shutters[usize::from(n)]) > REACH + LAG
        {
            f.holds = None;
        }
    }

    /// Quelqu'un agit. Vrai si la table a changé. Ce qui arrive trop tard ne fait
    /// rien, sans reproche.
    pub fn act(&mut self, i: usize, act: RefugeAct, now: Instant) -> Result<bool, &'static str> {
        if let RefugeAct::Walk { at, leap } = act {
            self.walk(i, at, leap, now);
            return Ok(false);
        }
        let near = |f: &Flame, p: Point| far(f.at, p) <= REACH + LAG;
        let f = &self.flames[i];
        if let RefugeAct::Vote(who) = act {
            let known = who.is_none_or(|w| {
                let one = self.flames.get(usize::from(w));
                one.is_some_and(|f| f.alive)
            });
            if self.phase != RefugePhase::Meeting || !f.alive || f.vote.is_some() || !known {
                return Ok(false);
            }
            self.flames[i].vote = Some(who);
            return Ok(true);
        }
        if self.phase != RefugePhase::Night || f.left {
            return Ok(false);
        }
        // Une fois éteint, on ne fait plus que ses corvées.
        if !f.alive && !matches!(act, RefugeAct::Chore(_)) {
            return Ok(false);
        }
        match act {
            RefugeAct::Walk { .. } | RefugeAct::Vote(_) => {}
            RefugeAct::Chore(n) => {
                let Some(spot) = chart(self.setup.place).chores.get(usize::from(n)) else {
                    return Ok(false);
                };
                if !near(f, (spot.x, spot.y)) || now < f.chore_at + CHORE || f.blower {
                    return Ok(false);
                }
                let f = &mut self.flames[i];
                let Some(mine) = f.chores.iter_mut().find(|c| c.0 == n && !c.1) else {
                    return Ok(false);
                };
                mine.1 = true;
                f.chore_at = now;
                self.check();
            }
            RefugeAct::Blow(who) => {
                let who = usize::from(who);
                let Some(t) = self.flames.get(who) else {
                    return Ok(false);
                };
                let close = chart(self.setup.place).sees(f.at, t.at, BREATH + LAG);
                let free = f.blower && f.flue.is_none() && now >= f.ready;
                if !free || !t.alive || t.blower || t.flue.is_some() || !close {
                    return Ok(false);
                }
                let at = t.at;
                let t = &mut self.flames[who];
                (t.alive, t.holds) = (false, None);
                self.ashes.push((who, at));
                let breath = Duration::from_secs(self.setup.breath.into());
                self.flames[i].ready = now + breath;
                self.check();
            }
            RefugeAct::Report(who) => {
                let found = |(w, p): &(usize, Point)| {
                    *w == usize::from(who) && chart(self.setup.place).sees(f.at, *p, NOTICE + LAG)
                };
                if f.flue.is_some() || !self.ashes.iter().any(found) {
                    return Ok(false);
                }
                self.meet(i, Some(who), now);
            }
            RefugeAct::Bell => {
                if self.trouble == Some(Trick::Storm) {
                    return Err("la tempête couvre la cloche : tenez d'abord les volets");
                }
                if !f.bell || f.flue.is_some() || !near(f, chart(self.setup.place).bell) {
                    return Ok(false);
                }
                self.flames[i].bell = false;
                self.meet(i, None, now);
            }
            RefugeAct::Trick(trick) => {
                if !f.blower || self.trouble.is_some() || now < self.trick {
                    return Ok(false);
                }
                self.trouble = Some(trick);
                self.storm = now + STORM;
            }
            RefugeAct::Relight => {
                if self.trouble != Some(Trick::Gust) || !near(f, chart(self.setup.place).lantern) {
                    return Ok(false);
                }
                self.calm(now);
            }
            RefugeAct::Hold(n) => {
                let ok = n.is_none_or(|n| {
                    let shutter = chart(self.setup.place).shutters.get(usize::from(n));
                    self.trouble == Some(Trick::Storm)
                        && f.flue.is_none()
                        && shutter.is_some_and(|s| near(f, *s))
                });
                if !ok || f.holds == n {
                    return Ok(false);
                }
                self.flames[i].holds = n;
                if self.held() == (true, true) {
                    self.calm(now);
                }
            }
            RefugeAct::Flue(to) => {
                let all = &chart(self.setup.place).flues;
                let Some(to) = to else {
                    if f.flue.is_none() {
                        return Ok(false);
                    }
                    self.flames[i].flue = None;
                    return Ok(true);
                };
                let Some(flue) = all.get(usize::from(to)) else {
                    return Ok(false);
                };
                let at = (flue.x, flue.y);
                let open = match f.flue {
                    Some(from) => all[usize::from(from)].net == flue.net,
                    None => near(f, at),
                };
                if !f.blower || !open {
                    return Ok(false);
                }
                let f = &mut self.flames[i];
                (f.flue, f.holds, f.at) = (Some(to), None, at);
                f.leap = f.leap.wrapping_add(1);
                (f.stride, f.walked) = (STRIDE, now);
            }
        }
        Ok(true)
    }

    /// Le mode test : le gérant déclenche ce qu'il veut voir, sans attendre.
    /// `robots` : les places qu'un robot tient.
    pub fn test(&mut self, i: usize, what: RefugeTest, robots: &[bool], now: Instant) -> bool {
        if self.over() || self.flames[i].left {
            return false;
        }
        let night = self.phase == RefugePhase::Night;
        match what {
            RefugeTest::Blower(on) => {
                if self.flames[i].blower == on {
                    return false;
                }
                // On échange : le compte des Souffleurs reste le bon.
                let other = (self.flames.iter().enumerate())
                    .filter(|(n, f)| *n != i && robots.get(*n) == Some(&true) && f.blower == on)
                    .max_by_key(|(_, f)| f.alive);
                let Some((other, _)) = other else {
                    return false;
                };
                self.flames[other].blower = !on;
                self.flames[i].blower = on;
                for n in [i, other] {
                    self.flames[n].flue = None;
                }
                self.check();
            }
            RefugeTest::Ready => {
                self.flames[i].ready = now;
                self.trick = now;
            }
            RefugeTest::Trick(trick) if night && self.trouble.is_none() => {
                self.trouble = Some(trick);
                self.storm = now + STORM;
            }
            RefugeTest::Out(true) if night && self.flames[i].alive => {
                let f = &mut self.flames[i];
                (f.alive, f.holds, f.flue) = (false, None, None);
                self.ashes.push((i, f.at));
                self.check();
            }
            RefugeTest::Out(false) if night && !self.flames[i].alive => {
                self.flames[i].alive = true;
                self.ashes.retain(|(who, _)| *who != i);
                self.told.retain(|who| usize::from(*who) != i);
                // Un fantôme traverse les murs : il reprend corps près du feu.
                let of = self.flames.len();
                let f = &mut self.flames[i];
                (f.at, f.leap) = (chart(self.setup.place).ring(i, of), f.leap.wrapping_add(1));
                (f.stride, f.walked) = (STRIDE, now);
            }
            RefugeTest::Meet if night => self.meet(i, None, now),
            RefugeTest::Skip if self.until.is_some() => self.wait(now, Duration::ZERO),
            RefugeTest::End(why) => self.end(why),
            _ => return false,
        }
        true
    }

    /// `listener` entend-il `speaker` ? `None` : quelqu'un du canal qui ne joue pas.
    pub fn hears(&self, listener: Option<usize>, speaker: Option<usize>) -> bool {
        let alive = |i: Option<usize>| i.map(|i| &self.flames[i]).filter(|f| f.alive);
        let Some(ear) = alive(listener).filter(|_| !self.over()) else {
            // Éteint ou de passage, on entend tout le monde.
            return true;
        };
        // Ceux-là en savent trop.
        let Some(mouth) = alive(speaker) else {
            return false;
        };
        match (self.phase, self.setup.voices) {
            (RefugePhase::Meeting | RefugePhase::Verdict, _) | (_, Voices::Always) => true,
            (_, Voices::Meetings) => false,
            (_, Voices::Near) => mouth.flue.is_none() && far(ear.at, mouth.at) <= EARSHOT,
        }
    }

    /// Ce que cette place voit bouger. `None` : quelqu'un qui regarde.
    pub fn steps(&self, me: Option<usize>) -> Option<Steps> {
        if !matches!(self.phase, RefugePhase::Roles | RefugePhase::Night) {
            return None;
        }
        let mine = me.map(|i| &self.flames[i]);
        let living = mine.filter(|f| f.alive);
        let sight = match living {
            Some(f) if f.blower => KEEN_SIGHT,
            _ if self.trouble == Some(Trick::Gust) => DIM_SIGHT,
            _ => SIGHT,
        };
        let sees =
            |p: Point| living.is_none_or(|f| chart(self.setup.place).sees(f.at, p, sight + 0.5));
        let shown = |(i, f): (usize, &Flame)| {
            let there = Some(i) != me && !f.left && f.flue.is_none();
            let known = f.alive || living.is_none();
            (there && known && sees(f.at)).then(|| (i as u8, pack(f.at)))
        };
        let ashes = self.ashes.iter().filter(|(_, p)| sees(*p));
        Some(Steps {
            me: mine.map_or(pack(chart(self.setup.place).fire), |f| pack(f.at)),
            leap: mine.map_or(0, |f| f.leap),
            seen: self.flames.iter().enumerate().filter_map(shown).collect(),
            ashes: ashes.map(|(i, p)| (*i as u8, pack(*p))).collect(),
        })
    }

    pub fn view(&self, me: Option<usize>, now: Instant) -> RefugeView {
        let mine = me.map(|i| &self.flames[i]);
        let list = |keep: &dyn Fn(&Flame) -> bool| -> Vec<u8> {
            let all = self.flames.iter().enumerate();
            all.filter(|(_, f)| keep(f)).map(|(i, _)| i as u8).collect()
        };
        let blows = mine.is_some_and(|f| f.blower);
        let living = mine.is_some_and(|f| f.alive);
        let (done, total) = self.progress();
        let verdict = self.phase == RefugePhase::Verdict;
        let ballot = |(i, f): (usize, &Flame)| Some((i as u8, f.vote?));
        let storm = self.trouble == Some(Trick::Storm);
        RefugeView {
            phase: self.phase,
            blowers: if blows || self.over() {
                list(&|f| f.blower)
            } else {
                vec![]
            },
            count: self.count,
            gone: if living {
                self.told.clone()
            } else {
                list(&|f| !f.alive)
            },
            chores: mine.map_or(vec![], |f| f.chores.clone()),
            done,
            total,
            caller: self.caller,
            found: self.found,
            voted: list(&|f| f.vote.is_some()),
            ballots: if verdict {
                let all = self.flames.iter().enumerate();
                all.filter_map(ballot).collect()
            } else {
                vec![]
            },
            chased: self.chased.filter(|_| verdict),
            was_blower: (self.chased.filter(|_| verdict && self.setup.reveal))
                .map(|i| self.flames[usize::from(i)].blower),
            breath: mine.filter(|_| blows).map_or(0, |f| millis(f.ready, now)),
            trick: if blows { millis(self.trick, now) } else { 0 },
            trouble: self.trouble,
            storm: if storm { millis(self.storm, now) } else { 0 },
            held: self.held(),
            bell: mine.is_some_and(|f| f.bell),
            flue: mine.and_then(|f| f.flue),
            ending: self.ending,
        }
    }
}

/// Un nom au hasard parmi ceux qui sont encore là : de quoi jouer tout seul dans
/// les essais.
#[cfg(test)]
fn pick(list: &[usize]) -> usize {
    list[super::below(list.len())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::below;

    const SECOND: Duration = Duration::from_secs(1);

    struct Night {
        game: Refuge,
        now: Instant,
        here: Vec<bool>,
    }

    impl Night {
        fn new(players: usize, setup: RefugeSetup) -> Self {
            let now = Instant::now();
            let mut night = Self {
                game: Refuge::new(setup, players, now),
                now,
                here: vec![true; players],
            };
            night.pass(ROLES);
            assert_eq!(night.game.phase, RefugePhase::Night);
            night
        }

        fn pass(&mut self, time: Duration) {
            self.now += time;
            self.game.tick(self.now, &self.here);
        }

        fn act(&mut self, i: usize, act: RefugeAct) -> bool {
            self.game.act(i, act, self.now).unwrap()
        }

        fn blower(&self) -> usize {
            self.game.flames.iter().position(|f| f.blower).unwrap()
        }

        fn others(&self) -> Vec<usize> {
            let f = &self.game.flames;
            (0..f.len()).filter(|i| !f[*i].blower).collect()
        }

        fn put(&mut self, i: usize, at: Point) {
            self.game.flames[i].at = at;
        }

        fn walk(&mut self, i: usize, at: Point) {
            let leap = self.game.flames[i].leap;
            self.act(i, RefugeAct::Walk { at: pack(at), leap });
        }

        /// Le Souffleur éteint cette place, dans la réserve.
        fn blow(&mut self, who: usize) {
            let b = self.blower();
            self.put(who, (25.0, 28.5));
            self.put(b, (25.8, 28.5));
            self.pass(Duration::from_secs(75));
            assert!(self.act(b, RefugeAct::Blow(who as u8)));
        }
    }

    #[test]
    fn roles_stay_secret() {
        let n = Night::new(8, RefugeSetup::default());
        let b = n.blower();
        assert_eq!(n.game.view(Some(b), n.now).blowers.len(), 2);
        for i in n.others() {
            let v = n.game.view(Some(i), n.now);
            assert!(v.blowers.is_empty() && v.breath == 0 && v.trick == 0);
            assert_eq!((v.count, v.chores.len()), (2, 10));
        }
        assert!(n.game.view(None, n.now).blowers.is_empty());
        assert_eq!(n.game.view(None, n.now).total, 6 * 10);
    }

    #[test]
    fn a_breath_leaves_ashes_and_a_meeting() {
        let mut n = Night::new(6, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        let victim = others[0];
        n.put(victim, (25.0, 28.5));
        n.put(b, (25.8, 28.5));
        // Trop tôt, puis de trop loin.
        assert!(!n.act(b, RefugeAct::Blow(victim as u8)));
        n.pass(Duration::from_secs(75));
        n.put(b, (29.5, 28.5));
        assert!(!n.act(b, RefugeAct::Blow(victim as u8)));
        n.put(b, (25.8, 28.5));
        assert!(!n.act(others[1], RefugeAct::Blow(victim as u8)));
        assert!(n.act(b, RefugeAct::Blow(victim as u8)));
        // Personne d'autre ne le sait avant de voir les cendres.
        let far_off = others[1];
        assert!(n.game.view(Some(far_off), n.now).gone.is_empty());
        assert_eq!(n.game.view(Some(victim), n.now).gone, [victim as u8]);
        assert!(n.game.steps(Some(far_off)).unwrap().ashes.is_empty());
        assert!(!n.act(far_off, RefugeAct::Report(victim as u8)));
        n.put(far_off, (23.0, 29.0));
        assert_eq!(n.game.steps(Some(far_off)).unwrap().ashes.len(), 1);
        assert!(n.act(far_off, RefugeAct::Report(victim as u8)));
        let v = n.game.view(Some(others[2]), n.now);
        assert_eq!(v.phase, RefugePhase::Meeting);
        assert_eq!(
            (v.caller, v.found),
            (Some(far_off as u8), Some(victim as u8))
        );
        assert_eq!(v.gone, [victim as u8]);
        // Un éteint ne vote pas, et on ne vote pas pour lui.
        assert!(!n.act(victim, RefugeAct::Vote(None)));
        assert!(!n.act(others[2], RefugeAct::Vote(Some(victim as u8))));
    }

    #[test]
    fn the_vote_chases_the_blower() {
        let mut n = Night::new(5, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        n.put(others[0], chart(Place::Refuge).bell);
        assert!(n.act(others[0], RefugeAct::Bell));
        for i in &others {
            assert!(n.act(*i, RefugeAct::Vote(Some(b as u8))));
            assert!(!n.act(*i, RefugeAct::Vote(None)));
            let v = n.game.view(Some(b), n.now);
            assert!(v.ballots.is_empty() && v.voted.contains(&(*i as u8)));
        }
        assert!(n.act(b, RefugeAct::Vote(None)));
        n.pass(Duration::from_millis(10));
        n.pass(LAST_WORDS);
        let v = n.game.view(Some(others[1]), n.now);
        assert_eq!(v.phase, RefugePhase::Verdict);
        assert_eq!((v.chased, v.was_blower), (Some(b as u8), Some(true)));
        assert_eq!(v.ballots.len(), 5);
        n.pass(VERDICT);
        let v = n.game.view(Some(others[1]), n.now);
        assert_eq!(v.ending, Some(Ending::Chased));
        assert_eq!(v.blowers, [b as u8]);
    }

    #[test]
    fn a_tie_chases_nobody() {
        let mut n = Night::new(5, RefugeSetup::default());
        let others = n.others();
        n.put(others[0], chart(Place::Refuge).bell);
        assert!(n.act(others[0], RefugeAct::Bell));
        n.act(others[0], RefugeAct::Vote(Some(others[1] as u8)));
        n.act(others[1], RefugeAct::Vote(Some(others[0] as u8)));
        n.pass(Duration::from_secs(90));
        assert_eq!(n.game.view(None, n.now).chased, None);
        n.pass(VERDICT);
        assert_eq!(n.game.phase, RefugePhase::Night);
        // Sa cloche a déjà sonné.
        n.put(others[0], chart(Place::Refuge).bell);
        assert!(!n.act(others[0], RefugeAct::Bell));
    }

    #[test]
    fn chores_win_and_ghosts_help() {
        let mut n = Night::new(5, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        n.blow(others[0]);
        for i in others.iter().chain([&b]) {
            for (c, _) in n.game.flames[*i].chores.clone() {
                let spot = &chart(Place::Refuge).chores[usize::from(c)];
                assert!(!n.act(*i, RefugeAct::Chore(c)) || *i != b);
                n.put(*i, (spot.x, spot.y));
                n.pass(SECOND * 2);
                assert_eq!(n.act(*i, RefugeAct::Chore(c)), *i != b, "{c}");
                assert!(!n.act(*i, RefugeAct::Chore(c)));
                if n.game.over() {
                    assert_eq!(n.game.ending, Some(Ending::Chores));
                    return;
                }
            }
        }
        panic!("les corvées ne finissent pas la partie");
    }

    #[test]
    fn blowers_win_by_numbers() {
        let mut n = Night::new(4, RefugeSetup::default());
        let others = n.others();
        n.blow(others[0]);
        assert!(!n.game.over());
        n.blow(others[1]);
        assert_eq!(n.game.ending, Some(Ending::Outnumbered));
    }

    #[test]
    fn leaving_can_end_the_game() {
        let mut n = Night::new(4, RefugeSetup::default());
        let b = n.blower();
        n.game.leave(b);
        assert_eq!(n.game.ending, Some(Ending::Chased));
    }

    #[test]
    fn a_break_stops_the_storm() {
        let mut n = Night::new(5, RefugeSetup::default());
        let b = n.blower();
        n.pass(FIRST_TRICK);
        assert!(n.act(b, RefugeAct::Trick(Trick::Storm)));
        let before = n.game.view(Some(b), n.now);
        let long = Duration::from_secs(600);
        n.now += long;
        n.game.shift(long);
        let after = n.game.view(Some(b), n.now);
        assert_eq!((before.storm, before.breath), (after.storm, after.breath));
        n.pass(SECOND);
        assert!(!n.game.over());
    }

    #[test]
    fn a_storm_needs_two_pairs_of_hands() {
        let mut n = Night::new(5, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        assert!(!n.act(b, RefugeAct::Trick(Trick::Storm)));
        n.pass(FIRST_TRICK);
        assert!(!n.act(others[0], RefugeAct::Trick(Trick::Storm)));
        assert!(n.act(b, RefugeAct::Trick(Trick::Storm)));
        n.put(others[0], chart(Place::Refuge).bell);
        assert!(n.game.act(others[0], RefugeAct::Bell, n.now).is_err());
        let [left, right] = chart(Place::Refuge).shutters;
        n.put(others[0], left);
        n.put(others[1], right);
        assert!(!n.act(others[0], RefugeAct::Hold(Some(1))));
        assert!(n.act(others[0], RefugeAct::Hold(Some(0))));
        assert_eq!(n.game.view(None, n.now).held, (true, false));
        // Il lâche en partant.
        n.pass(SECOND);
        n.walk(others[0], (left.0, left.1 + 2.5));
        assert_eq!(n.game.held(), (false, false));
        n.put(others[0], left);
        assert!(n.act(others[0], RefugeAct::Hold(Some(0))));
        assert!(n.act(others[1], RefugeAct::Hold(Some(1))));
        assert_eq!(n.game.trouble, None);
        n.pass(TRICK);
        assert!(n.act(b, RefugeAct::Trick(Trick::Storm)));
        n.pass(STORM);
        assert_eq!(n.game.ending, Some(Ending::Storm));
    }

    #[test]
    fn a_gust_blinds_the_flames_only() {
        let mut n = Night::new(5, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        n.put(b, (22.0, 28.5));
        n.put(others[0], (27.0, 28.5));
        let sees = |n: &Night, i: usize, who: usize| {
            let steps = n.game.steps(Some(i)).unwrap();
            steps.seen.iter().any(|(s, _)| usize::from(*s) == who)
        };
        assert!(sees(&n, b, others[0]) && sees(&n, others[0], b));
        n.pass(FIRST_TRICK);
        assert!(n.act(b, RefugeAct::Trick(Trick::Gust)));
        assert!(sees(&n, b, others[0]) && !sees(&n, others[0], b));
        assert!(!n.act(others[0], RefugeAct::Relight));
        n.put(others[0], chart(Place::Refuge).lantern);
        assert!(n.act(others[0], RefugeAct::Relight));
        assert_eq!(n.game.trouble, None);
    }

    #[test]
    fn flues_hide_and_carry_blowers() {
        let mut n = Night::new(5, RefugeSetup::default());
        let (b, others) = (n.blower(), n.others());
        let all = &chart(Place::Refuge).flues;
        let at = |i: usize| (all[i].x, all[i].y);
        n.put(others[0], at(0));
        assert!(!n.act(others[0], RefugeAct::Flue(Some(0))));
        assert!(!n.act(b, RefugeAct::Flue(Some(0))));
        n.put(b, at(0));
        assert!(n.act(b, RefugeAct::Flue(Some(0))));
        let seen = |n: &Night| n.game.steps(Some(others[0])).unwrap().seen;
        assert!(seen(&n).iter().all(|(i, _)| usize::from(*i) != b));
        // Pas d'un conduit à l'autre.
        assert!(!n.act(b, RefugeAct::Flue(Some(3))));
        assert!(n.act(b, RefugeAct::Flue(Some(1))));
        assert!(n.act(b, RefugeAct::Flue(None)));
        assert_eq!(n.game.flames[b].at, at(1));
    }

    #[test]
    fn nobody_runs_through_walls() {
        let mut n = Night::new(5, RefugeSetup::default());
        let i = n.others()[0];
        n.put(i, (20.0, 17.0));
        n.pass(SECOND * 5);
        n.walk(i, (20.4, 17.0));
        assert_eq!(n.game.flames[i].at, (20.4, 17.0));
        // Trop loin d'un coup, puis dans un mur : on le remet à sa place.
        let leap = n.game.flames[i].leap;
        n.walk(i, (28.0, 15.0));
        assert_eq!(n.game.flames[i].at, (20.4, 17.0));
        assert_ne!(n.game.flames[i].leap, leap);
        n.put(i, (17.5, 14.0));
        n.walk(i, (16.5, 14.0));
        assert_eq!(n.game.flames[i].at, (17.5, 14.0));
        // Courir sans arrêt ne va pas plus vite que la règle.
        n.put(i, (18.0, 18.5));
        n.pass(SECOND * 3);
        let mut x = 18.0;
        for _ in 0..40 {
            n.pass(Duration::from_millis(50));
            x += 0.5;
            n.walk(i, (x, 15.5));
            x = n.game.flames[i].at.0;
        }
        assert!(x - 18.0 <= STRIDE + 2.0 * SPEED * 1.13, "{x}");
    }

    #[test]
    fn voices_follow_the_night() {
        let mut n = Night::new(6, RefugeSetup::default());
        let others = n.others();
        let (a, c, d) = (others[0], others[1], others[2]);
        n.put(a, (20.0, 28.0));
        n.put(c, (24.0, 28.0));
        n.put(d, (40.0, 8.0));
        assert!(n.game.hears(Some(a), Some(c)) && !n.game.hears(Some(a), Some(d)));
        // Qui regarde entend tout, mais n'est pas entendu.
        assert!(n.game.hears(None, Some(d)) && !n.game.hears(Some(a), None));
        n.blow(c);
        assert!(!n.game.hears(Some(a), Some(c)) && n.game.hears(Some(c), Some(d)));
        n.put(a, (24.0, 28.0));
        assert!(n.act(a, RefugeAct::Report(c as u8)));
        assert!(n.game.hears(Some(a), Some(d)) && !n.game.hears(Some(a), Some(c)));
        n.game.setup.voices = Voices::Meetings;
        assert!(n.game.hears(Some(a), Some(d)));
        n.pass(Duration::from_secs(90));
        n.pass(VERDICT);
        assert_eq!(n.game.phase, RefugePhase::Night);
        assert!(!n.game.hears(Some(a), Some(d)));
    }

    /// Des parties au hasard finissent toujours, sans panique.
    #[test]
    fn random_games_end() {
        for players in [4, 7, 12] {
            let mut n = Night::new(players, RefugeSetup::default());
            for _ in 0..4000 {
                if n.game.over() {
                    break;
                }
                let i = below(players);
                let act = match below(9) {
                    0 | 1 => RefugeAct::Chore(below(20) as u8),
                    2 => RefugeAct::Blow(below(14) as u8),
                    3 => RefugeAct::Report(below(14) as u8),
                    4 => RefugeAct::Bell,
                    5 => RefugeAct::Vote(Some(pick(&n.others()) as u8)),
                    6 => RefugeAct::Trick(Trick::Storm),
                    7 => RefugeAct::Hold(Some(below(3) as u8)),
                    _ => RefugeAct::Flue(Some(below(10) as u8)),
                };
                let spots = &chart(Place::Refuge).chores;
                let spot = &spots[below(spots.len())];
                n.put(i, (spot.x, spot.y));
                let _ = n.game.act(i, act, n.now);
                n.pass(Duration::from_millis(700));
                for i in 0..players {
                    n.game.steps(Some(i));
                    n.game.view(Some(i), n.now);
                }
            }
            assert!(n.game.over(), "{players}");
        }
    }
}

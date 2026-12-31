//! « Loup-garou » : les rôles, la nuit appelée rôle par rôle, le jour et ses votes.
//! Le temps est donné par l'appelant : rien ici n'attend.

use super::{below, shuffle};
use std::time::{Duration, Instant};
use zogmate_proto::wolves::{
    Fate, GLIMPSE, Glimpse, Role, WolfAct, WolfEnding, WolfPhase, WolfTest, WolvesSetup, WolvesView,
};

/// Une fois que tout le monde a fait son choix.
const LAST_WORDS: Duration = Duration::from_millis(1500);
/// La Voyante regarde la carte qu'elle a retournée.
const SEEN: Duration = Duration::from_secs(5);
/// On attend un peu qui vient de perdre sa connexion.
const ABSENT: Duration = Duration::from_secs(8);

/// Combien dure chaque moment.
fn length(phase: WolfPhase, setup: &WolvesSetup) -> Duration {
    Duration::from_secs(match phase {
        WolfPhase::Roles => 15,
        WolfPhase::Cupid | WolfPhase::Seer | WolfPhase::Witch => 30,
        WolfPhase::Lovers => 8,
        WolfPhase::Wolves | WolfPhase::Election => 45,
        WolfPhase::News | WolfPhase::Verdict => 8,
        WolfPhase::Elected => 5,
        WolfPhase::Debate => setup.talk.into(),
        WolfPhase::Vote => 40,
        WolfPhase::Hunter | WolfPhase::Heir => 25,
        WolfPhase::Over => 0,
    })
}

struct Soul {
    role: Role,
    alive: bool,
    /// A quitté la partie.
    left: bool,
    ready: bool,
    vote: Option<Option<u8>>,
    /// La victime qu'un Loup-garou montre.
    mark: Option<u8>,
}

pub struct Wolves {
    setup: WolvesSetup,
    phase: WolfPhase,
    souls: Vec<Soul>,
    here: Vec<bool>,
    day: u8,
    /// Fin de cette phase, et sa durée.
    pub until: Option<(Instant, Duration)>,
    /// Depuis quand plus personne n'a rien à faire dans cette phase.
    calm: Option<Instant>,
    /// Personne ne peut agir : la phase fait semblant, pour ne rien trahir.
    idle: bool,
    lovers: Option<(usize, usize)>,
    mayor: Option<usize>,
    /// Ce que la Voyante a découvert, et sa dernière carte.
    seen: Vec<usize>,
    shown: Option<usize>,
    /// Ce que la Petite fille a reconnu, et si on l'a vue.
    glimpsed: Vec<usize>,
    glimpse: Option<Glimpse>,
    caught: bool,
    heal: bool,
    poison: bool,
    asleep: bool,
    victim: Option<usize>,
    healed: bool,
    poisoned: Option<usize>,
    news: Vec<(usize, Fate)>,
    /// Chasseurs morts qui n'ont pas encore tiré.
    duties: Vec<usize>,
    /// Ceux dont le rôle est connu de tous, même si on ne révèle rien.
    exposed: Vec<usize>,
    acting: Option<usize>,
    chased: Option<usize>,
    /// Après ces morts vient la nuit, ou le jour.
    dusk: bool,
    ending: Option<WolfEnding>,
}

impl Wolves {
    pub fn new(setup: WolvesSetup, players: usize, now: Instant) -> Self {
        let mut cast = setup.cast(players);
        shuffle(&mut cast);
        Self::with(setup, cast, now)
    }

    fn with(setup: WolvesSetup, cast: Vec<Role>, now: Instant) -> Self {
        let soul = |role| Soul {
            role,
            alive: true,
            left: false,
            ready: false,
            vote: None,
            mark: None,
        };
        let mut game = Self {
            here: vec![true; cast.len()],
            souls: cast.into_iter().map(soul).collect(),
            phase: WolfPhase::Roles,
            day: 0,
            until: None,
            calm: None,
            idle: false,
            lovers: None,
            mayor: None,
            seen: vec![],
            shown: None,
            glimpsed: vec![],
            glimpse: None,
            caught: false,
            heal: true,
            poison: true,
            asleep: false,
            victim: None,
            healed: false,
            poisoned: None,
            news: vec![],
            duties: vec![],
            exposed: vec![],
            acting: None,
            chased: None,
            dusk: true,
            ending: None,
            setup,
        };
        game.enter(WolfPhase::Roles, now);
        game
    }

    pub fn over(&self) -> bool {
        self.phase == WolfPhase::Over
    }

    /// La nuit, un émoji trahirait qui est réveillé. Le jour, seuls les vivants
    /// réagissent.
    pub fn may_cheer(&self, i: usize) -> bool {
        self.over() || !self.phase.is_night() && self.souls[i].alive
    }

    /// La partie sort d'une pause : tout ce qui attendait attend d'autant plus.
    pub fn shift(&mut self, time: Duration) {
        if let Some((end, _)) = &mut self.until {
            *end += time;
        }
        if let Some(at) = &mut self.calm {
            *at += time;
        }
    }

    fn enter(&mut self, phase: WolfPhase, now: Instant) {
        self.phase = phase;
        self.calm = None;
        self.idle = false;
        for s in &mut self.souls {
            s.ready = false;
            // Les voix restent affichées avec le résultat du vote.
            if !matches!(phase, WolfPhase::Elected | WolfPhase::Verdict) {
                s.vote = None;
            }
        }
        let mut time = length(phase, &self.setup);
        if matches!(phase, WolfPhase::Seer | WolfPhase::Witch | WolfPhase::Cupid)
            && !(0..self.souls.len()).any(|i| self.may(i))
        {
            self.idle = true;
            time = Duration::from_secs(5 + below(6) as u64);
        }
        self.until = Some((now + time, time));
    }

    fn living(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.souls.len()).filter(|i| self.souls[*i].alive)
    }

    fn any_living(&self) -> Option<usize> {
        let all: Vec<usize> = self.living().collect();
        (!all.is_empty()).then(|| all[below(all.len())])
    }

    /// Celui qui tient ce rôle, vivant ou non.
    fn holder(&self, role: Role) -> Option<usize> {
        self.souls.iter().position(|s| s.role == role)
    }

    fn is(&self, i: usize, role: Role) -> bool {
        self.souls[i].role == role
    }

    fn alive(&self, i: usize) -> bool {
        self.souls.get(i).is_some_and(|s| s.alive)
    }

    /// Mort, et plus rien à faire dans la partie : il peut tout savoir.
    fn ghost(&self, i: usize) -> bool {
        !self.souls[i].alive && !self.duties.contains(&i) && self.mayor != Some(i)
    }

    // -- La nuit -------------------------------------------------------------

    fn night(&mut self, now: Instant) {
        self.day = self.day.saturating_add(1);
        self.news.clear();
        for s in &mut self.souls {
            s.mark = None;
        }
        (self.victim, self.healed, self.poisoned) = (None, false, None);
        (self.shown, self.glimpse, self.asleep) = (None, None, false);
        (self.chased, self.acting) = (None, None);
        self.call(None, now);
    }

    /// Appelle le rôle suivant, ou lève le jour.
    fn call(&mut self, after: Option<WolfPhase>, now: Instant) {
        const ORDER: [WolfPhase; 5] = [
            WolfPhase::Cupid,
            WolfPhase::Lovers,
            WolfPhase::Seer,
            WolfPhase::Wolves,
            WolfPhase::Witch,
        ];
        let from = after.and_then(|p| ORDER.iter().position(|o| *o == p));
        let next = ORDER.iter().skip(from.map_or(0, |n| n + 1));
        // Un rôle mort s'appelle encore si personne ne sait qu'il l'est.
        let called = |role| {
            let who = self.holder(role);
            who.is_some_and(|i| self.souls[i].alive || !self.setup.reveal)
        };
        let next = next.copied().find(|p| match p {
            WolfPhase::Cupid => self.day == 1 && self.holder(Role::Cupid).is_some(),
            WolfPhase::Lovers => self.day == 1 && self.lovers.is_some(),
            WolfPhase::Seer => called(Role::Seer),
            WolfPhase::Witch => called(Role::Witch),
            _ => true,
        });
        match next {
            Some(phase) => self.enter(phase, now),
            None => self.dawn(now),
        }
    }

    fn dawn(&mut self, now: Instant) {
        if let Some(i) = self.victim.filter(|_| !self.healed) {
            self.kill(i, Fate::Night);
        }
        if let Some(i) = self.poisoned {
            self.kill(i, Fate::Night);
        }
        self.dusk = false;
        self.enter(WolfPhase::News, now);
    }

    /// La victime que les Loups-garous montrent le plus. À égalité, le sort choisit.
    fn devour(&mut self) {
        let marks = self.living().filter_map(|i| self.souls[i].mark);
        self.victim = self.most(marks.map(|m| (m, 1)).collect()).map(|m| m.0);
    }

    /// Le plus désigné, et si d'autres le sont autant : l'un d'eux au hasard.
    fn most(&self, voices: Vec<(u8, usize)>) -> Option<(usize, bool)> {
        let mut tally = vec![0; self.souls.len()];
        for (i, weight) in voices {
            tally[usize::from(i)] += weight;
        }
        let top = tally.iter().copied().max().filter(|n| *n > 0)?;
        let first: Vec<usize> = (0..tally.len()).filter(|i| tally[*i] == top).collect();
        Some((first[below(first.len())], first.len() > 1))
    }

    // -- Les morts -------------------------------------------------------------

    fn kill(&mut self, i: usize, fate: Fate) {
        if !self.souls[i].alive {
            return;
        }
        self.souls[i].alive = false;
        self.news.push((i, fate));
        if self.is(i, Role::Hunter) && fate != Fate::Left {
            self.duties.push(i);
        }
        if let Some((a, b)) = self.lovers
            && (i == a || i == b)
        {
            self.kill(if i == a { b } else { a }, Fate::Grief);
        }
    }

    /// Les amoureux sont-ils de camps opposés ?
    fn torn(&self) -> Option<(usize, usize)> {
        let wolf = |i| self.is(i, Role::Wolf);
        self.lovers.filter(|(a, b)| wolf(*a) != wolf(*b))
    }

    fn end(&mut self, why: WolfEnding) {
        self.phase = WolfPhase::Over;
        self.ending = Some(why);
        (self.until, self.calm) = (None, None);
        (self.acting, self.chased) = (None, None);
        self.duties.clear();
    }

    /// Un maire du village peut-il encore renverser un vote à égalité ? Si le maire
    /// vient de mourir, ou n'est pas encore élu, un Villageois peut le devenir.
    fn swing(&self) -> bool {
        let may_be = match self.mayor {
            Some(i) => !self.alive(i) || !self.is(i, Role::Wolf),
            None => self.setup.mayor,
        };
        // Après le vote, il faut encore passer la nuit sans perdre personne.
        let safe = !self.dusk || self.living().any(|i| self.is(i, Role::Witch) && self.heal);
        // Seul face à un Loup-garou, même un maire a perdu.
        may_be && safe && self.living().count() > 2
    }

    /// Le village ne peut-il plus rien contre les Loups-garous ? Ils sont au moins
    /// aussi nombreux que lui, et il n'a plus de quoi renverser les choses.
    fn hopeless(&self, wolves: usize, others: usize) -> bool {
        // Ceux que le village peut encore emporter : la potion de mort, un Chasseur
        // vivant, ou un Chasseur mort qui n'a pas tiré.
        let armed = |i: &usize| match self.souls[*i].role {
            Role::Hunter => true,
            Role::Witch => self.poison,
            _ => false,
        };
        let shots = self.living().filter(armed).count() + self.duties.len();
        // Deux Loups-garous amoureux tombent ensemble.
        let wolf = |i| self.alive(i) && self.is(i, Role::Wolf);
        let paired = self.lovers.is_some_and(|(a, b)| wolf(a) && wolf(b));
        let pack = wolves - usize::from(shots > 0 && paired);
        pack > shots && pack >= others + shots + usize::from(self.swing())
    }

    /// La partie est-elle finie ? On n'attend pas quand son issue est déjà certaine.
    fn check(&mut self) -> bool {
        if self.over() {
            return true;
        }
        let alive = self.living().count();
        let wolves = self.living().filter(|i| self.is(*i, Role::Wolf)).count();
        let torn = self.torn().is_some_and(|(a, _)| self.alive(a));
        let why = if alive == 0 {
            WolfEnding::Nobody
        } else if wolves == 0 {
            WolfEnding::Village
        } else if torn && alive == 2 && self.duties.is_empty() {
            WolfEnding::Lovers
        } else if !torn && self.hopeless(wolves, alive - wolves) {
            WolfEnding::Wolves
        } else {
            return false;
        };
        self.end(why);
        true
    }

    /// Après des morts : la partie finit si tout est joué. Sinon le Chasseur tire, le
    /// maire passe la main, et elle continue.
    fn resolve(&mut self, now: Instant) {
        if self.check() {
            return;
        }
        if let Some(i) = self.duties.first().copied() {
            self.acting = Some(i);
            self.exposed.push(i);
            self.enter(WolfPhase::Hunter, now);
            return;
        }
        self.acting = None;
        if let Some(i) = self.mayor.filter(|i| !self.alive(*i)) {
            self.acting = Some(i);
            self.enter(WolfPhase::Heir, now);
        } else if self.dusk {
            self.night(now);
        } else if self.setup.mayor && self.mayor.is_none() {
            self.enter(WolfPhase::Election, now);
        } else {
            self.enter(WolfPhase::Debate, now);
        }
    }

    /// Quelqu'un quitte la partie pour de bon.
    pub fn leave(&mut self, i: usize, now: Instant) {
        self.souls[i].left = true;
        self.here[i] = false;
        self.duties.retain(|d| *d != i);
        self.kill(i, Fate::Left);
        if self.over() {
            return;
        }
        if self.mayor == Some(i) {
            self.mayor = self.any_living();
        }
        self.forget_the_dead();
        if self.acting == Some(i) {
            self.resolve(now);
        } else {
            self.check();
        }
    }

    /// On ne désigne plus qui vient de partir, ni son amoureux : ceux qui l'avaient
    /// choisi choisissent à nouveau.
    fn forget_the_dead(&mut self) {
        let alive: Vec<bool> = self.souls.iter().map(|s| s.alive).collect();
        let gone = |to: u8| !alive[usize::from(to)];
        // Les voix d'un vote déjà fini restent affichées telles quelles.
        let voting = matches!(self.phase, WolfPhase::Election | WolfPhase::Vote);
        for s in &mut self.souls {
            s.mark = s.mark.filter(|to| !gone(*to));
            if voting && s.vote.flatten().is_some_and(gone) {
                s.vote = None;
            }
        }
        self.victim = self.victim.filter(|i| alive[*i]);
    }

    // -- Le jour -----------------------------------------------------------------

    /// Le résultat du vote. Le maire compte double ; à égalité, personne ne meurt.
    fn count_votes(&mut self) {
        let mut voices = vec![];
        let mut nobody = 0;
        for i in self.living() {
            let weight = if self.mayor == Some(i) { 2 } else { 1 };
            match self.souls[i].vote {
                Some(Some(to)) => voices.push((to, weight)),
                Some(None) => nobody += weight,
                None => {}
            }
        }
        let against = |to| {
            voices
                .iter()
                .filter(|v| v.0 == to)
                .map(|v| v.1)
                .sum::<usize>()
        };
        let chased = match self.most(voices.clone()) {
            Some((i, false)) if against(i as u8) > nobody => Some(i),
            _ => None,
        };
        self.chased = chased;
        self.news.clear();
        if let Some(i) = chased {
            self.kill(i, Fate::Vote);
        }
        self.dusk = true;
    }

    fn elect(&mut self) {
        let votes = self.living().filter_map(|i| self.souls[i].vote.flatten());
        let first = self.most(votes.map(|v| (v, 1)).collect());
        self.mayor = first.map(|f| f.0).or_else(|| self.any_living());
    }

    /// Cette phase est finie.
    fn next(&mut self, now: Instant) {
        match self.phase {
            WolfPhase::Roles => self.night(now),
            WolfPhase::Cupid => {
                if self.lovers.is_none() && !self.idle {
                    // Cupidon n'a rien dit : ses flèches partent au hasard.
                    let mut all: Vec<usize> = self.living().collect();
                    shuffle(&mut all);
                    if let [a, b, ..] = all[..] {
                        self.lovers = Some((a, b));
                    }
                }
                self.call(Some(self.phase), now);
            }
            WolfPhase::Wolves => {
                self.devour();
                self.call(Some(self.phase), now);
            }
            WolfPhase::Lovers | WolfPhase::Seer | WolfPhase::Witch => {
                self.call(Some(self.phase), now);
            }
            WolfPhase::News | WolfPhase::Elected | WolfPhase::Verdict => self.resolve(now),
            WolfPhase::Election => {
                self.elect();
                self.enter(WolfPhase::Elected, now);
            }
            WolfPhase::Debate => self.enter(WolfPhase::Vote, now),
            WolfPhase::Vote => {
                self.count_votes();
                self.enter(WolfPhase::Verdict, now);
            }
            WolfPhase::Hunter => {
                self.duties.retain(|d| Some(*d) != self.acting);
                self.resolve(now);
            }
            WolfPhase::Heir => {
                self.mayor = self.any_living();
                self.acting = None;
                self.enter(WolfPhase::Elected, now);
            }
            WolfPhase::Over => self.until = None,
        }
    }

    /// Plus personne n'a rien à faire : combien de temps attendre encore ? `None` :
    /// on attend quelqu'un.
    fn content(&self) -> Option<Duration> {
        let alive = |role| self.holder(role).filter(|i| self.souls[*i].alive);
        let one = |who: Option<usize>, after: Duration| match who {
            Some(i) if !self.may(i) => Some(after),
            Some(i) if self.here[i] => None,
            Some(_) => Some(ABSENT),
            None => Some(LAST_WORDS),
        };
        let mut here = self.living().filter(|i| self.here[*i]);
        match self.phase {
            _ if self.idle => None,
            WolfPhase::Roles | WolfPhase::Election | WolfPhase::Vote => {
                (!here.any(|i| self.may(i))).then_some(LAST_WORDS)
            }
            WolfPhase::Debate => {
                let all: Vec<usize> = here.collect();
                let ready = all.iter().filter(|i| self.souls[**i].ready).count();
                (ready * 2 > all.len()).then_some(LAST_WORDS)
            }
            WolfPhase::Cupid => one(alive(Role::Cupid), LAST_WORDS),
            WolfPhase::Seer => one(alive(Role::Seer), SEEN),
            WolfPhase::Witch => one(alive(Role::Witch), LAST_WORDS),
            WolfPhase::Wolves => {
                let pack = here.filter(|i| self.is(*i, Role::Wolf));
                let marks: Vec<Option<u8>> = pack.map(|i| self.souls[i].mark).collect();
                match marks.first() {
                    None => Some(ABSENT),
                    Some(None) => None,
                    Some(first) => marks.iter().all(|m| m == first).then_some(LAST_WORDS),
                }
            }
            WolfPhase::Hunter | WolfPhase::Heir => one(self.acting, LAST_WORDS),
            WolfPhase::Lovers
            | WolfPhase::News
            | WolfPhase::Elected
            | WolfPhase::Verdict
            | WolfPhase::Over => None,
        }
    }

    /// Le temps passe. Vrai si quelque chose a changé.
    pub fn tick(&mut self, now: Instant, here: &[bool]) -> bool {
        for (i, h) in self.here.iter_mut().enumerate() {
            *h = here.get(i).copied().unwrap_or(false);
        }
        if self.over() {
            return false;
        }
        let rest = self.content();
        let calm = rest.map(|_| *self.calm.get_or_insert(now));
        self.calm = calm;
        let settled = rest.zip(calm).is_some_and(|(time, at)| now >= at + time);
        if settled || self.until.is_some_and(|(end, _)| now >= end) {
            self.next(now);
            return true;
        }
        false
    }

    // -- Les gestes ----------------------------------------------------------------

    /// Est-ce à cette place d'agir ?
    fn may(&self, i: usize) -> bool {
        let s = &self.souls[i];
        match self.phase {
            WolfPhase::Hunter | WolfPhase::Heir => self.acting == Some(i),
            _ if !s.alive => false,
            WolfPhase::Roles | WolfPhase::Debate => !s.ready,
            WolfPhase::Election | WolfPhase::Vote => s.vote.is_none(),
            WolfPhase::Cupid => s.role == Role::Cupid && self.lovers.is_none(),
            WolfPhase::Seer => s.role == Role::Seer && self.shown.is_none(),
            WolfPhase::Wolves => {
                s.role == Role::Wolf || s.role == Role::Girl && self.glimpse.is_none()
            }
            WolfPhase::Witch => s.role == Role::Witch && !self.asleep && (self.heal || self.poison),
            _ => false,
        }
    }

    /// Quelqu'un agit. Vrai si la table a changé. Ce qui arrive trop tard, ou n'est
    /// pas permis, ne fait rien.
    pub fn act(&mut self, i: usize, act: WolfAct, now: Instant) -> bool {
        if !self.may(i) {
            return false;
        }
        let role = self.souls[i].role;
        let alive = |to: u8| self.alive(usize::from(to));
        match (self.phase, act) {
            (WolfPhase::Roles | WolfPhase::Debate, WolfAct::Ready) => self.souls[i].ready = true,
            (WolfPhase::Cupid, WolfAct::Pair(a, b)) if a != b && alive(a) && alive(b) => {
                self.lovers = Some((a.into(), b.into()));
            }
            (WolfPhase::Seer, WolfAct::See(to)) if alive(to) && usize::from(to) != i => {
                self.shown = Some(to.into());
                self.seen.push(to.into());
            }
            (WolfPhase::Wolves, WolfAct::Mark(to))
                if role == Role::Wolf && alive(to) && !self.is(to.into(), Role::Wolf) =>
            {
                if self.souls[i].mark.replace(to) == Some(to) {
                    return false;
                }
            }
            (WolfPhase::Wolves, WolfAct::Spy) if role == Role::Girl => {
                let (see, caught, of) = GLIMPSE;
                let luck = below(of);
                let wolves = self.living().filter(|w| self.is(*w, Role::Wolf));
                let wolves: Vec<usize> = wolves.collect();
                self.glimpse = Some(if luck < see && !wolves.is_empty() {
                    let one = wolves[below(wolves.len())];
                    self.glimpsed.push(one);
                    Glimpse::Wolf(one as u8)
                } else if (see..see + caught).contains(&luck) {
                    self.caught = true;
                    Glimpse::Caught
                } else {
                    Glimpse::Nothing
                });
                // Les Loups-garous ne reprennent pas leur choix pour autant.
                return true;
            }
            (WolfPhase::Witch, WolfAct::Heal) if self.heal && self.victim.is_some() => {
                (self.heal, self.healed) = (false, true);
            }
            (WolfPhase::Witch, WolfAct::Poison(to))
                if self.poison && alive(to) && usize::from(to) != i =>
            {
                (self.poison, self.poisoned) = (false, Some(to.into()));
            }
            (WolfPhase::Witch, WolfAct::Sleep) => self.asleep = true,
            (WolfPhase::Election | WolfPhase::Vote, WolfAct::Vote(to)) if to.is_none_or(alive) => {
                self.souls[i].vote = Some(to);
            }
            (WolfPhase::Hunter, WolfAct::Shoot(to)) if to.is_none_or(alive) => {
                self.duties.retain(|d| *d != i);
                self.acting = None;
                match to {
                    Some(to) => {
                        self.news.clear();
                        self.kill(to.into(), Fate::Shot);
                        self.enter(WolfPhase::News, now);
                    }
                    None => self.resolve(now),
                }
                return true;
            }
            (WolfPhase::Heir, WolfAct::Heir(to)) if alive(to) => {
                (self.mayor, self.acting) = (Some(to.into()), None);
                self.enter(WolfPhase::Elected, now);
            }
            _ => return false,
        }
        self.calm = None;
        true
    }

    // -- Mode test --------------------------------------------------------------------

    /// Le gérant, à cette place, déclenche ce qu'il veut voir.
    pub fn test(&mut self, i: usize, what: WolfTest, now: Instant) {
        if self.over() {
            return;
        }
        match what {
            WolfTest::Role(role) => {
                self.trade(i, role);
                // Ce qu'on savait avec l'autre carte ne compte plus.
                self.seen.clear();
                self.glimpsed.clear();
                (self.shown, self.glimpse, self.caught) = (None, None, false);
                for s in &mut self.souls {
                    s.mark = None;
                }
                self.calm = None;
                // Un rôle appelé dans le vide a maintenant quelqu'un, ou l'inverse.
                if matches!(self.phase, WolfPhase::Seer | WolfPhase::Witch) {
                    self.enter(self.phase, now);
                }
            }
            WolfTest::Skip => self.next(now),
            WolfTest::End(why) => {
                if why == WolfEnding::Lovers && self.torn().is_none() {
                    let wolf = self.is(i, Role::Wolf);
                    let other = (0..self.souls.len()).find(|o| self.is(*o, Role::Wolf) != wolf);
                    self.lovers = other.map(|o| (i, o));
                }
                self.end(why);
            }
        }
    }

    /// Échange les cartes. Si personne n'a ce rôle, un Villageois rend la sienne, pour
    /// qu'il reste autant de Loups-garous.
    fn trade(&mut self, i: usize, role: Role) {
        if self.is(i, role) {
            return;
        }
        let find = |role: Role, alive: bool| {
            let mut all = self.souls.iter();
            all.position(|s: &Soul| s.role == role && (s.alive || !alive))
        };
        let other = find(role, true).or_else(|| find(role, false));
        let other = other.or_else(|| find(Role::Villager, true));
        if let Some(o) = other {
            self.souls[o].role = self.souls[i].role;
        }
        self.souls[i].role = role;
    }

    // -- Ce que chacun entend et voit --------------------------------------------------

    /// `listener` entend-il `speaker` ? `None` : quelqu'un du canal qui ne joue pas.
    pub fn hears(&self, listener: Option<usize>, speaker: Option<usize>) -> bool {
        if self.over() {
            return true;
        }
        let open = !self.phase.is_night();
        match (listener, speaker) {
            (Some(ear), _) if self.ghost(ear) => true,
            (None, None) => true,
            // Les morts en savent trop, et qui passe peut les entendre.
            (_, Some(mouth)) if self.ghost(mouth) => false,
            (None, Some(_)) => open,
            (Some(_), None) => false,
            (Some(ear), Some(mouth)) => {
                let pack = |i| self.is(i, Role::Wolf) && self.souls[i].alive;
                open || self.phase == WolfPhase::Wolves && pack(ear) && pack(mouth)
                    || self.phase == WolfPhase::Lovers
                        && self
                            .lovers
                            .is_some_and(|(a, b)| [(a, b), (b, a)].contains(&(ear, mouth)))
            }
        }
    }

    /// La nuit, le temps qui reste ne se montre qu'à ceux que cela regarde : il
    /// dirait aux autres si un rôle est encore en vie.
    pub fn clock(&self, me: Option<usize>) -> bool {
        let mine = |role| me.is_some_and(|i| self.souls[i].alive && self.is(i, role));
        match self.phase {
            WolfPhase::Cupid => mine(Role::Cupid),
            WolfPhase::Seer => mine(Role::Seer),
            WolfPhase::Witch => mine(Role::Witch),
            WolfPhase::Wolves => mine(Role::Wolf),
            WolfPhase::Lovers => false,
            _ => true,
        }
    }

    pub fn view(&self, me: Option<usize>) -> WolvesView {
        let ghost = self.over() || me.is_some_and(|i| self.ghost(i));
        let mine = me.map(|i| self.souls[i].role);
        let wolf = mine == Some(Role::Wolf);
        let knows = |i: usize| {
            ghost
                || me == Some(i)
                || wolf && (self.is(i, Role::Wolf) || self.caught && self.is(i, Role::Girl))
                || mine == Some(Role::Seer) && self.seen.contains(&i)
                || mine == Some(Role::Girl) && self.glimpsed.contains(&i)
                || self.exposed.contains(&i)
                || self.setup.reveal && !self.souls[i].alive
        };
        let list = |keep: &dyn Fn(usize) -> bool| -> Vec<u8> {
            let all = (0..self.souls.len()).filter(|i| keep(*i));
            all.map(|i| i as u8).collect()
        };
        let seat = |i: Option<usize>| i.map(|i| i as u8);
        let pair = self.lovers.map(|(a, b)| (a as u8, b as u8));
        let loves = |i| self.lovers.is_some_and(|(a, b)| i == a || i == b);
        let witch = self.phase == WolfPhase::Witch && mine == Some(Role::Witch);
        let marking = self.phase == WolfPhase::Wolves && (wolf || ghost);
        let counted = matches!(self.phase, WolfPhase::Verdict | WolfPhase::Elected);
        WolvesView {
            phase: self.phase,
            day: self.day,
            role: mine,
            known: list(&knows)
                .into_iter()
                .map(|i| (i, self.souls[usize::from(i)].role))
                .collect(),
            dead: list(&|i| !self.souls[i].alive),
            lovers: pair
                .filter(|_| ghost || me.is_some_and(|i| loves(i) || self.is(i, Role::Cupid))),
            mayor: seat(self.mayor),
            acting: seat(self.acting),
            may: me.is_some_and(|i| self.may(i)),
            shown: seat(
                (self.shown).filter(|_| self.phase == WolfPhase::Seer && mine == Some(Role::Seer)),
            ),
            victim: seat(self.victim.filter(|_| witch && (self.heal || self.healed))),
            heal: mine == Some(Role::Witch) && self.heal,
            poison: mine == Some(Role::Witch) && self.poison,
            healed: witch && self.healed,
            marks: if marking {
                let marked = |i: usize| Some((i as u8, self.souls[i].mark?));
                self.living().filter_map(marked).collect()
            } else {
                vec![]
            },
            glimpse: self
                .glimpse
                .filter(|_| self.phase == WolfPhase::Wolves && mine == Some(Role::Girl)),
            voted: list(&|i| self.souls[i].ready || self.souls[i].vote.is_some()),
            ballots: if counted {
                let ballot = |i: usize| Some((i as u8, self.souls[i].vote?));
                (0..self.souls.len()).filter_map(ballot).collect()
            } else {
                vec![]
            },
            // La nuit, les départs s'annoncent au réveil avec le reste.
            news: (self.news.iter())
                .filter(|_| !self.phase.is_night())
                .map(|(i, fate)| (*i as u8, *fate))
                .collect(),
            chased: seat(self.chased),
            ending: self.ending,
            winners: list(&|i| self.wins(i)),
        }
    }

    /// Ceux qui ont gagné, morts compris.
    pub fn winners(&self) -> Vec<usize> {
        (0..self.souls.len()).filter(|i| self.wins(*i)).collect()
    }

    fn wins(&self, i: usize) -> bool {
        let torn = self.torn().is_some_and(|(a, b)| i == a || i == b);
        !self.souls[i].left
            && match self.ending {
                Some(WolfEnding::Lovers) => torn,
                Some(WolfEnding::Village) => !torn && !self.is(i, Role::Wolf),
                Some(WolfEnding::Wolves) => !torn && self.is(i, Role::Wolf),
                Some(WolfEnding::Nobody) | None => false,
            }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Role::*;
    use WolfPhase as P;
    use zogmate_proto::wolves::{MAX_VILLAGE, MIN_VILLAGE, robot};

    struct Village {
        game: Wolves,
        now: Instant,
        here: Vec<bool>,
    }

    impl Village {
        fn new(cast: &[Role], setup: WolvesSetup) -> Self {
            let now = Instant::now();
            let game = Wolves::with(setup, cast.to_vec(), now);
            Self {
                game,
                now,
                here: vec![true; cast.len()],
            }
        }

        fn wait(&mut self, ms: u64) {
            for _ in 0..ms.div_ceil(100) {
                self.now += Duration::from_millis(100);
                self.game.tick(self.now, &self.here);
            }
        }

        /// Laisse le temps passer jusqu'à ce moment.
        fn until(&mut self, phase: P) {
            for _ in 0..9000 {
                if self.game.phase == phase {
                    return;
                }
                self.wait(100);
            }
            panic!("{phase:?} n'arrive pas, on en est à {:?}", self.game.phase);
        }

        fn act(&mut self, i: usize, act: WolfAct) -> bool {
            self.game.act(i, act, self.now)
        }

        fn all_vote(&mut self, to: Option<u8>) {
            for i in 0..self.here.len() {
                self.act(i, WolfAct::Vote(to));
            }
        }

        fn view(&self, i: usize) -> WolvesView {
            self.game.view(Some(i))
        }
    }

    fn plain() -> WolvesSetup {
        WolvesSetup {
            mayor: false,
            ..Default::default()
        }
    }

    #[test]
    fn a_night_then_a_vote() {
        let mut v = Village::new(
            &[Wolf, Villager, Villager, Seer, Villager, Villager],
            plain(),
        );
        for i in 0..6 {
            assert!(v.act(i, WolfAct::Ready));
        }
        v.wait(1700);
        assert_eq!(v.game.phase, P::Seer);
        assert!(!v.act(1, WolfAct::See(0)));
        assert!(!v.act(3, WolfAct::See(3)));
        assert!(v.act(3, WolfAct::See(0)));
        assert_eq!(v.view(3).shown, Some(0));
        assert!(v.view(3).known.contains(&(0, Wolf)));
        assert_eq!(v.view(1).known, [(1, Villager)]);
        v.until(P::Wolves);
        assert!(!v.act(0, WolfAct::Mark(0)) && !v.act(1, WolfAct::Mark(2)));
        assert!(v.act(0, WolfAct::Mark(1)));
        v.until(P::News);
        assert_eq!(v.view(2).news, [(1, Fate::Night)]);
        // Son rôle est montré, et lui voit désormais tout.
        assert!(v.view(2).known.contains(&(1, Villager)));
        assert_eq!(v.view(1).known.len(), 6);
        v.until(P::Debate);
        for i in [0, 2] {
            v.act(i, WolfAct::Ready);
        }
        v.wait(2000);
        assert_eq!(v.game.phase, P::Debate, "deux sur cinq ne suffisent pas");
        v.act(3, WolfAct::Ready);
        v.wait(2000);
        assert_eq!(v.game.phase, P::Vote);
        assert!(
            !v.act(2, WolfAct::Vote(Some(1))),
            "on ne vote pas contre un mort"
        );
        assert!(!v.act(1, WolfAct::Vote(Some(0))), "un mort ne vote pas");
        v.all_vote(Some(0));
        assert!(v.view(2).ballots.is_empty());
        v.until(P::Verdict);
        assert_eq!(v.view(2).chased, Some(0));
        assert_eq!(v.view(2).ballots.len(), 5);
        v.until(P::Over);
        let end = v.view(2);
        assert_eq!(end.ending, Some(WolfEnding::Village));
        assert_eq!(end.winners, [1, 2, 3, 4, 5]);
    }

    #[test]
    fn the_witch_saves_once_and_kills_once() {
        let mut v = Village::new(
            &[Wolf, Witch, Villager, Villager, Villager, Villager],
            plain(),
        );
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(2));
        v.until(P::Witch);
        assert_eq!(v.view(1).victim, Some(2));
        assert_eq!(v.view(0).victim, None);
        assert!(v.act(1, WolfAct::Heal) && !v.act(1, WolfAct::Heal));
        assert!(!v.act(1, WolfAct::Poison(1)));
        assert!(v.act(1, WolfAct::Poison(3)));
        v.until(P::News);
        assert_eq!(v.view(0).news, [(3, Fate::Night)]);
        v.until(P::Vote);
        v.all_vote(None);
        v.until(P::Verdict);
        assert_eq!(v.view(0).chased, None);
        // Plus de potion : la Sorcière est appelée, mais n'a plus rien à faire.
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(2));
        v.until(P::Witch);
        assert!(!v.view(1).may && v.view(1).victim.is_none());
        v.until(P::News);
        assert_eq!(v.view(0).news, [(2, Fate::Night)]);
    }

    #[test]
    fn lovers_die_together_and_the_hunter_shoots() {
        let cast = [Wolf, Cupid, Hunter, Villager, Villager, Villager, Villager];
        let mut v = Village::new(&cast, plain());
        v.until(P::Cupid);
        assert!(!v.act(1, WolfAct::Pair(2, 2)));
        assert!(v.act(1, WolfAct::Pair(2, 3)));
        v.until(P::Lovers);
        assert_eq!(v.view(3).lovers, Some((2, 3)));
        assert_eq!(v.view(4).lovers, None);
        assert!(v.game.hears(Some(2), Some(3)) && !v.game.hears(Some(4), Some(3)));
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(3));
        v.until(P::News);
        assert_eq!(v.view(0).news, [(3, Fate::Night), (2, Fate::Grief)]);
        v.until(P::Hunter);
        // Tant qu'il n'a pas tiré, il ne sait rien de plus et on l'entend encore.
        assert_eq!(v.view(2).known, [(2, Hunter), (3, Villager)]);
        assert!(v.game.hears(Some(0), Some(2)));
        assert!(!v.act(2, WolfAct::Shoot(Some(3))));
        assert!(v.act(2, WolfAct::Shoot(Some(0))));
        assert_eq!(v.view(1).news, [(0, Fate::Shot)]);
        v.until(P::Over);
        assert_eq!(v.view(1).ending, Some(WolfEnding::Village));
    }

    #[test]
    fn torn_lovers_win_alone() {
        let cast = [Wolf, Villager, Cupid, Villager, Villager];
        let mut v = Village::new(&cast, plain());
        v.until(P::Cupid);
        v.act(2, WolfAct::Pair(0, 1));
        for prey in [2, 3] {
            v.until(P::Wolves);
            v.act(0, WolfAct::Mark(prey));
            v.until(P::Vote);
            v.all_vote((prey == 3).then_some(4));
            v.until(P::Verdict);
            v.wait(9000);
        }
        let end = v.view(0);
        assert_eq!(end.ending, Some(WolfEnding::Lovers));
        assert_eq!(end.winners, [0, 1]);
    }

    #[test]
    fn the_mayor_counts_double_and_names_an_heir() {
        let cast = [
            Wolf, Villager, Villager, Villager, Villager, Villager, Villager,
        ];
        let mut v = Village::new(&cast, WolvesSetup::default());
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(6));
        v.until(P::Election);
        v.all_vote(Some(1));
        v.until(P::Elected);
        assert_eq!(v.view(0).mayor, Some(1));
        v.until(P::Vote);
        // Deux contre deux : le maire l'emporte.
        for (i, to) in [(1, 2), (2, 3), (3, 2), (4, 3), (5, 3), (0, 2)] {
            assert!(v.act(i, WolfAct::Vote(Some(to))));
        }
        v.until(P::Verdict);
        assert_eq!(v.view(0).chased, Some(2));
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(1));
        v.until(P::Heir);
        assert_eq!((v.view(1).may, v.view(3).may), (true, false));
        assert_eq!(v.view(1).known.len(), 3, "il ne voit pas encore tout");
        assert!(v.act(1, WolfAct::Heir(4)));
        assert_eq!(v.view(3).mayor, Some(4));
        assert_eq!(v.view(1).known.len(), 7);
        v.until(P::Debate);
    }

    #[test]
    fn a_tie_spares_everyone() {
        let mut v = Village::new(
            &[Wolf, Villager, Villager, Villager, Villager, Villager],
            plain(),
        );
        v.until(P::Vote);
        let alive: Vec<usize> = v.game.living().collect();
        // Sans choix des Loups-garous, personne n'est mort.
        assert_eq!(alive.len(), 6);
        for i in alive {
            v.act(i, WolfAct::Vote(Some((i % 2) as u8)));
        }
        v.until(P::Verdict);
        assert_eq!(v.view(0).chased, None);
        assert_eq!(v.game.living().count(), 6);
    }

    #[test]
    fn only_wolves_hear_each_other_at_night() {
        let cast = [Wolf, Wolf, Villager, Villager, Villager, Villager, Villager];
        let mut v = Village::new(&cast, plain());
        assert!(!v.game.hears(Some(2), Some(3)));
        v.until(P::Wolves);
        assert!(v.game.hears(Some(0), Some(1)));
        assert!(!v.game.hears(Some(2), Some(1)) && !v.game.hears(Some(1), Some(2)));
        assert!(
            !v.game.hears(None, Some(0)),
            "qui passe n'entend pas la meute"
        );
        assert!(!v.game.clock(Some(2)) && v.game.clock(Some(0)));
        // Ils ne sont pas d'accord : on attend. Puis ils le sont.
        v.act(0, WolfAct::Mark(2));
        v.act(1, WolfAct::Mark(3));
        v.wait(5000);
        assert_eq!(v.game.phase, P::Wolves);
        assert_eq!(v.view(0).marks, [(0, 2), (1, 3)]);
        assert!(v.view(2).marks.is_empty());
        v.act(1, WolfAct::Mark(2));
        v.until(P::Debate);
        assert!(v.game.hears(Some(3), Some(0)) && v.game.hears(None, Some(0)));
        // Les morts entendent tout, mais on ne les entend plus.
        assert!(v.game.hears(Some(2), Some(0)) && !v.game.hears(Some(0), Some(2)));
        assert!(!v.game.hears(None, Some(2)) && !v.game.hears(Some(0), None));
    }

    #[test]
    fn a_hidden_death_does_not_show() {
        let cast = [Wolf, Seer, Villager, Villager, Villager, Villager, Villager];
        let mut v = Village::new(
            &cast,
            WolvesSetup {
                reveal: false,
                ..plain()
            },
        );
        v.until(P::Wolves);
        v.act(0, WolfAct::Mark(1));
        v.until(P::News);
        assert_eq!(v.view(2).known, [(2, Villager)]);
        // La Voyante est appelée quand même.
        v.until(P::Seer);
        v.wait(2000);
        assert_eq!(v.game.phase, P::Seer);
        v.until(P::Wolves);
    }

    #[test]
    fn someone_who_leaves_never_blocks_the_village() {
        let cast = [Wolf, Seer, Witch, Hunter, Villager, Villager, Villager];
        let mut v = Village::new(&cast, WolvesSetup::default());
        v.until(P::Seer);
        v.here[1] = false;
        v.game.leave(1, v.now);
        v.wait(2000);
        assert_eq!(v.game.phase, P::Wolves);
        assert!(v.view(4).news.is_empty());
        // Un absent ne fait pas attendre tout le temps prévu.
        v.here[0] = false;
        v.wait(8500);
        assert_eq!(v.game.phase, P::Witch);
        v.until(P::News);
        assert_eq!(v.view(4).news, [(1, Fate::Left)]);
        v.until(P::Election);
        v.all_vote(Some(4));
        v.until(P::Debate);
        v.here[4] = false;
        v.game.leave(4, v.now);
        let mayor = v.view(2).mayor.unwrap();
        assert!(v.game.alive(mayor.into()));
        v.here[0] = false;
        v.game.leave(0, v.now);
        assert_eq!(v.view(2).ending, Some(WolfEnding::Village));
    }

    /// Une partie sans pouvoirs ni amoureux, juste après des morts : qui reste, qui
    /// est maire, et si c'est le jour.
    fn after(cast: &[Role], dead: &[usize], mayor: Option<usize>, day: bool) -> Village {
        let mut v = Village::new(cast, WolvesSetup::default());
        for i in dead {
            v.game.souls[*i].alive = false;
        }
        (v.game.mayor, v.game.dusk) = (mayor, !day);
        (v.game.heal, v.game.poison) = (false, false);
        v
    }

    #[test]
    fn a_mayor_killed_at_three_names_nobody() {
        // Le Loup-garou dévore le maire : il ne reste que lui et un Villageois.
        let cast = [Wolf, Villager, Villager, Villager, Villager];
        let mut v = after(&cast, &[3, 4], Some(1), false);
        v.game.night(v.now);
        v.until(P::Wolves);
        assert!(v.act(0, WolfAct::Mark(1)));
        v.until(P::News);
        while v.game.phase == P::News {
            v.wait(100);
        }
        assert_eq!(v.game.phase, P::Over);
        assert_eq!(v.view(2).ending, Some(WolfEnding::Wolves));
        assert_eq!(v.view(2).winners, [0]);
    }

    #[test]
    fn the_game_ends_as_soon_as_it_is_settled() {
        use WolfEnding as E;
        let four = [Wolf, Wolf, Villager, Villager, Villager];
        let five = [Wolf, Villager, Villager, Hunter, Witch];
        type Case<'a> = (&'a [Role], &'a [usize], Option<usize>, bool, Option<E>);
        let cases: [Case; 12] = [
            // Un contre un : maire ou non, le Loup-garou a gagné.
            (&five, &[2, 3, 4], Some(1), true, Some(E::Wolves)),
            (&five, &[2, 3, 4], Some(0), true, Some(E::Wolves)),
            (&five, &[2, 3, 4], Some(2), false, Some(E::Wolves)),
            // Deux contre deux, de jour : la voix double du village compte encore,
            // qu'il ait un maire ou qu'il puisse en avoir un.
            (&four, &[4], Some(2), true, None),
            (&four, &[4], Some(4), true, None),
            (&four, &[4], Some(0), true, Some(E::Wolves)),
            // Après le vote, il est trop tard.
            (&four, &[4], Some(2), false, Some(E::Wolves)),
            (&four, &[4], Some(4), false, Some(E::Wolves)),
            // Deux contre un : la voix double ne fait qu'égalité.
            (&four, &[3, 4], Some(2), true, Some(E::Wolves)),
            // Le Chasseur peut emporter le dernier Loup-garou.
            (&five, &[1, 2, 4], Some(1), false, None),
            (&five, &[0], Some(1), true, Some(E::Village)),
            (&five, &[0, 1, 2, 3, 4], Some(1), true, Some(E::Nobody)),
        ];
        for (n, (cast, dead, mayor, day, ending)) in cases.into_iter().enumerate() {
            let mut v = after(cast, dead, mayor, day);
            v.game.resolve(v.now);
            assert_eq!(v.game.ending, ending, "cas {n}");
        }
        // Seule contre un Loup-garou, la Sorcière espère tant qu'elle a sa potion de mort.
        for (heal, poison) in [(false, true), (true, false)] {
            let mut v = after(&five, &[1, 2, 3], None, false);
            (v.game.heal, v.game.poison) = (heal, poison);
            v.game.setup.mayor = false;
            v.game.resolve(v.now);
            assert_eq!(v.game.over(), !poison);
        }
    }

    #[test]
    fn the_hunter_only_shoots_if_it_matters() {
        let shot = |cast: &[Role], dead: &[usize]| {
            let mut v = after(cast, dead, None, false);
            v.game.setup.mayor = false;
            v.game.kill(0, Fate::Night);
            v.game.resolve(v.now);
            (v.game.phase, v.game.ending)
        };
        let cast = [Hunter, Wolf, Wolf, Villager, Villager];
        // Plus de Loup-garou : le village a gagné, inutile de viser un innocent.
        assert_eq!(shot(&cast, &[1, 2]), (P::Over, Some(WolfEnding::Village)));
        // Un seul Loup-garou : il peut l'emporter, même s'il ne reste que lui.
        assert_eq!(shot(&cast, &[2, 3]), (P::Hunter, None));
        assert_eq!(shot(&cast, &[2, 3, 4]), (P::Hunter, None));
        // Deux contre un : sa flèche ne sauve plus personne.
        assert_eq!(shot(&cast, &[3]), (P::Over, Some(WolfEnding::Wolves)));
    }

    #[test]
    fn nobody_votes_against_someone_who_left() {
        let cast = [Wolf, Villager, Villager, Villager, Villager, Villager];
        let mut v = Village::new(&cast, WolvesSetup::default());
        v.until(P::Election);
        for i in 0..5 {
            assert!(v.act(i, WolfAct::Vote(Some(5))));
        }
        v.here[5] = false;
        v.game.leave(5, v.now);
        assert!(v.view(0).may, "sa voix est à redonner");
        v.all_vote(Some(1));
        v.until(P::Elected);
        assert_eq!(v.view(0).mayor, Some(1));
        v.until(P::Vote);
        for (i, to) in [(0, 4), (1, 4), (2, 0), (3, 0)] {
            assert!(v.act(i, WolfAct::Vote(Some(to))));
        }
        v.here[4] = false;
        v.game.leave(4, v.now);
        v.until(P::Verdict);
        assert_eq!(v.view(1).chased, Some(0));
    }

    /// Des parties entières, jouées par des robots qui ne savent que ce qu'ils
    /// voient, avec des départs et des gestes au hasard. Elles finissent toutes, et
    /// personne n'apprend ce qu'il ne doit pas savoir.
    #[test]
    fn whole_games_end_and_keep_their_secrets() {
        let mut endings = std::collections::HashSet::new();
        for round in 0..140 {
            let players = MIN_VILLAGE + round % (MAX_VILLAGE - MIN_VILLAGE + 1);
            let setup = WolvesSetup {
                reveal: round % 3 != 0,
                mayor: round % 5 != 0,
                talk: 30,
                ..Default::default()
            };
            let now = Instant::now();
            let mut v = Village {
                game: Wolves::new(setup.clone(), players, now),
                now,
                here: vec![true; players],
            };
            let mut steps = 0;
            while !v.game.over() {
                steps += 1;
                assert!(
                    steps < 40_000,
                    "la partie ne finit pas : {:?}",
                    v.game.phase
                );
                v.wait(500);
                let i = below(players);
                let odd = match below(40) {
                    0 => Some(WolfAct::Poison(below(20) as u8)),
                    1 => Some(WolfAct::Vote(Some(below(20) as u8))),
                    2 => Some(WolfAct::Shoot(Some(below(20) as u8))),
                    3 => Some(WolfAct::Pair(below(20) as u8, below(20) as u8)),
                    4 => Some(WolfAct::Mark(below(20) as u8)),
                    5 if round % 4 == 0 && below(30) == 0 && !v.game.souls[i].left => {
                        v.here[i] = false;
                        v.game.leave(i, v.now);
                        None
                    }
                    _ => robot(&v.view(i), i as u8, players, below),
                };
                if let Some(act) = odd.filter(|_| !v.game.souls[i].left) {
                    v.act(i, act);
                }
                if v.game.over() {
                    break;
                }
                for me in 0..players {
                    if v.game.ghost(me) {
                        continue;
                    }
                    let (seen, role) = (v.view(me), v.game.souls[me].role);
                    for (i, r) in &seen.known {
                        let i = usize::from(*i);
                        assert_eq!(*r, v.game.souls[i].role);
                        let fair = i == me
                            || matches!(role, Seer | Girl)
                            || role == Wolf && matches!(r, Wolf | Girl)
                            || !v.game.alive(i) && (setup.reveal || *r == Hunter);
                        assert!(fair, "{role:?} ne doit pas connaître {r:?}");
                    }
                    assert!(role == Wolf || seen.marks.is_empty());
                    assert!(role == Witch || seen.victim.is_none());
                    let ours = |(a, b): (u8, u8)| [a, b].contains(&(me as u8));
                    assert!(role == Cupid || seen.lovers.is_none_or(ours));
                }
                let passing = v.game.view(None);
                assert!(passing.lovers.is_none() && passing.marks.is_empty() && !passing.may);
            }
            endings.insert(format!("{:?}", v.game.ending));
        }
        assert!(endings.len() >= 2, "{endings:?}");
    }

    #[test]
    fn the_host_trades_cards_without_changing_the_pack() {
        let now = Instant::now();
        let mut g = Wolves::new(WolvesSetup::default(), 8, now);
        let wolves = |g: &Wolves| g.souls.iter().filter(|s| s.role == Role::Wolf).count();
        let all = [
            Role::Wolf,
            Role::Girl,
            Role::Seer,
            Role::Witch,
            Role::Villager,
            Role::Cupid,
            Role::Hunter,
        ];
        for role in all {
            g.test(0, WolfTest::Role(role), now);
            assert_eq!((g.souls[0].role, wolves(&g)), (role, 2));
        }
        g.test(0, WolfTest::Skip, now);
        assert_eq!(g.phase, WolfPhase::Cupid);
        g.test(0, WolfTest::End(WolfEnding::Lovers), now);
        assert!(g.over() && g.view(Some(0)).winners.contains(&0));
    }

    #[test]
    fn robots_finish_a_game_alone() {
        use crate::games::robots::Neighbor;
        let mut now = Instant::now();
        let mut g = Wolves::new(WolvesSetup::default(), 8, now);
        let mut crew: Vec<Neighbor> = (0..8).map(|_| Neighbor::default()).collect();
        for _ in 0..20_000 {
            for (i, robot) in crew.iter_mut().enumerate() {
                robot.play(&mut g, i, 8, now);
            }
            g.tick(now, &[true; 8]);
            if g.over() {
                return;
            }
            now += Duration::from_millis(500);
        }
        panic!("la partie ne finit pas : {:?}", g.phase);
    }
}

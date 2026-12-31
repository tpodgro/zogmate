//! La partie de chaque canal : qui y joue, qui la gère, et ce que chacun en voit.
//! Les règles sont dans `games`.

use super::{
    Channel, ChannelId, Client, Inner, Res, Server, V30, V33, V34, V35, V39, V42, V43, V44, V45,
    V49, V50, V52,
};
use crate::games::holdem::{Holdem, Next};
use crate::games::refuge::Refuge;
use crate::games::robots::{self, Lodger, Neighbor};
use crate::games::sketch::{self, Answer, Sketch};
use crate::games::wolves::Wolves;
use crate::store::random_hex;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};
use zogmate_proto::games::{
    Act, BALLOT, Ballot, Brief, CHEER_EVERY, CHEERS, CHIPS, DrawPhase, DrawView, Felt, HIDDEN,
    Hand, House, Ink, Kind, MAX_GUESS, MAX_WAGER, Move, PRIZES, Paused, PokerSetup, PokerView,
    ROBOT, ROOMS, Rebuy, Recess, Said, Seat, Setup, Stage, Status, THROW_EVERY, THROWS, Table,
    Test, Wager,
};
use zogmate_proto::refuge::{Place, RefugeAct};
use zogmate_proto::{ClientId, ServerMsg, clean_message, rights, sparks};

/// Une place gardée à qui perd sa connexion, le temps de revenir.
const GRACE: Duration = Duration::from_secs(180);
/// Ses tours passent alors sans attendre.
const HURRY: Duration = Duration::from_millis(1200);
/// Entre deux tours de cartes, à la fin d'un coup, et quand les cartes se montrent.
const PACE: Duration = Duration::from_millis(900);
const RUNOUT: Duration = Duration::from_millis(1700);
const HAND_WON: Duration = Duration::from_millis(4500);
const SHOWDOWN: Duration = Duration::from_millis(7000);
/// Le délai entre deux réactions, moins ce que le réseau peut resserrer.
const CHEER_PACE: Duration = Duration::from_millis(CHEER_EVERY - 200);
const THROW_PACE: Duration = Duration::from_millis(THROW_EVERY - 200);
/// Des cartes montrées par le gagnant restent au moins ce temps.
const REVEALED: Duration = Duration::from_millis(4000);
/// Il ne reste qu'un joueur : le temps laissé aux autres pour se recaver, puis
/// pour déposer la mise qu'ils ont annoncée.
const LAST_CALL: Duration = Duration::from_secs(20);
const PAYING: Duration = Duration::from_secs(45);
/// Une partie finie ou jamais commencée ne reste pas là pour toujours.
const FORGOTTEN: Duration = Duration::from_secs(1800);
/// Après un refus, la même personne attend avant de proposer encore une pause.
const REFUSED: Duration = Duration::from_secs(60);
/// Avec une mise, un dessin attend ainsi le retour des joueurs qui ont perdu leur
/// connexion.
const RETURN: Duration = Duration::from_secs(5);

struct Chair {
    identity: String,
    name: String,
    client: Option<ClientId>,
    /// Parti de lui-même, ou enlevé.
    left: bool,
    /// Depuis quand il n'est plus là.
    since: Option<Instant>,
    paid: bool,
    score: u32,
    /// Tours de suite passés sans jouer.
    missed: u8,
    /// Tournoi : mises déposées, recaves comprises.
    entries: u8,
    /// Depuis quand on attend la mise de sa recave.
    asked: Option<Instant>,
    /// Cashgame : ses jetons, tant qu'aucun coup ne se joue.
    stack: u32,
    /// Cashgame : il s'en va à la fin du coup.
    leaving: bool,
    /// Une place du mode test, que personne ne tient.
    robot: bool,
    /// Ce robot ne bouge plus.
    idle: bool,
}

impl Chair {
    fn new(identity: String, name: String, client: Option<ClientId>) -> Self {
        Self {
            identity,
            name,
            client,
            left: false,
            since: None,
            paid: false,
            score: 0,
            missed: 0,
            entries: 0,
            asked: None,
            stack: 0,
            leaving: false,
            robot: false,
            idle: false,
        }
    }

    fn here(&self) -> bool {
        (self.client.is_some() || self.robot && !self.idle) && !self.left
    }

    /// Une vraie personne, qui est là.
    fn person(&self) -> bool {
        self.here() && !self.robot
    }
}

enum Play {
    Waiting,
    Draw(Box<Sketch>),
    Poker(Box<Poker>),
    /// Sa fin aussi : c'est elle qui dit qui soufflait.
    Refuge(Box<Refuge>),
    /// Sa fin aussi : c'est elle qui montre tous les rôles.
    Wolves(Box<Wolves>),
    Over(Vec<u8>),
}

/// Ce que quelqu'un a apporté à un cashgame, et ce qu'il y a gagné ou perdu. Reste
/// en mémoire s'il s'en va : il peut revenir.
#[derive(Default, Clone, Copy)]
struct Account {
    brought: u32,
    net: i64,
}

struct Poker {
    /// Ses cartes sont montrées par son choix.
    revealed: Option<usize>,
    /// On attend une dernière recave avant de finir.
    last_call: bool,
    /// Ce coup est entré dans les comptes.
    booked: bool,
    table: Holdem,
    next: Next,
    level: usize,
    level_ends: Instant,
}

/// Une pause : le temps de la partie s'est arrêté à `at`.
struct Rest {
    by: String,
    voted: bool,
    at: Instant,
}

/// Un joueur propose une pause, ou de reprendre.
struct Vote {
    pause: bool,
    identity: String,
    by: String,
    voices: BTreeMap<String, bool>,
    end: Instant,
}

pub(super) struct Game {
    id: String,
    setup: Setup,
    house: House,
    /// La salle où se joue un poker.
    room: u8,
    /// Combien de joueurs se partagent le pot d'un tournoi.
    places: u8,
    /// Hors poker : les Sparks misés par chacun, et une fois la partie finie, qui a gagné.
    wager: Wager,
    /// Les comptes d'un cashgame, et le nombre de coups qu'ils couvrent.
    books: BTreeMap<String, Account>,
    hand: u32,
    /// Un cashgame lancé reprend dès qu'on est assez.
    rolling: bool,
    /// Fermé à la fin de ce coup, puis tout de suite.
    closing: bool,
    closed: bool,
    host: String,
    chairs: Vec<Chair>,
    /// Les robots de cette partie, à côté de leur place.
    lodgers: Vec<(usize, Lodger)>,
    neighbors: Vec<(usize, Neighbor)>,
    play: Play,
    /// Fin de ce qui se passe, et sa durée.
    until: Option<(Instant, Duration)>,
    /// Lettres montrées au dernier envoi.
    hints: usize,
    touched: Instant,
    rest: Option<Rest>,
    vote: Option<Vote>,
    /// Quand la dernière proposition de chacun a été refusée.
    refused: BTreeMap<String, Instant>,
    /// Les spectateurs assis, dans l'ordre d'arrivée. Aucun ne joue.
    stands: Vec<ClientId>,
}

impl Game {
    fn new(setup: Setup, host: &Client) -> Self {
        let mut game = Self::empty(setup, host.info.identity.clone());
        game.sit(host);
        game
    }

    fn empty(setup: Setup, host: String) -> Self {
        Self {
            id: random_hex(32),
            setup,
            house: House::default(),
            room: 0,
            places: 1,
            wager: Wager::default(),
            books: BTreeMap::new(),
            hand: 0,
            rolling: false,
            closing: false,
            closed: false,
            host,
            chairs: vec![],
            lodgers: vec![],
            neighbors: vec![],
            play: Play::Waiting,
            until: None,
            hints: 0,
            touched: Instant::now(),
            rest: None,
            vote: None,
            refused: BTreeMap::new(),
            stands: vec![],
        }
    }

    fn sit(&mut self, c: &Client) {
        let info = &c.info;
        let chair = Chair::new(info.identity.clone(), info.nickname.clone(), Some(info.id));
        self.chairs.push(chair);
        if let Play::Poker(p) = &mut self.play {
            p.table.sit(0);
        }
    }

    /// Fait asseoir un spectateur, ou le lève. Dit si cela change quelque chose.
    fn watch(&mut self, id: ClientId, on: bool) -> bool {
        let before = self.stands.len();
        if !on {
            self.stands.retain(|c| *c != id);
        } else if !self.stands.contains(&id) {
            self.stands.push(id);
        }
        before != self.stands.len()
    }

    /// Quelqu'un a déjà misé, ou apporté des jetons.
    fn staked(&self) -> bool {
        self.chairs.iter().any(|c| c.paid) || self.books.values().any(|a| a.brought > 0)
    }

    /// Les mises changent avant le début : chacun reste assis, mais rien de ce qui est
    /// déposé ne compte plus. Sous un nouveau nom, la table n'est plus celle où chacun
    /// a misé : son application reprend sa mise au registre, comme s'il l'avait quittée.
    fn unstake(&mut self) {
        self.id = random_hex(32);
        for c in &mut self.chairs {
            (c.paid, c.entries, c.stack) = (false, 0, 0);
        }
        self.books.clear();
        (self.hand, self.rolling) = (0, false);
    }

    /// Une version d'avant le partage du pot croirait que le gagnant emporte tout, et
    /// ne saurait pas réclamer sa part.
    fn shares(&self) -> bool {
        self.places > 1 && self.setup.stake() > 0 && !self.is_cash()
    }

    /// Les Sparks misés par chacun, quel que soit le jeu.
    fn stake(&self) -> u32 {
        self.setup.stake().max(self.wager.stake)
    }

    /// Une version qui ne connaît pas cette mise croirait la partie gratuite, ou son
    /// gagnant seul. Rend la première version qui la connaît, et de quoi le dire à
    /// celui qui arrive, puis au gérant.
    fn needs(&self) -> Option<(u32, [&'static str; 2])> {
        if self.wager.stake > 0 {
            return Some((V52, [OLD_WAGER, BEHIND_WAGER]));
        }
        self.shares().then_some((V50, [OUTDATED, BEHIND]))
    }

    /// La partie vient-elle de finir ? Ses gagnants ne changent plus, même s'ils s'en
    /// vont.
    fn crown(&mut self) {
        if self.wager.stake == 0 || self.wager.winners.is_some() {
            return;
        }
        let won: Vec<usize> = match &self.play {
            Play::Refuge(r) if r.over() => r.winners(),
            Play::Wolves(w) if w.over() => w.winners(),
            _ => return,
        };
        self.wager.winners = Some(self.names(&won));
    }

    fn names(&self, seats: &[usize]) -> Vec<String> {
        let name = |i: &usize| self.chairs[*i].identity.clone();
        seats.iter().map(name).collect()
    }

    fn is_cash(&self) -> bool {
        self.house.is_cash() && matches!(self.setup, Setup::Poker(_))
    }

    fn seat_of(&self, identity: &str) -> Option<usize> {
        self.chairs.iter().position(|c| c.identity == identity)
    }

    /// La place de quelqu'un qui joue encore.
    fn playing(&self, identity: &str) -> Option<usize> {
        self.seat_of(identity).filter(|i| !self.chairs[*i].left)
    }

    fn waiting(&self) -> bool {
        matches!(self.play, Play::Waiting)
    }

    fn running(&self) -> bool {
        match &self.play {
            Play::Draw(_) | Play::Poker(_) => true,
            Play::Refuge(r) => !r.over(),
            Play::Wolves(w) => !w.over(),
            Play::Waiting | Play::Over(_) => false,
        }
    }

    /// Des Sparks se jouent en ce moment.
    fn at_stake(&self) -> bool {
        self.running() && (self.stake() > 0 || self.is_cash())
    }

    fn here(&self) -> Vec<bool> {
        self.chairs.iter().map(Chair::here).collect()
    }

    /// L'heure de la partie : elle s'arrête pendant une pause.
    fn now(&self) -> Instant {
        self.rest.as_ref().map_or_else(Instant::now, |r| r.at)
    }

    fn wait(&mut self, time: Duration) {
        self.until = Some((self.now() + time, time));
    }

    /// Part du temps déjà écoulée, de 0 à 1.
    fn spent(&self) -> f32 {
        self.until.map_or(0.0, |(end, total)| {
            let left = end.saturating_duration_since(self.now());
            1.0 - left.as_secs_f32() / total.as_secs_f32().max(0.001)
        })
    }

    fn start(&mut self) -> Res {
        if self.is_cash() {
            return self.start_cash();
        }
        self.chairs.retain(Chair::here);
        let least = self.setup.least();
        if self.chairs.len() < least {
            return Err(match least {
                2 => "il faut être au moins deux pour jouer".into(),
                n => format!("il faut être au moins {n} pour jouer"),
            });
        }
        if self.stake() > 0 && self.chairs.iter().any(|c| !c.paid) {
            return Err("tout le monde n'a pas encore déposé sa mise".into());
        }
        for c in &mut self.chairs {
            (c.score, c.missed) = (0, 0);
            (c.entries, c.asked) = (1, None);
        }
        match &self.setup {
            Setup::Draw(d) => {
                self.play = Play::Draw(Box::new(Sketch::new(d.clone())));
                self.next_artist();
            }
            Setup::Poker(p) => {
                let level = Duration::from_secs(u64::from(p.level) * 60);
                let mut table = Holdem::new(self.chairs.len(), CHIPS);
                let next = table.deal(0);
                self.play = Play::Poker(Box::new(Poker {
                    revealed: None,
                    last_call: false,
                    booked: false,
                    table,
                    next,
                    level: 0,
                    level_ends: Instant::now() + level,
                }));
                self.pace();
            }
            Setup::Refuge(r) => {
                let night = Refuge::new(r.clone(), self.chairs.len(), Instant::now());
                self.until = night.until;
                self.play = Play::Refuge(Box::new(night));
                let robots = self.chairs.iter().enumerate().filter(|(_, c)| c.robot);
                self.lodgers = robots.map(|(i, _)| (i, Lodger::default())).collect();
            }
            Setup::Wolves(w) => {
                let village = Wolves::new(w.clone(), self.chairs.len(), Instant::now());
                self.until = village.until;
                self.play = Play::Wolves(Box::new(village));
                let robots = self.chairs.iter().enumerate().filter(|(_, c)| c.robot);
                self.neighbors = robots.map(|(i, _)| (i, Neighbor::default())).collect();
            }
        }
        Ok(())
    }

    fn start_cash(&mut self) -> Res {
        let ready = |c: &&Chair| c.here() && c.stack > 0;
        if self.chairs.iter().filter(ready).count() < 2 {
            return Err("il faut au moins deux joueurs avec des jetons".into());
        }
        let stacks: Vec<u32> = (self.chairs.iter_mut())
            .map(|c| std::mem::take(&mut c.stack))
            .collect();
        for c in &mut self.chairs {
            c.missed = 0;
        }
        let mut table = Holdem::cash(&stacks, self.house.blinds());
        // La table a pu s'arrêter faute de joueurs : les coups continuent de se suivre.
        table.number = self.hand;
        let next = table.deal(0);
        self.rolling = true;
        self.play = Play::Poker(Box::new(Poker {
            revealed: None,
            last_call: false,
            booked: false,
            table,
            next,
            level: 0,
            level_ends: Instant::now(),
        }));
        self.pace();
        Ok(())
    }

    // -- Mode test ---------------------------------------------------------

    fn tested(&self) -> bool {
        self.chairs.iter().any(|c| c.robot)
    }

    /// Le gérant règle son mode test.
    fn test(&mut self, seat: Option<usize>, what: Test) -> Res {
        match what {
            Test::Robots(n) => {
                if !self.waiting() {
                    return Err(STARTED.into());
                }
                if !self.setup.robots() {
                    return Err("les robots ne savent pas jouer à ce jeu".into());
                }
                if self.stake() > 0 && n > 0 {
                    return Err("les robots ne misent pas de Sparks".into());
                }
                let people = self.chairs.iter().filter(|c| !c.robot).count();
                let room = self.setup.seats().saturating_sub(people);
                let n = usize::from(n).min(room).min(robots::NAMES.len());
                self.chairs.retain(|c| !c.robot);
                for name in &robots::NAMES[..n] {
                    let mut chair =
                        Chair::new(format!("{ROBOT}{name}"), format!("🤖 {name}"), None);
                    chair.robot = true;
                    self.chairs.push(chair);
                }
            }
            Test::Freeze(on) => {
                for c in &mut self.chairs {
                    c.idle = on && c.robot;
                }
            }
            // Rien ne se force dans une partie entre personnes.
            Test::Refuge(_) | Test::Wolves(_) if !self.tested() => {
                return Err("le mode test demande au moins un robot".into());
            }
            Test::Refuge(what) => {
                let robots: Vec<bool> = self.chairs.iter().map(|c| c.robot).collect();
                let now = self.now();
                let Play::Refuge(r) = &mut self.play else {
                    return Ok(());
                };
                r.test(seat.ok_or("tu ne joues pas")?, what, &robots, now);
                self.until = r.until;
            }
            Test::Wolves(what) => {
                let now = self.now();
                let Play::Wolves(w) = &mut self.play else {
                    return Ok(());
                };
                w.test(seat.ok_or("tu ne joues pas")?, what, now);
                self.until = w.until;
            }
        }
        Ok(())
    }

    /// Chaque robot joue un instant. Vrai si la table a changé.
    fn play_robots(&mut self, now: Instant) -> bool {
        if self.rest.is_some() {
            return false;
        }
        let mut changed = false;
        match &mut self.play {
            Play::Refuge(r) => {
                for (i, robot) in &mut self.lodgers {
                    if self.chairs[*i].here() && !r.over() {
                        changed |= robot.play(r, *i, now);
                    }
                }
                self.until = r.until;
            }
            Play::Wolves(w) => {
                let seats = self.chairs.len();
                for (i, robot) in &mut self.neighbors {
                    if self.chairs[*i].here() && !w.over() {
                        changed |= robot.play(w, *i, seats, now);
                    }
                }
                self.until = w.until;
            }
            Play::Waiting | Play::Draw(_) | Play::Poker(_) | Play::Over(_) => {}
        }
        changed
    }

    // -- Pause -------------------------------------------------------------

    /// Quelqu'un demande une pause, ou la reprise. Le gérant décide seul ; pour un
    /// autre joueur, on vote.
    fn ask_pause(&mut self, pause: bool, me: &Client) -> Res {
        let identity = &me.info.identity;
        if !self.running() {
            return Err("il n'y a rien à mettre en pause".into());
        }
        if pause == self.rest.is_some() {
            return Ok(());
        }
        if self.host == *identity {
            self.set_pause(pause, me.info.nickname.clone(), false);
            return Ok(());
        }
        self.playing(identity).ok_or("tu ne joues pas")?;
        if self.vote.is_some() {
            return Err("un vote est déjà en cours".into());
        }
        if (self.refused.get(identity)).is_some_and(|at| at.elapsed() < REFUSED) {
            return Err("ta proposition vient d'être refusée : attends une minute".into());
        }
        self.vote = Some(Vote {
            pause,
            identity: identity.clone(),
            by: me.info.nickname.clone(),
            voices: BTreeMap::from([(identity.clone(), true)]),
            end: Instant::now() + Duration::from_secs(BALLOT),
        });
        self.count_vote();
        Ok(())
    }

    fn set_pause(&mut self, pause: bool, by: String, voted: bool) {
        self.vote = None;
        if pause {
            let at = Instant::now();
            self.rest = Some(Rest { by, voted, at });
        } else {
            self.resume();
        }
    }

    /// Le temps repart d'où il s'était arrêté.
    fn resume(&mut self) {
        let Some(rest) = self.rest.take() else {
            return;
        };
        let time = rest.at.elapsed();
        if let Some((end, _)) = &mut self.until {
            *end += time;
        }
        for c in &mut self.chairs {
            if let Some(at) = &mut c.asked {
                *at += time;
            }
            // Sa place lui a été gardée : elle l'est encore un moment.
            if c.since.is_some() {
                c.since = Some(Instant::now());
            }
        }
        match &mut self.play {
            Play::Poker(p) => {
                p.level_ends += time;
                // Personne ne se remet dans son tour en une seconde : il repart du début.
                if p.next == Next::Turn {
                    self.pace();
                }
            }
            Play::Refuge(r) => r.shift(time),
            Play::Wolves(w) => w.shift(time),
            _ => {}
        }
        self.check_sketch();
    }

    /// Les voix pour, contre, et les joueurs présents.
    fn voices(&self, vote: &Vote) -> (usize, usize, usize) {
        let here = || self.chairs.iter().filter(|c| c.person());
        let of = |yes| here().filter(move |c| vote.voices.get(&c.identity) == Some(&yes));
        (of(true).count(), of(false).count(), here().count())
    }

    /// Le vote est-il joué ? Il passe avec plus de la moitié des joueurs présents.
    /// Vrai s'il vient de finir.
    fn count_vote(&mut self) -> bool {
        let Some(vote) = &self.vote else {
            return false;
        };
        let (yes, no, all) = self.voices(vote);
        let passed = yes * 2 > all;
        if !passed && no * 2 < all && Instant::now() < vote.end {
            return false;
        }
        if let Some(vote) = self.vote.take() {
            if passed {
                self.set_pause(vote.pause, vote.by, true);
            } else {
                self.refused.insert(vote.identity, Instant::now());
            }
        }
        true
    }

    /// Une partie finie n'est plus en pause, et ses gagnants sont connus.
    fn wrap_up(&mut self) {
        if !self.running() {
            (self.rest, self.vote) = (None, None);
        }
        self.crown();
    }

    fn recess(&self, identity: &str) -> Recess {
        let millis = |d: Duration| d.as_millis().min(u128::from(u32::MAX)) as u32;
        Recess {
            paused: self.rest.as_ref().map(|r| Paused {
                by: r.by.clone(),
                voted: r.voted,
                since: millis(r.at.elapsed()),
            }),
            ballot: self.vote.as_ref().map(|v| {
                let (yes, no, all) = self.voices(v);
                Ballot {
                    pause: v.pause,
                    by: v.by.clone(),
                    yes: yes as u8,
                    no: no as u8,
                    voters: all as u8,
                    mine: v.voices.get(identity).copied(),
                    left: millis(v.end.saturating_duration_since(Instant::now())),
                }
            }),
        }
    }

    // -- Dessin ------------------------------------------------------------

    fn next_artist(&mut self) {
        let here = self.here();
        let enough = here.iter().filter(|h| **h).count() >= 2;
        let Play::Draw(s) = &mut self.play else {
            return;
        };
        self.hints = 0;
        if enough && s.next_artist(&here) {
            self.wait(Duration::from_secs(sketch::CHOOSE.into()));
            return;
        }
        let staked = self.wager.stake > 0;
        let stay = self.chairs.iter().filter(|c| !c.left).count();
        if staked && !enough && stay >= 2 {
            // Personne ne perd sa mise pour une connexion coupée un instant : sa place
            // lui est gardée, et on l'attend.
            s.phase = DrawPhase::Reveal;
            s.choices.clear();
            self.wait(RETURN);
            return;
        }
        let mut order: Vec<usize> = (0..self.chairs.len()).collect();
        // Qui est parti a perdu sa mise, même avec le plus de points.
        order.sort_by_key(|i| {
            let c = &self.chairs[*i];
            (staked && c.left, std::cmp::Reverse(c.score))
        });
        if staked {
            let best = self.chairs[order[0]].score;
            let mut won = order.clone();
            won.retain(|i| !self.chairs[*i].left && self.chairs[*i].score == best);
            won.sort_unstable();
            self.wager.winners = Some(self.names(&won));
        }
        self.play = Play::Over(order.iter().map(|i| *i as u8).collect());
        self.until = None;
    }

    fn picked(&mut self) {
        if let Setup::Draw(d) = &self.setup {
            self.wait(Duration::from_secs(d.seconds.into()));
        }
    }

    fn reveal(&mut self) {
        let here = self.here();
        if let Play::Draw(s) = &mut self.play {
            s.reveal(&here);
            for (i, n) in &s.gains {
                self.chairs[*i].score += n;
            }
        }
        self.wait(Duration::from_secs(sketch::REVEAL.into()));
    }

    /// Le dessinateur est parti, ou tous ceux qui restent ont trouvé.
    fn check_sketch(&mut self) {
        let here = self.here();
        let Play::Draw(s) = &self.play else { return };
        if self.wager.stake > 0 && self.chairs.iter().filter(|c| !c.left).count() < 2 {
            // Il ne reste personne contre qui jouer : le pot est gagné.
            self.next_artist();
            return;
        }
        match s.phase {
            DrawPhase::Choosing if !here[s.artist] => self.next_artist(),
            DrawPhase::Drawing if !here[s.artist] || s.all_found(&here) => self.reveal(),
            _ => {}
        }
    }

    // -- Poker -------------------------------------------------------------

    /// Combien de temps attendre la suite du coup.
    fn pace(&mut self) {
        self.book();
        let Play::Poker(p) = &self.play else { return };
        let Setup::Poker(PokerSetup { seconds, .. }) = self.setup else {
            return;
        };
        let time = match (p.next, p.table.turn) {
            (Next::Turn, Some(i)) => {
                let c = &self.chairs[i];
                if c.here() && c.missed < 2 {
                    Duration::from_secs(seconds.into())
                } else {
                    HURRY
                }
            }
            (Next::Over, _) if p.table.shown => SHOWDOWN,
            (Next::Over, _) => HAND_WON,
            _ if p.table.shown => RUNOUT,
            _ => PACE,
        };
        self.wait(time);
    }

    /// Le temps est passé : la carte suivante, le coup suivant, ou un tour sauté.
    fn step_poker(&mut self) {
        let level = match &self.setup {
            Setup::Poker(p) => Duration::from_secs(u64::from(p.level) * 60),
            Setup::Draw(_) | Setup::Refuge(_) | Setup::Wolves(_) => return,
        };
        let Play::Poker(p) = &mut self.play else {
            return;
        };
        match (p.next, p.table.turn) {
            (Next::Turn, Some(i)) => {
                let c = &mut self.chairs[i];
                c.missed = c.missed.saturating_add(1);
                let play = match p.table.options(i).0 {
                    0 => Move::Check,
                    _ => Move::Fold,
                };
                p.next = p.table.play(play).unwrap_or(p.next);
            }
            (Next::Over, _) if self.house.is_cash() => {
                self.next_cash_hand();
                return;
            }
            (Next::Over, _) => {
                if p.table.alive() <= 1 {
                    self.last_call();
                    return;
                }
                (p.revealed, p.last_call) = (None, false);
                if Instant::now() >= p.level_ends {
                    p.level += 1;
                    p.level_ends = Instant::now() + level;
                }
                p.next = p.table.deal(p.level);
            }
            _ => p.next = p.table.street(),
        }
        self.pace();
    }

    /// Il ne reste qu'un joueur. S'il est encore temps de se recaver, on attend un
    /// peu les autres.
    fn last_call(&mut self) {
        let open = (0..self.chairs.len()).any(|i| self.rebuy(i) == Rebuy::Open);
        let paying = |c: &Chair| c.here() && c.asked.is_some_and(|a| a.elapsed() < PAYING);
        let paying = self.chairs.iter().any(paying);
        let Play::Poker(p) = &mut self.play else {
            return;
        };
        if open && !p.last_call {
            p.last_call = true;
            self.wait(LAST_CALL);
        } else if paying {
            p.last_call = true;
            self.wait(Duration::from_secs(5));
        } else {
            self.finish_poker();
        }
    }

    /// Cette personne peut-elle se recaver ?
    fn rebuy(&self, i: usize) -> Rebuy {
        let Play::Poker(p) = &self.play else {
            return Rebuy::No;
        };
        let (c, h) = (&self.chairs[i], &p.table.players[i]);
        let out = h.status == Status::Out && h.coming == 0 && !h.gone;
        if self.is_cash() || !c.here() || !out {
            Rebuy::No
        } else if (c.asked).is_some_and(|a| self.now().saturating_duration_since(a) < PAYING) {
            Rebuy::Asked
        } else if p.level < self.house.rebuy.into() {
            Rebuy::Open
        } else {
            Rebuy::No
        }
    }

    /// Un tournoi où l'on peut encore se recaver accueille aussi qui n'y joue pas.
    /// Rend la place d'un joueur parti à reprendre, ou rien pour une nouvelle.
    fn entry(&self, identity: &str) -> Result<Option<usize>, &'static str> {
        let Play::Poker(p) = &self.play else {
            return Err(STARTED);
        };
        if self.is_cash() || p.level >= self.house.rebuy.into() {
            return Err(STARTED);
        }
        let free = self.setup.stake() == 0;
        // Une place dont la mise est dans le pot reste à qui l'a déposée.
        let empty = |i: usize| {
            let c = &self.chairs[i];
            let out = p.table.players[i].status == Status::Out;
            c.left && out && (free || c.entries == 0)
        };
        if let Some(i) = self.seat_of(identity) {
            return match p.table.players[i].status {
                _ if empty(i) => Ok(Some(i)),
                Status::Out => Err("tu as quitté cette partie"),
                _ => Err("attends la fin du coup"),
            };
        }
        if self.chairs.len() < self.setup.seats() {
            return Ok(None);
        }
        let old = (0..self.chairs.len()).find(|i| empty(*i));
        old.map(Some).ok_or("la table est pleine")
    }

    /// Quelqu'un entre dans un tournoi en cours. Avec une mise, sa place l'attend le
    /// temps qu'il la dépose.
    fn enter(&mut self, c: &Client) -> Res {
        let old = self.entry(&c.info.identity)?;
        let i = old.unwrap_or(self.chairs.len());
        if old.is_some() {
            let info = &c.info;
            self.chairs[i] =
                Chair::new(info.identity.clone(), info.nickname.clone(), Some(info.id));
            if let Play::Poker(p) = &mut self.play {
                p.table.reseat(i);
            }
        } else {
            self.sit(c);
        }
        if self.setup.stake() == 0 {
            self.rebought(i);
        } else {
            self.chairs[i].asked = Some(Instant::now());
        }
        Ok(())
    }

    /// Les jetons d'une recave ou d'une arrivée entrent en jeu au prochain coup.
    fn rebought(&mut self, i: usize) {
        let c = &mut self.chairs[i];
        (c.entries, c.asked, c.missed) = (c.entries.saturating_add(1), None, 0);
        if let Play::Poker(p) = &mut self.play {
            p.table.players[i].coming = CHIPS;
            if std::mem::take(&mut p.last_call) {
                self.wait(PACE);
            }
        }
    }

    // -- Cashgame ----------------------------------------------------------

    /// Un coup est fini : chacun voit les mêmes comptes, et ceux qui voulaient
    /// partir s'en vont.
    fn book(&mut self) {
        let cash = self.is_cash();
        let Play::Poker(p) = &mut self.play else {
            return;
        };
        if !cash || p.next != Next::Over || std::mem::replace(&mut p.booked, true) {
            return;
        }
        self.hand += 1;
        for (c, h) in self.chairs.iter_mut().zip(&p.table.players) {
            if h.gain != 0 {
                self.books.entry(c.identity.clone()).or_default().net += h.gain;
            }
            c.left |= c.leaving;
        }
    }

    /// Entre deux coups : les places quittées se libèrent, puis on redistribue s'il
    /// reste assez de monde.
    fn next_cash_hand(&mut self) {
        let Play::Poker(p) = &mut self.play else {
            return;
        };
        for i in (0..self.chairs.len()).rev() {
            if self.chairs[i].left {
                self.chairs.remove(i);
                p.table.unseat(i);
            }
        }
        if self.closing || p.table.alive() < 2 {
            for (c, h) in self.chairs.iter_mut().zip(&p.table.players) {
                c.stack = h.chips + h.coming;
            }
            self.closed = self.closing;
            self.play = Play::Waiting;
            self.until = None;
            return;
        }
        (p.revealed, p.booked) = (None, false);
        p.next = p.table.deal(0);
        self.pace();
    }

    /// Ce que quelqu'un apporte entre en jeu au prochain coup.
    fn bring(&mut self, i: usize, total: u32) -> Res {
        let c = &mut self.chairs[i];
        let account = self.books.entry(c.identity.clone()).or_default();
        let more = total.saturating_sub(account.brought);
        if more == 0 || more > self.house.caves().1 || c.leaving {
            return Err("cette mise n'est pas valable".into());
        }
        account.brought = total;
        c.missed = 0;
        if let Play::Poker(p) = &mut self.play {
            p.table.players[i].coming += more;
        } else {
            c.stack += more;
            if self.rolling {
                // Pas encore assez de monde : on attend le prochain.
                let _ = self.start_cash();
            }
        }
        Ok(())
    }

    /// Quelqu'un repart avec ses jetons, tout de suite ou à la fin du coup.
    fn leave_cash(&mut self, i: usize) {
        let Play::Poker(p) = &mut self.play else {
            self.chairs.remove(i);
            return;
        };
        let idle = p.table.over || p.table.players[i].status == Status::Out;
        self.chairs[i].leaving = true;
        self.chairs[i].left |= idle;
        let (turn, was) = (p.table.turn, p.next);
        p.next = p.table.leave(i);
        if p.next != was || p.table.turn != turn {
            self.pace();
        }
    }

    fn finish_poker(&mut self) {
        let Play::Poker(p) = &self.play else { return };
        let mut order: Vec<u8> = p.table.ranking.iter().map(|i| *i as u8).collect();
        let last = (p.table.players.iter()).position(|p| p.status != Status::Out);
        order.extend(last.map(|i| i as u8));
        order.reverse();
        self.play = Play::Over(order);
        self.until = None;
    }

    // -- Les personnes -----------------------------------------------------

    /// Quelqu'un quitte la partie pour de bon.
    fn leave(&mut self, i: usize) {
        if self.is_cash() {
            self.leave_cash(i);
            self.pass_on();
            return;
        }
        self.chairs[i].left = true;
        let now = self.now();
        if self.waiting() {
            self.chairs.remove(i);
        } else if let Play::Poker(p) = &mut self.play {
            let turn = p.table.turn;
            let was = p.next;
            p.next = p.table.leave(i);
            if p.next == Next::Over && p.table.alive() <= 1 && was == Next::Over {
                self.finish_poker();
            } else if p.next != was || p.table.turn != turn {
                self.pace();
            }
        } else if let Play::Refuge(r) = &mut self.play {
            r.leave(i);
            self.until = r.until;
        } else if let Play::Wolves(w) = &mut self.play {
            w.leave(i, now);
            self.until = w.until;
        }
        self.check_sketch();
        self.pass_on();
    }

    /// Un gérant parti laisse la partie à quelqu'un qui est là.
    fn pass_on(&mut self) {
        let host = self.chairs.iter().find(|c| c.identity == self.host);
        let gone = host.is_none_or(|c| {
            let long = |s: Instant| s.elapsed() > Duration::from_secs(20);
            c.left || c.client.is_none() && c.since.is_none_or(long)
        });
        if gone && let Some(next) = self.chairs.iter().find(|c| c.person()) {
            self.host = next.identity.clone();
        }
    }

    /// Plus personne n'y joue.
    fn deserted(&self) -> bool {
        if self.closed {
            return true;
        }
        let gone = |c: &Chair| c.left || c.robot || c.since.is_some_and(|s| s.elapsed() > GRACE);
        self.chairs.iter().all(gone) || !self.running() && self.touched.elapsed() > FORGOTTEN
    }

    /// Ce que cette personne voit de la table.
    fn view(&self, channel: ChannelId, identity: &str) -> Table {
        let me = self.playing(identity);
        let mut setup = self.setup.clone();
        let mut custom = 0;
        if let Setup::Draw(d) = &mut setup {
            custom = d.words.len() as u16;
            if identity != self.host {
                d.words.clear();
            }
        }
        let millis = |d: Duration| d.as_millis().min(u128::from(u32::MAX)) as u32;
        let now = self.now();
        let left = |end: Instant| millis(end.saturating_duration_since(now));
        let stage = match &self.play {
            Play::Waiting => Stage::Waiting,
            Play::Over(order) => Stage::Over(order.clone()),
            Play::Refuge(r) => Stage::Refuge(Box::new(r.view(me, now))),
            Play::Wolves(w) => Stage::Wolves(Box::new(w.view(me))),
            Play::Draw(s) => {
                let knows = s.phase == DrawPhase::Reveal
                    || me.is_some_and(|m| m == s.artist || s.found.contains(&m));
                let drawing = me == Some(s.artist);
                Stage::Draw(DrawView {
                    phase: s.phase,
                    round: s.round,
                    artist: s.artist as u8,
                    word: if knows {
                        s.word.clone()
                    } else {
                        s.masked(self.spent())
                    },
                    choices: if drawing { s.choices.clone() } else { vec![] },
                    found: s.found.iter().map(|i| *i as u8).collect(),
                    gains: if s.phase == DrawPhase::Reveal {
                        s.gains.iter().map(|(i, n)| (*i as u8, *n)).collect()
                    } else {
                        vec![]
                    },
                })
            }
            Play::Poker(p) => {
                let t = &p.table;
                let hand = |(i, h): (usize, &crate::games::holdem::Player)| {
                    // Éliminé à ce coup : ses cartes étaient sur la table.
                    let open = match h.status {
                        Status::Playing | Status::AllIn => true,
                        Status::Out => !h.gone,
                        Status::Folded => h.won > 0,
                    };
                    let seen = me == Some(i) || t.shown && open || p.revealed == Some(i);
                    Hand {
                        chips: h.chips,
                        bet: h.bet,
                        status: h.status,
                        cards: if seen {
                            h.cards.clone()
                        } else {
                            vec![HIDDEN; h.cards.len()]
                        },
                        last: h.last,
                        won: h.won,
                        rank: t.rank(i).filter(|_| seen),
                        away: !self.chairs[i].here() || self.chairs[i].missed >= 2,
                    }
                };
                let mine = me.filter(|m| t.turn == Some(*m));
                let (call, raise) = mine.map_or((0, (0, 0)), |m| t.options(m));
                Stage::Poker(PokerView {
                    number: t.number,
                    button: t.button as u8,
                    blinds: t.blinds,
                    raise_in: left(p.level_ends),
                    board: t.board.clone(),
                    pot: t.pot(),
                    hands: t.players.iter().enumerate().map(hand).collect(),
                    turn: t.turn.map(|i| i as u8),
                    call,
                    raise,
                    over: t.over,
                    best: t.best.clone(),
                })
            }
        };
        // Le temps d'un rôle appelé la nuit ne regarde que lui.
        let until = self.until.filter(|_| match &self.play {
            Play::Wolves(w) => w.clock(me),
            _ => true,
        });
        Table {
            id: self.id.clone(),
            channel,
            setup,
            custom,
            host: self.host.clone(),
            seats: (self.chairs.iter().enumerate())
                .map(|(i, c)| Seat {
                    identity: c.identity.clone(),
                    name: c.name.clone(),
                    here: c.here(),
                    paid: c.paid || self.is_cash() && self.stack(i) > 0,
                    score: c.score,
                })
                .collect(),
            me: me.map(|i| i as u8),
            stage,
            left: until.map_or(0, |(end, _)| left(end)),
            total: until.map_or(0, |(_, total)| millis(total)),
        }
    }

    /// Les jetons de cette place dans un cashgame, en jeu ou à venir.
    fn stack(&self, i: usize) -> u32 {
        match &self.play {
            Play::Poker(p) => p.table.players[i].chips + p.table.players[i].coming,
            _ => self.chairs[i].stack,
        }
    }

    /// Cette place a perdu au poker, comme `Table::lost`.
    fn lost(&self, i: usize) -> bool {
        match &self.play {
            Play::Poker(p) => {
                let h = &p.table.players[i];
                let arrives = !self.is_cash() && self.chairs[i].entries == 0;
                h.status == Status::Out && h.coming == 0 && !arrives
            }
            Play::Over(order) => {
                let first = order.first().map(|i| usize::from(*i));
                self.setup.kind() == Kind::Poker && first != Some(i)
            }
            _ => false,
        }
    }

    /// A gagné sans que ses cartes se montrent.
    fn may_show(&self, i: usize) -> bool {
        let Play::Poker(p) = &self.play else {
            return false;
        };
        let t = &p.table;
        let h = &t.players[i];
        t.over && !t.shown && p.revealed.is_none() && h.won > 0 && !h.cards.is_empty()
    }

    /// Le reste d'une table de poker, pour cette personne.
    fn felt(&self, identity: &str) -> Felt {
        let me = self.seat_of(identity).filter(|i| !self.chairs[*i].left);
        let cash = self.is_cash();
        let level = match &self.play {
            Play::Poker(p) => p.level.min(usize::from(u8::MAX)) as u8,
            _ => 0,
        };
        let coming = |i: usize| match &self.play {
            Play::Poker(p) => p.table.players[i].coming,
            _ => self.chairs[i].stack,
        };
        let nets = self.books.iter().filter(|(_, a)| a.net != 0);
        Felt {
            house: self.house,
            level,
            entries: self.chairs.iter().map(|c| c.entries).collect(),
            rebuy: match me {
                Some(i) => self.rebuy(i),
                None if self.entry(identity).is_ok() => Rebuy::Open,
                None => Rebuy::No,
            },
            last_call: matches!(&self.play, Play::Poker(p) if p.last_call),
            may_show: me.is_some_and(|i| self.may_show(i)),
            coming: (0..self.chairs.len()).map(coming).collect(),
            leaving: me.is_some_and(|i| self.chairs[i].leaving),
            brought: self.books.get(identity).map_or(0, |a| a.brought),
            hand: if cash { self.hand } else { 0 },
            nets: nets.map(|(id, a)| (id.clone(), a.net)).collect(),
        }
    }
}

/// La première version qui sait lire ce jeu.
fn since(kind: Kind) -> u32 {
    match kind {
        Kind::Draw | Kind::Poker => V30,
        Kind::Refuge => V35,
        Kind::Wolves => V43,
    }
}

const NO_GAME: &str = "il n'y a pas de partie dans ce canal";
const NOT_HOST: &str = "seul celui qui gère la partie peut faire ça";
const STARTED: &str = "la partie a déjà commencé";
const PAUSED: &str = "la partie est en pause";
const OUTDATED: &str = "mets Zogmate à jour pour jouer un tournoi à plusieurs gagnants";
const BEHIND: &str =
    "un joueur assis doit d'abord mettre Zogmate à jour pour jouer à plusieurs gagnants";
const OLD_WAGER: &str = "mets Zogmate à jour pour jouer avec une mise";
const BEHIND_WAGER: &str =
    "un joueur assis doit d'abord mettre Zogmate à jour pour jouer avec une mise";
const TO_THE_END: &str = "un tournoi avec mise se joue jusqu'au bout";
/// À qui voudrait écarter son adversaire, ou supprimer le canal où il joue.
pub(super) const RIVALS: &str =
    "tu joues des Sparks contre cette personne : attends la fin de la partie";
pub(super) const IN_PLAY: &str = "tu joues des Sparks dans ce canal : attends la fin de la partie";
const AWAY: &str = "tu regardes la partie d'un autre canal : arrête d'abord de la regarder";

impl Server {
    /// Ces deux personnes jouent des Sparks l'une contre l'autre : aucune ne se sert
    /// de son rôle pour écarter l'autre, qui y perdrait son coup ou sa mise.
    pub(super) fn rivals(st: &Inner, one: &str, other: &str) -> bool {
        let both = |g: &Game| g.playing(one).is_some() && g.playing(other).is_some();
        one != other && st.games.values().any(|g| g.at_stake() && both(g))
    }

    /// Cette personne joue des Sparks dans ce canal.
    pub(super) fn gambles_in(st: &Inner, identity: &str, channel: ChannelId) -> bool {
        let g = st.games.get(&channel);
        g.is_some_and(|g| g.at_stake() && g.playing(identity).is_some())
    }

    /// Quelqu'un agit dans la partie qu'il a sous les yeux.
    pub fn game(&self, id: ClientId, act: Act) -> Res {
        let mut st = self.lock();
        let st = &mut *st;
        let c = st.clients.get(&id).ok_or("client inconnu")?;
        // Sa table est celle d'ailleurs : il peut s'y asseoir parmi les spectateurs, et
        // rien de ce qu'il y touche ne vise son canal.
        if c.watching.is_some() && !matches!(act, Act::Watch(_)) {
            return Err(AWAY.into());
        }
        let channel = c.table_channel();
        let me = c.info.identity.clone();
        if let Act::Open(mut setup) = act {
            let ch = st.channels.get(&channel).ok_or("canal inconnu")?;
            if ch.afk {
                return Err("on ne joue pas dans le canal des inactifs".into());
            }
            if st.games.get(&channel).is_some_and(|g| !g.deserted()) {
                return Err("une partie est déjà ouverte dans ce canal".into());
            }
            setup.sanitize();
            st.games.insert(channel, Game::new(setup, c));
            Self::send_stands(st, channel);
            Self::send_table(st, channel);
            Self::send_games(st);
            return Ok(());
        }
        let manages = (st.channels.get(&channel)).is_some_and(|ch: &Channel| ch.managed_by(c));
        let drills = matches!(&act, Act::Test(what) if !matches!(what, Test::Robots(_)));
        let refused = drills && !st.store.proof(&me).is_some_and(unlocks_all);
        let g = st.games.get_mut(&channel).ok_or(NO_GAME)?;
        let seat = g.playing(&me);
        let host = g.host == me;
        let clients = &st.clients;
        // Ce qui empêche les joueurs assis de suivre cette mise.
        let outdated = |g: &Game| {
            let (least, [_, why]) = g.needs()?;
            let mut ids = g.chairs.iter().filter_map(|c| c.client);
            ids.any(|id| clients.get(&id).is_some_and(|c| c.protocol < least))
                .then_some(why)
        };
        // Et ce qui m'en empêche, moi.
        let behind = |g: &Game| {
            let (least, [why, _]) = g.needs()?;
            (c.protocol < least).then_some(why)
        };
        if let Act::Watch(on) = act {
            if on && seat.is_some() {
                return Err("tu joues déjà".into());
            }
            if g.watch(id, on) {
                Self::send_stands(st, channel);
            }
            return Ok(());
        }
        g.touched = Instant::now();
        if g.rest.is_some() {
            // Un trait parti juste avant la pause reste sur la feuille, et une mise
            // déposée compte toujours.
            match act {
                Act::Refuge(RefugeAct::Walk { .. }) => return Ok(()),
                Act::Rebuy
                | Act::Show
                | Act::Pick(_)
                | Act::Guess(_)
                | Act::Play(_)
                | Act::Refuge(_)
                | Act::Wolves(_)
                | Act::Test(_) => return Err(PAUSED.into()),
                _ => {}
            }
        }
        match act {
            Act::Open(_) | Act::Watch(_) => {}
            Act::Pause(on) => g.ask_pause(on, c)?,
            Act::Ballot(yes) => {
                seat.ok_or("tu ne joues pas")?;
                // Une voix arrivée après la fin du vote n'est pas une faute.
                let Some(vote) = &mut g.vote else {
                    return Ok(());
                };
                vote.voices.entry(me.clone()).or_insert(yes);
                g.count_vote();
            }
            Act::Join => {
                if seat.is_some() {
                    return Ok(());
                }
                if let Some(why) = behind(g) {
                    return Err(why.into());
                }
                let cash = g.is_cash();
                let enters = !cash && matches!(g.play, Play::Poker(_));
                if !cash
                    && !enters
                    && (g.stake() > 0 && !g.waiting()
                        || matches!(g.play, Play::Refuge(_) | Play::Wolves(_)))
                {
                    return Err(STARTED.into());
                }
                // Sa version ne saurait ni apporter ni reprendre ses Sparks.
                if cash && c.protocol < V34 {
                    return Err("mets Zogmate à jour pour jouer en cashgame".into());
                }
                if cash && g.closing {
                    return Err("la partie se ferme".into());
                }
                if enters && g.rest.is_some() {
                    return Err(PAUSED.into());
                }
                // Il revient : il retrouve sa place et ses points.
                if enters {
                    g.enter(c)?;
                } else if cash && g.seat_of(&me).is_some() {
                    return Err("attends la fin du coup".into());
                } else if let Some(i) = g.seat_of(&me) {
                    let chair = &mut g.chairs[i];
                    (chair.left, chair.client, chair.since) = (false, Some(id), None);
                } else if g.chairs.len() >= g.setup.seats() {
                    // Une personne passe avant un robot.
                    let robot = g.chairs.iter().rposition(|c| c.robot);
                    let Some(robot) = robot.filter(|_| g.waiting()) else {
                        return Err("la table est pleine".into());
                    };
                    g.chairs.remove(robot);
                    g.sit(c);
                } else if matches!(g.play, Play::Over(_)) {
                    return Err("attends la prochaine partie".into());
                } else {
                    g.sit(c);
                }
                // Il quitte les spectateurs pour jouer.
                if g.watch(id, false) {
                    Self::send_stands(st, channel);
                }
            }
            Act::Leave => g.leave(seat.ok_or("tu ne joues pas")?),
            Act::Remove(who) => {
                if !host {
                    return Err(NOT_HOST.into());
                }
                let i = g.seat_of(&who).ok_or("cette personne ne joue pas")?;
                // Elle y perdrait sa mise, au profit de qui l'enlève.
                if g.at_stake() {
                    return Err("on n'enlève personne d'une partie avec mise".into());
                }
                if !g.chairs[i].left {
                    g.leave(i);
                }
            }
            Act::Setup(mut setup) => {
                if !host {
                    return Err(NOT_HOST.into());
                }
                if !g.waiting() {
                    return Err(STARTED.into());
                }
                setup.sanitize();
                if g.is_cash() && setup.stake() > 0 {
                    return Err("un cashgame n'a pas de mise de départ".into());
                }
                if g.chairs.len() > setup.seats() {
                    return Err("il y a trop de joueurs pour ce jeu".into());
                }
                // Chacun a misé pour ce jeu, et ce montant.
                let same = setup.kind() == g.setup.kind() && setup.stake() == g.setup.stake();
                let before = std::mem::replace(&mut g.setup, setup);
                if let Some(why) = outdated(g) {
                    g.setup = before;
                    return Err(why.into());
                }
                if g.staked() && !same {
                    g.unstake();
                }
                // Le poker a sa propre mise.
                if matches!(g.setup, Setup::Poker(_)) {
                    g.wager = Wager::default();
                }
                if !g.setup.robots() {
                    g.chairs.retain(|c| !c.robot);
                }
            }
            Act::Test(_) if !host => return Err(NOT_HOST.into()),
            Act::Test(_) if refused => {
                return Err("les outils de test sont réservés à l'équipe de Zogmate".into());
            }
            Act::Test(what) => g.test(seat, what)?,
            Act::House(mut house) => {
                if !host {
                    return Err(NOT_HOST.into());
                }
                if !matches!(g.setup, Setup::Poker(_)) {
                    return Err(NO_GAME.into());
                }
                if !g.waiting() {
                    return Err(STARTED.into());
                }
                house.sanitize();
                // Permettre ou non la recave ne change pas ce que chacun a misé.
                if g.staked() && house.cash != g.house.cash {
                    g.unstake();
                }
                if let Setup::Poker(p) = &mut g.setup
                    && house.is_cash()
                {
                    p.stake = 0;
                }
                g.house = house;
            }
            Act::Room(_) if !host => return Err(NOT_HOST.into()),
            Act::Room(_) if !g.waiting() => return Err(STARTED.into()),
            Act::Room(room) if room >= ROOMS || !matches!(g.setup, Setup::Poker(_)) => {
                return Err(NO_GAME.into());
            }
            Act::Room(room) => g.room = room,
            Act::Winners(_) if !host => return Err(NOT_HOST.into()),
            Act::Winners(_) if !g.waiting() => return Err(STARTED.into()),
            Act::Winners(_) if !matches!(g.setup, Setup::Poker(_)) || g.is_cash() => {
                return Err(NO_GAME.into());
            }
            Act::Winners(places) => {
                let places = places.clamp(1, PRIZES.len() as u8);
                let before = std::mem::replace(&mut g.places, places);
                if let Some(why) = outdated(g) {
                    g.places = before;
                    return Err(why.into());
                }
                // Chacun a misé pour l'ancien partage.
                if g.staked() && places != before {
                    g.unstake();
                }
            }
            Act::Wager(_) if !host => return Err(NOT_HOST.into()),
            Act::Wager(_) if !g.waiting() => return Err(STARTED.into()),
            Act::Wager(_) if matches!(g.setup, Setup::Poker(_)) => return Err(NO_GAME.into()),
            Act::Wager(stake) => {
                let stake = stake.min(MAX_WAGER);
                let before = std::mem::replace(&mut g.wager.stake, stake);
                if let Some(why) = outdated(g) {
                    g.wager.stake = before;
                    return Err(why.into());
                }
                if g.staked() && stake != before {
                    g.unstake();
                }
                if stake > 0 {
                    g.chairs.retain(|c| !c.robot);
                }
            }
            Act::Start if !host => return Err(NOT_HOST.into()),
            Act::Start if !g.waiting() => return Err(STARTED.into()),
            Act::Start => g.start()?,
            Act::Again => {
                if !host {
                    return Err(NOT_HOST.into());
                }
                if g.running() {
                    return Err(STARTED.into());
                }
                for c in &mut g.chairs {
                    c.idle = false;
                }
                g.chairs.retain(Chair::here);
                g.lodgers.clear();
                g.neighbors.clear();
                for c in &mut g.chairs {
                    (c.score, c.paid, c.entries) = (0, false, 0);
                }
                g.id = random_hex(32);
                g.wager.winners = None;
                g.play = Play::Waiting;
                g.until = None;
            }
            Act::Close => {
                if !host && !manages {
                    return Err(NOT_HOST.into());
                }
                // Qui va perdre un tournoi ne l'annule pas.
                if g.at_stake() && !g.is_cash() && matches!(g.play, Play::Poker(_)) {
                    return Err(TO_THE_END.into());
                }
                // Un coup de cashgame va à son terme : fermer n'annule pas une perte.
                if g.is_cash() && matches!(&g.play, Play::Poker(p) if !p.table.over) {
                    g.closing = true;
                    g.set_pause(false, String::new(), false);
                } else {
                    st.games.remove(&channel);
                    Self::check_watchers_locked(st);
                }
            }
            Act::Ticket { body, signature } => {
                let seat = seat.ok_or("tu ne joues pas")?;
                if let Some(why) = behind(g) {
                    return Err(why.into());
                }
                let stake = g.stake();
                let wrong = || "cette mise n'est pas valable".to_string();
                let amount = |kind| ticket(kind, &body, &signature, &g.id, &me);
                if g.is_cash() {
                    let total = amount(sparks::CAVE).ok_or_else(wrong)?;
                    g.bring(seat, total)?;
                } else if g.waiting() && stake > 0 {
                    if amount(sparks::TICKET) != Some(stake) {
                        return Err(wrong());
                    }
                    g.chairs[seat].paid = true;
                } else if g.rebuy(seat) != Rebuy::No && stake > 0 {
                    let entries = u32::from(g.chairs[seat].entries) + 1;
                    // Arrivé en cours de partie, sa première mise est une mise de départ.
                    let kind = if entries == 1 {
                        sparks::TICKET
                    } else {
                        sparks::CAVE
                    };
                    if amount(kind) != stake.checked_mul(entries) {
                        return Err(wrong());
                    }
                    g.chairs[seat].paid = true;
                    g.rebought(seat);
                } else {
                    return Err(STARTED.into());
                }
            }
            Act::Rebuy => {
                let seat = seat.ok_or("tu ne joues pas")?;
                if g.rebuy(seat) != Rebuy::Open {
                    return Err("la recave n'est plus possible".into());
                }
                if g.setup.stake() == 0 {
                    g.rebought(seat);
                } else {
                    g.chairs[seat].asked = Some(Instant::now());
                }
            }
            Act::Show => {
                let seat = seat.ok_or("tu ne joues pas")?;
                if !g.may_show(seat) {
                    return Err("ce n'est pas le moment de montrer ta main".into());
                }
                if let Play::Poker(p) = &mut g.play {
                    p.revealed = Some(seat);
                }
                // Le temps de les voir, sans raccourcir une attente plus longue.
                let left = g.until.map(|(end, _)| end);
                if left.is_none_or(|end| end < Instant::now() + REVEALED) {
                    g.wait(REVEALED);
                }
            }
            Act::Refuge(act) => {
                let Play::Refuge(r) = &mut g.play else {
                    return Ok(());
                };
                // Ses pas partent avec ceux des autres, à leur rythme.
                let quiet = matches!(act, RefugeAct::Walk { .. });
                let seat = seat.ok_or("tu ne joues pas")?;
                let changed = r.act(seat, act, Instant::now())?;
                g.until = r.until;
                if quiet || !changed {
                    return Ok(());
                }
            }
            Act::Wolves(act) => {
                let Play::Wolves(w) = &mut g.play else {
                    return Ok(());
                };
                let seat = seat.ok_or("tu ne joues pas")?;
                let changed = w.act(seat, act, Instant::now());
                g.until = w.until;
                if !changed {
                    return Ok(());
                }
            }
            Act::Pick(n) => {
                let Play::Draw(s) = &mut g.play else {
                    return Err(NO_GAME.into());
                };
                if seat != Some(s.artist) || !s.pick(n.into()) {
                    return Err("ce n'est pas à toi de choisir".into());
                }
                g.picked();
                Self::send_ink(st, channel, None, true, vec![]);
            }
            Act::Ink(strokes) => {
                let Play::Draw(s) = &mut g.play else {
                    return Ok(());
                };
                // Un trait arrivé juste après la fin n'est pas une faute.
                if seat != Some(s.artist) || s.phase != DrawPhase::Drawing {
                    return Ok(());
                }
                if strokes.len() > 64 {
                    return Err("ce trait ne peut pas être dessiné".into());
                }
                let mut kept = vec![];
                let mut wrong = None;
                for ink in strokes {
                    match s.ink(ink.clone()) {
                        Ok(()) => kept.push(ink),
                        Err(e) => wrong = Some(e),
                    }
                }
                Self::send_ink(st, channel, Some(id), false, kept);
                return wrong.map_or(Ok(()), |e| Err(e.into()));
            }
            Act::Guess(text) => {
                let text = clean_message(&text.replace('\n', " "), MAX_GUESS);
                if text.is_empty() {
                    return Ok(());
                }
                let left = 1.0 - g.spent();
                let Play::Draw(s) = &mut g.play else {
                    return Err(NO_GAME.into());
                };
                let at = seat.ok_or("rejoins la partie pour proposer un mot")?;
                let artist = s.artist;
                let answer = s.guess(Some(at), &text, left);
                let knows = s.found.clone();
                let one = [id];
                let seat = at as u8;
                if answer != Answer::Found
                    && !Self::take_tokens(st.clients.get_mut(&id).ok_or("client inconnu")?, 0.5)
                {
                    return Err("tu envoies des messages trop vite".into());
                }
                match answer {
                    Answer::Found => {
                        Self::send_said(st, channel, Said::Found { seat }, None);
                        if let Some(g) = st.games.get_mut(&channel) {
                            g.check_sketch();
                        }
                    }
                    Answer::Near => {
                        let near = Said::Near { text: text.clone() };
                        let secret = false;
                        let said = Said::Guess { seat, text, secret };
                        Self::send_said(st, channel, said, None);
                        Self::send_said(st, channel, near, Some(&one));
                        return Ok(());
                    }
                    Answer::Talk(secret) => {
                        let who: Vec<ClientId> = (st.games.get(&channel).into_iter())
                            .flat_map(|g| g.chairs.iter().enumerate())
                            .filter(|(i, _)| *i == artist || knows.contains(i))
                            .filter_map(|(_, c)| c.client)
                            .collect();
                        let said = Said::Guess { seat, text, secret };
                        Self::send_said(st, channel, said, secret.then_some(&who[..]));
                        return Ok(());
                    }
                }
            }
            Act::Play(play) => {
                let seat = seat.ok_or("tu ne joues pas")?;
                let Play::Poker(p) = &mut g.play else {
                    return Err(NO_GAME.into());
                };
                // Le revoilà : ses tours ne passent plus tout seuls.
                g.chairs[seat].missed = 0;
                if p.table.turn != Some(seat) {
                    // « Me revoilà » se dit en demandant à attendre.
                    if play != Move::Check {
                        return Err("ce n'est pas ton tour".into());
                    }
                } else {
                    p.next = p.table.play(play)?;
                    g.pace();
                }
            }
        }
        if let Some(g) = st.games.get_mut(&channel) {
            g.wrap_up();
        }
        Self::send_table(st, channel);
        Self::send_games(st);
        Ok(())
    }

    /// Un joueur réagit d'un émoji. Une réaction à la fois, avec un délai entre
    /// deux : personne ne peut noyer la table.
    pub fn cheer(&self, id: ClientId, emoji: String) -> Res {
        if !CHEERS.contains(&emoji.as_str()) {
            return Err("réaction invalide".into());
        }
        let mut st = self.lock();
        let (channel, seat) = Self::reacting(&st, id)?;
        let c = st.clients.get(&id).ok_or("client inconnu")?;
        if c.cheered.is_some_and(|at| at.elapsed() < CHEER_PACE) {
            return Err("tu réagis trop vite".into());
        }
        if let Some(c) = st.clients.get_mut(&id) {
            c.cheered = Some(Instant::now());
        }
        let msg = ServerMsg::Cheered {
            seat: seat as u8,
            emoji,
        };
        for c in Self::players_in(&st, channel).filter(|c| c.protocol >= V33) {
            Self::send_to(c, &msg);
        }
        Ok(())
    }

    /// Un joueur lance un objet sur un autre, avec le même droit et aux mêmes
    /// moments qu'une réaction, et son propre délai.
    pub fn throw(&self, id: ClientId, target: u8, item: String) -> Res {
        if !THROWS.contains(&item.as_str()) {
            return Err("objet invalide".into());
        }
        let mut st = self.lock();
        let (channel, seat) = Self::reacting(&st, id)?;
        let to = usize::from(target);
        if to == seat {
            return Err("tu ne peux pas te viser".into());
        }
        let g = st.games.get(&channel).ok_or(NO_GAME)?;
        let there = g.chairs.get(to).is_some_and(|c| !c.left);
        // Un éteint ou un mort ne joue plus : on le laisse tranquille.
        if !there || !Self::awake(g, to) {
            return Err("ce joueur n'est plus là".into());
        }
        if g.lost(seat) {
            return Err("tu as perdu : tu ne peux plus rien lancer".into());
        }
        // Il ne pourrait pas répondre.
        if g.lost(to) {
            return Err("ce joueur a perdu : on ne lui lance plus rien".into());
        }
        let c = st.clients.get_mut(&id).ok_or("client inconnu")?;
        if c.threw.is_some_and(|at| at.elapsed() < THROW_PACE) {
            return Err("tu lances trop vite".into());
        }
        c.threw = Some(Instant::now());
        let msg = ServerMsg::Thrown {
            from: seat as u8,
            to: target,
            item,
        };
        for c in Self::players_in(&st, channel).filter(|c| c.protocol >= V45) {
            Self::send_to(c, &msg);
        }
        Ok(())
    }

    /// Le canal et la place de quelqu'un qui a le droit de réagir en ce moment.
    fn reacting(st: &Inner, id: ClientId) -> Result<(ChannelId, usize), String> {
        let c = st.clients.get(&id).ok_or("client inconnu")?;
        let channel = c.info.channel;
        if st.rights_in(c, channel) & rights::REACT == 0 {
            return Err("ton rôle ne permet pas de réagir ici".into());
        }
        let g = st.games.get(&channel).ok_or(NO_GAME)?;
        let seat = (g.seat_of(&c.info.identity).filter(|i| !g.chairs[*i].left))
            .ok_or("tu ne joues pas")?;
        if !Self::awake(g, seat) {
            return Err("on ne réagit pas pendant la nuit".into());
        }
        Ok((channel, seat))
    }

    /// Ce joueur peut-il réagir ? Ni la nuit, ni une fois mort ou éteint.
    fn awake(g: &Game, seat: usize) -> bool {
        match &g.play {
            Play::Refuge(r) => r.may_cheer(seat),
            Play::Wolves(w) => w.may_cheer(seat),
            _ => true,
        }
    }

    /// Ceux qui ont cette table sous les yeux : le canal, et qui la regarde
    /// d'ailleurs.
    fn players_in(st: &Inner, channel: ChannelId) -> impl Iterator<Item = &Client> {
        let inside = move |c: &&Client| c.table_channel() == channel && c.protocol >= V30;
        st.clients.values().filter(inside)
    }

    /// Regarde la partie d'un autre canal sans y entrer, ou revient à celle du sien
    /// (`None`). Il faut le même accès que pour regarder un partage d'écran.
    pub fn watch_game(&self, id: ClientId, channel: Option<ChannelId>) -> Res {
        let mut st = self.lock();
        let c = st.clients.get(&id).ok_or("client inconnu")?;
        // Le mien se regarde déjà.
        let channel = channel.filter(|ch| *ch != c.info.channel);
        if channel == c.watching {
            return Ok(());
        }
        if let Some(channel) = channel {
            if !Self::may_watch_game(&st, c, channel) {
                return Err("tu n'as pas accès à cette partie".into());
            }
            let seated = |g: &Game| g.playing(&c.info.identity).is_some();
            if st.games.get(&channel).is_some_and(seated) {
                return Err("tu joues dans cette partie : reviens dans son canal".into());
            }
            if (st.games.get(&c.info.channel)).is_some_and(seated) {
                return Err("quitte d'abord ta partie".into());
            }
        }
        if let Some(c) = st.clients.get_mut(&id) {
            c.watching = channel;
        }
        Self::rise(&mut st, id);
        Self::send_game(&st, id);
        Ok(())
    }

    fn may_watch_game(st: &Inner, c: &Client, channel: ChannelId) -> bool {
        st.games.contains_key(&channel)
            && st.rights_in(c, channel) & rights::WATCH != 0
            && Self::may_visit(st, c, channel)
    }

    /// Ramène à la table de leur canal ceux dont la partie regardée est finie ou ne
    /// leur est plus ouverte.
    pub(super) fn check_watchers_locked(st: &mut Inner) {
        let stale = |c: &&Client| (c.watching).is_some_and(|ch| !Self::may_watch_game(st, c, ch));
        let stale: Vec<ClientId> = (st.clients.values().filter(stale))
            .map(|c| c.info.id)
            .collect();
        for id in stale {
            if let Some(c) = st.clients.get_mut(&id) {
                c.watching = None;
            }
            Self::rise(st, id);
            Self::send_game(st, id);
        }
    }

    /// Lève quelqu'un des tribunes dont il n'a plus la partie sous les yeux : on ne
    /// garde pas sa place en regardant ailleurs.
    fn rise(st: &mut Inner, id: ClientId) {
        let here = st.clients.get(&id).map(Client::table_channel);
        let mut risen = vec![];
        for (channel, g) in &mut st.games {
            if here != Some(*channel) && g.watch(id, false) {
                risen.push(*channel);
            }
        }
        for channel in risen {
            Self::send_stands(st, channel);
        }
    }

    /// Renvoie les tribunes où quelqu'un est assis depuis un autre canal : qui le voit
    /// dépend de l'accès à ce canal, qui vient de changer.
    pub(super) fn refresh_stands(st: &Inner) {
        for (channel, g) in &st.games {
            let afar =
                |id: &ClientId| (st.clients.get(id)).is_some_and(|c| c.info.channel != *channel);
            if g.stands.iter().any(afar) {
                Self::send_stands(st, *channel);
            }
        }
    }

    fn send_game(st: &Inner, id: ClientId) {
        if let Some(c) = st.clients.get(&id) {
            for m in Self::show_game(st, id) {
                Self::send_to(c, &m);
            }
        }
    }

    fn table_msg(st: &Inner, c: &Client) -> ServerMsg {
        let channel = c.table_channel();
        let known = |g: &&Game| match &g.setup {
            Setup::Refuge(r) if r.place != Place::Refuge => c.protocol >= V42,
            setup => c.protocol >= since(setup.kind()),
        };
        let Some(g) = st.games.get(&channel).filter(known) else {
            return ServerMsg::Table(None);
        };
        let me = c.table_name();
        let mut view = Box::new(g.view(channel, me));
        if g.rest.is_some() && c.protocol < V39 {
            // Une version d'avant la pause verrait le temps filer.
            (view.left, view.total) = (0, 0);
        }
        let poker = matches!(g.setup, Setup::Poker(_));
        if poker && c.protocol >= V34 {
            return ServerMsg::Poker(view, Box::new(g.felt(me)));
        }
        // Une version d'avant le cashgame le prendrait pour un tournoi.
        ServerMsg::Table((!g.is_cash()).then_some(view))
    }

    /// La pause de sa partie, à dire avant la table elle-même.
    fn recess_msg(st: &Inner, c: &Client) -> Option<ServerMsg> {
        let g = st
            .games
            .get(&c.table_channel())
            .filter(|_| c.protocol >= V39)?;
        Some(ServerMsg::Recess(g.recess(c.table_name())))
    }

    /// La salle de son poker, à dire avant la table elle-même.
    fn room_msg(st: &Inner, c: &Client) -> Option<ServerMsg> {
        let g = st.games.get(&c.table_channel());
        let g = g.filter(|g| c.protocol >= V49 && matches!(g.setup, Setup::Poker(_)))?;
        Some(ServerMsg::Room(g.room))
    }

    /// Les places payées de son tournoi, à dire avant la table elle-même.
    fn winners_msg(st: &Inner, c: &Client) -> Option<ServerMsg> {
        let g = st.games.get(&c.table_channel());
        let g = g.filter(|g| c.protocol >= V50 && matches!(g.setup, Setup::Poker(_)))?;
        Some(ServerMsg::Winners(g.places))
    }

    /// La mise de sa partie hors poker, à dire avant la table elle-même.
    fn wager_msg(st: &Inner, c: &Client) -> Option<ServerMsg> {
        let g = st.games.get(&c.table_channel());
        let g = g.filter(|g| c.protocol >= V52 && !matches!(g.setup, Setup::Poker(_)))?;
        Some(ServerMsg::Wager(g.wager.clone()))
    }

    /// Les spectateurs assis à la partie que `c` a sous les yeux. Ceux qui regardent
    /// d'un canal qu'il ne voit pas n'y figurent pas.
    fn stands_msg(st: &Inner, c: &Client) -> ServerMsg {
        let met = |id: &ClientId| st.clients.get(id).is_some_and(|o| st.meets(c, o));
        let stands = st.games.get(&c.table_channel()).map(|g| &g.stands);
        let stands = stands.into_iter().flatten().copied().filter(met);
        ServerMsg::Stands(stands.collect())
    }

    fn send_stands(st: &Inner, channel: ChannelId) {
        for c in Self::players_in(st, channel).filter(|c| c.protocol >= V44) {
            Self::send_to(c, &Self::stands_msg(st, c));
        }
    }

    /// Envoie la table à chacun de ce canal, comme il doit la voir.
    fn send_table(st: &Inner, channel: ChannelId) {
        for c in Self::players_in(st, channel) {
            if let Some(recess) = Self::recess_msg(st, c) {
                Self::send_to(c, &recess);
            }
            if let Some(room) = Self::room_msg(st, c) {
                Self::send_to(c, &room);
            }
            if let Some(places) = Self::winners_msg(st, c) {
                Self::send_to(c, &places);
            }
            if let Some(wager) = Self::wager_msg(st, c) {
                Self::send_to(c, &wager);
            }
            Self::send_to(c, &Self::table_msg(st, c));
        }
    }

    fn send_ink(
        st: &Inner,
        channel: ChannelId,
        but: Option<ClientId>,
        fresh: bool,
        strokes: Vec<Ink>,
    ) {
        if strokes.is_empty() && !fresh {
            return;
        }
        let msg = ServerMsg::Inked { fresh, strokes };
        for c in Self::players_in(st, channel).filter(|c| Some(c.info.id) != but) {
            Self::send_to(c, &msg);
        }
    }

    fn send_said(st: &Inner, channel: ChannelId, said: Said, only: Option<&[ClientId]>) {
        let msg = ServerMsg::Said(said);
        for c in Self::players_in(st, channel) {
            if only.is_none_or(|o| o.contains(&c.info.id)) {
                Self::send_to(c, &msg);
            }
        }
    }

    pub(super) fn games_msg(st: &Inner) -> ServerMsg {
        let brief = |(channel, g): (&ChannelId, &Game)| Brief {
            channel: *channel,
            kind: g.setup.kind(),
            host: g.host.clone(),
            players: g.chairs.iter().filter(|c| !c.left && !c.robot).count() as u8,
            running: g.running(),
        };
        ServerMsg::Games(st.games.iter().map(brief).collect())
    }

    /// Les parties qu'un client de cette version comprend, si ce n'est pas toutes.
    pub(super) fn older_games(msg: &ServerMsg, protocol: u32) -> Option<ServerMsg> {
        let ServerMsg::Games(list) = msg else {
            return None;
        };
        let new = |b: &Brief| protocol < since(b.kind);
        let old = || list.iter().filter(|b| !new(b)).cloned().collect();
        (list.iter().any(new)).then(|| ServerMsg::Games(old()))
    }

    /// Envoie à chacun ce qu'il voit bouger dans les refuges. Appelé souvent : un
    /// client en retard saute un tour, sans rien perdre.
    pub fn games_steps(&self) {
        let mut st = self.lock();
        let st = &mut *st;
        let now = Instant::now();
        let mut changed = vec![];
        for (channel, g) in &mut st.games {
            if g.play_robots(now) {
                g.crown();
                changed.push(*channel);
            }
        }
        for channel in &changed {
            Self::send_table(st, *channel);
        }
        if !changed.is_empty() {
            Self::send_games(st);
        }
        for (channel, g) in &st.games {
            let Play::Refuge(r) = &g.play else { continue };
            for c in Self::players_in(st, *channel) {
                if c.protocol < V35 || c.tx.capacity() < super::CLIENT_QUEUE / 2 {
                    continue;
                }
                if let Some(steps) = r.steps(g.playing(c.table_name())) {
                    let _ = c.tx.try_send(ServerMsg::Steps(steps));
                }
            }
        }
    }

    /// Dans la partie de ce canal, `listener` entend-il `speaker` ? Une partie peut
    /// ne laisser passer que les voix proches.
    pub(super) fn game_hears(
        st: &Inner,
        channel: ChannelId,
        listener: &Client,
        speaker: &Client,
    ) -> bool {
        let Some(g) = st.games.get(&channel) else {
            return true;
        };
        // D'un autre canal, on écoute sans jouer.
        let seat = |c: &Client| (c.info.channel == channel).then(|| g.playing(&c.info.identity));
        let both = || (seat(listener).flatten(), seat(speaker).flatten());
        match &g.play {
            Play::Refuge(r) => {
                let (ear, mouth) = both();
                r.hears(ear, mouth)
            }
            Play::Wolves(w) => {
                let (ear, mouth) = both();
                w.hears(ear, mouth)
            }
            _ => true,
        }
    }

    /// Dit à tous quelles parties sont ouvertes, si cela a changé.
    fn send_games(st: &mut Inner) {
        let msg = Self::games_msg(st);
        if st.games_told.as_ref() != Some(&msg) {
            Self::broadcast_since(st, V30, &msg);
            st.games_told = Some(msg);
        }
    }

    /// La partie que quelqu'un a sous les yeux : celle du canal où il vient
    /// d'arriver, ou celle qu'il regarde d'ailleurs.
    pub(super) fn show_game(st: &Inner, id: ClientId) -> Vec<ServerMsg> {
        let Some(c) = st.clients.get(&id).filter(|c| c.protocol >= V30) else {
            return vec![];
        };
        let mut out = Vec::from_iter(Self::recess_msg(st, c));
        out.extend(Self::room_msg(st, c));
        out.extend(Self::winners_msg(st, c));
        out.extend(Self::wager_msg(st, c));
        if c.protocol >= V44 {
            out.push(Self::stands_msg(st, c));
        }
        out.push(Self::table_msg(st, c));
        if let Some(g) = st.games.get(&c.table_channel())
            && let Play::Draw(s) = &g.play
        {
            // Par morceaux : une feuille pleine ne tient pas dans une trame.
            let mut fresh = true;
            for part in s.sheet.chunks(300) {
                out.push(ServerMsg::Inked {
                    fresh: std::mem::take(&mut fresh),
                    strokes: part.to_vec(),
                });
            }
        }
        out
    }

    /// Quelqu'un arrive dans un canal, en change ou s'en va.
    pub(super) fn moved_games(st: &mut Inner, id: ClientId, identity: &str) {
        // Arrivé là où il regardait, ou à une place qu'on lui gardait : sa table est
        // celle de son canal.
        let now = st.clients.get(&id).map(|c| c.info.channel);
        let kept = now.and_then(|ch| st.games.get(&ch));
        let kept = kept.is_some_and(|g| g.playing(identity).is_some());
        if let Some(c) = st.clients.get_mut(&id)
            && (kept || c.watching == now)
        {
            c.watching = None;
        }
        // Assis d'ici à la partie d'ailleurs, il le reste en changeant de canal.
        Self::rise(st, id);
        let mut changed = vec![];
        for (channel, g) in &mut st.games {
            let Some(i) = g.seat_of(identity) else {
                continue;
            };
            let chair = &mut g.chairs[i];
            if chair.left {
                continue;
            }
            if now == Some(*channel) {
                (chair.client, chair.since) = (Some(id), None);
            } else if chair.client == Some(id) {
                (chair.client, chair.since) = (None, Some(Instant::now()));
                if g.rest.is_none() {
                    g.check_sketch();
                }
                // Son tour ne fait pas attendre les autres.
                if g.rest.is_none() && matches!(&g.play, Play::Poker(p) if p.table.turn == Some(i))
                {
                    g.pace();
                }
            } else {
                continue;
            }
            g.crown();
            changed.push(*channel);
        }
        Self::refresh_stands(st);
        for channel in changed {
            Self::send_table(st, channel);
        }
        Self::send_games(st);
    }

    /// Fait avancer les parties. Appelé plusieurs fois par seconde.
    pub fn games_tick(&self) {
        let mut st = self.lock();
        let st = &mut *st;
        if st.games.is_empty() {
            return;
        }
        let channels = &st.channels;
        let before = st.games.len();
        let mut closed = vec![];
        st.games.retain(|channel, g| {
            let keep = channels.contains_key(channel) && !g.deserted();
            if !keep {
                closed.push(*channel);
            }
            keep
        });
        let mut changed = closed;
        let now = Instant::now();
        for (channel, g) in &mut st.games {
            let mut moved = g.count_vote();
            // Parti depuis trop longtemps : sa place ne lui est plus gardée.
            let late =
                |c: &Chair| !c.left && !c.leaving && c.since.is_some_and(|s| s.elapsed() > GRACE);
            while g.rest.is_none()
                && let Some(i) = g.chairs.iter().position(late)
            {
                g.leave(i);
                moved = true;
            }
            let host = g.host.clone();
            g.pass_on();
            moved |= host != g.host;
            let here = g.here();
            if g.rest.is_some() {
                // Rien n'avance.
            } else if let Play::Refuge(r) = &mut g.play {
                moved |= r.tick(now, &here);
                g.until = r.until;
            } else if let Play::Wolves(w) = &mut g.play {
                moved |= w.tick(now, &here);
                g.until = w.until;
            } else if g.until.is_some_and(|(end, _)| now >= end) {
                moved = true;
                match &mut g.play {
                    Play::Draw(s) => match s.phase {
                        DrawPhase::Choosing => {
                            s.pick(0);
                            g.picked();
                        }
                        DrawPhase::Drawing => g.reveal(),
                        DrawPhase::Reveal => g.next_artist(),
                    },
                    Play::Poker(_) => g.step_poker(),
                    _ => g.until = None,
                }
            }
            if let Play::Draw(s) = &g.play {
                let hints = s.hint_count(g.spent());
                if s.phase == DrawPhase::Drawing && hints != g.hints {
                    g.hints = hints;
                    moved = true;
                }
            }
            if moved {
                g.wrap_up();
                g.touched = now;
                changed.push(*channel);
            }
        }
        if before != st.games.len() {
            Self::check_watchers_locked(st);
        }
        for channel in &changed {
            Self::send_table(st, *channel);
        }
        if !changed.is_empty() || before != st.games.len() {
            Self::send_games(st);
        }
    }
}

/// Rien si ce texte ne vient pas du registre.
fn signed(kind: &[u8], body: &str, signature: &str) -> Option<()> {
    let (key, signature) = (sparks::key()?, sparks::unhex(signature)?);
    let text = [kind, body.as_bytes()].concat();
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key)
        .verify(&text, &signature)
        .ok()
}

/// Cette preuve est-elle celle du compte administrateur de Zogmate ? Lui seul a tout
/// débloqué.
fn unlocks_all(proof: &sparks::Proof) -> bool {
    #[derive(serde::Deserialize)]
    struct Unlocked {
        identity: String,
        all: bool,
    }
    let read = || {
        signed(sparks::RECEIPT, &proof.body, &proof.signature)?;
        serde_json::from_str::<Unlocked>(&proof.body).ok()
    };
    read().is_some_and(|u| u.all && u.identity == proof.identity)
}

/// Le montant que prouve ce billet, s'il vient du registre, pour cette partie et
/// cette personne. `kind` : ce que le registre signe devant.
fn ticket(kind: &[u8], body: &str, signature: &str, table: &str, identity: &str) -> Option<u32> {
    signed(kind, body, signature)?;
    let ticket: sparks::Ticket = serde_json::from_str(body).ok()?;
    let mine = ticket.table == table && ticket.identity == identity;
    mine.then_some(ticket.amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une partie commencée, à 50 Sparks la place.
    fn wagered(kind: Kind, names: &[&str]) -> Game {
        let mut g = Game::empty(Setup::new(kind), names[0].into());
        g.wager.stake = 50;
        for (i, name) in names.iter().enumerate() {
            let (name, id) = (name.to_string(), i as ClientId + 1);
            g.chairs.push(Chair::new(name.clone(), name, Some(id)));
        }
        assert!(g.start().is_err(), "sans les mises");
        for c in &mut g.chairs {
            c.paid = true;
        }
        g.start().unwrap();
        g
    }

    #[test]
    fn sparks_are_at_stake_until_the_end() {
        let mut g = Game::empty(Setup::new(Kind::Poker), "Ana".into());
        for (i, name) in ["Ana", "Bob"].into_iter().enumerate() {
            let id = Some(i as ClientId + 1);
            g.chairs.push(Chair::new(name.into(), name.into(), id));
        }
        g.start().unwrap();
        assert!(!g.at_stake(), "une partie gratuite");
        g.play = Play::Waiting;
        g.house.cash = 1;
        for c in &mut g.chairs {
            c.stack = 100;
        }
        assert!(!g.at_stake());
        g.start().unwrap();
        assert!(g.at_stake(), "un cashgame lancé");
        g.play = Play::Waiting;
        assert!(!g.at_stake());

        let mut g = wagered(Kind::Draw, &["Ana", "Bob"]);
        assert!(g.at_stake());
        g.leave(1);
        assert!(!g.at_stake(), "la partie est finie");
    }

    fn winners(g: &mut Game) -> Option<Vec<String>> {
        g.wrap_up();
        g.wager.winners.clone()
    }

    #[test]
    fn a_tied_drawing_shares_the_pot() {
        let mut g = wagered(Kind::Draw, &["Ana", "Bob", "Zoe", "Max"]);
        for (c, score) in g.chairs.iter_mut().zip([70, 200, 200, 300]) {
            c.score = score;
        }
        // Max part avec le plus de points : il a perdu.
        g.leave(3);
        assert_eq!(winners(&mut g), None);
        while g.running() {
            g.next_artist();
        }
        let first = winners(&mut g).unwrap();
        assert_eq!(first, ["Bob", "Zoe"]);
        assert!(matches!(&g.play, Play::Over(order) if *order == [1, 2, 0, 3]));
        // Partir une fois la partie finie ne change plus rien.
        g.leave(1);
        assert_eq!(winners(&mut g).unwrap(), first);
    }

    #[test]
    fn a_lost_connection_does_not_lose_the_stake_at_once() {
        let mut g = wagered(Kind::Draw, &["Ana", "Bob"]);
        (g.chairs[1].client, g.chairs[1].since) = (None, Some(Instant::now()));
        g.next_artist();
        assert!(g.running() && g.until.is_some());
        assert_eq!(winners(&mut g), None);
        // Il revient, et la partie reprend.
        (g.chairs[1].client, g.chairs[1].since) = (Some(2), None);
        g.next_artist();
        assert!(matches!(&g.play, Play::Draw(s) if s.phase == DrawPhase::Choosing));
        // Sa place n'est plus gardée : l'autre gagne.
        g.leave(1);
        assert_eq!(winners(&mut g).unwrap(), ["Ana"]);
    }

    #[test]
    fn a_whole_side_wins_the_wager() {
        let names = ["Ana", "Bob", "Zoe", "Max", "Lou", "Tim"];
        let mut g = wagered(Kind::Wolves, &names);
        let role = |g: &Game, i: usize| match &g.play {
            Play::Wolves(w) => w.view(Some(i)).role,
            _ => panic!(),
        };
        let wolf = |g: &Game, i: usize| role(g, i) == Some(zogmate_proto::wolves::Role::Wolf);
        let (wolves, village): (Vec<usize>, Vec<usize>) = (0..6).partition(|i| wolf(&g, *i));
        // Tous les Loups-garous s'en vont : le village entier gagne.
        for i in wolves {
            assert_eq!(winners(&mut g), None);
            g.leave(i);
        }
        let team: Vec<&str> = village.iter().map(|i| names[*i]).collect();
        assert_eq!(winners(&mut g).unwrap(), team);
        g.leave(village[0]);
        assert_eq!(winners(&mut g).unwrap(), team);

        let mut g = wagered(Kind::Refuge, &names);
        let blows = |g: &Game, i: usize| match &g.play {
            Play::Refuge(r) => r.view(Some(i), Instant::now()).blowers.contains(&(i as u8)),
            _ => panic!(),
        };
        let (blowers, flames): (Vec<usize>, Vec<usize>) = (0..6).partition(|i| blows(&g, *i));
        for i in blowers {
            g.leave(i);
        }
        let team: Vec<&str> = flames.iter().map(|i| names[*i]).collect();
        assert_eq!(winners(&mut g).unwrap(), team);
    }

    /// Un client d'avant ne reçoit jamais un jeu qu'il ne sait pas lire.
    #[test]
    fn older_clients_never_hear_of_newer_games() {
        let brief = |kind, channel| Brief {
            channel,
            kind,
            host: "Ana".into(),
            players: 4,
            running: false,
        };
        let old = vec![brief(Kind::Draw, 1), brief(Kind::Poker, 3)];
        assert!(Server::older_games(&ServerMsg::Games(old.clone()), V34).is_none());
        let mut all = old.clone();
        all.insert(1, brief(Kind::Refuge, 2));
        let refuge = all.clone();
        all.push(brief(Kind::Wolves, 4));
        let all = ServerMsg::Games(all);
        for (protocol, known) in [(V34, old), (V35, refuge.clone()), (V35 + 5, refuge)] {
            match Server::older_games(&all, protocol) {
                Some(ServerMsg::Games(list)) => assert_eq!(list, known),
                m => panic!("{m:?}"),
            }
        }
        assert!(Server::older_games(&all, V43).is_none());
    }
}

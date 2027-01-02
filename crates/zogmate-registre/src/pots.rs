//! Les mises d'une partie, gardées ici jusqu'à ce qu'elle finisse.
//!
//! Le registre ne voit pas la partie et ne croit personne sur parole, pas même
//! le serveur où elle se joue. Un perdant dit qu'il a perdu ; le pot va à celui
//! qui reste. Si quelqu'un réclame alors qu'un autre joue encore, tout le monde
//! retrouve sa mise. Tricher peut donc annuler une mise, jamais prendre celle
//! d'un autre.
//!
//! Un tournoi qui permet la recave accueille aussi des joueurs en cours de route.
//! Le registre ne sait pas qui est assis : une mise arrivée après le début reste à
//! part tant qu'un joueur du départ ne l'a pas comptée dans ses nouvelles. Sans
//! cela elle est rendue, et ne pèse pas sur le pot des autres.
//!
//! Le pot peut aussi se partager entre les premiers. Chacun mise alors en sachant
//! combien de places sont payées. À la fin, ceux qui n'ont pas dit avoir perdu
//! envoient le classement : il ne compte que s'ils donnent tous le même. Celui qui ment
//! peut donc, là encore, faire rendre les mises, jamais prendre la part d'un autre.
//!
//! Dans les autres jeux, les gagnants se partagent tout à parts égales ([`EVEN`]). Tous
//! ceux qui sont restés jusqu'au bout disent qui a gagné, perdants compris. Si tous
//! disent « personne », la partie s'est arrêtée avant la fin : les mises sont rendues.

use crate::ledger::{Event, Refusal};
use crate::rules;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use zogmate_proto::games;

/// Une application envoie une nouvelle par minute pendant la partie. Au-delà de
/// ce silence, un joueur ne s'oppose plus à celui qui réclame.
const SILENT: u64 = 300;
/// Une réclamation à laquelle quelqu'un s'oppose encore est annulée.
const DISPUTE: u64 = 900;
/// Plus personne ne donne de nouvelles, avant le début, puis pendant la partie.
const FORGOTTEN: u64 = 600;
const DESERTED: u64 = 900;
const LONGEST: u64 = 12 * 3600;
/// Le temps laissé aux autres joueurs pour compter une mise arrivée après le début.
const UNKNOWN: u64 = 180;
/// Le sort d'une partie finie se sait encore quelque temps.
const REMEMBERED: u64 = rules::DAY;
/// Places autour d'une table de poker.
const SEATS: usize = games::MAX_POKER;
/// À la place du nombre de places payées : les gagnants, quel que soit leur nombre, se
/// partagent tout à parts égales.
pub const EVEN: u8 = 0;
/// Est-ce le numéro d'une partie, tel qu'un serveur les tire au hasard ?
pub fn named(table: &str) -> bool {
    table.len() == 64 && table.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Places autour d'une telle table : celles du plus grand jeu.
const CROWD: usize = zogmate_proto::wolves::MAX_VILLAGE;

/// Où en est une mise, pour celui qui demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    /// Déposée, la partie n'a pas commencé.
    Open,
    Playing,
    /// Le pot est pour moi.
    Won,
    Lost,
    /// Chacun a retrouvé sa mise.
    Refunded,
    /// J'ai quitté un cashgame avec `pot` Sparks.
    Cashed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stake {
    pub table: String,
    pub fate: Fate,
    /// Tout ce qui est misé, ou l'a été. En cashgame, ce qui est à moi.
    pub pot: u32,
    /// Tout ce que j'ai déposé pour cette partie.
    #[serde(default)]
    pub mine: u32,
    /// Ce que j'ai gagné : le pot, ou ma part.
    #[serde(default)]
    pub won: u32,
}

#[derive(Debug, Clone)]
struct Player {
    /// Vide : son compte est effacé.
    id: String,
    /// Mises déposées : une, plus ses recaves.
    entries: u8,
    conceded: bool,
    last: u64,
    claimed: Option<u64>,
    /// Arrivé en cours de partie à cette heure, et pas encore compté par les autres.
    late: Option<u64>,
    /// Les premiers de la partie, d'après lui, une fois qu'elle est finie.
    order: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
struct Pot {
    stake: u32,
    /// Places payées. Une seule : le dernier en jeu emporte tout. Ou [`EVEN`].
    places: u8,
    players: Vec<Player>,
    started: Option<u64>,
}

impl Pot {
    fn total(&self) -> u32 {
        let sure = self.players.iter().filter(|p| p.late.is_none());
        let entries = sure.map(|p| u32::from(p.entries));
        self.stake * entries.sum::<u32>()
    }

    /// Ce que chacun gagne si la partie finit dans cet ordre. Rien si ce classement
    /// ne tient pas debout.
    fn shares(&self, order: &[String]) -> Option<Vec<(String, u32)>> {
        let sure = || self.players.iter().filter(|p| p.late.is_none());
        let prizes = if self.places == EVEN {
            games::even(self.total(), order.len())
        } else {
            games::prizes(self.total(), self.places, sure().count())
        };
        let order = order.get(..prizes.len())?;
        let to = order.iter().enumerate().map(|(i, id)| {
            let twice = order[..i].contains(id);
            let known = sure().any(|p| p.id == *id);
            // Quelqu'un dont le compte est effacé : sa part n'est à personne.
            let gone = sure().any(|p| p.id.is_empty());
            let id = if known { id.clone() } else { String::new() };
            (!twice && (known || gone)).then_some(id)
        });
        to.zip(prizes).map(|(id, n)| Some((id?, n))).collect()
    }

    /// Le partage sur lequel tous ceux qui jouent encore sont d'accord. Un long
    /// silence passe pour un accord.
    fn shared(&self, active: &[&Player], now: u64) -> Option<Vec<(String, u32)>> {
        let to = self.shares(active.iter().find_map(|p| p.order.as_ref())?)?;
        let agrees = |p: &&Player| match &p.order {
            None => now.saturating_sub(p.last) >= SILENT,
            Some(order) => self.shares(order).as_ref() == Some(&to),
        };
        active.iter().all(agrees).then_some(to)
    }

    fn player(&mut self, id: &str) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    /// Ce qui se règle maintenant.
    fn settle(&self, table: &str, now: u64) -> Vec<Event> {
        let table = table.to_string();
        let quiet = |p: &&Player, time| now.saturating_sub(p.last) >= time;
        let back = |p: &Player| Event::Unstaked {
            id: p.id.clone(),
            table: table.clone(),
        };
        let Some(started) = self.started else {
            let gone = self.players.iter().filter(|p| quiet(p, FORGOTTEN));
            return gone.map(back).collect();
        };
        let active: Vec<&Player> = (self.players.iter())
            .filter(|p| !p.conceded && p.late.is_none())
            .collect();
        let late = || self.players.iter().filter(|p| p.late.is_some());
        // Personne n'a compté ces mises : elles reviennent à leur propriétaire.
        let end = |event| {
            let mut events: Vec<Event> = late().map(back).collect();
            events.push(event);
            events
        };
        let pay = |p: &Player| {
            end(Event::PotPaid {
                table: table.clone(),
                to: p.id.clone(),
                amount: self.total(),
            })
        };
        let alone = self.places == 1;
        if !alone && let Some(to) = self.shared(&active, now) {
            let table = table.clone();
            // Personne n'a gagné.
            return end(if to.is_empty() {
                Event::PotRefunded { table }
            } else {
                Event::PotShared { table, to }
            });
        }
        // Quelqu'un vient d'arriver : la partie continue peut-être contre lui.
        if alone
            && let [last] = active[..]
            && (last.claimed.is_some() || late().next().is_none())
        {
            return pay(last);
        }
        let mut claims = active.iter().filter_map(|p| Some((*p, p.claimed?)));
        let first = claims.next();
        if alone
            && let Some((winner, _)) = first
            && claims.next().is_none()
            && (active.iter()).all(|p| p.id == winner.id || quiet(p, SILENT))
        {
            return pay(winner);
        }
        let disputed = first.is_some_and(|(_, at)| now.saturating_sub(at) >= DISPUTE);
        let deserted = active.iter().all(|p| quiet(p, DESERTED));
        if disputed || deserted || now.saturating_sub(started) >= LONGEST {
            return vec![Event::PotRefunded { table }];
        }
        let unknown = |p: &&Player| p.late.is_some_and(|at| now.saturating_sub(at) >= UNKNOWN);
        late().filter(unknown).map(back).collect()
    }
}

/// Une partie finie.
#[derive(Debug, Clone)]
struct Done {
    at: u64,
    /// Ce que chaque gagnant a reçu. Vide : tout a été rendu.
    to: Vec<(String, u32)>,
    pot: u32,
    stake: u32,
    players: Vec<(String, u8)>,
}

#[derive(Debug, Default)]
pub(crate) struct Pots {
    live: BTreeMap<String, Pot>,
    done: BTreeMap<String, Done>,
    /// Le temps d'arrêt du registre ne compte comme un silence pour personne.
    awake: bool,
}

impl Pots {
    /// Rejoue un mouvement. Rend ce que chaque compte gagne ou perd.
    pub fn apply(&mut self, at: u64, event: &Event) -> Vec<(String, i64)> {
        match event {
            Event::Staked {
                id,
                table,
                amount,
                places,
            } => {
                let pot = self.live.entry(table.clone()).or_insert_with(|| Pot {
                    stake: *amount,
                    places: *places,
                    players: vec![],
                    started: None,
                });
                pot.players.push(Player {
                    id: id.clone(),
                    entries: 1,
                    conceded: id.is_empty(),
                    last: at,
                    claimed: None,
                    order: None,
                    // Effacé depuis, il ne peut plus rien reprendre.
                    late: pot.started.filter(|_| !id.is_empty()).map(|_| at),
                });
                vec![(id.clone(), -i64::from(*amount))]
            }
            Event::Restaked { id, table } => {
                let Some(pot) = self.live.get_mut(table) else {
                    return vec![];
                };
                let stake = i64::from(pot.stake);
                if let Some(p) = pot.player(id) {
                    p.entries += 1;
                }
                vec![(id.clone(), -stake)]
            }
            Event::Unstaked { id, table } => {
                let Some(pot) = self.live.get_mut(table) else {
                    return vec![];
                };
                let stake = i64::from(pot.stake);
                if let Some(i) = pot.players.iter().position(|p| p.id == *id) {
                    pot.players.remove(i);
                }
                if pot.players.is_empty() {
                    self.live.remove(table);
                }
                vec![(id.clone(), stake)]
            }
            Event::PotStarted { table } => {
                if let Some(pot) = self.live.get_mut(table) {
                    pot.started = Some(at);
                }
                vec![]
            }
            Event::Admitted { table } => {
                if let Some(pot) = self.live.get_mut(table) {
                    for p in &mut pot.players {
                        p.late = None;
                    }
                }
                vec![]
            }
            Event::Conceded { id, table } => {
                if let Some(p) = self.live.get_mut(table).and_then(|p| p.player(id)) {
                    p.conceded = true;
                }
                vec![]
            }
            Event::PotPaid { table, to, amount } => {
                self.finish(at, table, vec![(to.clone(), *amount)]);
                vec![(to.clone(), i64::from(*amount))]
            }
            Event::PotShared { table, to } => {
                self.finish(at, table, to.clone());
                to.iter().map(|(id, n)| (id.clone(), (*n).into())).collect()
            }
            Event::PotRefunded { table } => {
                let stake = self.live.get(table).map_or(0, |p| i64::from(p.stake));
                let back = self.finish(at, table, vec![]).into_iter();
                back.map(|(id, n)| (id, stake * i64::from(n))).collect()
            }
            _ => vec![],
        }
    }

    fn finish(&mut self, at: u64, table: &str, to: Vec<(String, u32)>) -> Vec<(String, u8)> {
        let Some(pot) = self.live.remove(table) else {
            return vec![];
        };
        let total = pot.total();
        let stake = pot.stake;
        let players: Vec<(String, u8)> = (pot.players.into_iter())
            .map(|p| (p.id, p.entries))
            .collect();
        self.done.retain(|_, d| d.at + REMEMBERED > at);
        let done = Done {
            at,
            to,
            pot: total,
            stake,
            players: players.clone(),
        };
        self.done.insert(table.to_string(), done);
        players
    }

    /// Les nouvelles déjà reçues, que le journal ne garde pas.
    pub fn take_over(&mut self, old: &Pots) {
        self.awake = old.awake;
        for (table, pot) in &mut self.live {
            for p in &mut pot.players {
                let was = old.live.get(table).map_or(&[][..], |p| &p.players);
                if let Some(was) = was.iter().find(|w| w.id == p.id) {
                    (p.last, p.claimed) = (was.last, was.claimed);
                    p.order.clone_from(&was.order);
                }
            }
        }
    }

    /// Ce qui se règle tout seul à cette heure.
    pub fn settle(&mut self, now: u64) -> Vec<Event> {
        if !self.awake {
            self.awake = true;
            for p in self.live.values_mut().flat_map(|p| &mut p.players) {
                p.last = now;
            }
        }
        let live = self.live.iter();
        live.flat_map(|(table, pot)| pot.settle(table, now))
            .collect()
    }

    /// `places` : combien de places seront payées, ou [`EVEN`]. Tous misent pour le même
    /// partage.
    pub fn stake(
        &self,
        id: &str,
        table: &str,
        amount: u32,
        places: u8,
    ) -> Result<Option<Event>, Refusal> {
        let even = places == EVEN;
        let most = if even {
            games::MAX_WAGER
        } else {
            games::MAX_STAKE
        };
        let known = (1..=most).contains(&amount) && usize::from(places) <= games::PRIZES.len();
        if !known || !named(table) {
            return Err(Refusal::BadRequest);
        }
        if self.done.contains_key(table) {
            return Err(Refusal::PotClosed);
        }
        if let Some(pot) = self.live.get(table) {
            // Il redemande la preuve d'une mise déjà déposée.
            if let Some(me) = pot.players.iter().find(|p| p.id == id) {
                let same = pot.stake == amount && pot.places == places && !me.conceded;
                return if same {
                    Ok(None)
                } else {
                    Err(Refusal::PotClosed)
                };
            }
            let same = pot.stake == amount && pot.places == places;
            let seats = if even { CROWD } else { SEATS };
            // On n'entre pas dans ces jeux-là en cours de partie.
            let late = even && pot.started.is_some();
            if !same || late || pot.players.len() >= seats {
                return Err(Refusal::PotClosed);
            }
        }
        Ok(Some(Event::Staked {
            id: id.to_string(),
            table: table.to_string(),
            amount,
            places,
        }))
    }

    /// Remet une mise après avoir tout perdu. `entry` : laquelle, à partir de deux.
    /// La demander deux fois ne la paie qu'une.
    pub fn rebuy(&self, id: &str, table: &str, entry: u8) -> Result<Option<Event>, Refusal> {
        let pot = self.live.get(table).filter(|p| p.started.is_some());
        let pot = pot.ok_or(Refusal::PotClosed)?;
        let me = pot
            .players
            .iter()
            .find(|p| p.id == id && !p.conceded && p.late.is_none());
        let me = me.ok_or(Refusal::PotClosed)?;
        if entry >= 2 && entry == me.entries {
            return Ok(None);
        }
        let fits = pot.total().checked_add(pot.stake).is_some();
        if me.entries.checked_add(1) != Some(entry) || !fits {
            return Err(Refusal::PotClosed);
        }
        Ok(Some(Event::Restaked {
            id: id.to_string(),
            table: table.to_string(),
        }))
    }

    /// La mise de cette partie.
    pub fn price(&self, table: &str) -> u32 {
        self.live.get(table).map_or(0, |p| p.stake)
    }

    /// Reprend sa mise avant le début, ou avant que les autres l'aient comptée.
    pub fn unstake(&self, id: &str, table: &str) -> Vec<Event> {
        let mine = self.live.get(table).is_some_and(|pot| {
            let free = |p: &Player| pot.started.is_none() || p.late.is_some();
            pot.players.iter().any(|p| p.id == id && free(p))
        });
        let event = Event::Unstaked {
            id: id.to_string(),
            table: table.to_string(),
        };
        Vec::from_iter(mine.then_some(event))
    }

    /// Des nouvelles d'un joueur. `players` : combien jouent, une fois la partie
    /// commencée. S'il manque une mise, quelqu'un a repris la sienne. Un joueur qui
    /// compte tout le monde confirme ceux qui sont arrivés en cours de route.
    pub fn playing(&mut self, id: &str, table: &str, players: u8, now: u64) -> Vec<Event> {
        let Some(pot) = self.live.get_mut(table) else {
            return vec![];
        };
        let even = pot.places == EVEN;
        let Some(me) = pot.player(id) else {
            return vec![];
        };
        me.last = now;
        if even {
            // Il la croyait finie : elle continue.
            (me.claimed, me.order) = (None, None);
        }
        let known = !me.conceded && me.late.is_none();
        let table = table.to_string();
        if pot.started.is_some() {
            let late = pot.players.iter().any(|p| p.late.is_some());
            let all = usize::from(players) >= pot.players.len();
            return Vec::from_iter((known && late && all).then_some(Event::Admitted { table }));
        }
        if players == 0 {
            return vec![];
        }
        if pot.players.len() < 2 || pot.players.len() != usize::from(players) {
            return vec![Event::PotRefunded { table }];
        }
        vec![Event::PotStarted { table }]
    }

    pub fn concede(&mut self, id: &str, table: &str) -> Vec<Event> {
        let Some(pot) = self.live.get_mut(table) else {
            return vec![];
        };
        if pot.started.is_none() || pot.player(id).is_some_and(|p| p.late.is_some()) {
            return self.unstake(id, table);
        }
        let open = pot.player(id).is_some_and(|p| !p.conceded);
        let event = Event::Conceded {
            id: id.to_string(),
            table: table.to_string(),
        };
        Vec::from_iter(open.then_some(event))
    }

    pub fn claim(&mut self, id: &str, table: &str, now: u64) {
        let pot = self.live.get_mut(table).filter(|p| p.started.is_some());
        if let Some(me) = pot.and_then(|p| p.player(id)) {
            me.last = now;
            me.claimed.get_or_insert(now);
        }
    }

    /// La partie est finie : ses premiers, dans l'ordre, d'après cette personne.
    pub fn rank(&mut self, id: &str, table: &str, order: Vec<String>, now: u64) {
        let pot = self.live.get_mut(table);
        let pot = pot.filter(|p| p.started.is_some() && p.places != 1);
        let most = pot.as_ref().map_or(0, |p| match p.places {
            EVEN => p.players.len(),
            _ => games::PRIZES.len(),
        });
        let fits = order.len() <= most && order.iter().all(|id| id.len() <= 128);
        if let Some(me) = pot.filter(|_| fits).and_then(|p| p.player(id)) {
            me.last = now;
            me.claimed.get_or_insert(now);
            me.order = Some(order);
        }
    }

    /// Où en est la mise de cette personne.
    pub fn view(&self, id: &str, table: &str) -> Option<Stake> {
        let (fate, pot, mine, won) = if let Some(pot) = self.live.get(table) {
            let me = pot.players.iter().find(|p| p.id == id)?;
            let fate = match pot.started {
                None => Fate::Open,
                Some(_) => Fate::Playing,
            };
            (fate, pot.total(), pot.stake * u32::from(me.entries), 0)
        } else {
            let done = self.done.get(table)?;
            let (_, entries) = done.players.iter().find(|p| p.0 == id)?;
            let won = done.to.iter().find(|(to, _)| to == id);
            let fate = match won {
                _ if done.to.is_empty() => Fate::Refunded,
                Some(_) => Fate::Won,
                None => Fate::Lost,
            };
            let mine = done.stake * u32::from(*entries);
            (fate, done.pot, mine, won.map_or(0, |(_, n)| *n))
        };
        Some(Stake {
            table: table.to_string(),
            fate,
            pot,
            mine,
            won,
        })
    }
}

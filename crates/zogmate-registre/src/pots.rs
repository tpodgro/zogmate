//! Les mises d'une partie, gardées ici jusqu'à ce qu'elle finisse.
//!
//! Le registre ne voit pas la partie et ne croit personne sur parole, pas même
//! le serveur où elle se joue. Un perdant dit qu'il a perdu ; le pot va à celui
//! qui reste. Si quelqu'un réclame alors qu'un autre joue encore, tout le monde
//! retrouve sa mise. Tricher peut donc annuler une mise, jamais prendre celle
//! d'un autre.

use crate::ledger::{Event, Refusal};
use crate::rules;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Une application envoie une nouvelle par minute pendant la partie. Au-delà de
/// ce silence, un joueur ne s'oppose plus à celui qui réclame.
const SILENT: u64 = 300;
/// Une réclamation à laquelle quelqu'un s'oppose encore est annulée.
const DISPUTE: u64 = 900;
/// Plus personne ne donne de nouvelles, avant le début, puis pendant la partie.
const FORGOTTEN: u64 = 600;
const DESERTED: u64 = 900;
const LONGEST: u64 = 12 * 3600;
/// Le sort d'une partie finie se sait encore quelque temps.
const REMEMBERED: u64 = rules::DAY;
/// Parties où une même personne peut avoir une mise.
const AT_ONCE: usize = 3;
/// Places autour d'une table.
const SEATS: usize = 8;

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stake {
    pub table: String,
    pub fate: Fate,
    /// Tout ce qui est misé, ou l'a été.
    pub pot: u32,
}

#[derive(Debug, Clone)]
struct Player {
    /// Vide : son compte est effacé.
    id: String,
    conceded: bool,
    last: u64,
    claimed: Option<u64>,
}

#[derive(Debug, Clone)]
struct Pot {
    stake: u32,
    players: Vec<Player>,
    started: Option<u64>,
}

impl Pot {
    fn total(&self) -> u32 {
        self.stake * self.players.len() as u32
    }

    fn player(&mut self, id: &str) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.id == id)
    }

    /// Ce qui se règle maintenant.
    fn settle(&self, table: &str, now: u64) -> Vec<Event> {
        let table = table.to_string();
        let quiet = |p: &&Player, time| now.saturating_sub(p.last) >= time;
        let Some(started) = self.started else {
            let gone = self.players.iter().filter(|p| quiet(p, FORGOTTEN));
            let back = |p: &Player| Event::Unstaked {
                id: p.id.clone(),
                table: table.clone(),
            };
            return gone.map(back).collect();
        };
        let active: Vec<&Player> = self.players.iter().filter(|p| !p.conceded).collect();
        let pay = |p: &Player| {
            vec![Event::PotPaid {
                table: table.clone(),
                to: p.id.clone(),
                amount: self.total(),
            }]
        };
        if let [last] = active[..] {
            return pay(last);
        }
        let mut claims = active.iter().filter_map(|p| Some((*p, p.claimed?)));
        let first = claims.next();
        if let Some((winner, _)) = first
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
        vec![]
    }
}

/// Une partie finie.
#[derive(Debug, Clone)]
struct Done {
    at: u64,
    /// Vide : tout a été rendu.
    to: Option<String>,
    pot: u32,
    players: Vec<String>,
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
            Event::Staked { id, table, amount } => {
                let pot = self.live.entry(table.clone()).or_insert_with(|| Pot {
                    stake: *amount,
                    players: vec![],
                    started: None,
                });
                pot.players.push(Player {
                    id: id.clone(),
                    conceded: id.is_empty(),
                    last: at,
                    claimed: None,
                });
                vec![(id.clone(), -i64::from(*amount))]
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
            Event::Conceded { id, table } => {
                if let Some(p) = self.live.get_mut(table).and_then(|p| p.player(id)) {
                    p.conceded = true;
                }
                vec![]
            }
            Event::PotPaid { table, to, amount } => {
                self.finish(at, table, Some(to.clone()));
                vec![(to.clone(), i64::from(*amount))]
            }
            Event::PotRefunded { table } => {
                let stake = self.live.get(table).map_or(0, |p| i64::from(p.stake));
                let back = self.finish(at, table, None).into_iter();
                back.map(|id| (id, stake)).collect()
            }
            _ => vec![],
        }
    }

    fn finish(&mut self, at: u64, table: &str, to: Option<String>) -> Vec<String> {
        let Some(pot) = self.live.remove(table) else {
            return vec![];
        };
        let total = pot.total();
        let players: Vec<String> = pot.players.into_iter().map(|p| p.id).collect();
        self.done.retain(|_, d| d.at + REMEMBERED > at);
        let done = Done {
            at,
            to,
            pot: total,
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

    pub fn stake(&self, id: &str, table: &str, amount: u32) -> Result<Option<Event>, Refusal> {
        let known = zogmate_proto::games::STAKES.contains(&amount) && amount > 0;
        if !known || table.len() != 64 || !table.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Refusal::BadRequest);
        }
        if self.done.contains_key(table) {
            return Err(Refusal::PotClosed);
        }
        if let Some(pot) = self.live.get(table) {
            // Il redemande la preuve d'une mise déjà déposée.
            if pot.players.iter().any(|p| p.id == id) && pot.stake == amount {
                return Ok(None);
            }
            if pot.started.is_some() || pot.stake != amount || pot.players.len() >= SEATS {
                return Err(Refusal::PotClosed);
            }
        }
        let mine = |p: &&Pot| p.players.iter().any(|p| p.id == id);
        if self.live.values().filter(mine).count() >= AT_ONCE {
            return Err(Refusal::StakedEnough);
        }
        Ok(Some(Event::Staked {
            id: id.to_string(),
            table: table.to_string(),
            amount,
        }))
    }

    /// Reprend sa mise avant le début.
    pub fn unstake(&self, id: &str, table: &str) -> Vec<Event> {
        let pot = self.live.get(table).filter(|p| p.started.is_none());
        let mine = pot.is_some_and(|p| p.players.iter().any(|p| p.id == id));
        let event = Event::Unstaked {
            id: id.to_string(),
            table: table.to_string(),
        };
        Vec::from_iter(mine.then_some(event))
    }

    /// Des nouvelles d'un joueur. `players` : combien jouent, une fois la partie
    /// commencée. S'il manque une mise, quelqu'un a repris la sienne.
    pub fn playing(&mut self, id: &str, table: &str, players: u8, now: u64) -> Vec<Event> {
        let Some(pot) = self.live.get_mut(table) else {
            return vec![];
        };
        let Some(me) = pot.player(id) else {
            return vec![];
        };
        me.last = now;
        let table = table.to_string();
        if players == 0 || pot.started.is_some() {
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
        if pot.started.is_none() {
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

    /// Où en est la mise de cette personne.
    pub fn view(&self, id: &str, table: &str) -> Option<Stake> {
        let (fate, pot) = if let Some(pot) = self.live.get(table) {
            pot.players.iter().find(|p| p.id == id)?;
            let fate = match pot.started {
                None => Fate::Open,
                Some(_) => Fate::Playing,
            };
            (fate, pot.total())
        } else {
            let done = self.done.get(table)?;
            done.players.iter().find(|p| *p == id)?;
            let fate = match &done.to {
                None => Fate::Refunded,
                Some(to) if to == id => Fate::Won,
                Some(_) => Fate::Lost,
            };
            (fate, done.pot)
        };
        Some(Stake {
            table: table.to_string(),
            fate,
            pot,
        })
    }
}

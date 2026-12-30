//! Ce que chacun apporte à une table de cashgame, gardé ici jusqu'à son départ.
//!
//! Comme pour un tournoi (voir `pots`), le registre ne voit pas la partie. Après
//! chaque coup, l'application de chaque joueur lui envoie les comptes de la table :
//! ce que chacun a gagné ou perdu depuis son arrivée. Ils comptent quand tous les
//! joueurs présents ont envoyé les mêmes. Celui qui refuse peut donc annuler un
//! coup perdu, jamais prendre les Sparks d'un autre.

use crate::ledger::{Event, Refusal};
use crate::pots::{Fate, Stake};
use crate::rules;
use std::collections::BTreeMap;

/// Au-delà de ce silence, on n'attend plus quelqu'un pour régler un coup.
const SILENT: u64 = 300;
/// Celui qui part attend au plus ce temps que les autres confirment son dernier
/// coup. Un joueur muet depuis aussi longtemps est parti.
const DISPUTE: u64 = 900;
/// Une table vide se sait encore quelque temps.
const REMEMBERED: u64 = rules::DAY;
/// Comptes gardés par joueur, en attendant ceux des autres.
const KEPT: usize = 6;
/// Personnes qui peuvent passer à une même table.
const MOST: usize = 64;

/// Gains et pertes, par identité. Leur somme est nulle.
pub type Nets = Vec<(String, i64)>;

#[derive(Debug, Clone, Default)]
struct Seat {
    /// Vide : son compte est effacé.
    id: String,
    brought: u32,
    net: i64,
    taken: i64,
    /// Ce que son dernier départ lui a rendu.
    paid: u32,
    last: u64,
    /// Depuis quand il attend ses Sparks pour partir.
    out: Option<u64>,
    /// Les comptes qu'il a envoyés, par nombre de coups.
    said: BTreeMap<u32, BTreeMap<String, i64>>,
}

impl Seat {
    /// Ce qui lui revient, avec ce gain ou cette perte.
    fn left(&self, net: i64) -> i64 {
        i64::from(self.brought) + net - self.taken
    }

    fn balance(&self) -> u32 {
        u32::try_from(self.left(self.net)).unwrap_or(0)
    }

    /// Son avis sur ces comptes. Parti avant ce coup, il n'a plus rien gagné ni
    /// perdu depuis.
    fn agrees(&self, hand: u32, books: &BTreeMap<String, i64>) -> bool {
        if let Some(mine) = self.said.get(&hand) {
            return mine == books;
        }
        let net = |b: &BTreeMap<String, i64>| b.get(&self.id).copied().unwrap_or(0);
        match self.said.last_key_value() {
            Some((last, mine)) if *last < hand => self.out.is_some() && net(mine) == net(books),
            Some(_) => false,
            None => self.out.is_some() && net(books) == self.net,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Table {
    /// Coups réglés.
    hand: u32,
    seats: Vec<Seat>,
    touched: u64,
}

impl Table {
    fn seat(&mut self, id: &str) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|s| s.id == id)
    }

    /// Ces comptes, rangés par place. Rien s'ils ne tiennent pas debout.
    fn fit(&self, books: &BTreeMap<String, i64>) -> Option<Vec<i64>> {
        let mut nets = vec![0i64; self.seats.len()];
        for (id, net) in books {
            let at = self.seats.iter().position(|s| s.id == *id);
            // Quelqu'un dont le compte est effacé : ses pertes restent à la table.
            let gone = || self.seats.iter().position(|s| s.id.is_empty());
            nets[at.or_else(gone)?] += net;
        }
        let fair = nets.iter().sum::<i64>() == 0;
        let able = self.seats.iter().zip(&nets).all(|(s, n)| s.left(*n) >= 0);
        (fair && able).then_some(nets)
    }

    /// Les derniers comptes sur lesquels tout le monde est d'accord.
    fn agreed(&self, now: u64) -> Option<(u32, &BTreeMap<String, i64>)> {
        let quiet = |s: &Seat| now.saturating_sub(s.last) >= SILENT;
        let counts = |s: &&Seat| !s.id.is_empty() && s.balance() > 0;
        // Le silence passe pour un accord, sauf chez qui a déjà dit autre chose :
        // partir sans attendre ne laisse personne changer ses comptes.
        let fine = |s: &Seat, hand: u32, books: &BTreeMap<String, i64>| {
            s.agrees(hand, books) || quiet(s) && !s.said.contains_key(&hand)
        };
        let newer = self.seats.iter().flat_map(|s| &s.said);
        let newer = newer.filter(|(hand, _)| **hand > self.hand);
        let good = newer.filter(|(hand, books)| {
            (self.seats.iter().filter(counts)).all(|s| fine(s, **hand, books))
                && self.fit(books).is_some()
        });
        good.map(|(h, b)| (*h, b)).max_by_key(|(h, _)| *h)
    }

    fn settle(&self, table: &str, now: u64) -> Vec<Event> {
        if let Some((hand, books)) = self.agreed(now) {
            return vec![Event::Booked {
                table: table.to_string(),
                hand,
                nets: books.iter().map(|(id, n)| (id.clone(), *n)).collect(),
            }];
        }
        let due = |s: &&Seat| {
            let settled = s.said.keys().next_back().is_none_or(|h| *h <= self.hand);
            let leaves = |at: u64| settled || now.saturating_sub(at) >= DISPUTE;
            let gone = now.saturating_sub(s.last) >= DISPUTE;
            !s.id.is_empty() && s.balance() > 0 && (gone || s.out.is_some_and(leaves))
        };
        let pay = |s: &Seat| Event::Cashed {
            id: s.id.clone(),
            table: table.to_string(),
            amount: s.balance(),
        };
        self.seats.iter().filter(due).map(pay).collect()
    }
}

#[derive(Debug, Default)]
pub(crate) struct Tables {
    live: BTreeMap<String, Table>,
    /// Le temps d'arrêt du registre ne compte comme un silence pour personne.
    awake: bool,
}

impl Tables {
    /// Rejoue un mouvement. Rend ce que chaque compte gagne ou perd.
    pub fn apply(&mut self, at: u64, event: &Event) -> Vec<(String, i64)> {
        match event {
            Event::Caved { id, table, amount } => {
                self.live.retain(|_, t| {
                    t.touched + REMEMBERED > at || t.seats.iter().any(|s| s.balance() > 0)
                });
                let t = self.live.entry(table.clone()).or_default();
                t.touched = at;
                if t.seat(id).is_none() {
                    t.seats.push(Seat {
                        id: id.clone(),
                        ..Seat::default()
                    });
                }
                if let Some(s) = t.seat(id) {
                    s.brought += amount;
                    (s.last, s.out) = (at, None);
                }
                vec![(id.clone(), -i64::from(*amount))]
            }
            Event::Booked { table, hand, nets } => {
                let Some(t) = self.live.get_mut(table) else {
                    return vec![];
                };
                (t.hand, t.touched) = (*hand, at);
                let mut books = BTreeMap::new();
                for (id, net) in nets {
                    *books.entry(id.clone()).or_insert(0) += net;
                }
                if let Some(nets) = t.fit(&books) {
                    for (s, net) in t.seats.iter_mut().zip(nets) {
                        s.net = net;
                    }
                }
                vec![]
            }
            Event::Cashed { id, table, amount } => {
                if let Some(t) = self.live.get_mut(table) {
                    t.touched = at;
                    if let Some(s) = t.seat(id) {
                        s.taken += i64::from(*amount);
                        (s.paid, s.out) = (*amount, s.out.or(Some(at)));
                    }
                }
                vec![(id.clone(), i64::from(*amount))]
            }
            _ => vec![],
        }
    }

    /// Les nouvelles déjà reçues, que le journal ne garde pas.
    pub fn take_over(&mut self, old: &Tables) {
        self.awake = old.awake;
        for (table, t) in &mut self.live {
            for s in &mut t.seats {
                let was = old.live.get(table).map_or(&[][..], |t| &t.seats);
                if let Some(was) = was.iter().find(|w| w.id == s.id) {
                    (s.last, s.out, s.said) = (was.last, was.out, was.said.clone());
                }
            }
        }
    }

    /// Ce qui se règle tout seul à cette heure.
    pub fn settle(&mut self, now: u64) -> Vec<Event> {
        if !self.awake {
            self.awake = true;
            for s in self.live.values_mut().flat_map(|t| &mut t.seats) {
                s.last = now;
            }
        }
        let live = self.live.iter();
        live.flat_map(|(table, t)| t.settle(table, now)).collect()
    }

    /// Apporte des Sparks. `before` : ce que la table compte déjà pour moi. Si le
    /// registre en sait plus, une preuve s'est perdue : il la redonne.
    pub fn bring(
        &self,
        id: &str,
        table: &str,
        amount: u32,
        before: u32,
    ) -> Result<Option<Event>, Refusal> {
        let known = (1..=zogmate_proto::games::MAX_STAKE).contains(&amount);
        if !known || table.len() != 64 || !table.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Refusal::BadRequest);
        }
        let t = self.live.get(table);
        let mine = t.and_then(|t| t.seats.iter().find(|s| s.id == id));
        let brought = mine.map_or(0, |s| s.brought);
        if brought > before {
            return Ok(None);
        }
        let full = mine.is_none() && t.is_some_and(|t| t.seats.len() >= MOST);
        if brought < before || full || brought.checked_add(amount).is_none() {
            return Err(Refusal::PotClosed);
        }
        Ok(Some(Event::Caved {
            id: id.to_string(),
            table: table.to_string(),
            amount,
        }))
    }

    /// Les comptes de la table après `hand` coups, d'après un joueur. `leaves` : il
    /// s'en va.
    pub fn books(
        &mut self,
        id: &str,
        table: &str,
        hand: u32,
        nets: Nets,
        leaves: bool,
        now: u64,
    ) -> Result<(), Refusal> {
        let sane = |(id, n): &(String, i64)| id.len() <= 64 && n.unsigned_abs() < 1 << 40;
        if nets.len() > MOST || !nets.iter().all(sane) {
            return Err(Refusal::BadRequest);
        }
        let Some(t) = self.live.get_mut(table) else {
            return Ok(());
        };
        let settled = t.hand;
        let Some(s) = t.seat(id) else {
            return Ok(());
        };
        s.last = now;
        if hand > settled {
            s.said
                .insert(hand, nets.into_iter().filter(|(_, n)| *n != 0).collect());
        }
        s.said.retain(|h, _| *h > settled);
        while s.said.len() > KEPT {
            s.said.pop_first();
        }
        if leaves {
            s.out.get_or_insert(now);
        } else if s.balance() > 0 {
            s.out = None;
        }
        Ok(())
    }

    /// Où en est cette personne.
    pub fn view(&self, id: &str, table: &str) -> Option<Stake> {
        let s = self.live.get(table)?.seats.iter().find(|s| s.id == id)?;
        let done = s.out.is_some() && s.balance() == 0;
        Some(Stake {
            table: table.to_string(),
            won: 0,
            fate: if done { Fate::Cashed } else { Fate::Playing },
            pot: if done { s.paid } else { s.balance() },
            mine: s.brought,
        })
    }
}

//! La porte du serveur : ce qu'une connexion peut coûter avant de s'être présentée.
//!
//! Une machine qui frappe sans cesse ferait calculer au serveur une poignée de main
//! chiffrée à chaque fois. Chaque foyer a donc droit à un nombre de tentatives. Une
//! adresse de départ peut aussi être inventée : dès que ça se bouscule, l'arrivant
//! doit d'abord prouver la sienne (QUIC « Retry »), ce qui ne coûte presque rien au
//! serveur. Celui qui emprunte l'adresse d'un autre ne lui ferme pas la porte : les
//! essais prouvés et les autres sont comptés à part.

use crate::visitor::home;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Arrivées d'un même foyer acceptées d'un coup : tout un groupe qui revient
/// après un redémarrage, par exemple.
const BURST: f64 = 30.0;
/// Puis tant par seconde.
const PER_SECOND: f64 = 1.0;
/// Arrivées en cours à partir desquelles chacun doit prouver son adresse.
const BUSY: usize = 16;
/// Arrivées en cours au maximum.
const MOST: usize = 256;
/// Foyers suivis au maximum.
const HOMES: usize = 10_000;

#[derive(Default)]
pub struct Door {
    pending: AtomicUsize,
    tries: Mutex<HashMap<(IpAddr, bool), Tries>>,
}

struct Tries {
    left: f64,
    at: Instant,
}

impl Tries {
    fn refill(&mut self, now: Instant) {
        let gone = now.saturating_duration_since(self.at).as_secs_f64();
        self.left = (self.left + gone * PER_SECOND).min(BURST);
        self.at = now;
    }
}

pub enum Answer {
    Enter(Pending),
    /// Qu'il prouve d'abord son adresse.
    Prove,
    Refuse,
}

/// Une arrivée en cours, jusqu'à ce que la personne soit entrée ou repartie.
pub struct Pending(Arc<Door>);

impl Drop for Pending {
    fn drop(&mut self) {
        self.0.pending.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Door {
    /// Quelqu'un frappe. `proven` : son adresse est vérifiée.
    pub fn knock(self: &Arc<Self>, from: IpAddr, proven: bool, now: Instant) -> Answer {
        let no = if proven {
            Answer::Refuse
        } else {
            Answer::Prove
        };
        let most = if proven { MOST } else { BUSY };
        if self.pending.load(Ordering::Relaxed) >= most || !self.spend(from, proven, now) {
            return no;
        }
        self.pending.fetch_add(1, Ordering::Relaxed);
        Answer::Enter(Pending(self.clone()))
    }

    fn spend(&self, from: IpAddr, proven: bool, now: Instant) -> bool {
        let mut tries = self.tries.lock().unwrap_or_else(|e| e.into_inner());
        let key = (home(from), proven);
        if tries.len() >= HOMES && !tries.contains_key(&key) {
            tries.retain(|_, t| {
                t.refill(now);
                t.left < BURST
            });
            if tries.len() >= HOMES {
                return false;
            }
        }
        let t = tries.entry(key).or_insert(Tries {
            left: BURST,
            at: now,
        });
        t.refill(now);
        if t.left < 1.0 {
            return false;
        }
        t.left -= 1.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ip(n: u8) -> IpAddr {
        [192, 0, 2, n].into()
    }

    fn enters(door: &Arc<Door>, from: IpAddr, proven: bool, now: Instant) -> bool {
        matches!(door.knock(from, proven, now), Answer::Enter(_))
    }

    #[test]
    fn a_home_that_insists_is_refused_then_forgiven() {
        let (door, now) = (Arc::new(Door::default()), Instant::now());
        let got = (0..100).filter(|_| enters(&door, ip(1), true, now)).count();
        assert_eq!(got, BURST as usize);
        assert!(matches!(door.knock(ip(1), true, now), Answer::Refuse));
        // Les autres n'en souffrent pas.
        assert!(enters(&door, ip(2), true, now));
        assert!(enters(&door, ip(1), true, now + Duration::from_secs(2)));
    }

    #[test]
    fn a_borrowed_address_does_not_lock_its_owner_out() {
        let (door, now) = (Arc::new(Door::default()), Instant::now());
        while enters(&door, ip(1), false, now) {}
        assert!(matches!(door.knock(ip(1), false, now), Answer::Prove));
        assert!(enters(&door, ip(1), true, now));
    }

    #[test]
    fn a_crowd_must_prove_its_addresses_and_is_bounded() {
        let (door, now) = (Arc::new(Door::default()), Instant::now());
        let mut inside = vec![];
        let mut asked = 0;
        for n in 0..=255 {
            match door.knock(ip(n), false, now) {
                Answer::Enter(p) => inside.push(p),
                Answer::Prove => asked += 1,
                Answer::Refuse => panic!("il peut encore prouver son adresse"),
            }
        }
        assert_eq!((inside.len(), asked), (BUSY, 256 - BUSY));
        for n in 0..=255 {
            for _ in 0..2 {
                if let Answer::Enter(p) = door.knock(ip(n), true, now) {
                    inside.push(p);
                }
            }
        }
        assert_eq!(inside.len(), MOST);
        inside.clear();
        assert!(enters(&door, ip(1), false, now));
    }

    #[test]
    fn invented_addresses_do_not_fill_the_memory() {
        let (door, now) = (Arc::new(Door::default()), Instant::now());
        for n in 0..HOMES as u32 + 500 {
            door.knock(std::net::Ipv4Addr::from_bits(n).into(), false, now);
        }
        assert_eq!(door.tries.lock().unwrap().len(), HOMES);
        // Le calme revenu, la place se libère.
        assert!(enters(&door, ip(1), false, now + Duration::from_secs(60)));
        assert_eq!(door.tries.lock().unwrap().len(), 1);
    }
}

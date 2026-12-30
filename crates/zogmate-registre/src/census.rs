//! Combien de serveurs Zogmate sont allumés, sur un PC ou sur un VPS.
//!
//! Chacun se signale toutes les cinq minutes avec un numéro tiré au hasard à son
//! démarrage. Tout reste en mémoire : rien n'est écrit, et un serveur qui se tait
//! est oublié.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};

/// Deux nouvelles manquées, et un peu de marge.
pub const FORGET: u64 = 660;
/// Serveurs comptés pour une même adresse : personne ne gonfle le total seul.
pub const PER_ADDRESS: usize = 10;
const MAX: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Pc,
    Vps,
}

#[derive(Debug, Deserialize)]
pub struct News {
    pub id: String,
    pub place: Place,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Servers {
    pub pc: usize,
    pub vps: usize,
}

struct Seen {
    last: u64,
    place: Place,
    from: IpAddr,
}

#[derive(Default)]
pub struct Census {
    seen: HashMap<String, Seen>,
}

/// En IPv6, un foyer a tout un bloc d'adresses : on retient le bloc.
pub(crate) fn home(from: IpAddr) -> IpAddr {
    match from.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() >> 64 << 64).into(),
        v4 => v4,
    }
}

impl Census {
    fn forget(&mut self, now: u64) {
        self.seen
            .retain(|_, s| now.saturating_sub(s.last) <= FORGET);
    }

    /// Note qu'un serveur est allumé. Faux : trop de serveurs à cette adresse.
    pub fn note(&mut self, news: News, from: IpAddr, now: u64) -> bool {
        let from = home(from);
        if !self.seen.contains_key(&news.id) {
            self.forget(now);
            let near = self.seen.values().filter(|s| s.from == from).count();
            if near >= PER_ADDRESS || self.seen.len() >= MAX {
                return false;
            }
        }
        let place = news.place;
        let last = now;
        self.seen.insert(news.id, Seen { last, place, from });
        true
    }

    pub fn count(&mut self, now: u64) -> Servers {
        self.forget(now);
        let pc = self.seen.values().filter(|s| s.place == Place::Pc).count();
        Servers {
            pc,
            vps: self.seen.len() - pc,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn news(id: usize, place: Place) -> News {
        News {
            id: id.to_string(),
            place,
        }
    }

    #[test]
    fn a_silent_server_is_forgotten() {
        let mut c = Census::default();
        let ip = "192.0.2.1".parse().unwrap();
        assert!(c.note(news(1, Place::Pc), ip, 1000));
        assert!(c.note(news(2, Place::Vps), ip, 1000));
        assert!(c.note(news(2, Place::Vps), ip, 1300));
        assert_eq!(c.count(1300), Servers { pc: 1, vps: 1 });
        assert_eq!(c.count(1001 + FORGET), Servers { pc: 0, vps: 1 });
    }

    #[test]
    fn one_address_cannot_inflate_the_count() {
        let mut c = Census::default();
        for i in 0..50 {
            let ip = format!("2001:db8::{i:x}").parse().unwrap();
            assert_eq!(c.note(news(i, Place::Pc), ip, 1000), i < PER_ADDRESS);
        }
        let other = "2001:db8:0:1::1".parse().unwrap();
        assert!(c.note(news(99, Place::Pc), other, 1000));
        assert_eq!(c.count(1000).pc, PER_ADDRESS + 1);
    }
}

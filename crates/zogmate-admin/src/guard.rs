//! Qui peut entrer, et jusqu'à quand.
//!
//! Tout vit en mémoire : redémarrer le panel ferme les sessions.

use crate::access::Access;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use zogmate_registre::{hex, random_code};

/// Essais ratés par adresse, par quart d'heure.
const TRIES: u32 = 10;
const WINDOW: u64 = 900;
/// Codes faux accompagnés de la bonne clé avant de fermer la porte une heure :
/// quelqu'un a la clé et cherche le code. Sans la clé, personne ne peut
/// provoquer cette fermeture.
const WRONG_CODES: u32 = 5;
const LOCK: u64 = 3_600;
/// Une session se ferme sans activité, et de toute façon au bout de la journée.
const IDLE: u64 = 1_800;
const LONGEST: u64 = 12 * 3_600;
/// Après un code du téléphone, durée pendant laquelle on peut changer des choses.
const FRESH: u64 = 600;
const MAX_SESSIONS: usize = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    Open(String),
    /// Clé ou code faux : on ne dit pas lequel.
    Refused,
    TooMany,
}

struct Session {
    since: u64,
    seen: u64,
    confirmed: u64,
    wrong: u32,
    mark: String,
}

#[derive(Default)]
pub struct Guard {
    window: u64,
    tries: HashMap<IpAddr, u32>,
    wrong_codes: u32,
    locked: u64,
    last_step: u64,
    sessions: HashMap<String, Session>,
    /// Essais refusés depuis le démarrage, et le dernier.
    pub refused: u64,
    pub last_refused: u64,
}

/// Une maison a toute une plage en IPv6 : on compte la plage.
fn place(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let bits = v6.to_bits() >> 64 << 64;
            IpAddr::V6(bits.into())
        }
        v4 => v4,
    }
}

/// On garde l'empreinte des jetons, pas les jetons.
fn digest(token: &str) -> String {
    hex(&Sha256::digest(token))
}

impl Guard {
    pub fn enter(
        &mut self,
        access: &Access,
        key: &str,
        code: &str,
        from: IpAddr,
        now: u64,
    ) -> Entry {
        if self.window != now / WINDOW {
            self.window = now / WINDOW;
            self.tries.clear();
        }
        let tries = self.tries.entry(place(from)).or_default();
        if *tries >= TRIES {
            return Entry::TooMany;
        }
        let known = access.is_key(key);
        let step = access.check_code(code, now, self.last_step);
        let open = now >= self.locked;
        if let (true, true, Some(step)) = (known, open, step) {
            self.last_step = step;
            self.wrong_codes = 0;
            return Entry::Open(self.start(access, now));
        }
        *tries += 1;
        self.refused += 1;
        self.last_refused = now;
        if known && open {
            self.wrong_codes += 1;
            tracing::warn!("bonne clé, mais code faux");
            if self.wrong_codes >= WRONG_CODES {
                self.wrong_codes = 0;
                self.locked = now + LOCK;
                tracing::warn!("connexion fermée pendant une heure");
            }
        }
        Entry::Refused
    }

    fn start(&mut self, access: &Access, now: u64) -> String {
        self.sessions
            .retain(|_, s| now < s.seen + IDLE && now < s.since + LONGEST);
        while self.sessions.len() >= MAX_SESSIONS {
            let oldest = self.sessions.iter().min_by_key(|(_, s)| s.seen);
            let Some(token) = oldest.map(|(t, _)| t.clone()) else {
                break;
            };
            self.sessions.remove(&token);
        }
        let token = random_code(52);
        self.sessions.insert(
            digest(&token),
            Session {
                since: now,
                seen: now,
                confirmed: now,
                wrong: 0,
                mark: access.mark().to_string(),
            },
        );
        token
    }

    fn session(&mut self, access: &Access, token: &str, now: u64) -> Option<&mut Session> {
        let token = digest(token);
        let alive = self.sessions.get(&token).is_some_and(|s| {
            now < s.seen + IDLE && now < s.since + LONGEST && s.mark == access.mark()
        });
        if !alive {
            self.sessions.remove(&token);
        }
        self.sessions.get_mut(&token)
    }

    /// La session est ouverte : on note son activité.
    pub fn is_in(&mut self, access: &Access, token: &str, now: u64) -> bool {
        let session = self.session(access, token, now);
        session.map(|s| s.seen = now).is_some()
    }

    /// Un code du téléphone a été donné il y a peu.
    pub fn is_fresh(&mut self, access: &Access, token: &str, now: u64) -> bool {
        self.session(access, token, now)
            .is_some_and(|s| now < s.confirmed + FRESH)
    }

    /// Nouveau code du téléphone, avant un changement. Cinq erreurs ferment la
    /// session.
    pub fn confirm(&mut self, access: &Access, token: &str, code: &str, now: u64) -> bool {
        let step = access.check_code(code, now, self.last_step);
        let Some(session) = self.session(access, token, now) else {
            return false;
        };
        if let Some(step) = step {
            (session.confirmed, session.wrong) = (now, 0);
            self.last_step = step;
            return true;
        }
        session.wrong += 1;
        if session.wrong >= WRONG_CODES {
            self.leave(token);
        }
        false
    }

    pub fn leave(&mut self, token: &str) {
        self.sessions.remove(&digest(token));
    }

    pub fn leave_all(&mut self) {
        self.sessions.clear();
    }

    pub fn sessions(&self, now: u64) -> usize {
        let open = self.sessions.values();
        open.filter(|s| now < s.seen + IDLE && now < s.since + LONGEST)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn ip(n: u8) -> IpAddr {
        IpAddr::from([192, 0, 2, n])
    }

    fn enter(g: &mut Guard, a: &Access, key: &str, now: u64) -> Option<String> {
        match g.enter(a, key, &a.code_at(now), ip(1), now) {
            Entry::Open(token) => Some(token),
            _ => None,
        }
    }

    #[test]
    fn both_the_key_and_the_code_are_needed() {
        let (a, key) = Access::generate();
        let mut g = Guard::default();
        assert_eq!(g.enter(&a, &key, "", ip(1), NOW), Entry::Refused);
        assert!(enter(&mut g, &a, "autre", NOW).is_none());
        let token = enter(&mut g, &a, &key, NOW).unwrap();
        assert!(g.is_in(&a, &token, NOW) && !g.is_in(&a, "autre", NOW));
        // Le même code ne sert pas deux fois.
        assert!(enter(&mut g, &a, &key, NOW).is_none());
        assert_eq!(g.refused, 3);
    }

    #[test]
    fn guessing_is_slowed_down_per_place() {
        let (a, key) = Access::generate();
        let mut g = Guard::default();
        for _ in 0..TRIES {
            assert_eq!(g.enter(&a, "x", "0", ip(9), NOW), Entry::Refused);
        }
        let code = a.code_at(NOW);
        assert_eq!(g.enter(&a, &key, &code, ip(9), NOW), Entry::TooMany);
        // Une autre adresse n'est pas gênée, et l'attente a une fin.
        assert!(enter(&mut g, &a, &key, NOW).is_some());
        assert_eq!(g.enter(&a, "x", "0", ip(9), NOW + WINDOW), Entry::Refused);
        let near = |s: &str| place(s.parse().unwrap());
        assert_eq!(near("2001:db8::1"), near("2001:db8::ffff:2"));
        assert_ne!(near("2001:db8::1"), near("2001:db8:0:1::1"));
        assert_eq!(near("::ffff:192.0.2.1"), ip(1));
    }

    #[test]
    fn a_stolen_key_closes_the_door() {
        let (a, key) = Access::generate();
        let mut g = Guard::default();
        for n in 0..WRONG_CODES {
            let entry = g.enter(&a, &key, "x", ip(n as u8 + 2), NOW);
            assert_eq!(entry, Entry::Refused);
        }
        assert!(enter(&mut g, &a, &key, NOW + LOCK - 1).is_none());
        assert!(enter(&mut g, &a, &key, NOW + LOCK + 60).is_some());
    }

    #[test]
    fn sessions_end() {
        let (a, key) = Access::generate();
        let mut g = Guard::default();
        let token = enter(&mut g, &a, &key, NOW).unwrap();
        // Toujours active, elle finit quand même.
        let mut now = NOW;
        while now + IDLE - 1 < NOW + LONGEST {
            now += IDLE - 1;
            assert!(g.is_in(&a, &token, now));
        }
        assert!(!g.is_in(&a, &token, NOW + LONGEST));
        let token = enter(&mut g, &a, &key, now + LONGEST).unwrap();
        assert!(!g.is_in(&a, &token, now + LONGEST + IDLE));
        // Remplacer l'accès ferme tout.
        let later = now + 2 * LONGEST;
        let token = enter(&mut g, &a, &key, later).unwrap();
        assert!(!g.is_in(&Access::generate().0, &token, later));
        assert!(!g.is_in(&a, &token, later));
    }

    #[test]
    fn changes_need_a_recent_code() {
        let (a, key) = Access::generate();
        let mut g = Guard::default();
        let token = enter(&mut g, &a, &key, NOW).unwrap();
        assert!(g.is_fresh(&a, &token, NOW + FRESH - 1));
        let now = NOW + FRESH;
        assert!(g.is_in(&a, &token, now) && !g.is_fresh(&a, &token, now));
        assert!(!g.confirm(&a, &token, "x", now));
        assert!(g.confirm(&a, &token, &a.code_at(now), now) && g.is_fresh(&a, &token, now));
        for _ in 0..WRONG_CODES {
            assert!(!g.confirm(&a, &token, "x", now));
        }
        assert!(!g.is_in(&a, &token, now));
    }
}

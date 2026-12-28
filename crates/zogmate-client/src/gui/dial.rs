//! Un appel que je passe, du premier essai jusqu'à la réponse.
//!
//! Joindre quelqu'un peut prendre du temps. Entre-temps, on a pu raccrocher,
//! ou l'ami a pu appeler de son côté : un appel dépassé ne doit pas sonner
//! après coup, et deux amis qui s'appellent se retrouvent dans un seul appel.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

const TRYING: u8 = 0;
const SENT: u8 = 1;
const DROPPED: u8 = 2;

/// Où en est la sonnerie, partagé avec le fil qui cherche à joindre l'ami.
#[derive(Clone, Default)]
pub struct Phase(Arc<AtomicU8>);

impl Phase {
    fn go(&self, to: u8) -> bool {
        self.0
            .compare_exchange(TRYING, to, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    /// Juste avant de sonner. Faux si l'appel a été abandonné.
    pub fn send(&self) -> bool {
        self.go(SENT)
    }

    /// Ça sonne chez lui, ou presque.
    pub fn sent(&self) -> bool {
        self.0.load(Ordering::Acquire) == SENT
    }

    /// Abandonne. Faux si ça sonne déjà : il faut alors raccrocher.
    pub fn drop_it(&self) -> bool {
        self.go(DROPPED)
    }
}

pub struct Dial {
    pub id: u64,
    pub identity: String,
    pub name: String,
    /// L'appel où j'attends l'ami (voir `App::call_place`).
    pub place: String,
    pub at: Instant,
    /// On a prévenu que c'était long.
    pub told: bool,
    /// Ça sonne chez lui depuis.
    pub rung: Option<Instant>,
    /// Il m'appelle aussi, mais c'est lui qui doit venir. Son invitation, et
    /// sa date, servent s'il ne vient pas.
    pub theirs: Option<(String, Instant)>,
    pub phase: Phase,
}

/// Que faire quand l'ami que j'appelle m'appelle aussi.
#[derive(Debug, PartialEq, Eq)]
pub enum Crossing {
    /// Je le rejoins.
    Join,
    /// Je l'attends : il me rejoint.
    Stay,
}

/// `dropped` : ma sonnerie n'était pas partie, et ne partira plus. Sinon les
/// deux ont sonné, et chacun doit tirer la même conclusion de son côté : la
/// plus petite identité garde l'appel.
pub fn crossing(dropped: bool, me: &str, them: &str) -> Crossing {
    if dropped || me.to_ascii_lowercase() > them.to_ascii_lowercase() {
        Crossing::Join
    } else {
        Crossing::Stay
    }
}

/// Personne à qui mène une invitation, sans le chemin pour y aller.
pub fn host(ticket: &str) -> &str {
    ticket.split_once('@').map_or(ticket, |(h, _)| h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_abandoned_call_never_rings() {
        let mine = Phase::default();
        let thread = mine.clone();
        assert!(mine.drop_it());
        assert!(!thread.send());
        // Partie, elle ne s'annule plus : il faut raccrocher.
        let mine = Phase::default();
        assert!(mine.send());
        assert!(!mine.drop_it());
    }

    /// Quel que soit l'ordre des évènements, l'un vient et l'autre attend.
    #[test]
    fn two_friends_calling_each_other_meet_once() {
        for (a, b) in [("0a", "F1"), ("f1", "0A")] {
            // Les deux ont sonné avant de voir l'appel de l'autre.
            assert_ne!(crossing(false, a, b), crossing(false, b, a));
            // Seul b a sonné : a renonce et vient ; b ne verra rien de lui.
            assert_eq!(crossing(true, a, b), Crossing::Join);
        }
    }

    #[test]
    fn an_invitation_names_its_host() {
        assert_eq!(host("appel:ab@1.2.3.4:5,6.7.8.9:1"), "appel:ab");
        assert_eq!(host("127.0.0.1:9986"), "127.0.0.1:9986");
    }
}

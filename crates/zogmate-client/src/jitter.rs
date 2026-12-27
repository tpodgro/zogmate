//! Tampon de gigue par locuteur : remet les paquets dans l'ordre, absorbe
//! les variations de délai du réseau et signale les pertes au décodeur.
//!
//! Le délai s'adapte à la connexion : un paquet en retard n'est pas une perte.
//! On le masque et on l'attend, ce qui allonge le tampon d'une trame. Quand la
//! connexion redevient régulière, une trame est fondue dans la suivante pour
//! revenir à un délai court.

use std::collections::BTreeMap;
use zogmate_proto::seq_diff;

/// Trames à accumuler avant de commencer la lecture (2 × 20 ms = 40 ms), au
/// minimum et au maximum selon la connexion.
const MIN_PREBUFFER: usize = 2;
const MAX_PREBUFFER: usize = 8;
/// Trames d'avance au-delà du délai voulu qu'on rattrape tout de suite.
const EXCESS: usize = 4;
/// Au-delà, on jette : la connexion s'est figée puis a tout livré d'un coup.
const MAX_BUFFERED: usize = 25;
/// Trames masquées de suite avant de considérer que le locuteur s'est tu.
const MAX_CONSECUTIVE_LOSS: u32 = 5;
/// Durée d'observation avant de raccourcir le délai (3 s).
const WINDOW: u32 = 150;

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Rien à jouer (silence).
    Silent,
    /// Trame normale.
    Frame(Vec<u8>),
    /// Deux trames à fondre en une seule, pour rattraper du retard.
    Merge(Vec<u8>, Vec<u8>),
    /// Trame perdue ; si le paquet suivant est présent, on peut s'en servir
    /// pour la reconstruire via FEC.
    Lost { next: Option<Vec<u8>> },
}

pub struct JitterBuffer {
    packets: BTreeMap<u16, (Vec<u8>, bool)>,
    next_seq: Option<u16>,
    playing: bool,
    losses: u32,
    /// Trames à accumuler avant la prochaine prise de parole.
    target: usize,
    /// Plus petite avance observée, et trames jouées depuis.
    lowest: usize,
    observed: u32,
    /// Trames à laisser passer avant de jouer, et avance qui en reste.
    wait: usize,
    slack: usize,
}

impl Default for JitterBuffer {
    fn default() -> Self {
        Self {
            packets: BTreeMap::new(),
            next_seq: None,
            playing: false,
            losses: 0,
            target: MIN_PREBUFFER,
            lowest: usize::MAX,
            observed: 0,
            wait: 0,
            slack: 0,
        }
    }
}

impl JitterBuffer {
    pub fn push(&mut self, seq: u16, data: &[u8], end: bool) {
        if let Some(next) = self.next_seq {
            // Rebouclage / gros saut (nouvelle prise de parole après un long silence).
            if seq_diff(seq, next).abs() > 1000 {
                self.reset();
            } else if self.playing && seq_diff(seq, next) < 0 {
                return; // trop tard
            }
        }
        self.packets.insert(seq, (data.to_vec(), end));
        if !self.playing {
            // Le paquet de séquence la plus ancienne (en tenant compte du rebouclage).
            self.next_seq = self.oldest();
            if self.packets.len() >= self.target || end {
                self.playing = true;
                self.losses = 0;
                self.observe_again();
            }
        }
    }

    /// Retient la suite pendant `frames` trames. Rien n'est perdu ni accéléré :
    /// l'avance prise se résorbe peu à peu, ou à la prochaine pause.
    pub fn hold(&mut self, frames: usize) {
        self.wait = frames;
        self.slack = frames;
    }

    fn oldest(&self) -> Option<u16> {
        let any = *self.packets.keys().next()?;
        Some(
            self.packets
                .keys()
                .copied()
                .fold(any, |best, k| if seq_diff(k, best) < 0 { k } else { best }),
        )
    }

    #[cfg(test)]
    pub fn is_active(&self) -> bool {
        self.playing
    }

    fn reset(&mut self) {
        self.packets.clear();
        self.next_seq = None;
        self.playing = false;
        self.losses = 0;
        self.slack = 0;
    }

    fn observe_again(&mut self) {
        self.lowest = usize::MAX;
        self.observed = 0;
    }

    /// Faut-il fondre deux trames en une ? Oui si l'avance déborde, ou si
    /// elle n'a servi à rien depuis un moment.
    fn should_merge(&mut self) -> bool {
        let depth = self.packets.len();
        if depth > self.target + EXCESS + self.slack {
            return true;
        }
        self.lowest = self.lowest.min(depth);
        self.observed += 1;
        if self.observed < WINDOW {
            return false;
        }
        let spare = self.lowest > MIN_PREBUFFER;
        self.observe_again();
        self.target = (self.target - 1).max(MIN_PREBUFFER);
        self.slack = self.slack.saturating_sub(1);
        spare
    }

    /// Trame suivante à jouer (appelé toutes les 20 ms).
    pub fn pop(&mut self) -> Next {
        if self.wait > 0 {
            self.wait -= 1;
            return Next::Silent;
        }
        if !self.playing {
            return Next::Silent;
        }
        if self.packets.len() > MAX_BUFFERED + self.slack {
            while self.packets.len() > self.target {
                if let Some(old) = self.oldest() {
                    self.packets.remove(&old);
                }
            }
            self.next_seq = self.oldest();
        }
        let Some(seq) = self.next_seq else {
            self.reset();
            return Next::Silent;
        };
        if self.packets.is_empty() {
            // Rien n'est arrivé : la suite est en retard. On masque sans
            // avancer, pour la jouer quand elle arrivera.
            if self.losses == 0 {
                self.target = (self.target + 1).min(MAX_PREBUFFER);
                self.observe_again();
            }
            self.losses += 1;
            if self.losses > MAX_CONSECUTIVE_LOSS {
                self.reset();
                return Next::Silent;
            }
            return Next::Lost { next: None };
        }
        let merge = self.should_merge();
        self.next_seq = Some(seq.wrapping_add(1));
        match self.packets.remove(&seq) {
            Some((data, end)) => {
                self.losses = 0;
                if end && self.packets.is_empty() {
                    self.playing = false;
                    self.next_seq = None;
                    self.slack = 0;
                }
                let after = seq.wrapping_add(1);
                if merge
                    && !end
                    && self.packets.len() > 1
                    && self.packets.get(&after).is_some_and(|(_, end)| !end)
                    && let Some((second, _)) = self.packets.remove(&after)
                {
                    self.next_seq = Some(after.wrapping_add(1));
                    return Next::Merge(data, second);
                }
                Next::Frame(data)
            }
            None => {
                self.losses += 1;
                if self.losses > MAX_CONSECUTIVE_LOSS {
                    // Long trou : on reprend à ce qui est arrivé.
                    self.next_seq = self.oldest();
                    self.losses = 0;
                    return Next::Lost { next: None };
                }
                let next = self
                    .packets
                    .get(&seq.wrapping_add(1))
                    .map(|(d, _)| d.clone());
                Next::Lost { next }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(n: u8) -> Next {
        Next::Frame(vec![n])
    }

    #[test]
    fn reorders_and_prebuffers() {
        let mut jb = JitterBuffer::default();
        jb.push(11, &[11], false);
        assert_eq!(jb.pop(), Next::Silent); // pré-remplissage
        jb.push(10, &[10], false);
        assert_eq!(jb.pop(), frame(10));
        assert_eq!(jb.pop(), frame(11));
    }

    #[test]
    fn loss_uses_fec() {
        let mut jb = JitterBuffer::default();
        jb.push(1, &[1], false);
        jb.push(3, &[3], false);
        assert_eq!(jb.pop(), frame(1));
        assert_eq!(
            jb.pop(),
            Next::Lost {
                next: Some(vec![3])
            }
        );
        assert_eq!(jb.pop(), frame(3));
    }

    #[test]
    fn wraps_around() {
        let mut jb = JitterBuffer::default();
        jb.push(65535, &[1], false);
        jb.push(0, &[2], false);
        assert_eq!(jb.pop(), frame(1));
        assert_eq!(jb.pop(), frame(2));
    }

    #[test]
    fn stops_after_end() {
        let mut jb = JitterBuffer::default();
        jb.push(5, &[5], false);
        jb.push(6, &[6], true);
        assert_eq!(jb.pop(), frame(5));
        assert_eq!(jb.pop(), frame(6));
        assert!(!jb.is_active());
        assert_eq!(jb.pop(), Next::Silent);
    }

    #[test]
    fn stops_after_long_loss() {
        let mut jb = JitterBuffer::default();
        jb.push(1, &[1], false);
        jb.push(2, &[2], false);
        jb.pop();
        jb.pop();
        for _ in 0..MAX_CONSECUTIVE_LOSS {
            assert!(matches!(jb.pop(), Next::Lost { .. }));
        }
        assert_eq!(jb.pop(), Next::Silent);
        assert!(!jb.is_active());
    }

    #[test]
    fn late_packets_are_played_not_dropped() {
        let mut jb = JitterBuffer::default();
        jb.push(1, &[1], false);
        jb.push(2, &[2], false);
        assert_eq!(jb.pop(), frame(1));
        assert_eq!(jb.pop(), frame(2));
        // Le paquet 3 arrive juste après l'instant où il aurait dû être joué,
        // et tous les suivants avec le même retard : un seul trou, puis rien.
        assert_eq!(jb.pop(), Next::Lost { next: None });
        for n in 3..100 {
            jb.push(n, &[n as u8], false);
            assert_eq!(jb.pop(), frame(n as u8));
        }
    }

    #[test]
    fn delay_shrinks_when_the_network_is_steady() {
        let mut jb = JitterBuffer::default();
        // Un à-coup a rempli le tampon.
        for n in 0..6 {
            jb.push(n, &[0], false);
        }
        let mut merged = 0;
        for n in 6..1500 {
            jb.push(n, &[0], false);
            match jb.pop() {
                Next::Merge(..) => merged += 1,
                Next::Frame(_) => {}
                other => panic!("{other:?}"),
            }
        }
        assert!((2..=5).contains(&merged), "{merged}");
        assert!(jb.packets.len() <= MIN_PREBUFFER + 1);
    }

    #[test]
    fn a_quick_pause_does_not_chop_the_next_sentence() {
        let mut jb = JitterBuffer::default();
        jb.push(1, &[1], true);
        jb.push(2, &[2], false);
        jb.push(3, &[3], false);
        for n in 1..60 {
            assert_eq!(jb.pop(), frame(n));
            jb.push(n as u16 + 3, &[n + 3], false);
        }
    }

    /// Retenue le temps d'un son, la phrase est jouée ensuite, entière.
    #[test]
    fn a_held_sentence_starts_later_and_loses_nothing() {
        let mut jb = JitterBuffer::default();
        jb.hold(11);
        let mut heard = Vec::new();
        for n in 0..100u8 {
            jb.push(n as u16, &[n], n == 99);
            match jb.pop() {
                Next::Silent => assert!(n < 11, "{n}"),
                Next::Frame(d) => heard.push(d[0]),
                other => panic!("{other:?}"),
            }
        }
        while let Next::Frame(d) = jb.pop() {
            heard.push(d[0]);
        }
        assert_eq!(heard, (0..100).collect::<Vec<_>>());
    }

    #[test]
    fn long_freeze_then_burst() {
        let mut jb = JitterBuffer::default();
        for n in 0..60 {
            jb.push(n, &[n as u8], false);
        }
        assert!(matches!(jb.pop(), Next::Frame(d) if d[0] > 50));
    }
}

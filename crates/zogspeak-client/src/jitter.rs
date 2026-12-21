//! Tampon de gigue par locuteur : remet les paquets dans l'ordre, absorbe
//! les variations de délai du réseau et signale les pertes au décodeur.

use std::collections::BTreeMap;
use zogspeak_proto::seq_diff;

/// Trames à accumuler avant de commencer la lecture (2 × 20 ms = 40 ms).
const PREBUFFER: usize = 2;
/// Au-delà, on saute des trames pour ne pas accumuler de latence.
const MAX_BUFFERED: usize = 10;
/// Pertes consécutives avant de considérer que le locuteur s'est tu.
const MAX_CONSECUTIVE_LOSS: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    /// Rien à jouer (silence).
    Silent,
    /// Trame normale.
    Frame(Vec<u8>),
    /// Trame perdue ; si le paquet suivant est présent, on peut s'en servir
    /// pour la reconstruire via FEC.
    Lost { next: Option<Vec<u8>> },
}

#[derive(Default)]
pub struct JitterBuffer {
    packets: BTreeMap<u16, (Vec<u8>, bool)>,
    next_seq: Option<u16>,
    playing: bool,
    losses: u32,
    end_reached: bool,
}

impl JitterBuffer {
    pub fn push(&mut self, seq: u16, data: &[u8], end: bool) {
        if let Some(next) = self.next_seq {
            if self.playing && seq_diff(seq, next) < 0 {
                return; // trop tard
            }
            // Rebouclage / gros saut (nouvelle prise de parole après un long silence).
            if seq_diff(seq, next).abs() > 1000 {
                self.reset();
            }
        }
        self.packets.insert(seq, (data.to_vec(), end));
        if !self.playing {
            // Le paquet de séquence la plus ancienne (en tenant compte du rebouclage).
            let first = self.oldest().expect("non vide");
            self.next_seq = Some(first);
            if self.packets.len() >= PREBUFFER || end {
                self.playing = true;
                self.losses = 0;
                self.end_reached = false;
            }
        }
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
        self.end_reached = false;
    }

    /// Trame suivante à jouer (appelé toutes les 20 ms).
    pub fn pop(&mut self) -> Next {
        if !self.playing {
            return Next::Silent;
        }
        // Trop de retard accumulé : on rattrape.
        while self.packets.len() > MAX_BUFFERED {
            if let Some(old) = self.oldest() {
                self.packets.remove(&old);
                self.next_seq = self.oldest();
            }
        }
        let Some(seq) = self.next_seq else {
            self.reset();
            return Next::Silent;
        };
        self.next_seq = Some(seq.wrapping_add(1));
        match self.packets.remove(&seq) {
            Some((data, end)) => {
                self.losses = 0;
                if end {
                    self.end_reached = true;
                }
                if self.end_reached && self.packets.is_empty() {
                    self.playing = false;
                    self.next_seq = None;
                }
                Next::Frame(data)
            }
            None => {
                self.losses += 1;
                if self.losses > MAX_CONSECUTIVE_LOSS
                    || (self.end_reached && self.packets.is_empty())
                {
                    self.reset();
                    return Next::Silent;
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
}

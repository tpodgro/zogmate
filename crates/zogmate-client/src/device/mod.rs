//! Le micro et la sortie de son de l'appareil.
//!
//! Sur un ordinateur, `cpal` parle à la carte son. Sur un téléphone, c'est le
//! système qui ouvre le micro et le haut-parleur (voir `relay.rs`) : lui seul sait
//! passer de l'écouteur au casque Bluetooth, et retirer l'écho avec la puce prévue
//! pour les appels. Le reste de la chaîne audio ne voit pas la différence.

use crate::link::Link;
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

#[cfg(not(any(target_os = "android", feature = "relay")))]
mod sound_card;
#[cfg(not(any(target_os = "android", feature = "relay")))]
pub use sound_card::{Stream, device_names, open_input, open_output};

#[cfg(any(target_os = "android", feature = "relay"))]
pub mod relay;
#[cfg(any(target_os = "android", feature = "relay"))]
pub use relay::{Stream, device_names, open_input, open_output};

pub type Prod = <HeapRb<f32> as Split>::Prod;
pub type Cons = <HeapRb<f32> as Split>::Cons;

pub type Input = (Stream, Cons, u32, Arc<Link>);
pub type Output = (Stream, OutputQueue, u32, Arc<OutputNeeds>);

/// Ce que la carte son réclame, mesuré pendant la lecture.
#[derive(Default)]
pub struct OutputNeeds {
    pub link: Arc<Link>,
    /// Plus gros bloc demandé d'un coup, en échantillons.
    pub block: AtomicUsize,
    /// Fois où il n'y avait plus rien à lui donner.
    pub underruns: AtomicU32,
}

/// File d'attente vers la carte son, en stéréo entrelacée. La gauche et la
/// droite n'y entrent et n'en sortent qu'ensemble.
pub struct OutputQueue(Prod);

impl OutputQueue {
    pub fn new(prod: Prod) -> Self {
        Self(prod)
    }

    /// Instants (gauche et droite) en attente.
    pub fn waiting(&self) -> usize {
        self.0.occupied_len() / 2
    }

    pub fn vacant(&self) -> usize {
        self.0.vacant_len() / 2
    }

    /// Ajoute un son de `channels` canaux entrelacés (1 ou 2). Faux si la place a
    /// manqué : la fin est perdue.
    pub fn push(&mut self, samples: &[f32], channels: usize) -> bool {
        for s in samples.chunks_exact(channels) {
            if self.vacant() == 0 {
                return false;
            }
            self.0.push_slice(&[s[0], s[channels - 1]]);
        }
        true
    }
}

/// Ce que joue le haut-parleur `i` d'une carte son qui en a `channels` : ceux de
/// gauche la gauche, ceux de droite la droite, le centre et le caisson les deux.
pub fn side(sides: [f32; 2], i: usize, channels: usize) -> f32 {
    if channels == 1 || i == 2 && channels != 4 || i == 3 && channels > 4 {
        (sides[0] + sides[1]) / 2.0
    } else {
        sides[i % 2]
    }
}

/// Ce qui sort vers le haut-parleur : la file, et un fondu quand elle se vide.
pub struct Drain {
    cons: Cons,
    needs: Arc<OutputNeeds>,
    fade: f32,
    last: [f32; 2],
    gain: f32,
    dry: bool,
}

impl Drain {
    pub fn new(cons: Cons, needs: Arc<OutputNeeds>, rate: u32) -> Self {
        Self {
            cons,
            needs,
            // 5 ms pour s'éteindre ou revenir quand les données manquent, au lieu
            // d'un saut brutal qui claque.
            fade: 200.0 / rate as f32,
            last: [0.0; 2],
            gain: 0.0,
            dry: true,
        }
    }

    /// La carte son réclame `block` instants.
    pub fn asked(&self, block: usize) {
        self.needs.link.beat();
        self.needs.block.fetch_max(block, Ordering::Relaxed);
    }

    /// Le bloc est parti : qui remplit la file peut reprendre.
    pub fn served(&self) {
        self.needs.link.ring();
    }

    /// La sortie ne marche plus.
    #[cfg(any(target_os = "android", feature = "relay"))]
    pub fn lose(&self) {
        self.needs.link.lose();
    }

    /// L'instant suivant, à gauche et à droite.
    pub fn sides(&mut self) -> [f32; 2] {
        let mut sides = [0f32; 2];
        if self.cons.occupied_len() >= 2 && self.cons.pop_slice(&mut sides) == 2 {
            self.last = sides;
            self.gain = (self.gain + self.fade).min(1.0);
            self.dry = false;
        } else {
            self.gain = (self.gain - self.fade).max(0.0);
            if !self.dry {
                self.dry = true;
                self.needs.underruns.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.last.map(|s| s * self.gain)
    }
}

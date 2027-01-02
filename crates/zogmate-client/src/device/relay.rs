//! Le micro et la sortie tenus par le système du téléphone.
//!
//! L'application Android ouvre un `AudioRecord` et un `AudioTrack`, puis fait
//! passer le son par ici, dix millisecondes à la fois : [`capture`] pour le micro,
//! [`play`] pour la sortie. [`Phone`] lui dit quand les ouvrir et les fermer.

use super::{Cons, Drain, Input, Output, OutputNeeds, OutputQueue, Prod};
use crate::link::Link;
use anyhow::{Result, anyhow};
use ringbuf::HeapRb;
use ringbuf::traits::{Producer, Split};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Ce que le téléphone sait faire. Appelé depuis les fils audio.
pub trait Phone: Send + Sync {
    /// Ouvre le micro (vrai) ou la sortie, et rend sa fréquence. `ticket`
    /// l'accompagne à chaque passage de son.
    fn open(&self, input: bool, ticket: u64) -> Result<u32>;
    fn close(&self, input: bool, ticket: u64);
}

static PHONE: OnceLock<Box<dyn Phone>> = OnceLock::new();

/// À appeler une fois, au démarrage.
pub fn set_phone(phone: Box<dyn Phone>) {
    let _ = PHONE.set(phone);
}

fn phone() -> Result<&'static dyn Phone> {
    let phone = PHONE.get().ok_or_else(|| anyhow!("son indisponible"))?;
    Ok(phone.as_ref())
}

static TICKETS: AtomicU64 = AtomicU64::new(1);
/// Micros et sorties ouverts. Il peut y en avoir deux le temps d'un passage de
/// l'un à l'autre, ou quand un son se joue à part.
static MICS: Mutex<Vec<(u64, Prod, Arc<Link>)>> = Mutex::new(Vec::new());
static SINKS: Mutex<Vec<(u64, Drain)>> = Mutex::new(Vec::new());

/// Un micro ou une sortie ouverts : les abandonner les ferme.
pub struct Stream {
    input: bool,
    ticket: u64,
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Ok(phone) = phone() {
            phone.close(self.input, self.ticket);
        }
        forget(self.ticket);
    }
}

fn forget(ticket: u64) {
    (MICS.lock().unwrap_or_else(|e| e.into_inner())).retain(|m| m.0 != ticket);
    (SINKS.lock().unwrap_or_else(|e| e.into_inner())).retain(|s| s.0 != ticket);
}

/// Le téléphone choisit lui-même : il n'y a rien à lister ici.
pub fn device_names() -> (Vec<String>, Vec<String>) {
    Default::default()
}

pub fn open_input(_: &Option<String>) -> Result<Input> {
    let ticket = TICKETS.fetch_add(1, Ordering::Relaxed);
    // Ouvert d'abord : sa fréquence décide de la taille de la file.
    let rate = phone()?.open(true, ticket)?;
    let stream = Stream {
        input: true,
        ticket,
    };
    let (prod, cons): (Prod, Cons) = HeapRb::<f32>::new(rate as usize / 2).split();
    let link = Arc::new(Link::mic());
    (MICS.lock().unwrap_or_else(|e| e.into_inner())).push((ticket, prod, link.clone()));
    Ok((stream, cons, rate, link))
}

pub fn open_output(_: &Option<String>) -> Result<Output> {
    let ticket = TICKETS.fetch_add(1, Ordering::Relaxed);
    let rate = phone()?.open(false, ticket)?;
    let stream = Stream {
        input: false,
        ticket,
    };
    let (prod, cons) = HeapRb::<f32>::new(rate as usize).split();
    let needs = Arc::new(OutputNeeds::default());
    let drain = Drain::new(cons, needs.clone(), rate);
    (SINKS.lock().unwrap_or_else(|e| e.into_inner())).push((ticket, drain));
    Ok((stream, OutputQueue::new(prod), rate, needs))
}

/// Du son du micro, en mono.
pub fn capture(ticket: u64, samples: &[i16]) {
    let mut mics = MICS.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, prod, link)) = mics.iter_mut().find(|m| m.0 == ticket) else {
        // Pas encore inscrit : le système donne du son dès l'ouverture.
        return;
    };
    for s in samples {
        let _ = prod.try_push(f32::from(*s) / 32768.0);
    }
    link.captured(samples.iter().any(|s| *s != 0));
    link.ring();
}

/// Remplit `out` (stéréo entrelacée) avec ce qu'il faut faire entendre.
pub fn play(ticket: u64, out: &mut [i16]) {
    let mut sinks = SINKS.lock().unwrap_or_else(|e| e.into_inner());
    let Some((_, drain)) = sinks.iter_mut().find(|s| s.0 == ticket) else {
        out.fill(0);
        return;
    };
    drain.asked(out.len() / 2);
    for frame in out.as_chunks_mut::<2>().0 {
        for (o, s) in frame.iter_mut().zip(drain.sides()) {
            *o = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        }
    }
    drain.served();
}

/// Le système a perdu ce micro ou cette sortie : la session en ouvre un autre.
pub fn broke(ticket: u64) {
    let mics = MICS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((.., link)) = mics.iter().find(|m| m.0 == ticket) {
        link.lose();
    }
    drop(mics);
    let sinks = SINKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, drain)) = sinks.iter().find(|s| s.0 == ticket) {
        drain.lose();
    }
}

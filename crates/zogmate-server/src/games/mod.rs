//! Les règles des jeux, sans réseau : [`holdem`] pour le poker, [`sketch`] pour
//! le dessin à deviner, [`refuge`] pour « Qui a soufflé ? », [`chart`] pour sa
//! carte et [`wolves`] pour « Loup-garou ». [`robots`] y joue seul, pour le mode test.
//! `state/table.rs` les relie aux personnes d'un canal.

pub mod chart;
pub mod holdem;
pub mod refuge;
pub mod robots;
pub mod sketch;
pub mod wolves;

/// Un nombre au hasard sous `n`, sans préférence. Le hasard vient du système :
/// personne ne peut prévoir les cartes.
pub fn below(n: usize) -> usize {
    let n = n.max(1) as u64;
    let limit = u64::MAX - u64::MAX % n;
    loop {
        let mut raw = [0; 8];
        getrandom::fill(&mut raw).expect("générateur aléatoire du système indisponible");
        let value = u64::from_le_bytes(raw);
        if value < limit {
            return (value % n) as usize;
        }
    }
}

pub fn shuffle<T>(list: &mut [T]) {
    for i in (1..list.len()).rev() {
        list.swap(i, below(i + 1));
    }
}

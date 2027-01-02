//! Ce que Zogmate envoie et reçoit, par usage, sur la dernière minute. Seules des
//! quantités sont comptées, pour dire dans un rapport d'où vient un gros débit.

use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Use {
    /// Toute la connexion au serveur, telle qu'elle passe sur le réseau : elle
    /// contient les quatre suivants.
    Server,
    Sound,
    Watched,
    Shared,
    Files,
    Update,
    Gifs,
}

/// Ce que contient la connexion au serveur, puis ce qui passe à côté.
pub const PARTS: [(Use, &str); 6] = [
    (Use::Sound, "voix et sons"),
    (Use::Watched, "partages regardés"),
    (Use::Shared, "mon partage"),
    (Use::Files, "fichiers"),
    (Use::Update, "mise à jour"),
    (Use::Gifs, "GIF"),
];
const USES: usize = PARTS.len() + 1;

/// Secondes gardées, dont celle en cours.
const KEPT: usize = 61;

/// Octets reçus et envoyés.
type Bytes = [u64; 2];

struct Meter {
    began: Instant,
    /// La seconde en cours, depuis `began`.
    second: u64,
    seconds: [[Bytes; USES]; KEPT],
}

impl Meter {
    fn new(now: Instant) -> Self {
        Self {
            began: now,
            second: 0,
            seconds: [[[0; 2]; USES]; KEPT],
        }
    }

    /// Avance jusqu'à `now`, en vidant les secondes où rien n'a été compté.
    fn reach(&mut self, now: Instant) {
        let second = now.saturating_duration_since(self.began).as_secs();
        for passed in (self.second + 1..=second).take(KEPT) {
            self.seconds[passed as usize % KEPT] = Default::default();
        }
        if second > self.second + KEPT as u64 {
            self.seconds = [Default::default(); KEPT];
        }
        self.second = self.second.max(second);
    }

    fn add(&mut self, now: Instant, what: Use, bytes: Bytes) {
        self.reach(now);
        let slot = &mut self.seconds[self.second as usize % KEPT][what as usize];
        slot[0] += bytes[0];
        slot[1] += bytes[1];
    }

    fn rates(&mut self, now: Instant, over: u64) -> Rates {
        self.reach(now);
        // La seconde en cours n'est pas finie : elle ne compte pas.
        let over = over.min(KEPT as u64 - 1).min(self.second);
        let mut out = Rates::default();
        for second in self.second - over..self.second {
            for (sum, bytes) in out.0.iter_mut().zip(&self.seconds[second as usize % KEPT]) {
                sum[0] += bytes[0] as f64 * 8e-6 / over as f64;
                sum[1] += bytes[1] as f64 * 8e-6 / over as f64;
            }
        }
        out
    }
}

/// Débits moyens, en Mbit/s, reçus puis envoyés.
#[derive(Default, Clone, Copy)]
pub struct Rates([[f64; 2]; USES]);

impl Rates {
    pub fn of(&self, what: Use) -> [f64; 2] {
        self.0[what as usize]
    }

    /// Tout ce que fait l'application, sauf un serveur hébergé.
    pub fn total(&self) -> [f64; 2] {
        let all = [Use::Server, Use::Update, Use::Gifs].map(|u| self.of(u));
        [0, 1].map(|way| all.iter().map(|r| r[way]).sum())
    }

    /// « mon partage 10,2 envoyés, voix et sons 0,3 reçus », ou vide.
    pub fn detail(&self) -> String {
        let mut out = Vec::new();
        for (what, name) in PARTS {
            for (rate, way) in self.of(what).into_iter().zip(["reçus", "envoyés"]) {
                if rate >= 0.05 {
                    out.push(format!("{name} {} {way}", number(rate)));
                }
            }
        }
        out.join(", ")
    }
}

pub fn number(rate: f64) -> String {
    format!("{rate:.1}").replace('.', ",")
}

static METER: LazyLock<Mutex<Meter>> = LazyLock::new(|| Mutex::new(Meter::new(Instant::now())));

fn add(what: Use, bytes: Bytes) {
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    meter.add(Instant::now(), what, bytes);
}

pub(crate) fn received(what: Use, bytes: usize) {
    add(what, [bytes as u64, 0]);
}

pub(crate) fn sent(what: Use, bytes: usize) {
    add(what, [0, bytes as u64]);
}

/// Débits moyens des `over` dernières secondes, une minute au plus.
pub fn rates(over: u64) -> Rates {
    let mut meter = METER.lock().unwrap_or_else(|e| e.into_inner());
    meter.rates(Instant::now(), over)
}

/// Compte tout ce qui passe par cette connexion, jusqu'à sa fin.
pub(crate) async fn follow(conn: quinn::Connection) {
    let mut before = [0; 2];
    loop {
        let over = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
        let stats = conn.stats();
        let now = [stats.udp_rx.bytes, stats.udp_tx.bytes];
        add(Use::Server, [now[0] - before[0], now[1] - before[1]]);
        before = now;
        if over.is_ok() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_follow_the_last_seconds() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut m = Meter::new(start);
        // 1,25 Mo envoyés par seconde : 10 Mbit/s.
        for s in 0..100 {
            m.add(at(s * 1000 + 500), Use::Shared, [0, 1_250_000]);
            m.add(at(s * 1000 + 600), Use::Server, [12_500, 1_300_000]);
        }
        for over in [1, 10, 60] {
            let r = m.rates(at(100_000), over);
            assert!((r.of(Use::Shared)[1] - 10.0).abs() < 1e-6, "{over}");
            assert!((r.total()[1] - 10.4).abs() < 1e-6);
            assert_eq!(r.detail(), "mon partage 10,0 envoyés");
        }
        // Cinq secondes de silence, puis bien plus qu'une minute.
        let r = m.rates(at(105_000), 10);
        assert!((r.of(Use::Shared)[1] - 5.0).abs() < 1e-6);
        let r = m.rates(at(900_000), 60);
        assert_eq!(r.total(), [0.0; 2]);
        assert!(r.detail().is_empty());
    }

    #[test]
    fn nothing_is_known_at_the_start() {
        let start = Instant::now();
        let mut m = Meter::new(start);
        m.add(start, Use::Files, [1000, 0]);
        assert_eq!(m.rates(start, 10).of(Use::Files), [0.0; 2]);
    }
}

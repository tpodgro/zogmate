//! Plafonds de l'hébergeur : ce qu'un serveur ne dépasse jamais, quoi que règlent
//! ses administrateurs. Ils s'écrivent dans la configuration, que seul l'hébergeur
//! peut changer. Sans eux, rien n'est limité.

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};
use zogmate_proto::ServerSettings;

/// Zéro partout : aucun plafond.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HostLimits {
    /// Connectés au maximum, bots compris.
    pub max_clients: u32,
    /// Taille maximale d'un fichier, en Mo.
    pub max_file_mb: u64,
    /// Place de tous les fichiers gardés, en Mo.
    pub max_storage_mb: u64,
    /// Débit sortant des partages d'écran et des fichiers, en Mbit/s. La voix passe
    /// toujours.
    pub max_out_mbps: u32,
}

impl HostLimits {
    pub fn is_none(&self) -> bool {
        *self == Self::default()
    }

    /// Ramène des réglages sous les plafonds. Vrai s'ils les dépassaient.
    pub fn bound(&self, s: &mut ServerSettings) -> bool {
        // Zéro veut dire « illimité » des deux côtés.
        let over = |value: u64, cap: u64| cap > 0 && (value == 0 || value > cap);
        let clients = over(s.max_clients.into(), self.max_clients.into());
        let files = over(s.max_file_mb, self.max_file_mb);
        if clients {
            s.max_clients = self.max_clients;
        }
        if files {
            s.max_file_mb = self.max_file_mb;
        }
        clients || files
    }

    /// Ce qu'on enregistre : un réglage au plafond devient « sans limite », pour
    /// suivre le plafond si l'hébergeur le relève.
    pub fn kept(&self, mut s: ServerSettings) -> ServerSettings {
        if self.max_clients > 0 && s.max_clients == self.max_clients {
            s.max_clients = 0;
        }
        if self.max_file_mb > 0 && s.max_file_mb == self.max_file_mb {
            s.max_file_mb = 0;
        }
        s
    }

    pub fn storage(&self) -> Option<u64> {
        (self.max_storage_mb > 0).then(|| self.max_storage_mb.saturating_mul(1024 * 1024))
    }

    /// Octets sortants par seconde.
    pub fn out(&self) -> Option<f64> {
        (self.max_out_mbps > 0).then(|| f64::from(self.max_out_mbps) * 125_000.0)
    }
}

/// Place prise par les fichiers gardés. Ceux en cours d'envoi sont réservés à part.
pub fn stored(files: &Path) -> u64 {
    let Ok(dir) = std::fs::read_dir(files) else {
        return 0;
    };
    dir.flatten()
        .filter(|e| e.path().extension().is_none_or(|x| x != "part"))
        .filter_map(|e| Some(e.metadata().ok()?.len()))
        .sum()
}

/// Débit d'un flux, en octets par seconde, lissé sur quelques secondes.
pub struct Flow {
    since: Instant,
    bytes: u64,
    rate: f64,
}

impl Flow {
    /// Sans nouvelles pendant ce temps, il ne coûte plus rien.
    const QUIET: Duration = Duration::from_secs(3);

    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            bytes: 0,
            rate: 0.0,
        }
    }

    pub fn add(&mut self, bytes: usize, now: Instant) {
        self.bytes += bytes as u64;
        let spent = now.saturating_duration_since(self.since);
        if spent < Duration::from_secs(1) {
            return;
        }
        let fresh = self.bytes as f64 / spent.as_secs_f64();
        // Une image complète pèse lourd : elle ne doit pas compter pour le reste.
        self.rate = match self.rate {
            0.0 => fresh,
            old => (old * 2.0 + fresh) / 3.0,
        };
        self.since = now;
        self.bytes = 0;
    }

    pub fn rate(&self, now: Instant) -> f64 {
        if now.saturating_duration_since(self.since) > Self::QUIET {
            return 0.0;
        }
        self.rate
    }
}

/// Ce qui est parti pendant la seconde en cours.
pub struct Second {
    since: Instant,
    bytes: f64,
}

impl Second {
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            bytes: 0.0,
        }
    }

    /// Compte cet envoi s'il reste de la place pour lui. Le premier d'une seconde
    /// passe toujours : sinon, plus gros que la place, il ne partirait jamais.
    pub fn take(&mut self, bytes: usize, room: f64, now: Instant) -> bool {
        if now.saturating_duration_since(self.since) >= Duration::from_secs(1) {
            *self = Self::new(now);
        }
        let after = self.bytes + bytes as f64;
        if self.bytes > 0.0 && after > room {
            return false;
        }
        self.bytes = after;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_stay_under_the_limits() {
        let limits = HostLimits {
            max_clients: 20,
            max_file_mb: 25,
            ..Default::default()
        };
        let settings = |max_clients, max_file_mb| ServerSettings {
            max_clients,
            max_file_mb,
            ..Default::default()
        };
        for (clients, files, want, over) in [
            (0, 0, (20, 25), true),
            (500, 10, (20, 10), true),
            (8, 25, (8, 25), false),
        ] {
            let mut s = settings(clients, files);
            assert_eq!(limits.bound(&mut s), over);
            assert_eq!((s.max_clients, s.max_file_mb), want);
        }
        // Au plafond, le réglage suit un plafond relevé. En dessous, il reste.
        let raised = HostLimits {
            max_clients: 40,
            ..limits
        };
        for (clients, want) in [(20, 40), (8, 8)] {
            let mut s = limits.kept(settings(clients, 25));
            raised.bound(&mut s);
            assert_eq!((s.max_clients, s.max_file_mb), (want, 25));
        }
        let mut free = settings(0, 0);
        assert!(!HostLimits::default().bound(&mut free));
        assert_eq!((free.max_clients, free.max_file_mb), (0, 0));
    }

    #[test]
    fn a_flow_is_measured_then_forgotten() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut flow = Flow::new(start);
        for n in 1..=50 {
            flow.add(1000, at(n * 100));
        }
        assert!((flow.rate(at(5000)) - 10_000.0).abs() < 500.0);
        assert_eq!(flow.rate(at(9000)), 0.0);
    }

    #[test]
    fn a_second_has_a_limited_room() {
        let start = Instant::now();
        let mut s = Second::new(start);
        assert!(s.take(900, 500.0, start));
        assert!(!s.take(1, 500.0, start));
        let later = start + Duration::from_secs(1);
        assert!(s.take(300, 500.0, later) && !s.take(300, 500.0, later));
    }
}

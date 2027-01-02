//! Les alias courts des serveurs (voir `zogmate_proto::alias`).
//!
//! Un serveur demande un alias et se signale toutes les cinq minutes, avec la clé
//! de son certificat : personne ne peut prendre l'alias d'un autre. L'alias est
//! réservé aussitôt, et s'ouvre après une semaine en ligne avec assez de monde. Un
//! serveur devenu trop calme est prévenu, puis le perd.
//!
//! L'administrateur de Zogmate n'attend pas : un serveur qu'il a désigné a son alias
//! aussitôt, et peut en changer. Il le perd comme les autres s'il devient trop calme.
//!
//! Limite connue : c'est le serveur qui dit s'il est actif, et un serveur modifié
//! peut mentir. Il doit quand même rester allumé, et un foyer n'a que quelques
//! alias.
//!
//! Le fichier contient les alias et l'empreinte des serveurs, jamais d'adresse.

use crate::census::home;
use crate::rules::DAY;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::IpAddr;
use std::path::PathBuf;
use zogmate_proto::alias::{
    FREE_DAYS, HOURS, SUSPEND_DAYS, Standing, WARN_DAYS, WEEK_HOURS, clean,
};

/// Alias demandés depuis un même foyer.
pub const PER_ADDRESS: usize = 5;
/// Une réservation qui n'aboutit pas ne bloque plus les autres après ce temps, et
/// s'efface si le serveur se tait.
const WAIT: u64 = 14 * DAY;
const SILENCE: u64 = 3 * DAY;
const MAX: usize = 100_000;

/// Noms qui feraient croire à un serveur officiel, ou d'une marque connue.
const RESERVED: &[&str] = &[
    "admin",
    "administrateur",
    "administrator",
    "aide",
    "api",
    "app",
    "apple",
    "discord",
    "epicgames",
    "facebook",
    "google",
    "help",
    "instagram",
    "microsoft",
    "minecraft",
    "moderateur",
    "moderator",
    "nintendo",
    "official",
    "officiel",
    "playstation",
    "riot",
    "riotgames",
    "rockstar",
    "root",
    "security",
    "securite",
    "server",
    "serveur",
    "staff",
    "steam",
    "support",
    "system",
    "systeme",
    "teamspeak",
    "tiktok",
    "twitch",
    "twitter",
    "ubisoft",
    "valve",
    "whatsapp",
    "www",
    "xbox",
    "youtube",
];
/// Refusés où qu'ils soient dans le nom.
const NOWHERE: &[&str] = &[
    "zogmate", "connard", "salope", "encule", "pute", "nigger", "nigga", "negro", "faggot",
    "hitler", "nazi", "pedophil", "bougnoul", "youpin", "fuck", "cunt", "whore",
];

fn reserved(name: &str) -> bool {
    // Un tiret au milieu ne change pas ce qu'on lit.
    let plain = name.replace('-', "");
    RESERVED.contains(&plain.as_str()) || NOWHERE.iter().any(|w| plain.contains(w))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Holder {
    /// Empreinte du certificat du serveur.
    server: String,
    asked: u64,
    /// Dernière nouvelle reçue.
    seen: u64,
    /// Heures où il s'est signalé, sur la dernière semaine.
    hours: BTreeSet<u64>,
    /// L'alias s'est ouvert.
    granted: Option<u64>,
    /// Dernière fois qu'il y avait assez de monde.
    active: u64,
    /// En mémoire seulement.
    #[serde(skip)]
    from: Option<IpAddr>,
}

impl Holder {
    /// Ouvre l'alias sans attendre, comme si du monde venait de passer.
    fn open(&mut self, now: u64) {
        self.granted = Some(now);
        self.active = now;
    }

    fn idle_days(&self, now: u64) -> u64 {
        now.saturating_sub(self.active) / DAY
    }

    fn standing(&self, now: u64) -> Standing {
        let idle = self.idle_days(now);
        if self.granted.is_none() {
            return Standing::Waiting {
                hours: self.hours.len() as u64,
                lively: idle < WARN_DAYS,
            };
        }
        match idle {
            d if d < WARN_DAYS => Standing::Active,
            d if d < SUSPEND_DAYS => Standing::Quiet {
                days: SUSPEND_DAYS - d,
            },
            d => Standing::Suspended {
                days: FREE_DAYS.saturating_sub(d),
            },
        }
    }

    fn gone(&self, now: u64) -> bool {
        match self.granted {
            Some(_) => self.idle_days(now) >= FREE_DAYS,
            None => now.saturating_sub(self.seen) >= SILENCE,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Book {
    names: BTreeMap<String, Holder>,
    /// Retirés par l'administrateur : plus personne ne peut les prendre.
    blocked: BTreeSet<String>,
    /// Serveurs désignés par l'administrateur : leur alias s'ouvre sans attendre.
    #[serde(default)]
    trusted: BTreeSet<String>,
}

/// Un alias, pour l'administrateur.
#[derive(Debug, Serialize, Deserialize)]
pub struct Row {
    pub name: String,
    pub server: String,
    pub standing: Standing,
}

pub(crate) struct Aliases {
    path: PathBuf,
    book: Book,
}

impl Aliases {
    /// Un fichier illisible est mis de côté : les Sparks continuent sans lui.
    pub fn open(path: PathBuf) -> Self {
        let book = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| {
                tracing::error!("alias illisibles, mis de côté : {e}");
                let _ = std::fs::rename(&path, path.with_extension("illisible"));
                Book::default()
            }),
            Err(_) => Book::default(),
        };
        Self { path, book }
    }

    fn save(&self) {
        let write = || -> Result<()> {
            use std::io::Write;
            let new = self.path.with_extension("nouveau");
            let mut file = std::fs::File::create(&new)?;
            file.write_all(&serde_json::to_vec(&self.book)?)?;
            file.sync_all()?;
            std::fs::rename(&new, &self.path).context("remplacement des alias")
        };
        if let Err(e) = write() {
            tracing::error!("alias non écrits : {e:#}");
        }
    }

    fn sweep(&mut self, now: u64) -> bool {
        let before = self.book.names.len();
        let Book { names, trusted, .. } = &mut self.book;
        names.retain(|_, h| {
            let gone = h.gone(now);
            // Perdu faute de monde : il ne revient pas tout seul.
            if gone && h.granted.is_some() {
                trusted.remove(&h.server);
            }
            !gone
        });
        self.book.names.len() != before
    }

    fn held_by(&self, server: &str) -> Option<String> {
        let mut all = self.book.names.iter();
        all.find(|(_, h)| h.server == server)
            .map(|(n, _)| n.clone())
    }

    /// Une nouvelle du serveur `server`, qui veut l'alias `name` ou rend le sien.
    pub fn note(
        &mut self,
        server: &str,
        name: Option<&str>,
        quiet: Option<u64>,
        from: IpAddr,
        now: u64,
    ) -> Standing {
        let mut changed = self.sweep(now);
        let held = self.held_by(server);
        let answer = match name {
            None => {
                if let Some(held) = &held {
                    self.book.names.remove(held);
                    changed = true;
                }
                Standing::Free
            }
            Some(asked) => {
                let wanted = self.claim(server, asked, held.as_deref(), home(from), now);
                // Un alias refusé ne fait pas perdre celui qu'on avait.
                let (kept, refusal) = match wanted {
                    Ok(name) => (Some(name), None),
                    Err(refusal) => (held.clone(), Some(refusal)),
                };
                changed |= kept != held;
                let mut standing = Standing::Free;
                let trusted = self.book.trusted.contains(server);
                if let Some(h) = kept.and_then(|n| self.book.names.get_mut(&n)) {
                    h.from = Some(home(from));
                    h.seen = now;
                    let hour = now / 3600;
                    if h.hours.insert(hour) {
                        h.hours.retain(|&x| x + WEEK_HOURS > hour);
                        changed = true;
                    }
                    let before = h.standing(now);
                    if let Some(quiet) = quiet {
                        h.active = h.active.max(now.saturating_sub(quiet));
                    }
                    if h.granted.is_none() && trusted {
                        h.open(now);
                    }
                    let ready = h.hours.len() as u64 >= HOURS && h.idle_days(now) < WARN_DAYS;
                    if h.granted.is_none() && ready {
                        h.granted = Some(now);
                    }
                    standing = h.standing(now);
                    changed |= standing != before;
                }
                refusal.unwrap_or(standing)
            }
        };
        if changed {
            self.save();
        }
        answer
    }

    /// Réserve `asked` pour ce serveur, à la place de `held` s'il en avait un autre.
    fn claim(
        &mut self,
        server: &str,
        asked: &str,
        held: Option<&str>,
        from: IpAddr,
        now: u64,
    ) -> Result<String, Standing> {
        let name = clean(asked)
            .filter(|n| !self.book.blocked.contains(n) && !reserved(n))
            .ok_or(Standing::Refused)?;
        if held == Some(&name) {
            return Ok(name);
        }
        let free = match self.book.names.get(&name) {
            None => true,
            Some(h) => h.granted.is_none() && now.saturating_sub(h.asked) >= WAIT,
        };
        if !free {
            return Err(Standing::Taken);
        }
        let holder = match held.and_then(|h| self.book.names.remove(h)) {
            // Changer d'alias garde la présence déjà acquise.
            Some(old) => Holder { asked: now, ..old },
            None => {
                let near = self.book.names.values();
                let near = near.filter(|h| h.from == Some(from)).count();
                let many = near >= PER_ADDRESS && !self.book.trusted.contains(server);
                if many || self.book.names.len() >= MAX {
                    return Err(Standing::TooMany);
                }
                Holder {
                    server: server.to_string(),
                    asked: now,
                    seen: now,
                    hours: BTreeSet::new(),
                    granted: None,
                    active: 0,
                    from: None,
                }
            }
        };
        self.book.names.insert(name.clone(), holder);
        Ok(name)
    }

    /// Le serveur que désigne cet alias, s'il est ouvert et pas suspendu.
    pub fn find(&self, name: &str, now: u64) -> Option<&str> {
        let holder = self.book.names.get(&clean(name)?)?;
        let open = matches!(
            holder.standing(now),
            Standing::Active | Standing::Quiet { .. }
        );
        open.then_some(holder.server.as_str())
    }

    pub fn list(&self, now: u64) -> Vec<Row> {
        let all = self.book.names.iter().filter(|(_, h)| !h.gone(now));
        all.map(|(name, h)| Row {
            name: name.clone(),
            server: h.server.clone(),
            standing: h.standing(now),
        })
        .collect()
    }

    /// L'administrateur désigne ce serveur, par l'empreinte de son certificat : son
    /// alias s'ouvre tout de suite, ou dès qu'il en demandera un. Faux : mal écrite.
    pub fn trust(&mut self, server: &str, now: u64) -> bool {
        let server = server.replace(':', "").to_ascii_lowercase();
        if crate::unhex(&server).is_none_or(|b| b.len() != 32) {
            return false;
        }
        self.sweep(now);
        let mut all = self.book.names.values_mut();
        if let Some(h) = all.find(|h| h.server == server && h.granted.is_none()) {
            h.open(now);
        }
        self.book.trusted.insert(server);
        self.save();
        true
    }

    /// Ouvre tout de suite un alias réservé. Faux : personne ne l'a demandé.
    pub fn open_now(&mut self, name: &str, now: u64) -> bool {
        self.sweep(now);
        let holder = clean(name).and_then(|n| self.book.names.get(&n));
        let Some(server) = holder.map(|h| h.server.clone()) else {
            return false;
        };
        self.trust(&server, now)
    }

    /// Retire un alias et le bloque, ou lève ce blocage. Faux : mal écrit.
    pub fn block(&mut self, name: &str, on: bool) -> bool {
        let Some(name) = clean(name) else {
            return false;
        };
        if on {
            if let Some(h) = self.book.names.remove(&name) {
                self.book.trusted.remove(&h.server);
            }
            self.book.blocked.insert(name);
        } else {
            self.book.blocked.remove(&name);
        }
        self.save();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 20_000 * DAY;
    const HOUR: u64 = 3600;
    const LIVELY: Option<u64> = Some(0);

    struct Bench(Aliases, PathBuf);

    impl Bench {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("zogmate-alias-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(Aliases::open(dir.join("alias.json")), dir)
        }

        fn note(&mut self, server: &str, name: &str, quiet: Option<u64>, now: u64) -> Standing {
            let from = format!("192.0.2.{}", server.len()).parse().unwrap();
            self.0.note(server, Some(name), quiet, from, now)
        }

        /// Une semaine allumé, une nouvelle par heure. Rend l'heure de la fin.
        fn week(&mut self, server: &str, name: &str, quiet: Option<u64>, from: u64) -> u64 {
            for h in 0..WEEK_HOURS {
                self.note(server, name, quiet, from + h * HOUR);
            }
            from + (WEEK_HOURS - 1) * HOUR
        }
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn an_alias_opens_after_a_week_online_with_people() {
        let mut b = Bench::new("semaine");
        let first = b.note("a", "Zogma", LIVELY, START);
        assert_eq!(
            first,
            Standing::Waiting {
                hours: 1,
                lively: true
            }
        );
        assert_eq!(b.0.find("zogma", START), None);
        // Réservé dès la demande.
        assert_eq!(b.note("bb", "zogma", LIVELY, START), Standing::Taken);
        let end = b.week("a", "zogma", LIVELY, START);
        assert_eq!(b.0.find("ZOGMA", end), Some("a"));
        // Relu tel quel après un redémarrage.
        let again = Aliases::open(b.1.join("alias.json"));
        assert_eq!(again.find("zogma", end), Some("a"));
        // Allumé une semaine sans personne : toujours en attente.
        let end = b.week("ccc", "desert", None, START);
        let alone = b.note("ccc", "desert", None, end);
        assert!(
            matches!(alone, Standing::Waiting { lively: false, .. }),
            "{alone:?}"
        );
        // Allumé une heure sur deux : pas assez.
        for h in 0..WEEK_HOURS {
            b.note("dddd", "soirs", LIVELY, START + h * 2 * HOUR);
        }
        assert_eq!(b.0.find("soirs", START + 2 * 7 * DAY), None);
    }

    #[test]
    fn a_quiet_server_is_warned_suspended_then_loses_it() {
        let mut b = Bench::new("calme");
        let end = b.week("a", "zogma", LIVELY, START);
        let mut at = |days: u64| {
            let now = end + days * DAY;
            let s = b.note("a", "zogma", Some(days * DAY), now);
            (s, b.0.find("zogma", now).is_some())
        };
        assert_eq!(at(6), (Standing::Active, true));
        assert_eq!(at(7), (Standing::Quiet { days: 7 }, true));
        assert_eq!(at(13), (Standing::Quiet { days: 1 }, true));
        assert_eq!(at(14), (Standing::Suspended { days: 16 }, false));
        // Suspendu, mais toujours à lui, et rendu dès que du monde revient.
        let now = end + 20 * DAY;
        assert_eq!(b.note("bb", "zogma", LIVELY, now), Standing::Taken);
        assert_eq!(b.note("a", "zogma", LIVELY, now), Standing::Active);
        // Éteint trente jours : libre pour un autre.
        let later = now + 30 * DAY;
        assert_eq!(b.0.find("zogma", later), None);
        let next = b.note("bb", "zogma", LIVELY, later);
        assert!(matches!(next, Standing::Waiting { .. }), "{next:?}");
    }

    #[test]
    fn a_reservation_does_not_block_a_name_for_ever() {
        let mut b = Bench::new("attente");
        // Allumé, sans personne : au bout de deux semaines, un autre peut le prendre.
        for d in 0..14 {
            b.note("a", "zogma", None, START + d * DAY);
        }
        assert_eq!(
            b.note("bb", "zogma", LIVELY, START + 13 * DAY),
            Standing::Taken
        );
        let next = b.note("bb", "zogma", LIVELY, START + 14 * DAY);
        assert!(matches!(next, Standing::Waiting { .. }), "{next:?}");
        assert_eq!(
            b.note("a", "zogma", None, START + 14 * DAY),
            Standing::Taken
        );
        // Éteint : au bout de trois jours.
        b.note("ccc", "autre", LIVELY, START + 14 * DAY);
        let next = b.note("dddd", "autre", LIVELY, START + 17 * DAY);
        assert!(matches!(next, Standing::Waiting { .. }), "{next:?}");
    }

    #[test]
    fn one_alias_each_and_it_can_change_or_be_given_back() {
        let mut b = Bench::new("un-seul");
        let end = b.week("a", "zogma", LIVELY, START);
        b.note("bb", "pris", LIVELY, end);
        // Un nom pris ne fait pas perdre le sien.
        assert_eq!(b.note("a", "pris", LIVELY, end), Standing::Taken);
        assert_eq!(b.0.find("zogma", end), Some("a"));
        assert_eq!(b.note("a", "nouveau", LIVELY, end), Standing::Active);
        assert_eq!(b.0.find("zogma", end), None);
        assert_eq!(b.0.find("nouveau", end), Some("a"));
        let from = "192.0.2.1".parse().unwrap();
        assert_eq!(b.0.note("a", None, None, from, end), Standing::Free);
        assert_eq!(b.0.find("nouveau", end), None);
    }

    #[test]
    fn the_administrator_does_not_wait() {
        let mut b = Bench::new("administrateur");
        let (mine, other) = ("ab".repeat(32), "cd".repeat(32));
        // Désigné avant la demande, avec l'empreinte telle que l'application l'affiche.
        let shown = ["AB"; 32].join(":");
        assert!(b.0.trust(&shown, START));
        assert_eq!(b.note(&mine, "zogma", None, START), Standing::Active);
        assert_eq!(b.0.find("zogma", START), Some(mine.as_str()));
        assert_eq!(b.note(&mine, "autre", None, START), Standing::Active);
        // Ou après, depuis le panel : par l'alias, s'il est réservé.
        assert!(!b.0.open_now("potes", START));
        b.note(&other, "potes", None, START);
        assert_eq!(b.0.find("potes", START), None);
        assert!(b.0.open_now("Potes", START));
        assert_eq!(b.0.find("potes", START), Some(other.as_str()));
        let again = Aliases::open(b.1.join("alias.json"));
        assert_eq!(again.find("potes", START), Some(other.as_str()));
        // Retiré, ou perdu faute de monde : il attend de nouveau comme les autres.
        b.0.block("potes", true);
        let next = b.note(&other, "copains", LIVELY, START);
        assert!(matches!(next, Standing::Waiting { .. }), "{next:?}");
        let later = START + 31 * DAY;
        let next = b.note(&mine, "autre", LIVELY, later);
        assert!(matches!(next, Standing::Waiting { .. }), "{next:?}");
        assert!(!b.0.trust("zogma", START));
    }

    #[test]
    fn some_names_are_refused() {
        let mut b = Bench::new("refus");
        for name in ["zogmate", "zogmate-fr", "sup-port", "Discord", "a.b", "x"] {
            assert_eq!(
                b.note("a", name, LIVELY, START),
                Standing::Refused,
                "{name}"
            );
        }
        b.note("a", "zogma", LIVELY, START);
        assert!(b.0.block("zogma", true));
        assert_eq!(b.note("a", "zogma", LIVELY, START), Standing::Refused);
        assert!(b.0.block("zogma", false));
        assert!(matches!(
            b.note("a", "zogma", LIVELY, START),
            Standing::Waiting { .. }
        ));
    }

    #[test]
    fn a_home_cannot_take_every_name() {
        let mut b = Bench::new("foyer");
        let from = "192.0.2.9".parse().unwrap();
        for i in 0..=PER_ADDRESS {
            let s = b.0.note(
                &format!("s{i}"),
                Some(&format!("nom{i}")),
                LIVELY,
                from,
                START,
            );
            assert_eq!(s == Standing::TooMany, i == PER_ADDRESS, "{i}");
        }
    }
}

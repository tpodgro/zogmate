//! Les visites et les clics sur le lien d'un créateur (`zogmate.com/?code=NOM`).
//!
//! Le site n'a ni cookie ni identifiant. Une personne compte une fois par jour et
//! par geste, reconnue à une empreinte de son adresse et de son navigateur, gardée
//! en mémoire jusqu'à minuit (UTC). Seuls les totaux du mois sont écrits, dans un
//! petit fichier à côté du journal.

use crate::census::home;
use crate::creators::{Row, Tracked};
use crate::rules::{self, DAY};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;

/// Gestes comptés par jour pour une même adresse, et en tout.
pub const PER_ADDRESS: u32 = 100;
const MAX: usize = 500_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum To {
    Visit,
    Store,
    Direct,
    Browser,
}

#[derive(Debug, Deserialize)]
pub struct Click {
    pub code: String,
    pub to: To,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clicks {
    pub visit: u32,
    pub store: u32,
    pub direct: u32,
    pub browser: u32,
}

impl Clicks {
    fn add(&mut self, to: To) {
        let n = match to {
            To::Visit => &mut self.visit,
            To::Store => &mut self.store,
            To::Direct => &mut self.direct,
            To::Browser => &mut self.browser,
        };
        *n = n.saturating_add(1);
    }
}

/// Chaque code, puis chaque mois (voir `rules::month_of`).
type Months = BTreeMap<String, BTreeMap<u64, Clicks>>;

pub(crate) struct Counter {
    path: PathBuf,
    months: Months,
    day: u64,
    seen: HashSet<[u8; 32]>,
    near: HashMap<IpAddr, u32>,
}

impl Counter {
    /// Un fichier illisible repart de zéro : ces chiffres ne valent pas un arrêt.
    pub fn open(path: PathBuf) -> Self {
        let months = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| {
                tracing::error!("clics illisibles, repartis de zéro : {e}");
                let _ = std::fs::rename(&path, path.with_extension("illisible"));
                Months::new()
            }),
            Err(_) => Months::new(),
        };
        Self {
            path,
            months,
            day: 0,
            seen: HashSet::new(),
            near: HashMap::new(),
        }
    }

    /// Compte un geste sur le lien de `code`, un nom normalisé et connu. Faux :
    /// trop de gestes viennent de cette adresse.
    pub fn note(&mut self, code: &str, to: To, from: IpAddr, browser: &str, now: u64) -> bool {
        let day = now / DAY;
        if self.day != day {
            self.day = day;
            self.seen.clear();
            self.near.clear();
        }
        let from = home(from);
        let who = Sha256::digest(format!("{code}|{to:?}|{from}|{browser}")).into();
        if self.seen.contains(&who) {
            return true;
        }
        let near = self.near.entry(from).or_default();
        if *near >= PER_ADDRESS || self.seen.len() >= MAX {
            return false;
        }
        *near += 1;
        self.seen.insert(who);
        let months = self.months.entry(code.to_string()).or_default();
        months.entry(rules::month_of(day)).or_default().add(to);
        if let Err(e) = self.save() {
            tracing::error!("clics non écrits : {e:#}");
        }
        true
    }

    fn save(&self) -> Result<()> {
        let new = self.path.with_extension("nouveau");
        std::fs::write(&new, serde_json::to_vec(&self.months)?)?;
        std::fs::rename(&new, &self.path).context("remplacement des clics")
    }

    /// Ajoute les clics au suivi des codes.
    pub fn join(&self, mut all: Vec<Tracked>) -> Vec<Tracked> {
        for code in &mut all {
            let name = crate::normalize_code(&code.name);
            for (month, clicks) in self.months.get(&name).into_iter().flatten() {
                let (year, month) = (month / 12, month % 12 + 1);
                let at = (code.months).binary_search_by_key(&(year, month), |r| (r.year, r.month));
                let at = at.unwrap_or_else(|at| {
                    let row = Row {
                        year,
                        month,
                        ..Row::default()
                    };
                    code.months.insert(at, row);
                    at
                });
                code.months[at].clicks = *clicks;
            }
        }
        all
    }
}

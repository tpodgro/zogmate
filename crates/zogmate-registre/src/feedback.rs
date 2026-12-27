//! Les feedbacks : ce que les gens proposent ou signalent, et ce que
//! l'administrateur en fait. Le journal du registre les garde (voir `ledger`),
//! ce module dit seulement où en est chacun.

use crate::rules::{DAY, Status, Topic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Feedbacks rendus à chaque personne, et montrés à l'administrateur par état.
const MINE: usize = 10;
const SHOWN: usize = 200;
/// Longueur de l'extrait rendu à son auteur : l'état voyage chaque minute.
const EXCERPT: usize = 120;

/// Un feedback, tel que l'administrateur le voit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sheet {
    pub n: u32,
    pub id: String,
    pub tag: String,
    pub at: u64,
    pub topic: Topic,
    pub text: String,
    pub version: String,
    pub status: Status,
    /// Sparks versés jusqu'ici.
    pub paid: u32,
    /// Chaque versement et sa date.
    #[serde(skip)]
    gains: Vec<(u64, u32)>,
    /// Dernier changement.
    #[serde(skip)]
    changed: u64,
}

/// Un de mes feedbacks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mine {
    pub n: u32,
    pub at: u64,
    pub excerpt: String,
    pub status: Status,
    /// Ce qu'il m'a rapporté, et quand.
    pub gains: Vec<(u64, u32)>,
}

/// Une page de feedbacks, et combien il y en a dans chaque état.
#[derive(Debug, Serialize)]
pub struct Feedbacks {
    pub counts: BTreeMap<Status, usize>,
    /// Du plus récent au plus ancien.
    pub list: Vec<Sheet>,
}

#[derive(Default)]
pub(crate) struct Board {
    all: BTreeMap<u32, Sheet>,
    last: u32,
}

impl Board {
    /// `id` est vide si le compte a été effacé : seul le numéro reste pris.
    pub fn add(&mut self, at: u64, id: &str, n: u32, topic: Topic, text: &str, version: &str) {
        self.last = self.last.max(n);
        if id.is_empty() {
            return;
        }
        let sheet = Sheet {
            n,
            id: id.to_string(),
            tag: zogmate_proto::tag_of(id),
            at,
            topic,
            text: text.to_string(),
            version: version.to_string(),
            status: Status::New,
            paid: 0,
            gains: vec![],
            changed: at,
        };
        self.all.insert(n, sheet);
    }

    pub fn judge(&mut self, at: u64, n: u32, status: Status, amount: u32) {
        if let Some(sheet) = self.all.get_mut(&n) {
            sheet.status = status;
            sheet.changed = at;
            sheet.paid += amount;
            if amount > 0 {
                sheet.gains.push((at, amount));
            }
        }
    }

    pub fn next(&self) -> u32 {
        self.last + 1
    }

    pub fn get(&self, n: u32) -> Option<&Sheet> {
        self.all.get(&n)
    }

    fn of<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Sheet> {
        self.all.values().filter(move |s| s.id == id)
    }

    pub fn has(&self, id: &str, text: &str) -> bool {
        self.of(id).any(|s| s.text == text)
    }

    pub fn sent_on(&self, id: &str, day: u64) -> usize {
        self.of(id).filter(|s| s.at / DAY == day).count()
    }

    pub fn mine(&self, id: &str) -> Vec<Mine> {
        let mut mine: Vec<&Sheet> = self.of(id).collect();
        mine.sort_by_key(|s| std::cmp::Reverse((s.changed, s.n)));
        let short = |s: &Sheet| Mine {
            n: s.n,
            at: s.at,
            excerpt: s.text.chars().take(EXCERPT).collect(),
            status: s.status,
            gains: s.gains.clone(),
        };
        mine.into_iter().take(MINE).map(short).collect()
    }

    pub fn list(&self, status: Status) -> Feedbacks {
        let mut counts = BTreeMap::new();
        for sheet in self.all.values() {
            *counts.entry(sheet.status).or_default() += 1;
        }
        let list = self.all.values().rev().filter(|s| s.status == status);
        Feedbacks {
            counts,
            list: list.take(SHOWN).cloned().collect(),
        }
    }
}

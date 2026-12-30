//! Les codes créateur : un nom choisi, que quelqu'un partage avec sa communauté.
//! Le journal du registre garde les mouvements (voir `ledger`), les compteurs se
//! recalculent en le relisant. Ils ne disent jamais qui s'est inscrit.

use crate::clicks::Clicks;
use crate::rules::{self, DAY, Item};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ce qu'un code accepte encore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Door {
    Open,
    /// Plus de nouveaux ; ceux déjà inscrits touchent encore leur gain.
    Closed,
    /// Plus rien n'est versé, à personne.
    Stopped,
}

impl Door {
    /// Un code dont le créateur a effacé son compte ne prend plus personne.
    pub(crate) fn owned(self, by: &str) -> Self {
        match self {
            Door::Open if by.is_empty() => Door::Closed,
            door => door,
        }
    }
}

/// Comment l'application d'un nouveau a été installée. Elle le dit elle-même.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Store,
    /// Par l'installeur téléchargé.
    Direct,
    #[default]
    #[serde(other)]
    Other,
}

/// Ce qui s'est passé un mois donné.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Month {
    pub joined: u32,
    /// Parmi eux, venus du Microsoft Store, puis de l'installeur.
    pub store: u32,
    pub direct: u32,
    /// Restés `rules::CREATOR_DAYS` jours.
    pub stayed: u32,
    /// Parmi eux, ceux qui ont rapporté au créateur : le plafond s'applique ici.
    pub rewarded: u32,
    /// Sparks versés au créateur, puis aux nouveaux.
    pub creator: u32,
    pub welcome: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Creator {
    pub name: String,
    /// Vide : le créateur a effacé son compte.
    pub by: String,
    pub item: Item,
    pub monthly: u32,
    pub made: u64,
    pub door: Door,
    /// Numérotés comme `rules::month_of`.
    pub months: BTreeMap<u64, Month>,
}

impl Creator {
    pub fn month(&mut self, at: u64) -> &mut Month {
        self.months.entry(rules::month_of(at / DAY)).or_default()
    }

    /// Le créateur peut-il encore être récompensé ce mois-ci ?
    pub fn room(&self, now: u64) -> bool {
        self.this_month(now).rewarded < self.monthly
    }

    pub fn this_month(&self, now: u64) -> Month {
        let month = rules::month_of(now / DAY);
        self.months.get(&month).copied().unwrap_or_default()
    }

    pub fn total(&self) -> Month {
        self.months.values().fold(Month::default(), |a, m| Month {
            joined: a.joined + m.joined,
            store: a.store + m.store,
            direct: a.direct + m.direct,
            stayed: a.stayed + m.stayed,
            rewarded: a.rewarded + m.rewarded,
            creator: a.creator + m.creator,
            welcome: a.welcome + m.welcome,
        })
    }

    pub fn mine(&self, now: u64) -> Mine {
        Mine {
            name: self.name.clone(),
            open: self.door == Door::Open,
            monthly: self.monthly,
            month: self.this_month(now),
            total: self.total(),
        }
    }
}

/// Mon code, tel que l'application me le montre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mine {
    pub name: String,
    pub open: bool,
    pub monthly: u32,
    pub month: Month,
    pub total: Month,
}

/// Le code d'un créateur que j'ai donné en arrivant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invited {
    pub name: String,
    /// Mes jours de vocal, sans dépasser `rules::CREATOR_DAYS`.
    pub days: u16,
    /// Les Sparks de bienvenue sont versés.
    pub paid: bool,
}

/// Un code, tel que le panel d'administration le montre.
#[derive(Debug, Clone, Serialize)]
pub struct Tracked {
    pub name: String,
    pub id: String,
    pub tag: String,
    pub item: Item,
    pub monthly: u32,
    pub made: u64,
    pub door: Door,
    /// Inscrits qui ont gagné des Sparks en vocal ces sept derniers jours.
    pub active: usize,
    pub total: Month,
    /// Du plus ancien au plus récent.
    pub months: Vec<Row>,
}

/// Un mois du suivi : ce que le registre a compté, et les clics sur le lien.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Row {
    pub year: u64,
    /// De 1 à 12.
    pub month: u64,
    pub all: Month,
    pub clicks: Clicks,
}

/// Un nom de code lisible à voix haute : lettres sans accent et chiffres.
pub(crate) fn tidy(name: &str) -> Option<String> {
    let name = name.trim().to_ascii_uppercase();
    let good = name.bytes().all(|b| b.is_ascii_alphanumeric());
    (good && rules::CREATOR_CODE.contains(&name.len())).then_some(name)
}

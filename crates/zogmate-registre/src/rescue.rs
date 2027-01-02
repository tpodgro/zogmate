//! La copie de secours des comptes, pour qui a perdu tous ses appareils.
//!
//! L'application chiffre le compte avec le code de secours avant de l'envoyer, et
//! ne donne jamais ce code : le registre garde des octets qu'il ne peut pas
//! ouvrir. Il les range à une place tirée du code elle aussi, à sens unique. Qui a
//! le code retrouve la place, la copie, puis l'ouvre chez lui.
//!
//! Un compte n'a qu'une copie, dans un fichier `identité-place`. Un fichier vide
//! sans place retient que la personne a supprimé la sienne : un autre de ses
//! appareils, pas encore au courant, ne doit pas la remettre.

use crate::census::home;
use crate::rules::DAY;
use crate::unhex;
use anyhow::{Context, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// Poids d'une copie : plus que ce qui passe d'un appareil à l'autre.
pub const WEIGHT: usize = 64 * 1024;
/// Poids de toutes les copies : au-delà, plus de nouvelles.
const ALL: u64 = 2 * 1024 * 1024 * 1024;
/// Par foyer et par jour : comptes qui déposent leur première copie, et codes
/// essayés sans rien trouver.
pub const NEW_PER_DAY: u32 = 20;
pub const MISSES_PER_DAY: u32 = 50;
const NEW: &str = "nouveau";

/// Demande de la copie rangée à cette place.
#[derive(Debug, Serialize, Deserialize)]
pub struct Seek {
    pub place: String,
}

/// Une copie, telle qu'elle voyage.
#[derive(Debug, Serialize, Deserialize)]
pub struct Found {
    pub sealed: String,
}

pub fn pack(sealed: &[u8]) -> String {
    STANDARD.encode(sealed)
}

pub fn unpack(sealed: &str) -> Option<Vec<u8>> {
    STANDARD.decode(sealed).ok()
}

/// Pourquoi une copie n'est pas prise, ou pas rendue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    BadRequest,
    /// Le code a été changé ou supprimé depuis un autre appareil.
    Replaced,
    Unknown,
    TooMany,
    Unavailable,
}

impl No {
    pub fn code(self) -> &'static str {
        match self {
            No::BadRequest => "bad_request",
            No::Replaced => "rescue_replaced",
            No::Unknown => "rescue_unknown",
            No::TooMany => "too_many",
            No::Unavailable => "unavailable",
        }
    }
}

struct Kept {
    /// Vide : supprimée.
    place: String,
    weight: u64,
}

/// Compteurs du jour, en mémoire : aucune adresse n'est écrite.
#[derive(Default)]
struct Today {
    day: u64,
    new: HashMap<IpAddr, u32>,
    missed: HashMap<IpAddr, u32>,
}

pub(crate) struct Rescues {
    dir: PathBuf,
    kept: HashMap<String, Kept>,
    /// Le compte de chaque place.
    places: HashMap<String, String>,
    weight: u64,
    today: Today,
}

fn digest(text: &str) -> bool {
    text.len() == 64 && !text.bytes().any(|b| b.is_ascii_uppercase()) && unhex(text).is_some()
}

impl Rescues {
    pub fn open(dir: PathBuf) -> Self {
        let mut all = Self {
            dir,
            kept: HashMap::new(),
            places: HashMap::new(),
            weight: 0,
            today: Today::default(),
        };
        let mut files: Vec<_> = (std::fs::read_dir(&all.dir).into_iter().flatten())
            .flatten()
            .filter_map(|f| {
                let name = f.file_name().into_string().ok()?;
                let (id, place) = name.split_once('-')?;
                let known = digest(id) && (place.is_empty() || digest(place));
                let about = f.metadata().ok().filter(|_| known)?;
                let (id, place) = (id.to_string(), place.to_string());
                Some((about.modified().ok()?, id, place, about.len()))
            })
            .collect();
        // Une coupure a pu laisser l'ancienne copie à côté de la nouvelle.
        files.sort();
        for (_, id, place, weight) in files {
            all.note(&id, Kept { place, weight });
        }
        all
    }

    fn file(&self, id: &str, place: &str) -> PathBuf {
        self.dir.join(format!("{id}-{place}"))
    }

    /// Retient la copie de ce compte, et oublie celle d'avant.
    fn note(&mut self, id: &str, kept: Kept) {
        self.weight += kept.weight;
        if !kept.place.is_empty() {
            self.places.insert(kept.place.clone(), id.to_string());
        }
        let place = kept.place.clone();
        if let Some(old) = self.kept.insert(id.to_string(), kept) {
            self.weight -= old.weight;
            if old.place != place {
                self.places.remove(&old.place);
                let _ = std::fs::remove_file(self.file(id, &old.place));
            }
        }
    }

    fn write(&self, to: &Path, sealed: &[u8]) -> Result<()> {
        std::fs::create_dir_all(&self.dir).context("création du dossier")?;
        let new = self.dir.join(NEW);
        let _ = std::fs::remove_file(&new);
        crate::signed::write_private(&new, sealed)?;
        std::fs::rename(&new, to).context("remplacement")
    }

    fn set(&mut self, id: &str, place: &str, sealed: &[u8]) -> Result<(), No> {
        self.write(&self.file(id, place), sealed).map_err(|e| {
            tracing::error!("copie de secours non écrite : {e:#}");
            No::Unavailable
        })?;
        let (place, weight) = (place.to_string(), sealed.len() as u64);
        self.note(id, Kept { place, weight });
        Ok(())
    }

    fn today(&mut self, now: u64) -> &mut Today {
        if self.today.day != now / DAY {
            self.today = Today {
                day: now / DAY,
                ..Today::default()
            };
        }
        &mut self.today
    }

    /// Range la copie de ce compte. `fresh` : le code vient d'être créé et remplace
    /// celui d'avant. Sinon, c'est la même copie, remise à jour.
    pub fn keep(
        &mut self,
        id: &str,
        place: &str,
        sealed: &str,
        fresh: bool,
        from: IpAddr,
        now: u64,
    ) -> Result<(), No> {
        let sealed = unpack(sealed).filter(|s| !s.is_empty() && s.len() <= WEIGHT);
        let sealed = sealed.filter(|_| digest(place)).ok_or(No::BadRequest)?;
        if self.places.get(place).is_some_and(|owner| owner != id) {
            return Err(No::BadRequest);
        }
        match self.kept.get(id) {
            Some(kept) if kept.place != place && !fresh => return Err(No::Replaced),
            Some(_) => {}
            None => {
                let new = self.today(now).new.entry(home(from)).or_default();
                if *new >= NEW_PER_DAY {
                    return Err(No::TooMany);
                }
                *new += 1;
            }
        }
        if self.weight + sealed.len() as u64 > ALL {
            tracing::error!("plus de place pour les copies de secours");
            return Err(No::Unavailable);
        }
        self.set(id, place, &sealed)
    }

    /// Supprime la copie de ce compte : son code ne sert plus à rien.
    pub fn drop_copy(&mut self, id: &str) -> Result<(), No> {
        match self.kept.contains_key(id) {
            true => self.set(id, "", &[]),
            false => Ok(()),
        }
    }

    /// La copie rangée à cette place.
    pub fn find(&mut self, place: &str, from: IpAddr, now: u64) -> Result<Found, No> {
        let missed = &mut self.today(now).missed;
        if (missed.get(&home(from))).is_some_and(|n| *n >= MISSES_PER_DAY) {
            return Err(No::TooMany);
        }
        let Some(id) = self.places.get(place) else {
            *self.today.missed.entry(home(from)).or_default() += 1;
            return Err(No::Unknown);
        };
        let sealed = std::fs::read(self.file(id, place)).map_err(|e| {
            tracing::error!("copie de secours illisible : {e}");
            No::Unavailable
        })?;
        let sealed = pack(&sealed);
        Ok(Found { sealed })
    }
}

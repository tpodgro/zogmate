//! Les feedbacks : ce que les gens proposent ou signalent, et ce que
//! l'administrateur en fait. Le journal du registre les garde (voir `ledger`),
//! ce module dit seulement où en est chacun.

use crate::rules::{DAY, PICTURE_MAX, PICTURES_KEPT, Status, Topic};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Feedbacks rendus à chaque personne, et montrés à l'administrateur par état.
const MINE: usize = 10;
const SHOWN: usize = 200;
/// Personnes dans le classement.
const TOP: usize = 10;
/// Longueur de l'extrait rendu à son auteur : l'état voyage chaque minute.
const EXCERPT: usize = 120;
/// Longueur d'un pseudo, comme sur un serveur.
const NAME_MAX: usize = 32;

/// Une capture, telle qu'elle voyage : du JPEG, en base64.
pub fn pack(jpeg: &[u8]) -> String {
    STANDARD.encode(jpeg)
}

/// La capture reçue. Rien si ce n'est pas un JPEG, ou s'il est trop lourd.
pub fn unpack(picture: &str) -> Option<Vec<u8>> {
    let jpeg = STANDARD.decode(picture).ok()?;
    (jpeg.len() <= PICTURE_MAX && jpeg.starts_with(&[0xFF, 0xD8, 0xFF])).then_some(jpeg)
}

/// Le pseudo donné par l'application, sans rien d'invisible ni de trop long. Il ne
/// prouve rien : seul le tag désigne un compte.
pub fn signature(name: &str) -> String {
    let odd = |c: char| {
        c.is_control()
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
    };
    let kept: String = name.chars().filter(|c| !odd(*c)).collect();
    let kept: String = kept.trim().chars().take(NAME_MAX).collect();
    kept.trim_end().to_string()
}

/// Un feedback, tel que l'administrateur le voit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sheet {
    pub n: u32,
    pub id: String,
    pub tag: String,
    /// Son pseudo ce jour-là. Vide : l'application ne le donnait pas encore.
    pub name: String,
    pub at: u64,
    pub topic: Topic,
    pub text: String,
    pub version: String,
    pub status: Status,
    /// Une capture est jointe, et encore gardée.
    pub picture: bool,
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

/// Ce qu'une personne a apporté, tous ses feedbacks confondus.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Contributor {
    pub id: String,
    pub tag: String,
    /// Son dernier pseudo connu, ou rien.
    pub name: String,
    pub sent: usize,
    /// Retenus, traités compris.
    pub kept: usize,
    pub done: usize,
    /// Sparks versés pour ses feedbacks.
    pub paid: u32,
}

/// Une page de feedbacks, et combien il y en a dans chaque état.
#[derive(Debug, Serialize)]
pub struct Feedbacks {
    pub counts: BTreeMap<Status, usize>,
    /// Du plus récent au plus ancien.
    pub list: Vec<Sheet>,
    /// Qui aide le plus, quel que soit l'état demandé.
    pub top: Vec<Contributor>,
}

#[derive(Default)]
pub(crate) struct Board {
    all: BTreeMap<u32, Sheet>,
    last: u32,
}

impl Board {
    /// `id` est vide si le compte a été effacé : seul le numéro reste pris.
    #[allow(clippy::too_many_arguments)]
    pub fn add(
        &mut self,
        at: u64,
        id: &str,
        n: u32,
        topic: Topic,
        text: &str,
        version: &str,
        name: &str,
    ) {
        self.last = self.last.max(n);
        if id.is_empty() {
            return;
        }
        let sheet = Sheet {
            n,
            id: id.to_string(),
            tag: zogmate_proto::tag_of(id),
            name: name.to_string(),
            at,
            topic,
            text: text.to_string(),
            version: version.to_string(),
            status: Status::New,
            picture: false,
            paid: 0,
            gains: vec![],
            changed: at,
        };
        self.all.insert(n, sheet);
    }

    /// Le feedback `n` a une capture. Au-delà de `PICTURES_KEPT`, la plus ancienne
    /// n'est plus gardée.
    pub fn illustrate(&mut self, n: u32) {
        if let Some(sheet) = self.all.get_mut(&n) {
            sheet.picture = true;
        }
        let mut with = self.all.values_mut().rev().filter(|s| s.picture);
        if let Some(old) = with.nth(PICTURES_KEPT) {
            old.picture = false;
        }
    }

    pub fn has_picture(&self, n: u32) -> bool {
        self.get(n).is_some_and(|s| s.picture)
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

    /// Ceux qui sont retenus, traités compris.
    pub fn kept<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Sheet> {
        self.of(id).filter(|s| s.status >= Status::Accepted)
    }

    /// Ce feedback est déjà là, avec sa capture s'il en a une.
    pub fn has(&self, id: &str, text: &str, picture: bool) -> bool {
        self.of(id)
            .any(|s| s.text == text && (s.picture || !picture))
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
            top: self.top(),
        }
    }

    /// D'abord les feedbacks retenus, puis traités : en envoyer beaucoup ne suffit
    /// pas à monter. À égalité, le nombre d'envois, puis le premier arrivé.
    fn top(&self) -> Vec<Contributor> {
        let mut people: Vec<Contributor> = vec![];
        let mut places = BTreeMap::new();
        for sheet in self.all.values() {
            let place = *places.entry(&sheet.id).or_insert_with(|| {
                people.push(Contributor {
                    id: sheet.id.clone(),
                    tag: sheet.tag.clone(),
                    name: String::new(),
                    sent: 0,
                    kept: 0,
                    done: 0,
                    paid: 0,
                });
                people.len() - 1
            });
            let person = &mut people[place];
            person.sent += 1;
            if !sheet.name.is_empty() {
                person.name.clone_from(&sheet.name);
            }
            person.kept += usize::from(matches!(sheet.status, Status::Accepted | Status::Done));
            person.done += usize::from(sheet.status == Status::Done);
            person.paid += sheet.paid;
        }
        people.sort_by_key(|p| std::cmp::Reverse((p.kept, p.done, p.sent)));
        people.truncate(TOP);
        people
    }
}

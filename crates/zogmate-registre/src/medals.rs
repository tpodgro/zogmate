//! Les badges du profil : ce que chacun demande, d'après ce que le registre compte.
//!
//! Leur liste, leurs noms et leurs dessins sont dans `assets/badges.json`, que fabrique
//! `tools/gen-badges.js`. Un numéro ne change jamais : il est dans les preuves signées.
//! L'application et la page déduisent seules ceux de l'ancienneté (1 à 11) et Flamme
//! Alpha (54) : la preuve dit déjà depuis quand, et qui était là au début.

use crate::rules::{First, MILESTONES};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Badges montrés sur une carte de profil.
pub const SHOWN: usize = 6;
/// Numéro du dernier badge.
pub const LAST: u8 = 54;

/// Parties gagnées d'un même jeu : au-delà, le registre ne les compte plus.
pub const WINS: usize = 10;

/// Les jeux de Zogmate où l'on gagne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Game {
    Draw,
    Poker,
    Refuge,
    Wolves,
}

const GAMES: [Game; 4] = [Game::Draw, Game::Poker, Game::Refuge, Game::Wolves];

/// Ce qui se compte pour un badge et que le compte ne garde pas ailleurs.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    /// Défis du jour réussis, jours de jeu, jours où mon écran a été regardé.
    pub quests: u32,
    pub games: u32,
    pub shares: u32,
    pub crowd: bool,
    /// Tous les défis d'une même semaine, et le dernier palier d'une saison.
    pub week: bool,
    pub season: bool,
    /// Objets offerts.
    pub given: u32,
    /// Parties gagnées, sans compter deux fois la même.
    pub wins: BTreeMap<Game, BTreeSet<String>>,
}

impl Tally {
    /// Cette victoire compte-t-elle encore ?
    pub fn counts(&self, game: Game, table: &str) -> bool {
        let wins = self.wins.get(&game);
        wins.is_none_or(|w| w.len() < WINS && !w.contains(table))
    }
}

/// Un compte, vu par les badges.
pub(crate) struct Facts<'a> {
    pub tally: &'a Tally,
    pub firsts: &'a BTreeSet<First>,
    pub voice_days: u16,
    pub sponsored: usize,
    /// Feedbacks retenus (traités compris) : idées, problèmes, tous. Puis ceux qui
    /// sont traités.
    pub ideas: usize,
    pub bugs: usize,
    pub kept: usize,
    pub done: usize,
    pub items: usize,
    pub mythic: bool,
}

/// Les badges gagnés, dans l'ordre de leurs numéros.
pub(crate) fn earned(f: &Facts) -> Vec<u8> {
    let first = |one| f.firsts.contains(&one);
    let wins = |game| f.tally.wins.get(&game).map_or(0, BTreeSet::len);
    let arrival = [
        First::Server,
        First::Flame,
        First::Friend,
        First::Call,
        First::Backup,
        First::Host,
    ]
    .map(first);
    let voice = MILESTONES.map(|(days, _)| f.voice_days >= days);
    let quests = [10, 50, 200, 500].map(|n| f.tally.quests >= n);
    let won = GAMES.map(|game| wins(game) >= WINS);
    let all: [(u8, &[bool]); 15] = [
        (12, &arrival),
        (18, &[arrival.iter().all(|got| *got)]),
        (19, &voice),
        (23, &[f.tally.crowd]),
        (24, &quests),
        (28, &[f.tally.week, f.tally.season]),
        (
            30,
            &[first(First::Game), first(First::Win), f.tally.games >= 25],
        ),
        (33, &won),
        (37, &[GAMES.iter().all(|game| wins(*game) > 0)]),
        (38, &[f.ideas > 0, f.bugs > 0, f.kept >= 5]),
        (41, &[f.done >= 10, f.done >= 25]),
        (
            43,
            &[
                first(First::Share),
                first(First::Clip),
                f.tally.shares >= 25,
            ],
        ),
        (46, &[1, 5, 15].map(|n| f.sponsored >= n)),
        (49, &[1, 10].map(|n| f.tally.given >= n)),
        (51, &[f.items >= 10, f.items >= 50, f.mythic]),
    ];
    let numbered = all.iter().flat_map(|(n, got)| (*n..).zip(got.iter()));
    numbered.filter(|(_, got)| **got).map(|(n, _)| n).collect()
}

/// Un choix possible : pas plus de `SHOWN` badges, chacun une fois.
pub fn choosable(badges: &[u8]) -> bool {
    let known = badges.iter().all(|n| (1..=LAST).contains(n));
    let once = badges.iter().collect::<BTreeSet<_>>().len() == badges.len();
    known && once && badges.len() <= SHOWN
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Qui a tout fait a tous les badges, et rien fait, aucun.
    #[test]
    fn every_badge_can_be_earned() {
        let tables: BTreeSet<String> = (0..WINS).map(|n| n.to_string()).collect();
        let tally = Tally {
            quests: 500,
            games: 25,
            shares: 25,
            crowd: true,
            week: true,
            season: true,
            given: 10,
            wins: GAMES.map(|g| (g, tables.clone())).into(),
        };
        let firsts = [
            First::Flame,
            First::Server,
            First::Friend,
            First::Call,
            First::Backup,
            First::Host,
            First::Game,
            First::Win,
            First::Share,
            First::Clip,
        ]
        .into();
        let most = Facts {
            tally: &tally,
            firsts: &firsts,
            voice_days: 365,
            sponsored: 15,
            ideas: 1,
            bugs: 1,
            kept: 25,
            done: 25,
            items: 50,
            mythic: true,
        };
        assert_eq!(earned(&most), (12..LAST).collect::<Vec<u8>>());
        let none = Facts {
            tally: &Tally::default(),
            firsts: &BTreeSet::new(),
            voice_days: 9,
            sponsored: 0,
            ideas: 0,
            bugs: 0,
            kept: 0,
            done: 0,
            items: 9,
            mythic: false,
        };
        assert_eq!(earned(&none), Vec::<u8>::new());
    }

    /// Les numéros d'ici sont ceux de la liste partagée.
    #[test]
    fn the_numbers_are_those_of_the_list() {
        let list = include_str!("../../../assets/badges.json");
        let list: serde_json::Value = serde_json::from_str(list).unwrap();
        let badges = list.as_array().unwrap().iter();
        let badges: Vec<(u64, &str)> = badges
            .flat_map(|f| f["badges"].as_array().unwrap())
            .map(|b| (b["n"].as_u64().unwrap(), b["nom"].as_str().unwrap()))
            .collect();
        let numbers: Vec<u64> = badges.iter().map(|b| b.0).collect();
        assert_eq!(numbers, (1..=u64::from(LAST)).collect::<Vec<_>>());
        for (n, name) in [
            (12, "Bienvenue"),
            (18, "Bien installé"),
            (19, "Murmure"),
            (23, "Grande tablée"),
            (24, "Apprenti"),
            (28, "Semaine parfaite"),
            (30, "Première partie"),
            (33, "Gribouilleur"),
            (37, "Touche-à-tout"),
            (38, "Bonne idée"),
            (41, "Bâtisseur"),
            (43, "En direct"),
            (46, "Main tendue"),
            (49, "Bonne surprise"),
            (51, "Coquet"),
            (54, "Flamme Alpha"),
        ] {
            assert!(badges.contains(&(n, name)), "{n} {name}");
        }
    }
}

//! Les comptes.
//!
//! La seule chose écrite est un journal (`journal.jsonl`), une ligne par
//! opération, réécrit seulement quand quelqu'un efface son compte : les soldes sont recalculés en le relisant au
//! démarrage. Une ligne contient tous les mouvements d'une opération, qui est
//! donc enregistrée en entier ou pas du tout.
//!
//! Le temps passé en vocal vit en mémoire : un redémarrage fait perdre au plus
//! la demi-heure en cours, jamais un gain déjà versé.

use crate::cash::{Nets, Tables};
use crate::creators::{self, Creator, Door, Invited, Origin, Row, Tracked};
use crate::feedback::{self, Board, Feedbacks, Mine, Sheet as FeedbackSheet};
use crate::medals::{self, Game, Tally};
use crate::moves::{self, Move, What};
use crate::pots::{self, Pots, Stake};
use crate::rules::{
    self, Catalogue, DAY, First, Item, Prize, Quest, SendLimits, Status, Tier, Topic, Weekly,
};
use crate::signed::{Action, Unlocked};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Raison d'un gain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Gain {
    Voice,
    Block,
    Share,
    Week,
    First(First),
    Sponsor,
    Sponsored,
    Code(Tier),
    Game,
    Crowd,
    /// Ce nombre de jours de vocal, depuis toujours.
    Days(u16),
    Quest(Quest),
    /// Un nouveau venu avec mon code créateur est resté, ou je suis ce nouveau.
    Creator,
    Welcome,
}

impl Gain {
    /// Inconnu des applications d'avant la 0.30.0, qui ne liraient pas une
    /// réponse où il figure.
    fn recent(self) -> bool {
        matches!(
            self,
            Gain::Game | Gain::Crowd | Gain::Days(_) | Gain::Quest(_)
        )
    }
}

fn one() -> u8 {
    1
}

fn is_one(n: &u8) -> bool {
    *n == 1
}

/// Un mouvement du journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Event {
    Opened {
        id: String,
        /// Code à donner à ses filleuls.
        code: String,
    },
    Earned {
        id: String,
        gain: Gain,
        amount: u32,
    },
    Bought {
        id: String,
        item: Item,
        price: u32,
    },
    /// Premier port d'objets achetés, puis un achat rendu avec son prix.
    Worn {
        id: String,
        items: Vec<Item>,
    },
    Returned {
        id: String,
        items: Vec<Item>,
        price: u32,
    },
    Sponsored {
        id: String,
        by: String,
    },
    /// Un jour de vocal avec son parrain.
    Together {
        id: String,
    },
    /// Code créateur, puis ce qu'il devient. `by` est vide une fois le compte du
    /// créateur effacé.
    CreatorMade {
        name: String,
        by: String,
        item: Item,
        monthly: u32,
    },
    CreatorSet {
        name: String,
        door: Door,
        monthly: u32,
    },
    /// Quelqu'un arrive avec ce code, puis reste. `rewarded` : le créateur touche
    /// sa part, le plafond du mois n'est pas atteint.
    Invited {
        id: String,
        name: String,
        from: Origin,
    },
    Stayed {
        id: String,
        name: String,
        rewarded: bool,
    },
    CodeMade {
        /// Empreinte du code : le journal ne permet pas de s'en servir.
        code: String,
        tier: Tier,
        uses: u32,
        until: Option<u64>,
        note: String,
    },
    CodeRevoked {
        code: String,
    },
    CodeUsed {
        id: String,
        code: String,
    },
    /// Solde corrigé à la main. `change` est ce qui a été réellement appliqué.
    Adjusted {
        id: String,
        change: i64,
        note: String,
    },
    Given {
        id: String,
        item: Item,
    },
    Taken {
        id: String,
        item: Item,
    },
    TierCleared {
        id: String,
    },
    /// Code qui donne un nombre de Sparks choisi, sans palier.
    GiftMade {
        code: String,
        amount: u32,
        uses: u32,
        until: Option<u64>,
        note: String,
    },
    GiftUsed {
        id: String,
        code: String,
        amount: u32,
    },
    /// Don d'une personne à une autre.
    Sent {
        from: String,
        to: String,
        amount: u32,
    },
    /// Objets achetés par une personne pour une autre, en une fois.
    Gifted {
        from: String,
        to: String,
        items: Vec<Item>,
        price: u32,
    },
    /// Un objet entre dans la liste d'envies, ou en sort.
    Wished {
        id: String,
        item: Item,
        on: bool,
    },
    /// Limites de dons changées pour tout le monde, puis l'envoi d'un seul compte.
    /// Rien : ce compte retrouve la limite de tout le monde.
    LimitsSet {
        limits: SendLimits,
    },
    SendLimitSet {
        id: String,
        limit: Option<u32>,
    },
    /// Limite d'envoi que quelqu'un s'est choisie.
    SendLimitChosen {
        id: String,
        limit: u32,
    },
    /// Limite de jeu que quelqu'un s'est choisie. Rien : aucune.
    PlayLimitChosen {
        id: String,
        limit: Option<u32>,
    },
    /// Mise déposée pour une partie (voir `pots`), puis ce qu'elle devient.
    Staked {
        id: String,
        table: String,
        amount: u32,
        /// Places payées à la fin. Absent : une seule. Zéro : voir `pots::EVEN`.
        #[serde(default = "one", skip_serializing_if = "is_one")]
        places: u8,
    },
    Unstaked {
        id: String,
        table: String,
    },
    PotStarted {
        table: String,
    },
    Conceded {
        id: String,
        table: String,
    },
    PotPaid {
        table: String,
        to: String,
        amount: u32,
    },
    /// Le pot partagé entre les premiers.
    PotShared {
        table: String,
        to: Vec<(String, u32)>,
    },
    /// Chacun retrouve sa mise.
    PotRefunded {
        table: String,
    },
    /// Une mise de plus dans le même pot.
    Restaked {
        id: String,
        table: String,
    },
    /// Les mises arrivées après le début comptent dans le pot.
    Admitted {
        table: String,
    },
    /// Sparks apportés à un cashgame (voir `cash`), comptes confirmés par tous, et
    /// ce que quelqu'un a repris en partant.
    Caved {
        id: String,
        table: String,
        amount: u32,
    },
    Booked {
        table: String,
        hand: u32,
        nets: Nets,
    },
    Cashed {
        id: String,
        table: String,
        amount: u32,
    },
    /// Feedback envoyé (voir `feedback`), puis ce qu'il devient et rapporte.
    FeedbackSent {
        id: String,
        n: u32,
        topic: Topic,
        text: String,
        version: String,
        /// Le pseudo de son auteur ce jour-là.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        name: String,
        /// Une capture est jointe, dans un fichier à part (voir `picture_path`).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        picture: bool,
    },
    FeedbackJudged {
        id: String,
        n: u32,
        status: Status,
        amount: u32,
    },
    /// Étoiles de la saison : un défi de la semaine, ou du jour quand `weekly` est
    /// vide.
    Starred {
        id: String,
        season: u32,
        weekly: Option<Weekly>,
        stars: u32,
    },
    /// Partie gagnée, et badges choisis pour la carte (voir `medals`).
    Won {
        id: String,
        game: Game,
        table: String,
    },
    Shown {
        id: String,
        badges: Vec<u8>,
    },
    /// Récompense d'un palier de la saison : un objet, ou des Sparks.
    Rewarded {
        id: String,
        season: u32,
        tier: u8,
        item: Option<Item>,
        amount: u32,
    },
}

impl Event {
    /// Les comptes que ce mouvement change. Ceux d'un pot ou d'un cashgame se
    /// connaissent en l'appliquant.
    fn whom(&self) -> [&str; 2] {
        match self {
            Event::Sent { from, to, .. } | Event::Gifted { from, to, .. } => [from, to],
            Event::Opened { id, .. }
            | Event::Earned { id, .. }
            | Event::Bought { id, .. }
            | Event::Worn { id, .. }
            | Event::Returned { id, .. }
            | Event::Sponsored { id, .. }
            | Event::Together { id }
            | Event::Invited { id, .. }
            | Event::Stayed { id, .. }
            | Event::CodeUsed { id, .. }
            | Event::Adjusted { id, .. }
            | Event::Given { id, .. }
            | Event::Wished { id, .. }
            | Event::Taken { id, .. }
            | Event::TierCleared { id }
            | Event::SendLimitSet { id, .. }
            | Event::SendLimitChosen { id, .. }
            | Event::PlayLimitChosen { id, .. }
            | Event::GiftUsed { id, .. }
            | Event::FeedbackSent { id, .. }
            | Event::FeedbackJudged { id, .. }
            | Event::Starred { id, .. }
            | Event::Won { id, .. }
            | Event::Shown { id, .. }
            | Event::Rewarded { id, .. } => [id, ""],
            Event::CreatorMade { by, .. } => [by, ""],
            Event::CodeMade { .. }
            | Event::CreatorSet { .. }
            | Event::CodeRevoked { .. }
            | Event::GiftMade { .. }
            | Event::LimitsSet { .. }
            | Event::Staked { .. }
            | Event::Unstaked { .. }
            | Event::PotStarted { .. }
            | Event::Admitted { .. }
            | Event::Conceded { .. }
            | Event::PotPaid { .. }
            | Event::PotShared { .. }
            | Event::PotRefunded { .. }
            | Event::Restaked { .. }
            | Event::Caved { .. }
            | Event::Booked { .. }
            | Event::Cashed { .. } => ["", ""],
        }
    }

    /// Ce qu'il reste d'un mouvement une fois ce compte effacé. Un code utilisé
    /// et un filleul parrainé le restent, sans dire par qui. Un don reste compté
    /// chez l'autre personne.
    fn without(self, gone: &str) -> Option<Event> {
        match self {
            Event::Sponsored { id, by } if by == gone && id != gone => {
                let by = String::new();
                Some(Event::Sponsored { id, by })
            }
            // Le nom reste pris, et les chiffres du code restent justes.
            Event::CreatorMade {
                name,
                by,
                item,
                monthly,
            } if by == gone => {
                let by = String::new();
                Some(Event::CreatorMade {
                    name,
                    by,
                    item,
                    monthly,
                })
            }
            Event::Invited { id, name, from } if id == gone => {
                let id = String::new();
                Some(Event::Invited { id, name, from })
            }
            Event::Stayed { id, name, rewarded } if id == gone => {
                let id = String::new();
                Some(Event::Stayed { id, name, rewarded })
            }
            Event::CodeUsed { id, code } | Event::GiftUsed { id, code, .. } if id == gone => {
                let id = String::new();
                Some(Event::CodeUsed { id, code })
            }
            Event::Sent { from, to, amount } => {
                let keep = |id: String| if id == gone { String::new() } else { id };
                let (from, to) = (keep(from), keep(to));
                let known = !(from.is_empty() && to.is_empty());
                known.then_some(Event::Sent { from, to, amount })
            }
            Event::Gifted {
                from,
                to,
                items,
                price,
            } => {
                let keep = |id: String| if id == gone { String::new() } else { id };
                let (from, to) = (keep(from), keep(to));
                let known = !(from.is_empty() && to.is_empty());
                known.then_some(Event::Gifted {
                    from,
                    to,
                    items,
                    price,
                })
            }
            // Le pot des autres joueurs garde le même montant.
            Event::Staked {
                id,
                table,
                amount,
                places,
            } if id == gone => {
                let id = String::new();
                Some(Event::Staked {
                    id,
                    table,
                    amount,
                    places,
                })
            }
            Event::Unstaked { id, table } if id == gone => {
                let id = String::new();
                Some(Event::Unstaked { id, table })
            }
            Event::Restaked { id, table } if id == gone => {
                let id = String::new();
                Some(Event::Restaked { id, table })
            }
            Event::Caved { id, table, amount } if id == gone => {
                let id = String::new();
                Some(Event::Caved { id, table, amount })
            }
            Event::Cashed { id, table, amount } if id == gone => {
                let id = String::new();
                Some(Event::Cashed { id, table, amount })
            }
            Event::Booked {
                table,
                hand,
                mut nets,
            } => {
                for (id, _) in nets.iter_mut().filter(|(id, _)| id == gone) {
                    id.clear();
                }
                Some(Event::Booked { table, hand, nets })
            }
            Event::PotPaid { table, to, amount } if to == gone => {
                let to = String::new();
                Some(Event::PotPaid { table, to, amount })
            }
            Event::PotShared { table, mut to } => {
                for (id, _) in to.iter_mut().filter(|(id, _)| id == gone) {
                    id.clear();
                }
                Some(Event::PotShared { table, to })
            }
            // Son numéro reste pris : il ne désignera jamais un autre feedback.
            Event::FeedbackSent { id, n, topic, .. } if id == gone => Some(Event::FeedbackSent {
                id: String::new(),
                n,
                topic,
                text: String::new(),
                version: String::new(),
                name: String::new(),
                picture: false,
            }),
            Event::Opened { ref id, .. }
            | Event::Earned { ref id, .. }
            | Event::Bought { ref id, .. }
            | Event::Worn { ref id, .. }
            | Event::Returned { ref id, .. }
            | Event::Sponsored { ref id, .. }
            | Event::Together { ref id }
            | Event::Adjusted { ref id, .. }
            | Event::Given { ref id, .. }
            | Event::Wished { ref id, .. }
            | Event::Taken { ref id, .. }
            | Event::SendLimitSet { ref id, .. }
            | Event::SendLimitChosen { ref id, .. }
            | Event::PlayLimitChosen { ref id, .. }
            | Event::Conceded { ref id, .. }
            | Event::FeedbackJudged { ref id, .. }
            | Event::Starred { ref id, .. }
            | Event::Won { ref id, .. }
            | Event::Shown { ref id, .. }
            | Event::Rewarded { ref id, .. }
            | Event::TierCleared { ref id } => (id != gone).then_some(self),
            Event::CodeUsed { .. }
            | Event::CreatorMade { .. }
            | Event::CreatorSet { .. }
            | Event::Invited { .. }
            | Event::Stayed { .. }
            | Event::GiftUsed { .. }
            | Event::Staked { .. }
            | Event::Unstaked { .. }
            | Event::PotStarted { .. }
            | Event::Admitted { .. }
            | Event::PotPaid { .. }
            | Event::PotRefunded { .. }
            | Event::Restaked { .. }
            | Event::Caved { .. }
            | Event::Cashed { .. }
            | Event::FeedbackSent { .. }
            | Event::CodeMade { .. }
            | Event::CodeRevoked { .. }
            | Event::GiftMade { .. }
            | Event::LimitsSet { .. } => Some(self),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Entry {
    at: u64,
    events: Vec<Event>,
}

#[derive(Debug, Default, Clone)]
struct Today {
    voice: bool,
    blocks: u8,
    share: bool,
    game: bool,
    crowd: bool,
    quests: BTreeSet<Quest>,
}

impl Today {
    fn earned(&self) -> u32 {
        u32::from(self.voice) * rules::FIRST_VOICE
            + u32::from(self.blocks) * rules::BLOCK
            + u32::from(self.share) * rules::SHARE
            + u32::from(self.game) * rules::GAME
            + u32::from(self.crowd) * rules::CROWD
            + self.quests.len() as u32 * rules::QUEST
    }
}

#[derive(Debug, Default)]
struct Account {
    opened: u64,
    code: String,
    balance: u32,
    items: BTreeSet<Item>,
    /// Liste d'envies, dans l'ordre où elle a été faite. Un objet reçu depuis y
    /// reste, sans se voir.
    wishes: Vec<Item>,
    firsts: BTreeSet<First>,
    tier: Option<Tier>,
    /// Sparks déjà reçus par des codes. Reste quand le palier est retiré : un
    /// autre code ne verse pas deux fois la même somme.
    granted: u32,
    corrections: Vec<Correction>,
    /// Gains du jour, pour les jours récents seulement.
    days: BTreeMap<u64, Today>,
    /// Jours de vocal depuis toujours, et paliers déjà versés.
    voice_total: u16,
    milestones: BTreeSet<u16>,
    /// Dernière semaine récompensée.
    week: Option<u64>,
    sponsor: Option<String>,
    /// Jours de vocal avec le parrain.
    together: BTreeSet<u64>,
    /// Code créateur donné en arrivant, sous sa forme normalisée, et si ses Sparks
    /// sont versés.
    invited: Option<(String, bool)>,
    /// Parrainages récompensés, par mois.
    sponsored: BTreeMap<u64, usize>,
    /// Dernier jour où j'ai donné, et reçu, et combien ce jour-là.
    sent: (u64, u32),
    got: (u64, u32),
    /// Ce que ce compte peut donner en un jour : le plafond fixé depuis le
    /// panneau, et ce que la personne a choisi.
    send_limit: Option<u32>,
    chosen: Option<u32>,
    play: PlayLimit,
    /// Dernier jour joué, et ce que j'y ai perdu. Une mise compte comme perdue
    /// jusqu'à ce qu'elle revienne.
    lost: (u64, u32),
    /// Derniers dons reçus, du plus ancien au plus récent.
    received: Vec<Received>,
    /// Derniers objets offerts, dans le même ordre. Un objet repris y reste.
    presents: Vec<Present>,
    /// Derniers mouvements du solde, dans le même ordre.
    moves: Vec<Move>,
    pass: Pass,
    /// Ce que comptent les badges, et ceux que j'ai choisi de montrer.
    tally: Tally,
    shown: Vec<u8>,
    /// Achats récents, du plus ancien au plus récent, et combien j'en ai rendu dans
    /// le dernier mois où je l'ai fait.
    purchases: Vec<Purchase>,
    returned: (u64, u32),
}

/// Un achat qui peut encore se rendre : un objet, ou ceux d'un pack.
#[derive(Debug)]
struct Purchase {
    /// Ligne du journal : les objets d'un pack s'y trouvent ensemble.
    line: u64,
    at: u64,
    /// Chaque objet, et ce qu'il a coûté.
    items: Vec<(Item, u32)>,
    worn: bool,
}

impl Purchase {
    fn has(&self, item: Item) -> bool {
        self.items.iter().any(|(i, _)| *i == item)
    }

    /// Jusqu'à quand il se rend (secondes Unix).
    fn until(&self) -> u64 {
        self.at
            + if self.worn {
                rules::RETURN_WORN
            } else {
                rules::RETURN_DELAY
            }
    }

    fn view(&self) -> Returnable {
        Returnable {
            items: self.items.iter().map(|(i, _)| *i).collect(),
            price: self.items.iter().map(|(_, p)| p).sum(),
            worn: self.worn,
            until: self.until(),
        }
    }
}

/// Ce que je peux perdre au jeu en un jour. Baisser cette limite vaut tout de
/// suite ; la relever attend le lendemain, pour ne pas le faire en pleine partie.
#[derive(Debug, Default)]
struct PlayLimit {
    now: Option<u32>,
    /// Celle qui suivra, et à partir de quel jour.
    next: Option<(u64, Option<u32>)>,
}

impl PlayLimit {
    /// La limite de ce jour.
    fn on(&self, day: u64) -> Option<u32> {
        match self.next {
            Some((from, next)) if day >= from => next,
            _ => self.now,
        }
    }

    fn choose(&mut self, limit: Option<u32>, day: u64) {
        let most = |l: Option<u32>| l.unwrap_or(u32::MAX);
        self.now = self.on(day);
        self.next = None;
        if most(limit) > most(self.now) {
            self.next = Some((day + 1, limit));
        } else {
            self.now = limit;
        }
    }
}

/// Où j'en suis dans une saison. La suivante repart de zéro.
#[derive(Debug, Default)]
struct Pass {
    season: u32,
    stars: u32,
    /// Défis réussis, avec leur semaine.
    weekly: BTreeSet<(u64, Weekly)>,
    /// Paliers reçus, à partir de 1 : l'objet, ou des Sparks.
    tiers: BTreeMap<u8, (Option<Item>, u32)>,
}

/// Ce qui reste d'une limite du jour, d'après le dernier jour compté.
fn left(limit: u32, counted: (u64, u32), day: u64) -> u32 {
    let used = if counted.0 == day { counted.1 } else { 0 };
    limit.saturating_sub(used)
}

/// La plus grande limite d'envoi que cette personne peut choisir.
fn most(account: &Account) -> u32 {
    account.send_limit.unwrap_or(rules::DAILY_MOST)
}

/// Ce que ma limite de jeu laisse encore miser aujourd'hui.
fn play_left(account: &Account, day: u64) -> Option<u32> {
    let limit = account.play.on(day)?;
    Some(left(limit, account.lost, day))
}

/// Ajoute `amount` au compte du jour.
fn count(counted: &mut (u64, u32), day: u64, amount: u32) {
    if counted.0 != day {
        *counted = (day, 0);
    }
    counted.1 = counted.1.saturating_add(amount);
}

impl Account {
    /// Change le solde, sans passer sous zéro, et le note dans l'historique.
    fn shift(&mut self, at: u64, change: i64, what: What) {
        let before = i64::from(self.balance);
        let after = (before + change).clamp(0, i64::from(u32::MAX));
        self.balance = after as u32;
        let change = after - before;
        if change != 0 {
            moves::keep(&mut self.moves, Move { at, change, what });
        }
    }

    /// Les envies que je n'ai pas encore.
    fn wishes(&self) -> Vec<Item> {
        if self.tier == Some(Tier::Admin) {
            return vec![];
        }
        let wishes = self.wishes.iter().copied();
        wishes.filter(|i| !self.items.contains(i)).collect()
    }

    /// Reçoit un objet de `from`, ou de l'administrateur si c'est vide.
    fn receive(&mut self, at: u64, item: Item, from: &str) {
        self.items.insert(item);
        let n = self.presents.last().map_or(1, |p| p.n + 1);
        // Repris puis offert de nouveau : un seul cadeau.
        self.presents.retain(|p| p.item != item);
        let from = from.to_string();
        self.presents.push(Present { n, at, item, from });
        if self.presents.len() > RECEIVED {
            self.presents.remove(0);
        }
    }

    /// Ma saison, vide si c'en est une nouvelle.
    fn pass(&mut self, season: u32) -> &mut Pass {
        if self.pass.season != season {
            self.pass = Pass {
                season,
                ..Default::default()
            };
        }
        &mut self.pass
    }

    /// Où j'en suis d'un défi de la semaine de `day`, sans dépasser son but.
    fn weekly(&self, quest: Weekly, day: u64) -> u32 {
        let week = rules::week_of(day);
        let days = || (self.days.iter()).filter(|(d, _)| rules::week_of(**d) == week);
        let count = |of: fn(&Today) -> bool| days().filter(|(_, t)| of(t)).count() as u32;
        let done = match quest {
            Weekly::Days => count(|t| t.voice),
            Weekly::Shares => count(|t| t.share),
            Weekly::Games => count(|t| t.game),
            Weekly::Crowd => count(|t| t.crowd),
            Weekly::Perfect => count(|t| t.quests.len() >= rules::QUESTS_DAILY),
            Weekly::Challenges => days().map(|(_, t)| t.quests.len() as u32).sum(),
            Weekly::Blocks => days().map(|(_, t)| u32::from(t.blocks)).sum(),
            // Le lundi est le premier jour, le samedi le sixième.
            Weekly::Weekend => days()
                .filter(|(d, t)| t.voice && (**d + 3) % 7 >= 5)
                .count() as u32,
            Weekly::Unknown => 0,
        };
        done.min(quest.goal())
    }

    /// A parlé ces sept derniers jours.
    fn active(&self, today: u64) -> bool {
        self.days.iter().any(|(d, t)| d + 7 > today && t.voice)
    }

    /// Jours de vocal dans la semaine de `day`.
    fn voice_days(&self, day: u64) -> usize {
        let week = rules::week_of(day);
        let days = self.days.iter();
        days.filter(|(d, t)| t.voice && rules::week_of(**d) == week)
            .count()
    }
}

/// Présence en vocal, en mémoire.
#[derive(Debug, Default)]
struct Presence {
    last: u64,
    room: String,
    shared: bool,
    game: bool,
    crowd: bool,
    day: u64,
    voice_secs: u64,
    share_secs: u64,
    game_secs: u64,
    crowd_secs: u64,
    together_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct GiftCode {
    /// Début de l'empreinte, pour le désigner sans le révéler.
    pub id: String,
    /// Rien pour un code personnalisé, qui donne `amount` Sparks.
    pub tier: Option<Tier>,
    pub amount: u32,
    pub uses: u32,
    pub used: u32,
    pub until: Option<u64>,
    pub note: String,
    pub revoked: bool,
}

impl GiftCode {
    fn new(
        code: &str,
        tier: Option<Tier>,
        amount: u32,
        uses: u32,
        until: Option<u64>,
        note: &str,
    ) -> Self {
        Self {
            id: code[..8].to_string(),
            tier,
            amount,
            uses,
            used: 0,
            until,
            note: note.to_string(),
            revoked: false,
        }
    }
}

/// Une correction faite depuis le panel d'administration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Correction {
    pub at: u64,
    pub change: i64,
    pub note: String,
}

/// Un compte, tel que le panel d'administration le montre. Ni les jours ni les
/// salons n'y figurent : ils ne servent qu'à compter les gains.
#[derive(Debug, Clone, Serialize)]
pub struct Sheet {
    pub id: String,
    pub tag: String,
    pub sponsor_code: String,
    pub opened: u64,
    pub balance: u32,
    pub tier: Option<Tier>,
    pub items: Vec<Item>,
    pub sponsored: bool,
    /// Parrainages récompensés.
    pub sponsorships: usize,
    pub corrections: Vec<Correction>,
    /// Ce que ce compte peut donner en un jour, le plafond fixé depuis le panneau
    /// et ce que la personne a choisi.
    pub limit: u32,
    pub send_limit: Option<u32>,
    pub chosen: Option<u32>,
    /// Dernier jour où il a donné, compté depuis 1970, et combien ce jour-là.
    pub sent: (u64, u32),
}

/// Quelqu'un qui s'est servi d'un code cadeau.
#[derive(Debug, Clone, Serialize)]
pub struct Redeemer {
    pub id: String,
    pub tag: String,
    pub at: u64,
    pub tier: Option<Tier>,
}

/// Ce qui s'est passé un jour donné, tous comptes confondus.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize)]
pub struct DayTotals {
    pub opened: u32,
    pub earned: u64,
    pub spent: u64,
}

#[derive(Debug, Serialize)]
pub struct Overview {
    pub accounts: usize,
    /// Comptes qui ont gagné des Sparks en vocal ces sept derniers jours.
    pub active: usize,
    /// Sparks détenus par tout le monde.
    pub held: u64,
    pub items: usize,
    pub tiers: Vec<(Tier, usize)>,
    /// Les trente derniers jours, du plus ancien au plus récent.
    pub days: Vec<(u64, DayTotals)>,
}

/// Raison d'un refus. L'application en fait une phrase, dans sa langue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    NotOpened,
    BadRequest,
    UnknownItem,
    AlreadyOwned,
    NotEnough,
    UnknownCode,
    CodeExpired,
    CodeSpent,
    /// Palier déjà atteint : le code n'est pas consommé.
    TierReached,
    AlreadySponsored,
    /// Un code créateur est déjà donné, ou ce compte en a déjà un à partager.
    AlreadyInvited,
    HasCreatorCode,
    /// Ce nom de code est pris.
    NameTaken,
    TooLateForSponsor,
    /// La personne à qui j'offre un objet, ou un pack, l'a déjà.
    TheyOwnIt,
    /// La personne à qui je donne n'a pas de compte.
    NoAccount,
    /// Mon compte est trop récent pour donner.
    TooSoon,
    /// Limite du jour atteinte, pour moi ou pour l'autre.
    SentEnough,
    ReceivedEnough,
    /// Ma limite de jeu ne laisse pas miser autant aujourd'hui.
    PlayedEnough,
    /// Cette partie ne prend plus de mise, ou pas celle-là.
    PotClosed,
    /// Ce feedback n'existe pas, ou plus.
    UnknownFeedback,
    /// Ce feedback n'a pas de capture, ou elle n'est plus gardée.
    UnknownPicture,
    /// Ma liste d'envies est pleine.
    WishesFull,
    /// La vitrine a changé : cet objet coûte plus que le prix affiché.
    PriceChanged,
    /// Cet achat n'existe pas, ou ne se rend plus.
    NotReturnable,
    /// Assez d'achats rendus ce mois-ci.
    ReturnedEnough,
    /// Assez de feedbacks pour aujourd'hui.
    FeedbackEnough,
    /// Le disque a refusé l'écriture : rien n'a été compté.
    Unavailable,
}

/// Un don reçu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Received {
    /// Numéro du don, à partir de 1 : l'application annonce les nouveaux.
    pub n: u32,
    pub at: u64,
    /// Identité. Vide si cette personne a effacé son compte.
    pub from: String,
    pub amount: u32,
}

/// Un objet offert par quelqu'un, ou par l'administrateur.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Present {
    /// Numéro du cadeau, à partir de 1 : l'application annonce les nouveaux.
    pub n: u32,
    pub at: u64,
    pub item: Item,
    /// Identité. Vide si c'est l'administrateur, ou un compte effacé depuis.
    #[serde(default)]
    pub from: String,
}

/// Dons, et objets offerts, gardés en mémoire pour chaque personne.
const RECEIVED: usize = 20;

/// Ce que je peux donner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sending {
    /// À partir de quand (secondes Unix).
    pub from: u64,
    /// Encore aujourd'hui, quel que soit mon solde.
    pub left: u32,
    /// Ma limite par jour, et la plus grande que je peux choisir. Rien : ce
    /// registre ne me laisse pas la choisir.
    #[serde(default)]
    pub limit: Option<(u32, u32)>,
    /// Ce registre sait aussi offrir un objet.
    #[serde(default)]
    pub gifts: bool,
}

/// Un achat que je peux rendre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Returnable {
    pub items: Vec<Item>,
    /// Ce qu'il a coûté, et que je retrouve.
    pub price: u32,
    pub worn: bool,
    /// Jusqu'à quand (secondes Unix), si rien ne change.
    pub until: u64,
}

/// Mes achats à rendre.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Returns {
    /// Encore ce mois-ci.
    pub left: u32,
    /// Du plus ancien au plus récent.
    pub purchases: Vec<Returnable>,
}

/// Ma limite de jeu.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Play {
    /// Ce que je peux perdre en un jour, et encore aujourd'hui. Rien : pas de
    /// limite.
    pub limit: Option<u32>,
    pub left: Option<u32>,
    /// Celle qui la remplacera, et quand (secondes Unix).
    pub next: Option<(Option<u32>, u64)>,
}

/// Où en est la journée : déjà payé ou non, et le temps compté, en secondes. Un
/// redémarrage du registre oublie ce temps, jamais ce qui est payé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Daily {
    /// Jour dont il s'agit, compté depuis 1970 (UTC).
    pub day: u64,
    pub voice: (bool, u32),
    /// Demi-heures payées.
    pub blocks: u8,
    pub share: (bool, u32),
    pub game: (bool, u32),
    pub crowd: (bool, u32),
    /// Les défis du jour, et ceux qui sont réussis.
    pub quests: Vec<(Quest, bool)>,
    /// La prime de la semaine est payée.
    pub week: bool,
}

/// Un palier de la saison, tel qu'il a été reçu ou tel qu'il le sera.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reward {
    /// Étoiles qu'il demande en tout.
    pub stars: u32,
    /// Rien : des Sparks, aussi à la place d'un objet que j'ai déjà.
    pub item: Option<Item>,
    pub amount: u32,
    pub got: bool,
}

/// La saison en cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Season {
    /// Numéro, à partir de zéro : `n % 4` donne son thème.
    pub n: u32,
    /// Quand la suivante commence (secondes Unix).
    pub ends: u64,
    pub stars: u32,
    /// Les défis de la semaine : où j'en suis, le but, et s'il est payé.
    pub weekly: Vec<(Weekly, u32, u32, bool)>,
    /// Du premier palier au dernier.
    pub rewards: Vec<Reward>,
    /// Ce qui vient ensuite. Rien : ce registre s'arrête au dernier palier.
    #[serde(default)]
    pub beyond: Option<Beyond>,
}

/// Après le dernier palier : `amount` Sparks toutes les `every` étoiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Beyond {
    pub every: u32,
    pub amount: u32,
    /// Combien de fois c'est déjà reçu.
    pub got: u8,
}

/// La vitrine du jour : des objets moins chers, les mêmes pour tout le monde.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shop {
    /// Jour dont il s'agit, compté depuis 1970 (UTC).
    pub day: u64,
    /// Chaque objet, et son prix du jour.
    pub items: Vec<(Item, u32)>,
}

/// Vide après l'effacement du compte.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub balance: u32,
    pub sponsor_code: String,
    pub sponsored: bool,
    /// Jours de vocal déjà passés avec son parrain.
    pub together: usize,
    /// Le registre connaît les codes créateur : `Action::Invite` marche.
    #[serde(default)]
    pub invites: bool,
    #[serde(default)]
    pub invited: Option<Invited>,
    /// Mes codes créateur, du plus ancien au plus récent.
    #[serde(default)]
    pub creator: Vec<creators::Mine>,
    pub firsts: Vec<First>,
    /// Celles que les applications d'avant la 0.30.0 ne connaissent pas.
    #[serde(default)]
    pub more_firsts: Vec<First>,
    /// Jours de vocal depuis toujours. Rien : ce registre est plus ancien.
    #[serde(default)]
    pub days: Option<u16>,
    /// Le détail du jour. Rien : ce registre est plus ancien.
    #[serde(default)]
    pub daily: Option<Daily>,
    pub tier: Option<Tier>,
    /// Gagné aujourd'hui par l'usage, sur `rules::DAILY`.
    pub today: u32,
    /// Jours de vocal cette semaine.
    pub week: usize,
    /// Gains de cette opération.
    pub gains: Vec<(Gain, u32)>,
    /// Derniers dons reçus, du plus ancien au plus récent.
    #[serde(default)]
    pub received: Vec<Received>,
    /// Derniers objets offerts, dans le même ordre.
    #[serde(default)]
    pub presents: Vec<Present>,
    /// Rien : ce registre est d'avant les dons.
    #[serde(default)]
    pub sending: Option<Sending>,
    /// Rien : ce registre ne connaît pas la limite de jeu.
    #[serde(default)]
    pub play: Option<Play>,
    /// Ma mise dans la partie dont parlait la demande.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stake: Option<Stake>,
    /// Mes derniers feedbacks, du plus récemment changé au plus ancien. Rien :
    /// ce registre ne les connaît pas.
    #[serde(default)]
    pub feedbacks: Option<Vec<Mine>>,
    /// Ce registre accepte une capture avec un feedback.
    #[serde(default)]
    pub pictures: bool,
    /// Ce registre compte mes victoires et retient les badges que je montre.
    #[serde(default)]
    pub badges: bool,
    /// Rien avant la première saison, ou si ce registre ne les connaît pas.
    #[serde(default)]
    pub season: Option<Season>,
    /// Rien : ce registre ne connaît ni la vitrine, ni les envies.
    #[serde(default)]
    pub shop: Option<Shop>,
    /// Rien : ce registre ne reprend pas les achats.
    #[serde(default)]
    pub returns: Option<Returns>,
    /// Ce registre sait rendre l'historique.
    #[serde(default)]
    pub history: bool,
    /// L'historique, du plus ancien au plus récent, quand il est demandé.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<Move>,
}

impl State {
    pub fn did(&self, first: First) -> bool {
        self.firsts.contains(&first) || self.more_firsts.contains(&first)
    }
}

pub struct Ledger {
    path: PathBuf,
    journal: File,
    /// Fin de la dernière ligne complète, et combien de lignes sont comptées.
    end: u64,
    lines: u64,
    catalogue: Catalogue,
    accounts: HashMap<String, Account>,
    by_code: HashMap<String, String>,
    gifts: BTreeMap<String, GiftCode>,
    /// Codes créateur, par leur nom normalisé.
    creators: BTreeMap<String, Creator>,
    presence: HashMap<String, Presence>,
    /// Qui s'est servi de chaque code, et quand.
    redeemers: HashMap<String, Vec<(String, u64)>>,
    totals: BTreeMap<u64, DayTotals>,
    pots: Pots,
    tables: Tables,
    board: Board,
    limits: SendLimits,
    /// Comptes changés, à prévenir.
    changed: BTreeSet<String>,
}

/// Plus grande correction d'un solde, ou plus gros cadeau, en une fois : arrête une faute de frappe.
pub const MAX_CHANGE: i64 = 100_000;

fn digest(code: &str) -> String {
    crate::hex(&Sha256::digest(format!(
        "zogmate-cadeau:{}",
        crate::normalize_code(code)
    )))
}

impl Ledger {
    pub fn open(path: &Path, catalogue: Catalogue) -> Result<Self> {
        let mut journal = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .with_context(|| format!("ouverture de {}", path.display()))?;
        journal
            .try_lock()
            .context("un autre registre utilise déjà ce dossier")?;
        let mut data = Vec::new();
        journal.read_to_end(&mut data)?;
        // Une coupure pendant l'écriture laisse une fin de ligne manquante :
        // cette opération n'a pas été confirmée, on l'enlève. Toute autre
        // ligne illisible arrête le démarrage plutôt que de fausser un solde.
        let end = data.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        if end < data.len() {
            tracing::warn!("dernière ligne du journal incomplète, retirée");
            journal.set_len(end as u64)?;
        }
        let mut ledger = Self {
            path: path.to_path_buf(),
            journal,
            end: end as u64,
            lines: 0,
            catalogue,
            accounts: HashMap::new(),
            by_code: HashMap::new(),
            gifts: BTreeMap::new(),
            creators: BTreeMap::new(),
            presence: HashMap::new(),
            redeemers: HashMap::new(),
            totals: BTreeMap::new(),
            pots: Pots::default(),
            tables: Tables::default(),
            board: Board::default(),
            limits: SendLimits::default(),
            changed: BTreeSet::new(),
        };
        for (n, line) in data[..end].split(|b| *b == b'\n').enumerate() {
            if line.is_empty() {
                continue;
            }
            let entry: Entry = serde_json::from_slice(line)
                .with_context(|| format!("journal illisible, ligne {}", n + 1))?;
            ledger.lines += 1;
            for event in &entry.events {
                ledger.apply(entry.at, event);
            }
        }
        ledger.changed.clear();
        ledger.sweep_pictures();
        Ok(ledger)
    }

    /// Efface un compte : le journal est réécrit sans lui, puis relu.
    fn erase(&mut self, id: &str) -> Result<()> {
        let mut data = vec![0; self.end as usize];
        self.journal.seek(SeekFrom::Start(0))?;
        self.journal.read_exact(&mut data)?;
        let mut kept = Vec::with_capacity(data.len());
        for line in data.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let mut entry: Entry = serde_json::from_slice(line)?;
            let events = entry.events.into_iter();
            entry.events = events.filter_map(|e| e.without(id)).collect();
            if !entry.events.is_empty() {
                serde_json::to_writer(&mut kept, &entry)?;
                kept.push(b'\n');
            }
        }
        let new = self.path.with_extension("nouveau");
        let _ = std::fs::remove_file(&new);
        crate::signed::write_private(&new, &kept)?;
        // Relu et verrouillé avant de prendre la place de l'ancien : si quelque
        // chose échoue, rien n'a changé.
        let mut next = Self::open(&new, self.catalogue.clone())?;
        next.journal.sync_all()?;
        std::fs::rename(&new, &self.path)?;
        #[cfg(unix)]
        if let Some(dir) = self.path.parent().and_then(|d| File::open(d).ok()) {
            let _ = dir.sync_all();
        }
        next.path = std::mem::take(&mut self.path);
        next.presence = std::mem::take(&mut self.presence);
        next.presence.remove(id);
        next.pots.take_over(&self.pots);
        next.tables.take_over(&self.tables);
        *self = next;
        Ok(())
    }

    /// Écrit l'opération sur le disque, puis seulement l'applique.
    fn commit(&mut self, at: u64, events: Vec<Event>) -> Result<(), Refusal> {
        if events.is_empty() {
            return Ok(());
        }
        let entry = Entry { at, events };
        let mut line = serde_json::to_vec(&entry).map_err(|_| Refusal::Unavailable)?;
        line.push(b'\n');
        let written = self
            .journal
            .seek(SeekFrom::Start(self.end))
            .and_then(|_| self.journal.write_all(&line))
            .and_then(|()| self.journal.sync_data());
        if let Err(e) = written {
            tracing::error!("écriture du journal : {e}");
            // Une ligne à moitié écrite serait relue au prochain démarrage.
            let _ = self.journal.set_len(self.end);
            return Err(Refusal::Unavailable);
        }
        self.end += line.len() as u64;
        self.lines += 1;
        for event in &entry.events {
            self.apply(at, event);
        }
        Ok(())
    }

    fn apply(&mut self, at: u64, event: &Event) {
        let day = at / DAY;
        let whom = event.whom().into_iter().filter(|id| !id.is_empty());
        self.changed.extend(whom.map(String::from));
        match event {
            Event::Opened { id, code } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.opened = at;
                account.code = code.clone();
                self.by_code.insert(code.clone(), id.clone());
                self.totals.entry(day).or_default().opened += 1;
            }
            Event::Earned { id, gain, amount } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, i64::from(*amount), What::Gain(*gain));
                self.totals.entry(day).or_default().earned += u64::from(*amount);
                match gain {
                    Gain::Voice
                    | Gain::Block
                    | Gain::Share
                    | Gain::Game
                    | Gain::Crowd
                    | Gain::Quest(_) => {
                        if *gain == Gain::Voice {
                            account.voice_total = account.voice_total.saturating_add(1);
                        }
                        let tally = &mut account.tally;
                        match gain {
                            Gain::Share => tally.shares += 1,
                            Gain::Game => tally.games += 1,
                            Gain::Crowd => tally.crowd = true,
                            Gain::Quest(_) => tally.quests += 1,
                            _ => {}
                        }
                        account.days.retain(|d, _| d + 7 > day);
                        let today = account.days.entry(day).or_default();
                        match gain {
                            Gain::Voice => today.voice = true,
                            Gain::Block => today.blocks += 1,
                            Gain::Game => today.game = true,
                            Gain::Crowd => today.crowd = true,
                            Gain::Quest(quest) => {
                                today.quests.insert(*quest);
                            }
                            _ => today.share = true,
                        }
                    }
                    Gain::Week => account.week = Some(rules::week_of(day)),
                    Gain::Days(days) => {
                        account.milestones.insert(*days);
                    }
                    Gain::First(first) => {
                        account.firsts.insert(*first);
                    }
                    Gain::Sponsor => {
                        *account.sponsored.entry(rules::month_of(day)).or_default() += 1;
                    }
                    Gain::Code(tier) => {
                        account.tier = Some(*tier);
                        account.granted = account.granted.max(tier.amount());
                    }
                    Gain::Sponsored | Gain::Creator | Gain::Welcome => {}
                }
            }
            Event::Bought { id, item, price } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, -i64::from(*price), What::Bought(*item));
                account.items.insert(*item);
                let purchases = &mut account.purchases;
                purchases.retain(|p| at < p.at + rules::RETURN_DELAY);
                match purchases.last_mut().filter(|p| p.line == self.lines) {
                    Some(pack) => pack.items.push((*item, *price)),
                    None => purchases.push(Purchase {
                        line: self.lines,
                        at,
                        items: vec![(*item, *price)],
                        worn: false,
                    }),
                }
                self.totals.entry(day).or_default().spent += u64::from(*price);
            }
            Event::Worn { id, items } => {
                let account = self.accounts.entry(id.clone()).or_default();
                for purchase in &mut account.purchases {
                    purchase.worn |= items.iter().any(|i| purchase.has(*i));
                }
            }
            Event::Returned { id, items, price } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, i64::from(*price), What::Returned(items.clone()));
                account.items.retain(|i| !items.contains(i));
                // Rendu, il ne me fait plus envie.
                account.wishes.retain(|i| !items.contains(i));
                count(&mut account.returned, rules::month_of(day), 1);
                let of = |p: &Purchase| items.iter().any(|i| p.has(*i));
                if let Some(n) = account.purchases.iter().position(of) {
                    // Ces Sparks n'ont finalement pas été dépensés ce jour-là.
                    let bought = account.purchases.remove(n).at / DAY;
                    let spent = &mut self.totals.entry(bought).or_default().spent;
                    *spent = spent.saturating_sub(u64::from(*price));
                }
            }
            Event::Sponsored { id, by } => {
                self.accounts.entry(id.clone()).or_default().sponsor = Some(by.clone());
            }
            Event::Together { id } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.together.insert(day);
            }
            Event::CreatorMade {
                name,
                by,
                item,
                monthly,
            } => {
                let creator = Creator {
                    name: name.clone(),
                    by: by.clone(),
                    item: *item,
                    monthly: *monthly,
                    made: at,
                    door: Door::Open.owned(by),
                    months: BTreeMap::new(),
                };
                self.creators.insert(crate::normalize_code(name), creator);
            }
            Event::CreatorSet {
                name,
                door,
                monthly,
            } => {
                if let Some(creator) = self.creators.get_mut(name) {
                    (creator.door, creator.monthly) = (door.owned(&creator.by), *monthly);
                    self.changed.insert(creator.by.clone());
                }
            }
            Event::Invited { id, name, from } => {
                if let Some(creator) = self.creators.get_mut(name) {
                    let month = creator.month(at);
                    month.joined += 1;
                    match from {
                        Origin::Store => month.store += 1,
                        Origin::Direct => month.direct += 1,
                        Origin::Other => {}
                    }
                    self.changed.insert(creator.by.clone());
                }
                if !id.is_empty() {
                    let account = self.accounts.entry(id.clone()).or_default();
                    account.invited = Some((name.clone(), false));
                }
            }
            Event::Stayed { id, name, rewarded } => {
                if let Some(creator) = self.creators.get_mut(name) {
                    let month = creator.month(at);
                    month.stayed += 1;
                    month.welcome += rules::WELCOMED;
                    if *rewarded {
                        month.rewarded += 1;
                        month.creator += rules::CREATOR;
                    }
                    self.changed.insert(creator.by.clone());
                }
                if !id.is_empty() {
                    let account = self.accounts.entry(id.clone()).or_default();
                    account.invited = Some((name.clone(), true));
                }
            }
            Event::CodeMade {
                code,
                tier,
                uses,
                until,
                note,
            } => {
                let gift = GiftCode::new(code, Some(*tier), tier.amount(), *uses, *until, note);
                self.gifts.insert(code.clone(), gift);
            }
            Event::CodeRevoked { code } => {
                if let Some(gift) = self.gifts.get_mut(code) {
                    gift.revoked = true;
                }
            }
            Event::CodeUsed { id, code } => self.count_use(at, id, code),
            Event::Adjusted { id, change, note } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, *change, What::Adjusted);
                account.corrections.push(Correction {
                    at,
                    change: *change,
                    note: note.clone(),
                });
            }
            Event::Given { id, item } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.receive(at, *item, "");
            }
            Event::Gifted {
                from,
                to,
                items,
                price,
            } => {
                // Un nom vide : ce compte a été effacé depuis.
                if let Some(account) = self.accounts.get_mut(from) {
                    let what = What::Offered {
                        to: to.clone(),
                        items: items.clone(),
                    };
                    account.shift(at, -i64::from(*price), what);
                    account.tally.given += items.len() as u32;
                }
                if let Some(account) = self.accounts.get_mut(to) {
                    for item in items {
                        account.receive(at, *item, from);
                    }
                }
                self.totals.entry(day).or_default().spent += u64::from(*price);
            }
            Event::Wished { id, item, on } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.wishes.retain(|i| i != item);
                if *on {
                    account.wishes.push(*item);
                }
            }
            Event::Taken { id, item } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.items.remove(item);
                // Ce que l'administrateur a repris ne se rend plus.
                for purchase in &mut account.purchases {
                    purchase.items.retain(|(i, _)| i != item);
                }
                account.purchases.retain(|p| !p.items.is_empty());
            }
            Event::TierCleared { id } => {
                self.accounts.entry(id.clone()).or_default().tier = None;
            }
            Event::LimitsSet { limits } => {
                self.limits = *limits;
                self.changed.extend(self.accounts.keys().cloned());
            }
            Event::SendLimitSet { id, limit } => {
                self.accounts.entry(id.clone()).or_default().send_limit = *limit;
            }
            Event::SendLimitChosen { id, limit } => {
                self.accounts.entry(id.clone()).or_default().chosen = Some(*limit);
            }
            Event::PlayLimitChosen { id, limit } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.play.choose(*limit, day);
            }
            Event::GiftMade {
                code,
                amount,
                uses,
                until,
                note,
            } => {
                let gift = GiftCode::new(code, None, *amount, *uses, *until, note);
                self.gifts.insert(code.clone(), gift);
            }
            Event::GiftUsed { id, code, amount } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, i64::from(*amount), What::Code);
                self.totals.entry(day).or_default().earned += u64::from(*amount);
                self.count_use(at, id, code);
            }
            Event::Sent { from, to, amount } => {
                // Un nom vide : ce compte a été effacé depuis.
                if let Some(account) = self.accounts.get_mut(from) {
                    account.shift(at, -i64::from(*amount), What::Sent(to.clone()));
                    count(&mut account.sent, day, *amount);
                }
                if let Some(account) = self.accounts.get_mut(to) {
                    account.shift(at, i64::from(*amount), What::Received(from.clone()));
                    count(&mut account.got, day, *amount);
                    let n = account.received.last().map_or(1, |r| r.n + 1);
                    account.received.push(Received {
                        n,
                        at,
                        from: from.clone(),
                        amount: *amount,
                    });
                    if account.received.len() > RECEIVED {
                        account.received.remove(0);
                    }
                }
            }
            Event::Staked { .. }
            | Event::Unstaked { .. }
            | Event::PotStarted { .. }
            | Event::Admitted { .. }
            | Event::Conceded { .. }
            | Event::PotPaid { .. }
            | Event::PotShared { .. }
            | Event::PotRefunded { .. }
            | Event::Restaked { .. }
            | Event::Caved { .. }
            | Event::Booked { .. }
            | Event::Cashed { .. } => {
                let mut changes = self.pots.apply(at, event);
                changes.extend(self.tables.apply(at, event));
                let what = match event {
                    Event::PotPaid { .. } | Event::PotShared { .. } => What::Won,
                    Event::Unstaked { .. } | Event::PotRefunded { .. } => What::Refunded,
                    Event::Cashed { .. } => What::CashedOut,
                    _ => What::Bet,
                };
                for (id, change) in changes {
                    // Un nom vide : ce compte a été effacé depuis.
                    if let Some(account) = self.accounts.get_mut(&id) {
                        account.shift(at, change, what.clone());
                        let before = if account.lost.0 == day {
                            i64::from(account.lost.1)
                        } else {
                            0
                        };
                        let lost = (before - change).clamp(0, i64::from(u32::MAX));
                        account.lost = (day, lost as u32);
                        self.changed.insert(id);
                    }
                }
            }
            Event::FeedbackSent {
                id,
                n,
                topic,
                text,
                version,
                name,
                picture,
            } => {
                self.board.add(at, id, *n, *topic, text, version, name);
                if *picture {
                    self.board.illustrate(*n);
                }
            }
            Event::FeedbackJudged {
                id,
                n,
                status,
                amount,
            } => {
                self.board.judge(at, *n, *status, *amount);
                let account = self.accounts.entry(id.clone()).or_default();
                account.shift(at, i64::from(*amount), What::Feedback);
                self.totals.entry(day).or_default().earned += u64::from(*amount);
            }
            Event::Starred {
                id,
                season,
                weekly,
                stars,
            } => {
                let account = self.accounts.entry(id.clone()).or_default();
                let pass = account.pass(*season);
                pass.stars += stars;
                if let Some(quest) = weekly {
                    let week = rules::week_of(day);
                    pass.weekly.insert((week, *quest));
                    let done = pass.weekly.iter().filter(|(w, _)| *w == week).count();
                    account.tally.week |= done >= rules::WEEKLIES;
                }
            }
            Event::Rewarded {
                id,
                season,
                tier,
                item,
                amount,
            } => {
                let account = self.accounts.entry(id.clone()).or_default();
                account.pass(*season).tiers.insert(*tier, (*item, *amount));
                account.tally.season |= usize::from(*tier) == rules::TIERS;
                account.items.extend(item);
                account.shift(at, i64::from(*amount), What::Season);
                self.totals.entry(day).or_default().earned += u64::from(*amount);
            }
            Event::Won { id, game, table } => {
                let account = self.accounts.entry(id.clone()).or_default();
                let wins = account.tally.wins.entry(*game).or_default();
                wins.insert(table.clone());
            }
            Event::Shown { id, badges } => {
                self.accounts.entry(id.clone()).or_default().shown = badges.clone();
            }
        }
    }

    fn count_use(&mut self, at: u64, id: &str, code: &str) {
        if let Some(gift) = self.gifts.get_mut(code) {
            gift.used += 1;
        }
        if id.is_empty() {
            return;
        }
        let who = self.redeemers.entry(code.to_string()).or_default();
        who.push((id.to_string(), at));
    }

    /// Les comptes qui ont changé depuis la dernière fois.
    pub fn changed(&mut self) -> BTreeSet<String> {
        self.changed.remove("");
        std::mem::take(&mut self.changed)
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.accounts.contains_key(id)
    }

    /// Ce compte a-t-il le palier Admin ?
    pub fn is_admin(&self, id: &str) -> bool {
        let account = self.accounts.get(id);
        account.is_some_and(|a| a.tier == Some(Tier::Admin))
    }

    /// Objets débloqués, à signer.
    pub fn unlocked(&self, id: &str) -> Unlocked {
        let account = self.accounts.get(id);
        Unlocked {
            identity: id.to_string(),
            all: account.is_some_and(|a| a.tier == Some(Tier::Admin)),
            items: account.map_or(vec![], |a| a.items.iter().copied().collect()),
            since: account.map(|a| a.opened / DAY),
            alpha: account.is_some_and(|a| a.opened <= rules::ALPHA_UNTIL),
            badges: account.map_or(vec![], |a| self.badges(id, a)),
            shown: account.map_or(vec![], |a| a.shown.clone()),
            wishes: account.map_or(vec![], Account::wishes),
        }
    }

    /// Les badges gagnés, sans ceux que l'ancienneté donne.
    fn badges(&self, id: &str, account: &Account) -> Vec<u8> {
        let all = account.tier == Some(Tier::Admin);
        let kept = || self.board.kept(id);
        let about = |topic| kept().filter(|s| s.topic == topic).count();
        medals::earned(&medals::Facts {
            tally: &account.tally,
            firsts: &account.firsts,
            voice_days: account.voice_total,
            sponsored: account.sponsored.values().sum(),
            ideas: about(Topic::Idea),
            bugs: about(Topic::Bug),
            kept: kept().count(),
            done: kept().filter(|s| s.status == Status::Done).count(),
            // Tout est débloqué : tout est à lui.
            items: if all { usize::MAX } else { account.items.len() },
            mythic: all || account.items.iter().any(|i| self.catalogue.mythic(*i)),
        })
    }

    /// Exécute une demande déjà vérifiée. `now` est l'heure du registre.
    pub fn act(&mut self, id: &str, action: Action, now: u64) -> Result<State, Refusal> {
        if action != Action::Open && !self.is_open(id) {
            return Err(Refusal::NotOpened);
        }
        if action == Action::Erase {
            self.erase(id).map_err(|e| {
                tracing::error!("effacement d'un compte : {e:#}");
                Refusal::Unavailable
            })?;
            return Ok(State::default());
        }
        self.settle_pots(now);
        let table = match &action {
            Action::Stake { table, .. }
            | Action::StakeShared { table, .. }
            | Action::Wager { table, .. }
            | Action::Ranking { table, .. }
            | Action::Unstake { table }
            | Action::Playing { table, .. }
            | Action::Concede { table }
            | Action::Claim { table }
            | Action::Rebuy { table, .. }
            | Action::Bring { table, .. }
            | Action::Books { table, .. }
            | Action::CashOut { table, .. } => Some(table.clone()),
            _ => None,
        };
        let history = action == Action::History;
        let old = matches!(action, Action::Beat { people: 0, .. });
        let illustrated = matches!(
            action,
            Action::Feedback {
                picture: Some(_),
                ..
            }
        );
        let events = match action {
            Action::Open => self.open_account(id),
            Action::Follow | Action::History => vec![],
            Action::Beat {
                room,
                shared,
                game,
                people,
            } => {
                let crowd = people >= rules::CROWD_PEOPLE;
                self.beat(id, room, [shared, game, crowd], now)?
            }
            Action::First(first) => self.first(id, first),
            Action::Quest(quest) => self.quest(id, quest, now),
            Action::Won { game, table } => self.won(id, game, table)?,
            Action::Show(badges) => self.show(id, badges)?,
            Action::Sponsor(code) => self.sponsor(id, &code, now)?,
            Action::Invite { code, from } => self.invite(id, &code, from, now)?,
            Action::Buy(item) => self.buy(id, item, now)?,
            Action::Deal { item, price, to } => {
                if self.price(item, now)? > price {
                    return Err(Refusal::PriceChanged);
                }
                match to {
                    Some(to) => self.gift(id, to, item, now)?,
                    None => self.buy(id, item, now)?,
                }
            }
            Action::Wish { item, on } => self.wish(id, item, on)?,
            Action::Pack(n) => self.buy_pack(id, n)?,
            Action::Worn(items) => self.wear(id, items, now),
            Action::Return(item) => self.give_back(id, item, now)?,
            Action::Redeem(code) => self.redeem(id, &code, now)?,
            Action::Send { to, amount } => self.send(id, to, amount, now)?,
            Action::Gift { to, item } => self.gift(id, to, item, now)?,
            Action::GiftPack { to, pack } => self.gift_pack(id, to, pack, now)?,
            Action::SendLimit(limit) => self.choose_limit(id, limit)?,
            Action::PlayLimit(limit) => self.choose_play_limit(id, limit)?,
            Action::Stake { table, amount } => self.stake(id, &table, amount, 1, now)?,
            Action::StakeShared {
                table,
                amount,
                places,
            } => {
                if places == pots::EVEN {
                    return Err(Refusal::BadRequest);
                }
                self.stake(id, &table, amount, places, now)?
            }
            Action::Wager { table, amount } => self.stake(id, &table, amount, pots::EVEN, now)?,
            Action::Unstake { table } => self.pots.unstake(id, &table),
            Action::Playing { table, players } => self.pots.playing(id, &table, players, now),
            Action::Concede { table } => self.pots.concede(id, &table),
            Action::Claim { table } => {
                self.pots.claim(id, &table, now);
                vec![]
            }
            Action::Ranking { table, order } => {
                self.pots.rank(id, &table, order, now);
                vec![]
            }
            Action::Rebuy { table, entry } => self.rebuy(id, &table, entry, now)?,
            Action::Bring {
                table,
                amount,
                before,
            } => self.bring(id, &table, amount, before, now)?,
            Action::Books { table, hand, nets } => {
                self.tables.books(id, &table, hand, nets, false, now)?;
                vec![]
            }
            Action::CashOut { table, hand, nets } => {
                self.tables.books(id, &table, hand, nets, true, now)?;
                vec![]
            }
            Action::Feedback {
                topic,
                text,
                version,
                name,
                picture,
            } => self.feedback(id, topic, &text, version, &name, picture.as_deref(), now)?,
            // Traitées avant, sans compte.
            Action::Offer
            | Action::AskServer(_)
            | Action::CancelServer
            | Action::TookServer
            | Action::KeepRescue { .. }
            | Action::DropRescue
            | Action::TrustServer(_) => {
                return Err(Refusal::BadRequest);
            }
            Action::Erase => vec![],
        };
        let gains = events
            .iter()
            .filter_map(|e| match e {
                Event::Earned {
                    id: who,
                    gain,
                    amount,
                } if who == id && !(old && gain.recent()) => Some((*gain, *amount)),
                // L'application 0.24.0 ne lirait pas un gain inconnu, et elle
                // écrit « code cadeau » quel que soit le palier.
                Event::GiftUsed { amount, .. } => Some((Gain::Code(Tier::Alpha), *amount)),
                _ => None,
            })
            .collect();
        let done = self.commit(now, events);
        if illustrated {
            self.sweep_pictures();
        }
        done?;
        // Si le disque refuse, ce sera pour la prochaine demande.
        let _ = self.commit(now, self.season_gains(id, now));
        self.settle_pots(now);
        let account = &self.accounts[id];
        let day = now / DAY;
        let (more_firsts, known) = account.firsts.iter().partition(|f| f.recent());
        Ok(State {
            balance: account.balance,
            sponsor_code: account.code.clone(),
            sponsored: account.sponsor.is_some(),
            together: account.together.len().min(rules::SPONSOR_DAYS),
            invites: true,
            invited: account.invited.as_ref().map(|(name, paid)| Invited {
                name: self.creators.get(name).map_or(name, |c| &c.name).clone(),
                days: account.voice_total.min(rules::CREATOR_DAYS),
                paid: *paid,
            }),
            creator: self.codes_of(id).map(|c| c.mine(now)).collect(),
            firsts: known,
            more_firsts,
            days: Some(account.voice_total),
            daily: Some(self.daily(id, now)),
            tier: account.tier,
            today: account.days.get(&day).map_or(0, Today::earned),
            week: account.voice_days(day),
            gains,
            received: account.received.clone(),
            presents: account.presents.clone(),
            sending: Some(Sending {
                from: rules::send_from(account.opened),
                left: left(self.send_limit(account), account.sent, day),
                limit: Some((self.send_limit(account), most(account))),
                gifts: true,
            }),
            play: Some(Play {
                limit: account.play.on(day),
                left: play_left(account, day),
                next: (account.play.next)
                    .filter(|(from, _)| day < *from)
                    .map(|(from, limit)| (limit, from * DAY)),
            }),
            stake: table.and_then(|t| self.pots.view(id, &t).or_else(|| self.tables.view(id, &t))),
            feedbacks: Some(self.board.mine(id)),
            pictures: true,
            badges: true,
            season: self.season(id, now),
            shop: Some(self.shop(now)),
            returns: Some(Returns {
                left: self.returns_left(account, now),
                purchases: (account.purchases.iter())
                    .filter(|p| now < p.until())
                    .map(Purchase::view)
                    .collect(),
            }),
            history: true,
            moves: if history {
                account.moves.clone()
            } else {
                vec![]
            },
        })
    }

    /// La vitrine du jour, avec ses prix.
    fn shop(&self, now: u64) -> Shop {
        let day = now / DAY;
        let priced = |item| Some((item, rules::shop_price(self.catalogue.price(item)?)));
        let items = self.catalogue.shop(day).into_iter();
        Shop {
            day,
            items: items.filter_map(priced).collect(),
        }
    }

    /// Ce que coûte un objet à cette heure : moins s'il est dans la vitrine.
    fn price(&self, item: Item, now: u64) -> Result<u32, Refusal> {
        let full = self.catalogue.price(item).ok_or(Refusal::UnknownItem)?;
        let shown = self.catalogue.shop(now / DAY).contains(&item);
        Ok(if shown { rules::shop_price(full) } else { full })
    }

    /// Règle les pots dont le sort est connu. Si le disque refuse, ce sera pour
    /// la prochaine demande.
    fn settle_pots(&mut self, now: u64) {
        let events = self.pots.settle(now);
        let _ = self.commit(now, events);
        // Des comptes confirmés libèrent ceux qui attendaient pour partir.
        for _ in 0..3 {
            let events = self.tables.settle(now);
            if events.is_empty() || self.commit(now, events).is_err() {
                break;
            }
        }
    }

    /// Est-ce que ce compte peut mettre autant en jeu ?
    fn can_play(&self, id: &str, amount: u32, now: u64) -> Result<(), Refusal> {
        let account = &self.accounts[id];
        if account.balance < amount {
            return Err(Refusal::NotEnough);
        }
        if play_left(account, now / DAY).is_some_and(|left| left < amount) {
            return Err(Refusal::PlayedEnough);
        }
        Ok(())
    }

    fn rebuy(&self, id: &str, table: &str, entry: u8, now: u64) -> Result<Vec<Event>, Refusal> {
        let Some(event) = self.pots.rebuy(id, table, entry)? else {
            return Ok(vec![]);
        };
        self.can_play(id, self.pots.price(table), now)?;
        Ok(vec![event])
    }

    fn bring(
        &self,
        id: &str,
        table: &str,
        amount: u32,
        before: u32,
        now: u64,
    ) -> Result<Vec<Event>, Refusal> {
        let Some(event) = self.tables.bring(id, table, amount, before)? else {
            return Ok(vec![]);
        };
        self.can_play(id, amount, now)?;
        Ok(vec![event])
    }

    fn stake(
        &self,
        id: &str,
        table: &str,
        amount: u32,
        places: u8,
        now: u64,
    ) -> Result<Vec<Event>, Refusal> {
        let Some(event) = self.pots.stake(id, table, amount, places)? else {
            return Ok(vec![]);
        };
        self.can_play(id, amount, now)?;
        Ok(vec![event])
    }

    fn open_account(&self, id: &str) -> Vec<Event> {
        if self.is_open(id) {
            return vec![];
        }
        let code = loop {
            let code = crate::random_code(rules::SPONSOR_CODE);
            if !self.by_code.contains_key(&code) && !self.creators.contains_key(&code) {
                break code;
            }
        };
        let id = id.to_string();
        vec![Event::Opened { id, code }]
    }

    fn beat(
        &mut self,
        id: &str,
        room: String,
        [shared, game, crowd]: [bool; 3],
        now: u64,
    ) -> Result<Vec<Event>, Refusal> {
        if room.len() != 64 || !room.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Refusal::BadRequest);
        }
        let day = now / DAY;
        let account = &self.accounts[id];
        let with_sponsor = account
            .sponsor
            .as_ref()
            .and_then(|s| self.presence.get(s))
            .is_some_and(|p| p.room == room && now.saturating_sub(p.last) <= rules::BEAT_GAP);

        let p = self.presence.entry(id.to_string()).or_default();
        if p.day != day {
            (p.voice_secs, p.share_secs, p.together_secs) = (0, 0, 0);
            (p.game_secs, p.crowd_secs) = (0, 0);
            p.day = day;
        }
        let gap = now.saturating_sub(p.last);
        if gap <= rules::BEAT_GAP {
            p.voice_secs += gap;
            // Un partage, une partie ou une bande ne comptent qu'entre deux
            // nouvelles qui les annoncent.
            if shared && p.shared {
                p.share_secs += gap;
            }
            if game && p.game {
                p.game_secs += gap;
            }
            if crowd && p.crowd {
                p.crowd_secs += gap;
            }
            if with_sponsor && p.room == room {
                p.together_secs += gap;
            }
        }
        (p.last, p.room, p.shared) = (now, room, shared);
        (p.game, p.crowd) = (game, crowd);

        let today = account.days.get(&day).cloned().unwrap_or_default();
        let mut events = vec![];
        let mut stayed = None;
        let mut earn = |id: &str, gain, amount| {
            events.push(Event::Earned {
                id: id.to_string(),
                gain,
                amount,
            });
        };
        if !today.voice && p.voice_secs >= rules::FIRST_VOICE_SECS {
            earn(id, Gain::Voice, rules::FIRST_VOICE);
            let week = rules::week_of(day);
            if account.voice_days(day) + 1 >= rules::WEEK_DAYS && account.week != Some(week) {
                earn(id, Gain::Week, rules::WEEK);
            }
            let total = account.voice_total.saturating_add(1);
            for (days, amount) in rules::MILESTONES {
                if total >= days && !account.milestones.contains(&days) {
                    earn(id, Gain::Days(days), amount);
                }
            }
            if let Some((name, false)) = &account.invited
                && total >= rules::CREATOR_DAYS
                && let Some(creator) = self.creators.get(name)
                && creator.door != Door::Stopped
            {
                // Le créateur a pu effacer son compte.
                let rewarded = self.accounts.contains_key(&creator.by) && creator.room(now);
                earn(id, Gain::Welcome, rules::WELCOMED);
                if rewarded {
                    earn(&creator.by, Gain::Creator, rules::CREATOR);
                }
                stayed = Some(Event::Stayed {
                    id: id.to_string(),
                    name: name.clone(),
                    rewarded,
                });
            }
        }
        let blocks = (p.voice_secs / rules::BLOCK_SECS).min(rules::BLOCKS as u64) as u8;
        for _ in today.blocks..blocks {
            earn(id, Gain::Block, rules::BLOCK);
        }
        if !today.share && p.share_secs >= rules::SHARE_SECS {
            earn(id, Gain::Share, rules::SHARE);
        }
        if !today.game && p.game_secs >= rules::GAME_SECS {
            earn(id, Gain::Game, rules::GAME);
        }
        if !today.crowd && p.crowd_secs >= rules::CROWD_SECS {
            earn(id, Gain::Crowd, rules::CROWD);
        }
        if let Some(sponsor) = &account.sponsor
            && p.together_secs >= rules::SPONSOR_SECS
            && account.together.len() < rules::SPONSOR_DAYS
            && !account.together.contains(&day)
        {
            if account.together.len() + 1 == rules::SPONSOR_DAYS {
                earn(id, Gain::Sponsored, rules::SPONSORED);
                let month = rules::month_of(day);
                let already = self
                    .accounts
                    .get(sponsor)
                    .and_then(|s| s.sponsored.get(&month))
                    .copied()
                    .unwrap_or(0);
                // Le parrain a pu effacer son compte.
                if self.is_open(sponsor) && already < rules::SPONSOR_PER_MONTH {
                    earn(sponsor, Gain::Sponsor, rules::SPONSOR);
                }
            }
            events.push(Event::Together { id: id.to_string() });
        }
        events.extend(stayed);
        Ok(events)
    }

    fn first(&self, id: &str, first: First) -> Vec<Event> {
        if self.accounts[id].firsts.contains(&first) {
            return vec![];
        }
        vec![Event::Earned {
            id: id.to_string(),
            gain: Gain::First(first),
            amount: first.amount(),
        }]
    }

    /// Une victoire de plus, tant qu'un badge en a besoin.
    fn won(&self, id: &str, game: Game, table: String) -> Result<Vec<Event>, Refusal> {
        if !pots::named(&table) {
            return Err(Refusal::BadRequest);
        }
        if !self.accounts[id].tally.counts(game, &table) {
            return Ok(vec![]);
        }
        let id = id.to_string();
        Ok(vec![Event::Won { id, game, table }])
    }

    fn show(&self, id: &str, badges: Vec<u8>) -> Result<Vec<Event>, Refusal> {
        if !medals::choosable(&badges) {
            return Err(Refusal::BadRequest);
        }
        if self.accounts[id].shown == badges {
            return Ok(vec![]);
        }
        let id = id.to_string();
        Ok(vec![Event::Shown { id, badges }])
    }

    /// Un défi d'un autre jour ne rapporte rien : l'application n'a pas encore vu
    /// les nouveaux.
    fn quest(&self, id: &str, quest: Quest, now: u64) -> Vec<Event> {
        let day = now / DAY;
        let done = self.accounts[id].days.get(&day);
        if !rules::quests(day).contains(&quest) || done.is_some_and(|t| t.quests.contains(&quest)) {
            return vec![];
        }
        let mut events = vec![Event::Earned {
            id: id.to_string(),
            gain: Gain::Quest(quest),
            amount: rules::QUEST,
        }];
        events.extend(rules::season(day).map(|season| Event::Starred {
            id: id.to_string(),
            season,
            weekly: None,
            stars: rules::STARS_DAILY,
        }));
        events
    }

    /// Ce que la saison me doit : les défis de la semaine que je viens de réussir,
    /// puis les paliers atteints. Versé tout seul, il n'y a rien à réclamer.
    fn season_gains(&self, id: &str, now: u64) -> Vec<Event> {
        let day = now / DAY;
        let Some(season) = rules::season(day) else {
            return vec![];
        };
        let account = &self.accounts[id];
        let pass = Some(&account.pass).filter(|p| p.season == season);
        let mut stars = pass.map_or(0, |p| p.stars);
        let mut events = vec![];
        let week = rules::week_of(day);
        for quest in rules::weeklies(week) {
            let paid = pass.is_some_and(|p| p.weekly.contains(&(week, quest)));
            if !paid && account.weekly(quest, day) >= quest.goal() {
                stars += rules::STARS_WEEKLY;
                events.push(Event::Starred {
                    id: id.to_string(),
                    season,
                    weekly: Some(quest),
                    stars: rules::STARS_WEEKLY,
                });
            }
        }
        for (tier, prize) in (1..).zip(rules::prizes(season)) {
            let got = pass.is_some_and(|p| p.tiers.contains_key(&tier));
            if !got && stars >= u32::from(tier) * rules::TIER_STARS {
                let (item, amount) = self.prize(account, prize);
                events.push(Event::Rewarded {
                    id: id.to_string(),
                    season,
                    tier,
                    item,
                    amount,
                });
            }
        }
        // Au-delà, des Sparks à chaque fois.
        for tier in rules::TIERS as u8 + 1..=u8::MAX {
            if stars < u32::from(tier) * rules::TIER_STARS {
                break;
            }
            if !pass.is_some_and(|p| p.tiers.contains_key(&tier)) {
                events.push(Event::Rewarded {
                    id: id.to_string(),
                    season,
                    tier,
                    item: None,
                    amount: rules::BEYOND,
                });
            }
        }
        events
    }

    /// Ce qu'un palier donne à ce compte. Un objet déjà à lui devient des Sparks.
    fn prize(&self, account: &Account, prize: Prize) -> (Option<Item>, u32) {
        match prize {
            Prize::Sparks(amount) => (None, amount),
            Prize::Item(item) if account.items.contains(&item) => {
                let price = self.catalogue.price(item);
                (None, price.map_or(rules::SPARE, |p| p / 2))
            }
            Prize::Item(item) => (Some(item), 0),
        }
    }

    fn season(&self, id: &str, now: u64) -> Option<Season> {
        let day = now / DAY;
        let n = rules::season(day)?;
        let account = &self.accounts[id];
        let pass = Some(&account.pass).filter(|p| p.season == n);
        let week = rules::week_of(day);
        let weekly = |quest: Weekly| {
            let paid = pass.is_some_and(|p| p.weekly.contains(&(week, quest)));
            (quest, account.weekly(quest, day), quest.goal(), paid)
        };
        let reward = |(tier, prize): (u8, Prize)| {
            let got = pass.and_then(|p| p.tiers.get(&tier));
            let (item, amount) = got.copied().unwrap_or_else(|| self.prize(account, prize));
            Reward {
                stars: u32::from(tier) * rules::TIER_STARS,
                item,
                amount,
                got: got.is_some(),
            }
        };
        Some(Season {
            n,
            ends: rules::season_end(n) * DAY,
            stars: pass.map_or(0, |p| p.stars),
            weekly: rules::weeklies(week).into_iter().map(weekly).collect(),
            rewards: (1..).zip(rules::prizes(n)).map(reward).collect(),
            beyond: Some(Beyond {
                every: rules::TIER_STARS,
                amount: rules::BEYOND,
                got: pass.map_or(0, |p| p.tiers.range(rules::TIERS as u8 + 1..).count() as u8),
            }),
        })
    }

    /// Où en est la journée.
    fn daily(&self, id: &str, now: u64) -> Daily {
        let day = now / DAY;
        let account = &self.accounts[id];
        let today = account.days.get(&day).cloned().unwrap_or_default();
        let live = self.presence.get(id).filter(|p| p.day == day);
        let secs = |of: fn(&Presence) -> u64| live.map_or(0, of) as u32;
        Daily {
            day,
            voice: (today.voice, secs(|p| p.voice_secs)),
            blocks: today.blocks,
            share: (today.share, secs(|p| p.share_secs)),
            game: (today.game, secs(|p| p.game_secs)),
            crowd: (today.crowd, secs(|p| p.crowd_secs)),
            quests: (rules::quests(day).into_iter())
                .map(|q| (q, today.quests.contains(&q)))
                .collect(),
            week: account.week == Some(rules::week_of(day)),
        }
    }

    fn sponsor(&self, id: &str, code: &str, now: u64) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        if account.sponsor.is_some() {
            return Err(Refusal::AlreadySponsored);
        }
        if now.saturating_sub(account.opened) > rules::SPONSOR_DELAY {
            return Err(Refusal::TooLateForSponsor);
        }
        let by = self
            .by_code
            .get(&crate::normalize_code(code))
            .ok_or(Refusal::UnknownCode)?;
        // Un parrain était là avant : ni soi-même, ni parrainage croisé.
        if by == id || self.accounts[by].opened >= account.opened {
            return Err(Refusal::UnknownCode);
        }
        Ok(vec![Event::Sponsored {
            id: id.to_string(),
            by: by.clone(),
        }])
    }

    /// Le code reçu en arrivant : celui d'un créateur, sinon celui d'un ami.
    fn invite(&self, id: &str, code: &str, from: Origin, now: u64) -> Result<Vec<Event>, Refusal> {
        let name = crate::normalize_code(code);
        let Some(creator) = self.creators.get(&name) else {
            return self.sponsor(id, code, now);
        };
        let account = &self.accounts[id];
        if creator.by == id {
            return Err(Refusal::UnknownCode);
        }
        if account.invited.is_some() {
            return Err(Refusal::AlreadyInvited);
        }
        if creator.door != Door::Open {
            return Err(Refusal::CodeExpired);
        }
        if now.saturating_sub(account.opened) > rules::SPONSOR_DELAY {
            return Err(Refusal::TooLateForSponsor);
        }
        let (id, item) = (id.to_string(), creator.item);
        let mut events = vec![Event::Invited {
            id: id.clone(),
            name,
            from,
        }];
        if account.tier != Some(Tier::Admin) && !account.items.contains(&item) {
            events.push(Event::Given { id, item });
        }
        Ok(events)
    }

    fn codes_of(&self, id: &str) -> impl Iterator<Item = &Creator> {
        let mut mine: Vec<_> = self.creators.values().filter(|c| c.by == id).collect();
        mine.sort_by_key(|c| c.made);
        mine.into_iter()
    }

    /// Crée un code créateur pour ce compte. Contrairement à un code cadeau, il est
    /// public : le journal garde son nom.
    pub fn make_creator(
        &mut self,
        name: &str,
        id: &str,
        item: Item,
        monthly: u32,
        now: u64,
    ) -> Result<(), Refusal> {
        self.sheet(id)?;
        let name = creators::tidy(name).ok_or(Refusal::BadRequest)?;
        if self.catalogue.price(item) != rules::price(1) {
            return Err(Refusal::UnknownItem);
        }
        if monthly > rules::CREATOR_MOST {
            return Err(Refusal::BadRequest);
        }
        let short = crate::normalize_code(&name);
        if self.creators.contains_key(&short) || self.by_code.contains_key(&short) {
            return Err(Refusal::NameTaken);
        }
        // Un seul à la fois : le plafond vaut pour la personne.
        if self.codes_of(id).any(|c| c.door == Door::Open) {
            return Err(Refusal::HasCreatorCode);
        }
        let event = Event::CreatorMade {
            name,
            by: id.to_string(),
            item,
            monthly,
        };
        self.commit(now, vec![event])
    }

    /// Ouvre, ferme ou arrête un code, et change son plafond.
    pub fn set_creator(
        &mut self,
        name: &str,
        door: Door,
        monthly: u32,
        now: u64,
    ) -> Result<(), Refusal> {
        let name = crate::normalize_code(name);
        let creator = self.creators.get(&name).ok_or(Refusal::UnknownCode)?;
        if monthly > rules::CREATOR_MOST {
            return Err(Refusal::BadRequest);
        }
        if door == Door::Open && creator.door != Door::Open {
            if creator.by.is_empty() {
                return Err(Refusal::NotOpened);
            }
            if self.codes_of(&creator.by).any(|c| c.door == Door::Open) {
                return Err(Refusal::HasCreatorCode);
            }
        }
        let event = Event::CreatorSet {
            name,
            door,
            monthly,
        };
        self.commit(now, vec![event])
    }

    /// Ce lien mène-t-il à un code qui sert encore ?
    pub fn shares(&self, code: &str) -> bool {
        let creator = self.creators.get(&crate::normalize_code(code));
        creator.is_some_and(|c| c.door == Door::Open)
    }

    /// Un fichier rangé à côté du journal.
    pub(crate) fn beside(&self, name: &str) -> PathBuf {
        self.path.with_file_name(name)
    }

    /// Le suivi de tous les codes créateur, sans dire qui s'est inscrit.
    pub fn creators(&self, now: u64) -> Vec<Tracked> {
        let today = now / DAY;
        let mut active: HashMap<&str, usize> = HashMap::new();
        for account in self.accounts.values() {
            if let Some((name, _)) = &account.invited
                && account.active(today)
            {
                *active.entry(name).or_default() += 1;
            }
        }
        let track = |(short, c): (&String, &Creator)| Tracked {
            name: c.name.clone(),
            id: c.by.clone(),
            tag: match c.by.as_str() {
                "" => String::new(),
                by => zogmate_proto::tag_of(by),
            },
            item: c.item,
            monthly: c.monthly,
            made: c.made,
            door: c.door,
            active: active.get(short.as_str()).copied().unwrap_or(0),
            total: c.total(),
            months: (c.months.iter())
                .map(|(m, all)| Row {
                    year: m / 12,
                    month: m % 12 + 1,
                    all: *all,
                    ..Row::default()
                })
                .collect(),
        };
        self.creators.iter().map(track).collect()
    }

    /// Un objet qui se vend, et que je n'ai pas. En retirer un marche toujours.
    fn wish(&self, id: &str, item: Item, on: bool) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        if on == account.wishes.contains(&item) {
            return Ok(vec![]);
        }
        if on {
            let price = self.catalogue.price(item).ok_or(Refusal::UnknownItem)?;
            if price == 0 || account.tier == Some(Tier::Admin) || account.items.contains(&item) {
                return Err(Refusal::AlreadyOwned);
            }
            if account.wishes().len() >= rules::WISHES {
                return Err(Refusal::WishesFull);
            }
        }
        Ok(vec![Event::Wished {
            id: id.to_string(),
            item,
            on,
        }])
    }

    fn buy(&self, id: &str, item: Item, now: u64) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        let price = self.price(item, now)?;
        if price == 0 || account.tier == Some(Tier::Admin) || account.items.contains(&item) {
            return Err(Refusal::AlreadyOwned);
        }
        if account.balance < price {
            return Err(Refusal::NotEnough);
        }
        Ok(vec![Event::Bought {
            id: id.to_string(),
            item,
            price,
        }])
    }

    /// Les objets payants d'un pack que ce compte n'a pas, avec leur prix.
    fn missing(&self, account: &Account, n: u8) -> Result<BTreeMap<Item, u32>, Refusal> {
        let pack = self.catalogue.pack(n).ok_or(Refusal::UnknownItem)?;
        let mut missing = BTreeMap::new();
        for item in pack {
            let price = self.catalogue.price(*item).ok_or(Refusal::UnknownItem)?;
            if price > 0 && account.tier != Some(Tier::Admin) && !account.items.contains(item) {
                missing.insert(*item, price);
            }
        }
        Ok(missing)
    }

    /// Les objets d'un pack que ce compte n'a pas, tous ou aucun. Dans le
    /// journal, ce sont des achats normaux, qui se partagent le prix du pack.
    fn buy_pack(&self, id: &str, n: u8) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        let missing = self.missing(account, n)?;
        if missing.is_empty() {
            return Err(Refusal::AlreadyOwned);
        }
        let mut full: u32 = missing.values().sum();
        let mut left = rules::pack_price(full);
        if account.balance < left {
            return Err(Refusal::NotEnough);
        }
        let share = |(item, price)| {
            let part = left * price / full;
            left -= part;
            full -= price;
            Event::Bought {
                id: id.to_string(),
                item,
                price: part,
            }
        };
        Ok(missing.into_iter().map(share).collect())
    }

    /// Ce que je porte pour la première fois, parmi mes achats encore à rendre.
    fn wear(&self, id: &str, mut items: Vec<Item>, now: u64) -> Vec<Event> {
        let purchases = &self.accounts[id].purchases;
        let fresh = |i: &Item| {
            let mut unworn = purchases.iter().filter(|p| !p.worn && now < p.until());
            unworn.any(|p| p.has(*i))
        };
        items.retain(fresh);
        items.sort_unstable();
        items.dedup();
        if items.is_empty() {
            return vec![];
        }
        let id = id.to_string();
        vec![Event::Worn { id, items }]
    }

    fn returns_left(&self, account: &Account, now: u64) -> u32 {
        let month = rules::month_of(now / DAY);
        left(rules::RETURNS_MONTHLY, account.returned, month)
    }

    /// Rend un achat au prix payé. Un cadeau n'en est pas un : il est chez l'autre.
    fn give_back(&self, id: &str, item: Item, now: u64) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        let found = account.purchases.iter().find(|p| p.has(item));
        let found = found.filter(|p| now < p.until());
        let Returnable { items, price, .. } = found.ok_or(Refusal::NotReturnable)?.view();
        if self.returns_left(account, now) == 0 {
            return Err(Refusal::ReturnedEnough);
        }
        let id = id.to_string();
        Ok(vec![Event::Returned { id, items, price }])
    }

    /// À qui j'offre un objet. Offrir attend comme un don, contre les comptes
    /// ouverts à la chaîne. La limite d'envoi par jour ne compte pas : un objet ne
    /// redevient pas des Sparks. Seul un envoi coupé depuis le panneau l'arrête.
    fn giftee(&self, id: &str, to: &str, now: u64) -> Result<&Account, Refusal> {
        if to == id {
            return Err(Refusal::BadRequest);
        }
        let account = &self.accounts[id];
        if now < rules::send_from(account.opened) {
            return Err(Refusal::TooSoon);
        }
        if account.send_limit == Some(0) {
            return Err(Refusal::SentEnough);
        }
        self.accounts.get(to).ok_or(Refusal::NoAccount)
    }

    fn gift(&self, id: &str, to: String, item: Item, now: u64) -> Result<Vec<Event>, Refusal> {
        let other = self.giftee(id, &to, now)?;
        let price = self.price(item, now)?;
        if price == 0 || other.tier == Some(Tier::Admin) || other.items.contains(&item) {
            return Err(Refusal::TheyOwnIt);
        }
        self.wrap(id, to, vec![item], price)
    }

    fn gift_pack(&self, id: &str, to: String, n: u8, now: u64) -> Result<Vec<Event>, Refusal> {
        let missing = self.missing(self.giftee(id, &to, now)?, n)?;
        if missing.is_empty() {
            return Err(Refusal::TheyOwnIt);
        }
        let price = rules::pack_price(missing.values().sum());
        self.wrap(id, to, missing.into_keys().collect(), price)
    }

    fn wrap(
        &self,
        id: &str,
        to: String,
        items: Vec<Item>,
        price: u32,
    ) -> Result<Vec<Event>, Refusal> {
        if self.accounts[id].balance < price {
            return Err(Refusal::NotEnough);
        }
        let from = id.to_string();
        Ok(vec![Event::Gifted {
            from,
            to,
            items,
            price,
        }])
    }

    fn redeem(&self, id: &str, code: &str, now: u64) -> Result<Vec<Event>, Refusal> {
        let code = digest(code);
        let gift = self.gifts.get(&code).ok_or(Refusal::UnknownCode)?;
        if gift.revoked || gift.until.is_some_and(|t| now >= t) {
            return Err(Refusal::CodeExpired);
        }
        let Some(tier) = gift.tier else {
            // Il s'ajoute au reste, mais une seule fois par personne.
            let mut who = self.redeemers.get(&code).into_iter().flatten();
            if who.any(|(who, _)| who == id) || gift.used >= gift.uses {
                return Err(Refusal::CodeSpent);
            }
            return Ok(vec![Event::GiftUsed {
                id: id.to_string(),
                amount: gift.amount,
                code,
            }]);
        };
        if self.accounts[id].tier >= Some(tier) {
            return Err(Refusal::TierReached);
        }
        if gift.used >= gift.uses {
            return Err(Refusal::CodeSpent);
        }
        // Les paliers ne s'additionnent pas : on verse la différence.
        let amount = tier.amount().saturating_sub(self.accounts[id].granted);
        let id = id.to_string();
        Ok(vec![
            Event::CodeUsed {
                id: id.clone(),
                code,
            },
            Event::Earned {
                id,
                gain: Gain::Code(tier),
                amount,
            },
        ])
    }

    fn send(&self, id: &str, to: String, amount: u32, now: u64) -> Result<Vec<Event>, Refusal> {
        if amount == 0 || to == id {
            return Err(Refusal::BadRequest);
        }
        let account = &self.accounts[id];
        if now < rules::send_from(account.opened) {
            return Err(Refusal::TooSoon);
        }
        let other = self.accounts.get(&to).ok_or(Refusal::NoAccount)?;
        if account.balance < amount {
            return Err(Refusal::NotEnough);
        }
        let day = now / DAY;
        let limit = self.send_limit(account);
        if left(limit, account.sent, day) < amount {
            return Err(Refusal::SentEnough);
        }
        // Un plafond relevé depuis le panneau vaut aussi pour la personne qui
        // reçoit. Une limite choisie, non : ce serait contourner la sienne.
        let raised = account.send_limit > Some(self.limits.send);
        if !raised && left(self.limits.receive, other.got, day) < amount {
            return Err(Refusal::ReceivedEnough);
        }
        let from = id.to_string();
        Ok(vec![Event::Sent { from, to, amount }])
    }

    /// Ce que ce compte peut donner en un jour.
    fn send_limit(&self, account: &Account) -> u32 {
        let usual = account.send_limit.unwrap_or(self.limits.send);
        account.chosen.unwrap_or(usual).min(most(account))
    }

    fn choose_limit(&self, id: &str, limit: u32) -> Result<Vec<Event>, Refusal> {
        let account = &self.accounts[id];
        if limit > most(account) {
            return Err(Refusal::BadRequest);
        }
        if account.chosen == Some(limit) {
            return Ok(vec![]);
        }
        let id = id.to_string();
        Ok(vec![Event::SendLimitChosen { id, limit }])
    }

    fn choose_play_limit(&self, id: &str, limit: Option<u32>) -> Result<Vec<Event>, Refusal> {
        if limit > Some(rules::DAILY_MOST) {
            return Err(Refusal::BadRequest);
        }
        let play = &self.accounts[id].play;
        if play.next.map_or(play.now, |(_, next)| next) == limit {
            return Ok(vec![]);
        }
        let id = id.to_string();
        Ok(vec![Event::PlayLimitChosen { id, limit }])
    }

    #[allow(clippy::too_many_arguments)]
    fn feedback(
        &self,
        id: &str,
        topic: Topic,
        text: &str,
        version: String,
        name: &str,
        picture: Option<&str>,
        now: u64,
    ) -> Result<Vec<Event>, Refusal> {
        let text = text.trim();
        let odd = |c: char| c.is_control() && c != '\n';
        if !(rules::FEEDBACK_MIN..=rules::FEEDBACK_MAX).contains(&text.chars().count())
            || text.contains(odd)
            || version.len() > 32
            || version.contains(char::is_control)
        {
            return Err(Refusal::BadRequest);
        }
        let picture = match picture.map(feedback::unpack) {
            Some(None) => return Err(Refusal::BadRequest),
            jpeg => jpeg.flatten(),
        };
        // Renvoyé faute de réponse : il est déjà là.
        if self.board.has(id, text, picture.is_some()) {
            return Ok(vec![]);
        }
        if self.board.sent_on(id, now / DAY) >= rules::FEEDBACK_DAILY {
            return Err(Refusal::FeedbackEnough);
        }
        let n = self.board.next();
        if let Some(jpeg) = &picture {
            self.keep_picture(n, jpeg).map_err(|e| {
                tracing::error!("capture non gardée : {e:#}");
                Refusal::Unavailable
            })?;
        }
        Ok(vec![Event::FeedbackSent {
            id: id.to_string(),
            n,
            topic,
            text: text.to_string(),
            version,
            name: feedback::signature(name),
            picture: picture.is_some(),
        }])
    }

    /// Les captures sont à côté du journal, une par fichier : il est relu en
    /// entier au démarrage, elles l'alourdiraient trop.
    fn pictures_dir(&self) -> PathBuf {
        self.path.with_file_name("captures")
    }

    fn picture_path(&self, n: u32) -> PathBuf {
        self.pictures_dir().join(format!("{n}.jpg"))
    }

    fn keep_picture(&self, n: u32, jpeg: &[u8]) -> Result<()> {
        std::fs::create_dir_all(self.pictures_dir())?;
        let path = self.picture_path(n);
        let _ = std::fs::remove_file(&path);
        crate::signed::write_private(&path, jpeg)
    }

    /// Efface les captures dont aucun feedback ne parle : son auteur a effacé son
    /// compte, elle est trop ancienne, ou l'envoi n'a pas abouti.
    fn sweep_pictures(&self) {
        let Ok(files) = std::fs::read_dir(self.pictures_dir()) else {
            return;
        };
        for path in files.flatten().map(|f| f.path()) {
            let n = path.file_stem().and_then(|n| n.to_str()?.parse().ok());
            if n.is_some_and(|n| self.board.has_picture(n)) {
                continue;
            }
            if let Err(e) = std::fs::remove_file(&path) {
                tracing::error!("capture non effacée : {e}");
            }
        }
    }

    /// La capture jointe à un feedback, pour l'administrateur (voir `feedback::pack`).
    pub fn picture(&self, n: u32) -> Result<String, Refusal> {
        let kept = self.board.has_picture(n).then(|| self.picture_path(n));
        let jpeg = kept.and_then(|path| std::fs::read(path).ok());
        jpeg.map(|j| feedback::pack(&j))
            .ok_or(Refusal::UnknownPicture)
    }

    pub fn feedbacks(&self, status: Status) -> Feedbacks {
        self.board.list(status)
    }

    /// Dit ce que devient un feedback. Chaque étape ne paie qu'une fois, et
    /// revenir en arrière ne reprend rien.
    pub fn judge(&mut self, n: u32, status: Status, now: u64) -> Result<FeedbackSheet, Refusal> {
        let feedback = self.board.get(n).ok_or(Refusal::UnknownFeedback)?;
        if status == Status::New || status == feedback.status {
            return Err(Refusal::BadRequest);
        }
        let event = Event::FeedbackJudged {
            id: feedback.id.clone(),
            n,
            status,
            amount: status.worth().saturating_sub(feedback.paid),
        };
        self.commit(now, vec![event])?;
        self.board.get(n).cloned().ok_or(Refusal::UnknownFeedback)
    }

    /// Crée un code cadeau. Il n'est montré qu'ici : le journal n'en garde que
    /// l'empreinte.
    pub fn make_code(
        &mut self,
        tier: Tier,
        uses: u32,
        until: Option<u64>,
        note: &str,
        now: u64,
    ) -> Result<String, Refusal> {
        self.make(now, |code| Event::CodeMade {
            code,
            tier,
            uses,
            until,
            note: note.to_string(),
        })
    }

    /// Crée un code qui donne `amount` Sparks à chaque personne, en plus de ce
    /// qu'elle a déjà. Même secret que `make_code`.
    pub fn make_gift(
        &mut self,
        amount: u32,
        uses: u32,
        until: Option<u64>,
        note: &str,
        now: u64,
    ) -> Result<String, Refusal> {
        if amount == 0 || i64::from(amount) > MAX_CHANGE {
            return Err(Refusal::BadRequest);
        }
        self.make(now, |code| Event::GiftMade {
            code,
            amount,
            uses,
            until,
            note: note.to_string(),
        })
    }

    fn make(&mut self, now: u64, event: impl FnOnce(String) -> Event) -> Result<String, Refusal> {
        let code = crate::random_code(16);
        self.commit(now, vec![event(digest(&code))])?;
        let groups: Vec<_> = (0..4).map(|i| &code[i * 4..i * 4 + 4]).collect();
        Ok(groups.join("-"))
    }

    pub fn codes(&self) -> Vec<GiftCode> {
        self.gifts.values().cloned().collect()
    }

    fn code_of(&self, short: &str) -> Result<String, Refusal> {
        let mut gifts = self.gifts.iter();
        gifts
            .find(|(_, g)| g.id == short)
            .map(|(code, _)| code.clone())
            .ok_or(Refusal::UnknownCode)
    }

    /// Annule un code, désigné par son identifiant. Ce qui a déjà été reçu le
    /// reste.
    pub fn revoke_code(&mut self, short: &str, now: u64) -> Result<(), Refusal> {
        let code = self.code_of(short)?;
        self.commit(now, vec![Event::CodeRevoked { code }])
    }

    /// Les comptes qui se sont servis d'un code, du plus récent au plus ancien.
    pub fn redeemers(&self, short: &str) -> Result<Vec<Redeemer>, Refusal> {
        let code = self.code_of(short)?;
        let who = self.redeemers.get(&code).into_iter().flatten().rev();
        Ok(who
            .map(|(id, at)| Redeemer {
                id: id.clone(),
                tag: zogmate_proto::tag_of(id),
                at: *at,
                tier: self.accounts.get(id).and_then(|a| a.tier),
            })
            .collect())
    }

    pub fn overview(&self, now: u64) -> Overview {
        let today = now / DAY;
        let accounts = self.accounts.values();
        let mut tiers = BTreeMap::new();
        for tier in accounts.clone().filter_map(|a| a.tier) {
            *tiers.entry(tier).or_default() += 1;
        }
        Overview {
            accounts: self.accounts.len(),
            active: accounts.clone().filter(|a| a.active(today)).count(),
            held: accounts.clone().map(|a| u64::from(a.balance)).sum(),
            items: accounts.map(|a| a.items.len()).sum(),
            tiers: tiers.into_iter().collect(),
            days: (today.saturating_sub(29)..=today)
                .map(|d| (d, self.totals.get(&d).cloned().unwrap_or_default()))
                .collect(),
        }
    }

    fn sheet(&self, id: &str) -> Result<Sheet, Refusal> {
        let account = self.accounts.get(id).ok_or(Refusal::NotOpened)?;
        Ok(Sheet {
            id: id.to_string(),
            tag: zogmate_proto::tag_of(id),
            sponsor_code: account.code.clone(),
            opened: account.opened,
            balance: account.balance,
            tier: account.tier,
            items: account.items.iter().copied().collect(),
            sponsored: account.sponsor.is_some(),
            sponsorships: account.sponsored.values().sum(),
            corrections: account.corrections.clone(),
            limit: self.send_limit(account),
            send_limit: account.send_limit,
            chosen: account.chosen,
            sent: account.sent,
        })
    }

    /// Cherche un compte par son identité, son code de parrainage ou son tag.
    /// Un tag est court : plusieurs comptes peuvent avoir le même. On ne peut
    /// pas parcourir les comptes, seulement en demander un.
    pub fn find(&self, asked: &str) -> Vec<Sheet> {
        let asked = asked.trim();
        let short = crate::normalize_code(asked);
        let found: Vec<&String> = if let Some((id, _)) = self.accounts.get_key_value(asked) {
            vec![id]
        } else if let Some(id) = self.by_code.get(&short) {
            vec![id]
        } else {
            let ids = self.accounts.keys();
            ids.filter(|id| zogmate_proto::tag_of(id) == short)
                .collect()
        };
        found.iter().filter_map(|id| self.sheet(id).ok()).collect()
    }

    /// Ajoute ou enlève des Sparks, sans jamais passer sous zéro.
    pub fn adjust(
        &mut self,
        id: &str,
        change: i64,
        note: &str,
        now: u64,
    ) -> Result<Sheet, Refusal> {
        let balance = i64::from(self.sheet(id)?.balance);
        if !(-MAX_CHANGE..=MAX_CHANGE).contains(&change) {
            return Err(Refusal::BadRequest);
        }
        let change = (balance + change).clamp(0, i64::from(u32::MAX)) - balance;
        if change == 0 {
            return Err(Refusal::BadRequest);
        }
        let (id, note) = (id.to_string(), note.to_string());
        self.correct(now, id.clone(), Event::Adjusted { id, change, note })
    }

    pub fn give(&mut self, id: &str, item: Item, now: u64) -> Result<Sheet, Refusal> {
        let sheet = self.sheet(id)?;
        let price = self.catalogue.price(item).ok_or(Refusal::UnknownItem)?;
        if price == 0 || sheet.items.contains(&item) {
            return Err(Refusal::AlreadyOwned);
        }
        let id = id.to_string();
        self.correct(now, id.clone(), Event::Given { id, item })
    }

    /// Offre un pack : ses objets payants que ce compte n'a pas. Dans le journal, ce
    /// sont des objets offerts un par un, que l'application annonce comme les autres.
    pub fn give_pack(&mut self, id: &str, n: u8, now: u64) -> Result<Sheet, Refusal> {
        let sheet = self.sheet(id)?;
        let pack = self.catalogue.pack(n).ok_or(Refusal::UnknownItem)?;
        let mut events = vec![];
        for item in pack {
            let price = self.catalogue.price(*item).ok_or(Refusal::UnknownItem)?;
            if price > 0 && !sheet.items.contains(item) {
                let (id, item) = (id.to_string(), *item);
                events.push(Event::Given { id, item });
            }
        }
        if events.is_empty() {
            return Err(Refusal::AlreadyOwned);
        }
        self.commit(now, events)?;
        self.sheet(id)
    }

    /// Reprend un objet. L'application le retire quand elle demande son
    /// prochain reçu ; l'ancien, sans date de fin, reste valable jusque-là.
    pub fn take(&mut self, id: &str, item: Item, now: u64) -> Result<Sheet, Refusal> {
        if !self.sheet(id)?.items.contains(&item) {
            return Err(Refusal::UnknownItem);
        }
        let id = id.to_string();
        self.correct(now, id.clone(), Event::Taken { id, item })
    }

    /// Les limites de dons de tout le monde.
    pub fn limits(&self) -> SendLimits {
        self.limits
    }

    pub fn set_limits(&mut self, limits: SendLimits, now: u64) -> Result<SendLimits, Refusal> {
        if limits.send.max(limits.receive) > rules::DAILY_MOST {
            return Err(Refusal::BadRequest);
        }
        self.commit(now, vec![Event::LimitsSet { limits }])?;
        Ok(self.limits)
    }

    /// Fixe ce qu'un seul compte peut donner au plus en un jour, ou lui rend le
    /// choix.
    pub fn set_send_limit(
        &mut self,
        id: &str,
        limit: Option<u32>,
        now: u64,
    ) -> Result<Sheet, Refusal> {
        self.sheet(id)?;
        if limit > Some(rules::DAILY_MOST) {
            return Err(Refusal::BadRequest);
        }
        let id = id.to_string();
        self.correct(now, id.clone(), Event::SendLimitSet { id, limit })
    }

    /// Retire le palier d'un code. Les Sparks qu'il a donnés restent.
    pub fn clear_tier(&mut self, id: &str, now: u64) -> Result<Sheet, Refusal> {
        if self.sheet(id)?.tier.is_none() {
            return Err(Refusal::BadRequest);
        }
        let id = id.to_string();
        self.correct(now, id.clone(), Event::TierCleared { id })
    }

    fn correct(&mut self, now: u64, id: String, event: Event) -> Result<Sheet, Refusal> {
        self.commit(now, vec![event])?;
        self.sheet(&id)
    }

    /// Prix de chaque objet du catalogue.
    pub fn prices(&self) -> Vec<(Item, u32)> {
        self.catalogue.prices()
    }
}

//! Tout ce qui se règle : combien rapporte une action, combien coûte un objet.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DAY: u64 = 86_400;

/// Premier vocal du jour, une fois `FIRST_VOICE_SECS` passées à plusieurs.
pub const FIRST_VOICE: u32 = 10;
pub const FIRST_VOICE_SECS: u64 = 600;
/// Puis toutes les demi-heures, quatre fois par jour.
pub const BLOCK: u32 = 5;
pub const BLOCK_SECS: u64 = 1_800;
pub const BLOCKS: u8 = 4;
/// Partage d'écran regardé, une fois par jour.
pub const SHARE: u32 = 10;
pub const SHARE_SECS: u64 = 600;
/// Une partie d'un jeu de Zogmate, une fois par jour.
pub const GAME: u32 = 10;
pub const GAME_SECS: u64 = 600;
/// Vocal à cinq ou plus, une fois par jour.
pub const CROWD: u32 = 10;
pub const CROWD_SECS: u64 = 600;
pub const CROWD_PEOPLE: u8 = 5;
/// Vocal sur quatre jours différents de la semaine (du lundi au dimanche, UTC).
pub const WEEK: u32 = 30;
pub const WEEK_DAYS: usize = 4;

/// Ce que l'usage rapporte au plus en un jour.
pub const DAILY: u32 =
    FIRST_VOICE + BLOCK * BLOCKS as u32 + SHARE + GAME + CROWD + QUEST * QUESTS_DAILY as u32;

/// Défis tirés chaque jour, les mêmes pour tout le monde.
pub const QUEST: u32 = 5;
pub const QUESTS_DAILY: usize = 3;

/// Jours de vocal, depuis toujours et pas forcément de suite, et ce qu'ils
/// rapportent une fois atteints.
pub const MILESTONES: [(u16, u32); 4] = [(10, 50), (30, 150), (100, 400), (365, 1_000)];

/// Au-delà de ce silence, le temps écoulé entre deux nouvelles ne compte pas.
/// L'application en envoie une par minute.
pub const BEAT_GAP: u64 = 150;

/// Parrainage, versé après `SPONSOR_DAYS` jours de vocal ensemble.
pub const SPONSOR: u32 = 150;
pub const SPONSORED: u32 = 100;
pub const SPONSOR_DAYS: usize = 3;
pub const SPONSOR_SECS: u64 = 600;
/// Délai pour donner le code de son parrain après son arrivée.
pub const SPONSOR_DELAY: u64 = 7 * DAY;
/// Parrainages récompensés par mois, pour le parrain.
pub const SPONSOR_PER_MONTH: usize = 5;

/// Dons entre personnes : ce qu'on peut envoyer, et recevoir, au plus en un
/// jour, et combien de temps après son arrivée. Sans ces limites, quelqu'un qui
/// ouvre des comptes à la chaîne pourrait réunir leurs gains sur un seul.
pub const SEND_DAILY: u32 = 500;
pub const SEND_DELAY: u64 = 7 * DAY;
/// Les comptes ouverts avant le 27 décembre 2026 à 20 h (UTC) donnent sans
/// attendre. Les Sparks venaient d'arriver : le registre ne sait pas depuis quand
/// ces personnes ont Zogmate. Une date passée : personne ne peut plus en profiter
/// en ouvrant des comptes.
pub const SEND_AT_ONCE_BEFORE: u64 = 1_798_401_600;

/// Le moment à partir duquel un compte ouvert à `opened` peut donner.
pub fn send_from(opened: u64) -> u64 {
    if opened < SEND_AT_ONCE_BEFORE {
        opened
    } else {
        opened + SEND_DELAY
    }
}

/// Un feedback : ce qu'il rapporte quand il est retenu, puis en plus quand il
/// est traité.
pub const FEEDBACK_ACCEPTED: u32 = 50;
pub const FEEDBACK_DONE: u32 = 100;
/// Feedbacks qu'une personne peut envoyer en un jour, et leur longueur.
pub const FEEDBACK_DAILY: usize = 5;
pub const FEEDBACK_MIN: usize = 10;
pub const FEEDBACK_MAX: usize = 1_500;

/// De quoi parle un feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    Idea,
    Bug,
    Other,
}

/// Où en est un feedback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    New,
    Ignored,
    Accepted,
    Done,
}

impl Status {
    /// Ce qu'un feedback arrivé là a rapporté en tout.
    pub fn worth(self) -> u32 {
        match self {
            Status::New | Status::Ignored => 0,
            Status::Accepted => FEEDBACK_ACCEPTED,
            Status::Done => FEEDBACK_ACCEPTED + FEEDBACK_DONE,
        }
    }
}

/// Gains versés une seule fois.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum First {
    Flame,
    Server,
    Friend,
    Call,
    Backup,
    Host,
    Game,
    Win,
    Share,
    Clip,
}

impl First {
    /// Inconnue des applications d'avant la 0.30.0, qui ne liraient pas une
    /// réponse où elle figure.
    pub fn recent(self) -> bool {
        matches!(self, First::Game | First::Win | First::Share | First::Clip)
    }

    pub fn amount(self) -> u32 {
        match self {
            First::Flame | First::Server | First::Friend | First::Call => 20,
            First::Game | First::Share | First::Clip => 20,
            First::Backup | First::Win => 30,
            First::Host => 50,
        }
    }
}

/// Un défi du jour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quest {
    Poke,
    Watch,
    Win,
    React,
    Trio,
    Clip,
    Dress,
    Call,
    /// Venu d'un registre plus récent que l'application.
    #[serde(other)]
    Unknown,
}

/// Dans l'ordre du tirage : chaque jour mêle des défis rapides et d'autres qui
/// demandent plus.
const QUESTS: [Quest; 8] = [
    Quest::Poke,
    Quest::Watch,
    Quest::Win,
    Quest::React,
    Quest::Trio,
    Quest::Clip,
    Quest::Dress,
    Quest::Call,
];

/// Les défis de ce jour, compté depuis 1970.
pub fn quests(day: u64) -> [Quest; QUESTS_DAILY] {
    let first = day % QUESTS.len() as u64 * QUESTS_DAILY as u64;
    std::array::from_fn(|n| QUESTS[(first as usize + n) % QUESTS.len()])
}

/// Paliers des codes cadeaux, du plus petit au plus grand. Ils ne donnent
/// aucun droit sur un serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tier {
    Alpha,
    Vip,
    Ambassadeur,
    Moderateur,
    Admin,
}

impl Tier {
    /// Points du palier. `Admin` n'en donne pas : il débloque tout.
    pub fn amount(self) -> u32 {
        match self {
            Tier::Alpha => 500,
            Tier::Vip => 1_000,
            Tier::Ambassadeur => 2_000,
            Tier::Moderateur => 3_500,
            Tier::Admin => 0,
        }
    }
}

/// Un objet : sa famille et son numéro, qui ne changent jamais.
pub type Item = (u8, u8);

/// Prix d'un niveau. `None` : niveau inconnu.
pub fn price(level: u8) -> Option<u32> {
    [0, 100, 250, 600, 1_200, 3_000]
        .get(level as usize)
        .copied()
}

/// Remise d'un pack, en centièmes.
pub const PACK_DISCOUNT: u32 = 30;

/// Prix d'un pack : ses objets qu'on n'a pas encore, avec la remise, à la
/// dizaine la plus proche.
pub fn pack_price(missing: u32) -> u32 {
    (missing * (100 - PACK_DISCOUNT) + 500) / 1_000 * 10
}

/// Niveau de chaque objet, et objets de chaque pack.
#[derive(Debug, Clone, Default)]
pub struct Catalogue(BTreeMap<Item, u8>, Vec<Vec<Item>>);

impl Catalogue {
    pub fn new(items: impl IntoIterator<Item = (Item, u8)>) -> Self {
        Self(items.into_iter().collect(), Vec::new())
    }

    /// Avec ces packs, numérotés à partir de 1. Un numéro ne change jamais.
    pub fn with_packs(self, packs: Vec<Vec<Item>>) -> Self {
        Self(self.0, packs)
    }

    pub fn pack(&self, n: u8) -> Option<&[Item]> {
        let at = usize::from(n).checked_sub(1)?;
        self.1.get(at).map(Vec::as_slice)
    }

    /// Celui de l'application : les tenues (`assets/accessoires.json`), les voix
    /// et les animations de poke.
    pub fn builtin() -> Self {
        use zogmate_proto::skin::{SLOTS, count, level, pack_items, packs};
        use zogmate_proto::{pokes, voices};
        let items = (0..SLOTS.len()).flat_map(|slot| (1..=count(slot)).map(move |n| (slot, n)));
        let items = items.filter_map(|(slot, n)| Some(((slot as u8, n), level(slot, n)?)));
        let voices = (1..)
            .zip(voices::SOLD)
            .map(|(n, v)| ((voices::FAMILY, n), v.2));
        let pokes = pokes::sold().map(|(n, s)| ((pokes::FAMILY, n), s.1));
        let pack = |(_, skin): &(String, Vec<u8>)| {
            pack_items(skin).map(|(slot, n)| (slot as u8, n)).collect()
        };
        Self::new(items.chain(voices).chain(pokes)).with_packs(packs().iter().map(pack).collect())
    }

    pub fn price(&self, item: Item) -> Option<u32> {
        self.0.get(&item).and_then(|l| price(*l))
    }

    pub fn prices(&self) -> Vec<(Item, u32)> {
        let items = self.0.iter();
        items.filter_map(|(i, l)| Some((*i, price(*l)?))).collect()
    }
}

/// Semaine (du lundi au dimanche) d'un jour compté depuis 1970.
pub fn week_of(day: u64) -> u64 {
    (day + 3) / 7
}

/// Mois civil d'un jour compté depuis 1970, sous la forme `année * 12 + mois`.
pub fn month_of(day: u64) -> u64 {
    // Algorithme « civil_from_days » : l'année y commence en mars.
    let z = day + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let from_march = (5 * doy + 2) / 153;
    (yoe + era * 400) * 12 + from_march + 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weeks_start_on_monday() {
        // 1970-01-01 était un jeudi, le lundi suivant est le jour 4.
        assert_eq!(week_of(0), week_of(3));
        assert_ne!(week_of(3), week_of(4));
        assert_eq!(week_of(4), week_of(10));
    }

    #[test]
    fn every_quest_comes_back_within_eight_days() {
        for start in [0, 20_458] {
            let seen: Vec<Quest> = (start..start + 8).flat_map(quests).collect();
            for quest in QUESTS {
                let times = seen.iter().filter(|q| **q == quest).count();
                assert_eq!(times, QUESTS_DAILY, "{quest:?}");
            }
            assert!(
                (start..start + 8).all(|d| !quests(d).iter().any(|q| quests(d + 1).contains(q)))
            );
        }
        // Un défi inventé plus tard n'empêche pas de lire les autres.
        let later: Vec<Quest> = serde_json::from_str(r#"["poke","dance"]"#).unwrap();
        assert_eq!(later, [Quest::Poke, Quest::Unknown]);
    }

    #[test]
    fn months_follow_the_calendar() {
        assert_eq!(month_of(0), 1970 * 12);
        assert_eq!(month_of(30), 1970 * 12);
        assert_eq!(month_of(31), 1970 * 12 + 1);
        // 29 février et 1er mars 2024.
        assert_eq!(month_of(19_782), 2024 * 12 + 1);
        assert_eq!(month_of(19_783), 2024 * 12 + 2);
        // 31 décembre 2026 et 1er janvier 2027.
        assert_eq!(month_of(20_818), 2026 * 12 + 11);
        assert_eq!(month_of(20_819), 2027 * 12);
    }

    #[test]
    fn every_item_has_a_price() {
        let catalogue = Catalogue::builtin();
        assert!(catalogue.0.len() > 50);
        assert!(catalogue.0.keys().all(|i| catalogue.price(*i).is_some()));
        // Une voix vendue n'est pas gratuite.
        for n in 1..=zogmate_proto::voices::SOLD.len() as u8 {
            let price = catalogue.price((zogmate_proto::voices::FAMILY, n));
            assert!(price > Some(0));
        }
        // Une animation gratuite n'est pas en vente.
        use zogmate_proto::pokes;
        for (n, s) in (0..).zip(pokes::STYLES) {
            let price = catalogue.price((pokes::FAMILY, n));
            assert_eq!(price.is_some_and(|p| p > 0), s.1 > 0, "{}", s.0);
        }
    }
}

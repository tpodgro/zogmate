//! Tout ce qui se règle : combien rapporte une action, combien coûte un objet.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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
/// Longueur d'un code de parrainage.
pub const SPONSOR_CODE: usize = 8;
/// Délai pour donner le code de son parrain après son arrivée.
pub const SPONSOR_DELAY: u64 = 7 * DAY;
/// Parrainages récompensés par mois, pour le parrain.
pub const SPONSOR_PER_MONTH: usize = 5;

/// Codes créateur : un objet tout de suite, puis ces Sparks à chacun quand le
/// nouveau a parlé `CREATOR_DAYS` jours, pas forcément avec le créateur.
pub const CREATOR: u32 = 150;
pub const WELCOMED: u32 = 150;
pub const CREATOR_DAYS: u16 = 3;
/// Nouveaux récompensés par mois pour un créateur, au départ et au plus.
pub const CREATOR_PER_MONTH: u32 = 100;
pub const CREATOR_MOST: u32 = 10_000;
/// Longueur du nom d'un code.
pub const CREATOR_CODE: std::ops::RangeInclusive<usize> = 3..=16;

/// Dons entre personnes. Chacun choisit dans l'application ce qu'il peut envoyer
/// en un jour ; `SEND_DAILY` vaut tant qu'il n'a rien choisi. Contre quelqu'un qui
/// ouvre des comptes à la chaîne pour réunir leurs gains sur un seul, il reste
/// l'attente à l'arrivée, et ce que le panneau peut abaisser : ce qu'on reçoit en
/// un jour, ou l'envoi d'un seul compte.
pub const SEND_DAILY: u32 = 500;
/// La plus grande limite possible : autant dire aucune.
pub const DAILY_MOST: u32 = 100_000;

/// Les limites de dons de tout le monde, par jour : l'envoi de qui n'a rien
/// choisi, et ce que chacun peut recevoir.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendLimits {
    pub send: u32,
    pub receive: u32,
}

impl Default for SendLimits {
    fn default() -> Self {
        Self {
            send: SEND_DAILY,
            receive: DAILY_MOST,
        }
    }
}

pub const SEND_DELAY: u64 = 7 * DAY;
/// Les comptes ouverts avant le 27 décembre 2026 à 20 h (UTC) donnent sans
/// attendre. Les Sparks venaient d'arriver : le registre ne sait pas depuis quand
/// ces personnes ont Zogmate. Une date passée : personne ne peut plus en profiter
/// en ouvrant des comptes.
pub const SEND_AT_ONCE_BEFORE: u64 = 1_798_401_600;

/// Les comptes ouverts jusqu'au 31 décembre 2026 à 13 h 54 min 51 s, heure de Paris,
/// ont le badge des premiers. Une date passée : personne ne peut plus l'avoir.
pub const ALPHA_UNTIL: u64 = 1_798_721_691;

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
pub const FEEDBACK_DAILY: usize = 20;
pub const FEEDBACK_MIN: usize = 10;
pub const FEEDBACK_MAX: usize = 1_500;
/// Poids d'une capture jointe, en octets. Une fois signée et envoyée, elle doit
/// tenir dans le mégaoctet que nginx accepte par défaut.
pub const PICTURE_MAX: usize = 500_000;
/// Captures gardées, tous feedbacks confondus : les plus anciennes s'effacent.
pub const PICTURES_KEPT: usize = 200;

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

/// Une saison dure treize semaines, du lundi au dimanche (UTC). La première
/// commence le lundi 28 décembre 2026 ; les quatre thèmes se suivent ensuite sans
/// interruption, une fois par an ou presque.
pub const SEASON_WEEKS: u64 = 13;
pub const SEASON_FIRST_WEEK: u64 = 2_974;

/// Étoiles d'un défi du jour, puis d'un défi de la semaine.
pub const STARS_DAILY: u32 = 1;
pub const STARS_WEEKLY: u32 = 5;
/// Défis tirés chaque semaine, les mêmes pour tout le monde.
pub const WEEKLIES: usize = 4;
/// Étoiles entre deux paliers. Une saison en offre bien plus que la récompense
/// finale n'en demande : on peut arriver en cours de route.
pub const TIER_STARS: u32 = 15;
/// Après le dernier palier, chaque `TIER_STARS` étoiles de plus : la saison ne
/// s'arrête pas pour qui l'a finie.
pub const BEYOND: u32 = 30;
/// Ce que vaut un objet exclusif qu'on a déjà, gagné un an plus tôt. Les autres
/// valent la moitié de leur prix.
pub const SPARE: u32 = 300;

/// Un défi de la semaine. Le registre le déduit de ce qu'il compte déjà chaque
/// jour : l'application n'a rien de plus à lui envoyer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekly {
    /// Du vocal, plusieurs jours.
    Days,
    /// Un écran regardé, plusieurs jours.
    Shares,
    /// Des défis du jour.
    Challenges,
    /// Du vocal à cinq ou plus.
    Crowd,
    /// Des demi-heures de vocal.
    Blocks,
    /// Une partie, plusieurs jours.
    Games,
    /// Du vocal le samedi et le dimanche.
    Weekend,
    /// Tous les défis d'un même jour.
    Perfect,
    /// Venu d'un registre plus récent que l'application.
    #[serde(other)]
    Unknown,
}

const WEEKLY: [Weekly; 8] = [
    Weekly::Days,
    Weekly::Shares,
    Weekly::Challenges,
    Weekly::Crowd,
    Weekly::Blocks,
    Weekly::Games,
    Weekly::Weekend,
    Weekly::Perfect,
];

impl Weekly {
    pub fn goal(self) -> u32 {
        match self {
            Weekly::Days => 3,
            Weekly::Challenges => 6,
            Weekly::Blocks => 8,
            Weekly::Shares | Weekly::Games | Weekly::Weekend => 2,
            Weekly::Crowd | Weekly::Perfect => 1,
            Weekly::Unknown => u32::MAX,
        }
    }
}

/// Les défis de cette semaine (voir `week_of`).
pub fn weeklies(week: u64) -> [Weekly; WEEKLIES] {
    let first = week as usize % WEEKLY.len() * WEEKLIES;
    std::array::from_fn(|n| WEEKLY[(first + n) % WEEKLY.len()])
}

/// Ce que donne un palier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prize {
    Sparks(u32),
    Item(Item),
}

const YEAR: usize = 4;
pub const TIERS: usize = 12;

/// Les objets de chaque saison, dans l'ordre des paliers : hiver, printemps, été,
/// automne. Le quatrième et le dernier ne se gagnent qu'ici.
const PRIZES: [[Item; 5]; YEAR] = {
    use zogmate_proto::pokes;
    use zogmate_proto::skin::{GLASSES, HEAD, MATTER, TOOL, TRIM};
    const HAT: u8 = HEAD as u8;
    const SKIN: u8 = MATTER as u8;
    const EYEWEAR: u8 = GLASSES as u8;
    const NECK: u8 = TRIM as u8;
    const HAND: u8 = TOOL as u8;
    [
        // Écharpe, Ski, Givrée, Chapka, poke Fusée ; puis Boule à neige.
        [
            (NECK, 4),
            (EYEWEAR, 9),
            (SKIN, 2),
            (HAT, 37),
            (pokes::FAMILY, 6),
        ],
        // Fleurs, Sakura, Marguerites, Nid, Monarque ; puis Coquelicots.
        [(HAT, 13), (SKIN, 16), (EYEWEAR, 23), (HAT, 38), (NECK, 12)],
        // Glace, Bouée, Natation, Ananas, Arc-en-ciel ; puis Lagon.
        [(HAND, 21), (NECK, 24), (EYEWEAR, 19), (HAT, 39), (SKIN, 18)],
        // Parapluie, Champignon, Lanterne, Citrouille, Ailes de chauve-souris ; puis Érable.
        [(HAND, 17), (HAT, 32), (HAND, 22), (HAT, 40), (NECK, 27)],
    ]
};
/// La matière du dernier palier.
const LAST: [u8; YEAR] = [23, 24, 25, 26];

/// La saison de ce jour, compté depuis 1970. Rien avant la première.
pub fn season(day: u64) -> Option<u32> {
    let weeks = week_of(day).checked_sub(SEASON_FIRST_WEEK)?;
    Some((weeks / SEASON_WEEKS) as u32)
}

/// Le jour où la saison suivante commence.
pub fn season_end(season: u32) -> u64 {
    (SEASON_FIRST_WEEK + (u64::from(season) + 1) * SEASON_WEEKS) * 7 - 3
}

/// Les paliers d'une saison, du premier au dernier.
pub fn prizes(season: u32) -> [Prize; TIERS] {
    let theme = season as usize % YEAR;
    let [a, b, c, d, e] = PRIZES[theme].map(Prize::Item);
    let sparks = Prize::Sparks;
    let last = Prize::Item((zogmate_proto::skin::MATTER as u8, LAST[theme]));
    [
        sparks(20),
        a,
        sparks(30),
        b,
        sparks(40),
        c,
        sparks(50),
        d,
        sparks(60),
        e,
        sparks(100),
        last,
    ]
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

/// Le niveau le plus haut.
const MYTHIC: u8 = 5;

/// Remise d'un pack, en centièmes.
pub const PACK_DISCOUNT: u32 = 30;

/// Prix d'un pack : ses objets qu'on n'a pas encore, avec la remise, à la
/// dizaine la plus proche.
pub fn pack_price(missing: u32) -> u32 {
    (missing * (100 - PACK_DISCOUNT) + 500) / 1_000 * 10
}

/// Remise de la vitrine du jour, en centièmes.
pub const SHOP_DISCOUNT: u32 = 30;
/// Ce que la vitrine prend chaque jour dans chaque rayon : peu commun, rare,
/// épique, puis légendaire et mythique ensemble.
const SHOP: [usize; 4] = [2, 2, 1, 1];
/// Un achat jamais porté se rend pendant quatorze jours. Porté, il ne se rend que
/// dans l'heure qui suit l'achat : sinon, la boutique prêterait ses objets.
pub const RETURN_DELAY: u64 = 14 * DAY;
pub const RETURN_WORN: u64 = 3_600;
/// Achats rendus au plus par mois. Un pack compte pour un.
pub const RETURNS_MONTHLY: u32 = 3;

/// Objets qu'une liste d'envies peut contenir.
pub const WISHES: usize = 6;

/// Prix d'un objet de la vitrine, à la dizaine la plus proche.
pub fn shop_price(full: u32) -> u32 {
    (full * (100 - SHOP_DISCOUNT) + 500) / 1_000 * 10
}

/// Niveau de chaque objet, objets de chaque pack, et rayons de la vitrine.
#[derive(Debug, Clone, Default)]
pub struct Catalogue(BTreeMap<Item, u8>, Vec<Vec<Item>>, [Vec<Item>; SHOP.len()]);

impl Catalogue {
    pub fn new(items: impl IntoIterator<Item = (Item, u8)>) -> Self {
        Self(items.into_iter().collect(), Vec::new(), Default::default())
    }

    /// Avec ces packs, numérotés à partir de 1. Un numéro ne change jamais.
    pub fn with_packs(self, packs: Vec<Vec<Item>>) -> Self {
        Self(self.0, packs, self.2)
    }

    /// Avec une vitrine, qui choisit parmi ces objets. Les gratuits n'y vont pas.
    pub fn with_shop(mut self, items: impl IntoIterator<Item = Item>) -> Self {
        for item in items {
            let level = self.0.get(&item).copied().unwrap_or(0);
            if let Some(shelf) = usize::from(level).checked_sub(1) {
                self.2[shelf.min(SHOP.len() - 1)].push(item);
            }
        }
        self
    }

    /// La vitrine de ce jour, compté depuis 1970 : la même pour tout le monde. Un
    /// rayon montre tous ses objets, ou presque, avant de recommencer dans un autre
    /// ordre.
    pub fn shop(&self, day: u64) -> Vec<Item> {
        let mut shown = Vec::new();
        for (shelf, take) in self.2.iter().zip(SHOP) {
            let days = (shelf.len() / take).max(1) as u64;
            let (turn, at) = (day / days, (day % days) as usize);
            let mut order = shelf.clone();
            order.sort_by_cached_key(|(family, n)| {
                Sha256::digest(format!("zogmate-vitrine:{turn}:{family}:{n}")).to_vec()
            });
            shown.extend(order.into_iter().skip(at * take).take(take));
        }
        shown
    }

    pub fn pack(&self, n: u8) -> Option<&[Item]> {
        let at = usize::from(n).checked_sub(1)?;
        self.1.get(at).map(Vec::as_slice)
    }

    /// Celui de l'application : les tenues (`assets/accessoires.json`), les voix
    /// et les animations de poke.
    pub fn builtin() -> Self {
        use zogmate_proto::skin::{SLOTS, count, level, offered, pack_items, packs, seasonal};
        use zogmate_proto::{pokes, voices};
        let items = (0..SLOTS.len()).flat_map(|slot| (1..=count(slot)).map(move |n| (slot, n)));
        // Un objet de saison se gagne, il n'a pas de prix.
        let items = items.filter(|(slot, n)| !seasonal(*slot, *n));
        let items = items.filter_map(|(slot, n)| Some(((slot as u8, n), level(slot, n)?)));
        let voices = (1..)
            .zip(voices::SOLD)
            .map(|(n, v)| ((voices::FAMILY, n), v.2));
        let pokes = pokes::sold().map(|(n, s)| ((pokes::FAMILY, n), s.1));
        let pack = |(_, skin): &(String, Vec<u8>)| {
            pack_items(skin).map(|(slot, n)| (slot as u8, n)).collect()
        };
        // La vitrine habille ma flamme : ni les voix, ni les animations.
        let shown = (0..SLOTS.len()).flat_map(|slot| (1..=count(slot)).map(move |n| (slot, n)));
        let shown = shown.filter(|(slot, n)| offered(*slot, *n) && !seasonal(*slot, *n));
        Self::new(items.chain(voices).chain(pokes))
            .with_packs(packs().iter().map(pack).collect())
            .with_shop(shown.map(|(slot, n)| (slot as u8, n)))
    }

    pub fn price(&self, item: Item) -> Option<u32> {
        self.0.get(&item).and_then(|l| price(*l))
    }

    /// Du niveau le plus cher.
    pub fn mythic(&self, item: Item) -> bool {
        self.0.get(&item) == Some(&MYTHIC)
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
    fn seasons_follow_each_other() {
        // Lundi 28 décembre 2026, puis lundi 29 mars.
        assert_eq!((season(20_814), season(20_815)), (None, Some(0)));
        assert_eq!(season_end(0), 20_906);
        assert_eq!((season(20_905), season(20_906)), (Some(0), Some(1)));
        // Chaque défi revient une semaine sur deux.
        let two: std::collections::BTreeSet<_> = (7..9).flat_map(weeklies).collect();
        assert_eq!(two.len(), WEEKLY.len());
        let later: Weekly = serde_json::from_str("\"dance\"").unwrap();
        assert_eq!(later, Weekly::Unknown);
    }

    /// Le dessin, le registre et l'atelier parlent des mêmes objets.
    #[test]
    fn a_season_gives_real_items_and_two_are_only_there() {
        use zogmate_proto::skin::{SLOTS, count, seasonal};
        let catalogue = Catalogue::builtin();
        let mut only = std::collections::BTreeSet::new();
        for n in 0..YEAR as u32 {
            let mut here = 0;
            for prize in prizes(n) {
                let Prize::Item(item) = prize else { continue };
                if seasonal(item.0.into(), item.1) {
                    assert_eq!(catalogue.price(item), None);
                    here += u32::from(only.insert(item));
                } else {
                    assert!(catalogue.price(item) > Some(0), "{item:?}");
                }
            }
            assert_eq!(here, 2);
        }
        let drawn = (0..SLOTS.len()).flat_map(|s| (1..=count(s)).map(move |n| (s, n)));
        assert_eq!(drawn.filter(|(s, n)| seasonal(*s, *n)).count(), only.len());
        // En venant à moitié, on va au bout.
        let week = 7 * QUESTS_DAILY as u32 * STARS_DAILY + WEEKLIES as u32 * STARS_WEEKLY;
        assert!(week * SEASON_WEEKS as u32 / 2 > TIERS as u32 * TIER_STARS);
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

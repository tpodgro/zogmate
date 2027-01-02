//! Le barème, les plafonds, les codes et les tentatives de triche.

use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use zogmate_registre::creators::{Door, Origin};
use zogmate_registre::feedback::pack;
use zogmate_registre::http::{Answer, Service};
use zogmate_registre::ledger::{Gain, Ledger, Refusal, Reward, State};
use zogmate_registre::medals::{Game, WINS};
use zogmate_registre::moves::What;
use zogmate_registre::pots::Fate;
use zogmate_registre::rescue;
use zogmate_registre::rules::{
    self, Catalogue, DAY, FEEDBACK_DAILY, FEEDBACK_MAX, First, PICTURE_MAX, PICTURES_KEPT, Prize,
    Quest, SEND_AT_ONCE_BEFORE, SendLimits, Status, Tier, Topic, Weekly,
};
use zogmate_registre::signed::{Action, Request, Seal};

/// Un lundi à minuit (UTC).
const MONDAY: u64 = 20_458 * DAY;
const HOME: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let name = format!("zogmate-registre-{}", zogmate_registre::random_code(12));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
    fn journal(&self) -> PathBuf {
        self.0.join("journal.jsonl")
    }
    fn ledger(&self) -> Ledger {
        let items = [((1, 1), 0), ((1, 2), 1), ((2, 1), 2), ((3, 1), 4)];
        // Un pack à portée d'un code Alpha, un trop cher, un gratuit.
        let packs = vec![
            vec![(1, 1), (1, 2), (2, 1)],
            vec![(1, 2), (3, 1)],
            vec![(1, 1)],
        ];
        let catalogue = Catalogue::new(items).with_packs(packs);
        Ledger::open(&self.journal(), catalogue).unwrap()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn room(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn open(l: &mut Ledger, id: &str, now: u64) -> State {
    l.act(id, Action::Open, now).unwrap()
}

fn balance(l: &mut Ledger, id: &str) -> u32 {
    l.act(id, Action::Open, MONDAY).unwrap().balance
}

fn beat(n: u8, shared: bool, game: bool, people: u8) -> Action {
    Action::Beat {
        room: room(n),
        shared,
        game,
        people,
    }
}

/// Parle `minutes` minutes, une nouvelle par minute.
fn talk(l: &mut Ledger, ids: &[(&str, u8)], from: u64, minutes: u64, shared: bool) {
    for m in 0..=minutes {
        for (id, r) in ids {
            l.act(id, beat(*r, shared, false, 1), from + m * 60)
                .unwrap();
        }
    }
}

#[test]
fn an_evening_pays_thirty_and_a_day_of_voice_forty() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    talk(&mut l, &[("a", 1)], MONDAY, 9, false);
    assert_eq!(balance(&mut l, "a"), 0);
    talk(&mut l, &[("a", 1)], MONDAY + 600, 110, false);
    let state = open(&mut l, "a", MONDAY);
    assert_eq!((state.balance, state.today, state.week), (30, 30, 1));
    // Toute la journée, avec un partage : le plafond tient.
    talk(&mut l, &[("a", 1)], MONDAY + 3 * 3600, 20 * 60, true);
    assert_eq!(balance(&mut l, "a"), 40);
}

#[test]
fn flooding_the_registry_does_not_speed_up_time() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for i in 0..5_000 {
        l.act("a", beat(1, true, true, 5), MONDAY + i / 100)
            .unwrap();
    }
    assert_eq!(balance(&mut l, "a"), 0);
    // Deux nouvelles très espacées ne valent pas le temps qui les sépare.
    for h in 1..20 {
        l.act("a", beat(1, false, true, 5), MONDAY + h * 3600)
            .unwrap();
    }
    assert_eq!(balance(&mut l, "a"), 0);
}

#[test]
fn four_days_in_a_week_pay_once() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for d in 0..7 {
        talk(&mut l, &[("a", 1)], MONDAY + d * DAY, 10, false);
        let expected = 10 * (d as u32 + 1) + if d >= 3 { 30 } else { 0 };
        assert_eq!(balance(&mut l, "a"), expected, "jour {d}");
    }
    // Trois jours la semaine suivante : pas de prime.
    for d in 7..10 {
        talk(&mut l, &[("a", 1)], MONDAY + d * DAY, 10, false);
    }
    // Avec le palier des dix jours de vocal.
    assert_eq!(balance(&mut l, "a"), 130 + 50);
}

#[test]
fn a_game_and_a_crowd_pay_once_a_day() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for m in 0..=9 {
        l.act("a", beat(1, false, true, 5), MONDAY + m * 60)
            .unwrap();
    }
    assert_eq!(balance(&mut l, "a"), 0);
    // La partie s'arrête, puis quelqu'un part : le temps ne compte plus.
    l.act("a", beat(1, false, false, 5), MONDAY + 600).unwrap();
    assert_eq!(balance(&mut l, "a"), 10 + 10);
    l.act("a", beat(1, false, true, 4), MONDAY + 660).unwrap();
    assert_eq!(balance(&mut l, "a"), 20);
    let state = l.act("a", beat(1, false, true, 4), MONDAY + 720).unwrap();
    assert_eq!(state.gains, vec![(Gain::Game, 10)]);
    for m in 13..=1_200 {
        l.act("a", beat(1, true, true, 5), MONDAY + m * 60).unwrap();
    }
    let state = open(&mut l, "a", MONDAY);
    assert_eq!((state.balance, state.today), (60, 60));
    // Rien n'est perdu, ni versé deux fois, après un redémarrage.
    drop(l);
    let mut l = dir.ledger();
    talk_playing(&mut l, MONDAY + 73_000);
    assert_eq!(balance(&mut l, "a"), 60);
    talk_playing(&mut l, MONDAY + DAY);
    assert_eq!(balance(&mut l, "a"), 60 + 30);
}

fn talk_playing(l: &mut Ledger, from: u64) {
    for m in 0..=12 {
        l.act("a", beat(1, false, true, 5), from + m * 60).unwrap();
    }
}

#[test]
fn voice_days_reach_milestones_once() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    // Un jour sur sept : pas de prime de la semaine, et rien ne presse.
    for d in 0..30 {
        talk(&mut l, &[("a", 1)], MONDAY + d * 7 * DAY, 10, false);
        let n = d as u32 + 1;
        let bonus = if n >= 30 {
            200
        } else {
            50 * u32::from(n >= 10)
        };
        assert_eq!(balance(&mut l, "a"), 10 * n + bonus, "jour {n}");
    }
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(open(&mut l, "a", MONDAY).days, Some(30));
    talk(&mut l, &[("a", 1)], MONDAY + 300 * DAY, 10, false);
    assert_eq!(balance(&mut l, "a"), 310 + 200);
}

#[test]
fn quests_of_the_day_pay_once_and_change_tomorrow() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let today = rules::quests(MONDAY / DAY);
    let tomorrow = rules::quests(MONDAY / DAY + 1);
    for _ in 0..2 {
        for quest in today.into_iter().chain(tomorrow).chain([Quest::Unknown]) {
            l.act("a", Action::Quest(quest), MONDAY).unwrap();
        }
    }
    let state = open(&mut l, "a", MONDAY);
    assert_eq!((state.balance, state.today), (15, 15));
    assert_eq!(state.daily.unwrap().quests, today.map(|q| (q, true)));
    drop(l);
    let mut l = dir.ledger();
    l.act("a", Action::Quest(today[0]), MONDAY).unwrap();
    assert_eq!(balance(&mut l, "a"), 15);
    let next = open(&mut l, "a", MONDAY + DAY).daily.unwrap();
    assert_eq!(next.quests, tomorrow.map(|q| (q, false)));
    let state = l.act("a", Action::Quest(tomorrow[1]), MONDAY + DAY);
    assert_eq!(state.unwrap().gains, vec![(Gain::Quest(tomorrow[1]), 5)]);
}

#[test]
fn the_day_shows_what_is_paid_and_what_is_left() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    talk(&mut l, &[("a", 1)], MONDAY, 6, true);
    let day = open(&mut l, "a", MONDAY + 400).daily.unwrap();
    assert_eq!((day.voice, day.share), ((false, 360), (false, 360)));
    talk(&mut l, &[("a", 1)], MONDAY + 420, 30, true);
    let day = open(&mut l, "a", MONDAY + 3_000).daily.unwrap();
    assert!(day.voice.0 && day.share.0 && !day.game.0 && !day.crowd.0);
    assert_eq!((day.blocks, day.week), (1, false));
    // Le lendemain, tout recommence.
    let day = open(&mut l, "a", MONDAY + DAY).daily.unwrap();
    assert_eq!((day.voice, day.blocks), ((false, 0), 0));
}

#[test]
fn an_older_app_only_reads_what_it_knows() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for first in [First::Flame, First::Win] {
        l.act("a", Action::First(first), MONDAY).unwrap();
    }
    let state = open(&mut l, "a", MONDAY);
    assert_eq!(state.firsts, vec![First::Flame]);
    assert!(state.did(First::Win) && !state.did(First::Clip));
    // La 0.29 n'annonce ni partie, ni nombre : ses nouvelles se lisent encore.
    let old = format!(r#"{{"beat":{{"room":"{}","shared":false}}}}"#, room(1));
    let old: Action = serde_json::from_str(&old).unwrap();
    assert_eq!(old, beat(1, false, false, 0));
    for d in 0..10 {
        let start = MONDAY + d * 7 * DAY;
        for m in 0..10 {
            l.act("a", old.clone(), start + m * 60).unwrap();
        }
        // Le palier est versé, sans le nommer.
        let state = l.act("a", old.clone(), start + 600).unwrap();
        assert_eq!(state.gains, vec![(Gain::Voice, 10)]);
    }
    assert_eq!(balance(&mut l, "a"), 20 + 30 + 100 + 50);
}

/// Le premier lundi de la première saison.
const SEASON: u64 = 20_815 * DAY;

/// Réussit les trois défis de ce jour.
fn challenges(l: &mut Ledger, id: &str, now: u64) -> State {
    let quests = rules::quests(now / DAY);
    let mut last = None;
    for quest in quests {
        last = Some(l.act(id, Action::Quest(quest), now).unwrap());
    }
    last.unwrap()
}

#[test]
fn a_season_starts_on_its_day() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", SEASON - DAY);
    assert_eq!(challenges(&mut l, "a", SEASON - 1).season, None);
    // Ce qui est gagné la veille ne compte pas.
    let season = open(&mut l, "a", SEASON).season.unwrap();
    assert_eq!((season.n, season.stars), (0, 0));
    assert_eq!((season.weekly.len(), season.rewards.len()), (4, 12));
    let season = challenges(&mut l, "a", SEASON).season.unwrap();
    // Trois défis du jour, et peut-être celui de la journée parfaite.
    let perfect = rules::weeklies(rules::SEASON_FIRST_WEEK).contains(&Weekly::Perfect);
    assert_eq!(season.stars, 3 + if perfect { 5 } else { 0 });
    // Le même défi, deux fois : une seule étoile.
    assert_eq!(challenges(&mut l, "a", SEASON).season.unwrap(), season);
}

#[test]
fn weekly_quests_pay_once_and_come_back() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", SEASON);
    let paid = |s: &State, q: Weekly| {
        let season = s.season.as_ref().unwrap();
        season.weekly.iter().find(|w| w.0 == q).copied()
    };
    // Une semaine avec le défi « trois jours », l'une des deux premières.
    let start = (0..2).map(|w| SEASON + w * 7 * DAY);
    let start = start
        .into_iter()
        .find(|t| rules::weeklies(rules::week_of(t / DAY)).contains(&Weekly::Days))
        .unwrap();
    for d in 0..3 {
        talk(&mut l, &[("a", 1)], start + d * DAY, 10, false);
        let state = open(&mut l, "a", start + d * DAY + 700);
        let n = d as u32 + 1;
        assert_eq!(
            paid(&state, Weekly::Days),
            Some((Weekly::Days, n, 3, n == 3))
        );
        let stars = if n == 3 { rules::STARS_WEEKLY } else { 0 };
        assert_eq!(state.season.unwrap().stars, stars);
    }
    // Le lendemain, rien de plus ; deux semaines après, il recommence.
    talk(&mut l, &[("a", 1)], start + 3 * DAY, 10, false);
    let state = open(&mut l, "a", start + 3 * DAY + 700);
    assert_eq!(state.season.unwrap().stars, rules::STARS_WEEKLY);
    let state = open(&mut l, "a", start + 14 * DAY);
    assert_eq!(
        paid(&state, Weekly::Days),
        Some((Weekly::Days, 0, 3, false))
    );
}

#[test]
fn tiers_give_sparks_and_items_once() {
    let dir = Dir::new();
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    open(&mut l, "a", SEASON);
    let Prize::Item(first) = rules::prizes(0)[1] else {
        panic!("le deuxième palier est un objet")
    };
    let Prize::Item(second) = rules::prizes(0)[3] else {
        panic!("le quatrième palier est un objet")
    };
    // Le deuxième objet est déjà à moi : il devient la moitié de son prix.
    l.give("a", second, SEASON).unwrap();
    let mut state = open(&mut l, "a", SEASON);
    let planned = state.season.as_ref().unwrap().rewards[3].clone();
    assert_eq!((planned.item, planned.got), (None, false));
    for d in 0..40 {
        state = challenges(&mut l, "a", SEASON + d * DAY);
    }
    let season = state.season.clone().unwrap();
    let tiers = (season.stars / rules::TIER_STARS).min(12) as usize;
    assert!((4..12).contains(&tiers), "{tiers}");
    for (n, reward) in season.rewards.iter().enumerate() {
        assert_eq!(reward.got, n < tiers);
    }
    assert_eq!(season.rewards[1].item, Some(first));
    assert_eq!(
        season.rewards[3],
        Reward {
            got: true,
            ..planned.clone()
        }
    );
    assert!(l.unlocked("a").items.contains(&first));
    let won: u32 = season.rewards[..tiers].iter().map(|r| r.amount).sum();
    assert_eq!(state.balance, 40 * 3 * rules::QUEST + won);
    // Tout se retrouve après un redémarrage, sans rien verser deux fois.
    drop(l);
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    let again = open(&mut l, "a", SEASON + 39 * DAY);
    assert_eq!((again.balance, again.season), (state.balance, state.season));
    // La saison suivante repart de zéro, et les objets restent.
    let next = open(&mut l, "a", rules::season_end(0) * DAY);
    let season = next.season.unwrap();
    assert_eq!((season.n, season.stars), (1, 0));
    assert!(season.rewards.iter().all(|r| !r.got));
    assert!(l.unlocked("a").items.contains(&first));
    // Effacer le compte efface aussi sa saison.
    l.act("a", Action::Erase, SEASON).unwrap();
    drop(l);
    assert!(
        !std::fs::read_to_string(dir.journal())
            .unwrap()
            .contains("\"a\"")
    );
}

#[test]
fn a_seasonal_item_is_not_for_sale() {
    let dir = Dir::new();
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    open(&mut l, "a", SEASON);
    l.adjust("a", 50_000, "", SEASON).unwrap();
    let Prize::Item(last) = rules::prizes(0)[11] else {
        panic!("le dernier palier est un objet")
    };
    let refused = l.act("a", Action::Buy(last), SEASON);
    assert_eq!(refused, Err(Refusal::UnknownItem));
}

#[test]
fn one_time_gains_are_paid_once() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for _ in 0..3 {
        l.act("a", Action::First(First::Host), MONDAY).unwrap();
    }
    assert_eq!(balance(&mut l, "a"), 50);
}

#[test]
fn sponsoring_needs_three_days_in_the_same_room() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let code = open(&mut l, "parrain", MONDAY).sponsor_code;
    open(&mut l, "filleul", MONDAY + 60);
    let s = l
        .act("filleul", Action::Sponsor(code.to_lowercase()), MONDAY + 60)
        .unwrap();
    assert!(s.sponsored);
    // Chacun dans son salon : ça ne compte pas.
    talk(
        &mut l,
        &[("parrain", 1), ("filleul", 2)],
        MONDAY + 600,
        30,
        false,
    );
    let state = open(&mut l, "filleul", MONDAY);
    assert_eq!(state.together, 0);
    for d in 1..=3 {
        let before = open(&mut l, "filleul", MONDAY);
        assert_eq!(before.together, d - 1);
        let both = [("parrain", 1), ("filleul", 1)];
        talk(&mut l, &both, MONDAY + d as u64 * DAY, 12, false);
    }
    // Mardi à jeudi avec le lundi : quatre jours, donc aussi la prime.
    assert_eq!(balance(&mut l, "filleul"), 100 + 45 + 30);
    assert_eq!(balance(&mut l, "parrain"), 150 + 45 + 30);
    // Les jours suivants ne paient plus de parrainage.
    let both = [("parrain", 1), ("filleul", 1)];
    talk(&mut l, &both, MONDAY + 4 * DAY, 12, false);
    assert_eq!(balance(&mut l, "parrain"), 150 + 45 + 30 + 10);
}

#[test]
fn a_sponsor_is_paid_five_times_a_month() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let code = open(&mut l, "parrain", MONDAY).sponsor_code;
    let ids: Vec<String> = (0..6).map(|i| format!("f{i}")).collect();
    for id in &ids {
        open(&mut l, id, MONDAY + 1);
        l.act(id, Action::Sponsor(code.clone()), MONDAY + 1)
            .unwrap();
    }
    let mut all: Vec<_> = ids.iter().map(|i| (i.as_str(), 1)).collect();
    all.insert(0, ("parrain", 1));
    for d in 0..3 {
        talk(&mut l, &all, MONDAY + d * DAY, 11, false);
    }
    assert_eq!(balance(&mut l, "parrain"), 5 * 150 + 30);
    // Le sixième filleul reçoit quand même sa part.
    assert_eq!(balance(&mut l, "f5"), 100 + 30);
}

#[test]
fn sponsoring_refuses_oneself_loops_and_late_comers() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let a = open(&mut l, "a", MONDAY).sponsor_code;
    let b = open(&mut l, "b", MONDAY + 1).sponsor_code;
    let mut sponsor =
        |id: &str, code: &str, now| l.act(id, Action::Sponsor(code.into()), now).map(|_| ());
    assert_eq!(sponsor("a", &a, MONDAY), Err(Refusal::UnknownCode));
    assert_eq!(sponsor("a", &b, MONDAY + 2), Err(Refusal::UnknownCode));
    let late = MONDAY + 8 * DAY;
    assert_eq!(sponsor("b", &a, late), Err(Refusal::TooLateForSponsor));
    assert_eq!(sponsor("b", &a, MONDAY + 2), Ok(()));
    assert_eq!(sponsor("b", &a, MONDAY + 2), Err(Refusal::AlreadySponsored));
}

#[test]
fn buying_takes_the_price_once() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let buy = |l: &mut Ledger, item| l.act("a", Action::Buy(item), MONDAY).map(|s| s.balance);
    assert_eq!(buy(&mut l, (1, 2)), Err(Refusal::NotEnough));
    let code = l.make_code(Tier::Alpha, 1, None, "", MONDAY).unwrap();
    l.act("a", Action::Redeem(code), MONDAY).unwrap();
    assert_eq!(buy(&mut l, (1, 2)), Ok(400));
    assert_eq!(buy(&mut l, (1, 2)), Err(Refusal::AlreadyOwned));
    assert_eq!(buy(&mut l, (1, 1)), Err(Refusal::AlreadyOwned));
    assert_eq!(buy(&mut l, (3, 1)), Err(Refusal::NotEnough));
    assert_eq!(buy(&mut l, (9, 9)), Err(Refusal::UnknownItem));
    assert_eq!(l.unlocked("a").items, vec![(1, 2)]);
}

#[test]
fn a_pack_costs_less_and_comes_whole() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    for id in ["a", "b"] {
        open(&mut l, id, MONDAY);
        let code = l.make_code(Tier::Alpha, 1, None, "", MONDAY).unwrap();
        l.act(id, Action::Redeem(code), MONDAY).unwrap();
    }
    let buy = |l: &mut Ledger, id: &str, n| l.act(id, Action::Pack(n), MONDAY).map(|s| s.balance);
    // 100 + 250, moins 30 % : 245, soit 250 à la dizaine.
    assert_eq!(buy(&mut l, "a", 1), Ok(250));
    assert_eq!(l.unlocked("a").items, vec![(1, 2), (2, 1)]);
    assert_eq!(buy(&mut l, "a", 1), Err(Refusal::AlreadyOwned));
    // Trop cher : rien n'est débloqué, même ce qui serait à portée.
    assert_eq!(buy(&mut l, "b", 2), Err(Refusal::NotEnough));
    assert_eq!(l.unlocked("b").items, vec![]);
    assert_eq!(buy(&mut l, "b", 3), Err(Refusal::AlreadyOwned));
    for n in [0, 4] {
        assert_eq!(buy(&mut l, "b", n), Err(Refusal::UnknownItem));
    }
    // Ce que j'ai déjà n'est pas compté : 250, moins 30 %, 180 à la dizaine.
    l.act("b", Action::Buy((1, 2)), MONDAY).unwrap();
    assert_eq!(buy(&mut l, "b", 1), Ok(400 - 180));
    drop(l);
    let mut l = dir.ledger();
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (250, 220));
}

#[test]
fn a_given_pack_brings_what_is_missing() {
    let dir = Dir::new();
    {
        let mut l = dir.ledger();
        open(&mut l, "a", MONDAY);
        l.give("a", (1, 2), MONDAY).unwrap();
        // (1, 1) est gratuit et (1, 2) déjà là : seul (2, 1) est offert.
        let sheet = l.give_pack("a", 1, MONDAY).unwrap();
        assert_eq!((sheet.items, sheet.balance), (vec![(1, 2), (2, 1)], 0));
        for n in [1, 3] {
            assert_eq!(
                l.give_pack("a", n, MONDAY).err(),
                Some(Refusal::AlreadyOwned)
            );
        }
        for n in [0, 4] {
            assert_eq!(
                l.give_pack("a", n, MONDAY).err(),
                Some(Refusal::UnknownItem)
            );
        }
        assert_eq!(l.give_pack("b", 1, MONDAY).err(), Some(Refusal::NotOpened));
    }
    let l = dir.ledger();
    assert_eq!(l.unlocked("a").items, vec![(1, 2), (2, 1)]);
}

fn give(l: &mut Ledger, from: &str, to: &str, amount: u32, now: u64) -> Result<State, Refusal> {
    let to = to.to_string();
    l.act(from, Action::Send { to, amount }, now)
}

#[test]
fn sparks_go_from_one_person_to_another() {
    let dir = Dir::new();
    let week = MONDAY + 7 * DAY;
    {
        let mut l = dir.ledger();
        for id in ["a", "b"] {
            open(&mut l, id, MONDAY);
        }
        l.adjust("a", 300, "", MONDAY).unwrap();
        for (to, amount, refusal) in [
            ("a", 10, Refusal::BadRequest),
            ("b", 0, Refusal::BadRequest),
            ("b", 301, Refusal::NotEnough),
            ("b", u32::MAX, Refusal::NotEnough),
            ("personne", 10, Refusal::NoAccount),
            ("", 10, Refusal::NoAccount),
        ] {
            assert_eq!(give(&mut l, "a", to, amount, week), Err(refusal));
        }
        assert!(!l.is_open("personne") && !l.is_open(""));
        let state = give(&mut l, "a", "b", 120, week).unwrap();
        assert_eq!((state.balance, state.sending.unwrap().left), (180, 380));
        assert!(state.gains.is_empty() && state.received.is_empty());
        give(&mut l, "a", "b", 30, week + 5).unwrap();
        // Un don ne crée pas de Sparks.
        assert_eq!(l.overview(week).held, 300);
    }
    let mut l = dir.ledger();
    let state = open(&mut l, "b", week);
    assert_eq!(state.balance, 150);
    let got: Vec<_> = state.received.iter().map(|r| (r.n, r.amount)).collect();
    assert_eq!(got, vec![(1, 120), (2, 30)]);
    assert!(state.received.iter().all(|r| r.from == "a"));
    assert_eq!(balance(&mut l, "a"), 150);
}

fn gift(l: &mut Ledger, from: &str, to: &str, item: (u8, u8)) -> Result<State, Refusal> {
    let to = to.to_string();
    l.act(from, Action::Gift { to, item }, MONDAY + 7 * DAY)
}

#[test]
fn an_item_is_bought_for_someone_else() {
    let dir = Dir::new();
    let day = MONDAY + 7 * DAY;
    {
        let mut l = dir.ledger();
        for id in ["a", "b"] {
            open(&mut l, id, MONDAY);
        }
        l.adjust("a", 1_000, "", MONDAY).unwrap();
        // Avoir l'objet ou non ne change rien, et le mien reste à moi.
        l.act("a", Action::Buy((1, 2)), day).unwrap();
        l.changed();
        let state = gift(&mut l, "a", "b", (1, 2)).unwrap();
        assert_eq!((state.balance, state.presents), (800, vec![]));
        assert_eq!(l.changed().into_iter().collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(l.unlocked("a").items, vec![(1, 2)]);
        assert_eq!(l.unlocked("b").items, vec![(1, 2)]);
        assert_eq!(gift(&mut l, "a", "b", (2, 1)).unwrap().balance, 550);
        assert_eq!(l.unlocked("a").items, vec![(1, 2)]);
        for (to, item, refusal) in [
            ("a", (2, 1), Refusal::BadRequest),
            ("b", (1, 2), Refusal::TheyOwnIt),
            // Gratuit : tout le monde l'a.
            ("b", (1, 1), Refusal::TheyOwnIt),
            ("b", (3, 1), Refusal::NotEnough),
            ("b", (9, 9), Refusal::UnknownItem),
            ("personne", (2, 1), Refusal::NoAccount),
            ("", (2, 1), Refusal::NoAccount),
        ] {
            assert_eq!(gift(&mut l, "a", to, item), Err(refusal), "{to} {item:?}");
        }
    }
    let mut l = dir.ledger();
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (550, 0));
    let told = open(&mut l, "b", day).presents;
    let told: Vec<_> = (told.iter()).map(|p| (p.n, p.item, &*p.from)).collect();
    assert_eq!(told, vec![(1, (1, 2), "a"), (2, (2, 1), "a")]);
}

#[test]
fn a_gifted_pack_costs_what_the_other_misses() {
    let dir = Dir::new();
    let day = MONDAY + 7 * DAY;
    let mut l = dir.ledger();
    for id in ["a", "b", "c"] {
        open(&mut l, id, MONDAY);
    }
    l.adjust("a", 500, "", MONDAY).unwrap();
    l.give("b", (1, 2), MONDAY).unwrap();
    let pack = |l: &mut Ledger, to: &str, pack| {
        let to = to.to_string();
        let done = l.act("a", Action::GiftPack { to, pack }, day);
        done.map(|s| s.balance)
    };
    // Comme pour soi : 180 pour (2, 1) seul, 250 pour le pack entier.
    assert_eq!(pack(&mut l, "b", 1), Ok(320));
    assert_eq!(pack(&mut l, "c", 1), Ok(70));
    for (to, n, refusal) in [
        ("b", 1, Refusal::TheyOwnIt),
        ("b", 3, Refusal::TheyOwnIt),
        ("b", 4, Refusal::UnknownItem),
        ("b", 2, Refusal::NotEnough),
    ] {
        assert_eq!(pack(&mut l, to, n), Err(refusal));
    }
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(balance(&mut l, "a"), 70);
    assert_eq!(l.unlocked("a").items, vec![]);
    for id in ["b", "c"] {
        assert_eq!(l.unlocked(id).items, vec![(1, 2), (2, 1)]);
    }
}

#[test]
fn gifting_an_item_waits_a_week_but_has_no_daily_limit() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let since = SEND_AT_ONCE_BEFORE;
    for id in ["a", "b"] {
        open(&mut l, id, since);
        l.adjust(id, 5_000, "", since).unwrap();
    }
    let gift = |l: &mut Ledger, item, now| {
        let to = "b".to_string();
        l.act("a", Action::Gift { to, item }, now).map(|_| ())
    };
    let day = since + 7 * DAY;
    assert_eq!(gift(&mut l, (3, 1), day - 1), Err(Refusal::TooSoon));
    // Plus cher que la limite d'envoi, qui reste entière.
    gift(&mut l, (3, 1), day).unwrap();
    assert_eq!(open(&mut l, "a", day).sending.unwrap().left, 500);
    // L'envoi coupé depuis le panneau arrête aussi les cadeaux.
    l.set_send_limit("a", Some(0), day).unwrap();
    assert_eq!(gift(&mut l, (1, 2), day), Err(Refusal::SentEnough));
}

#[test]
fn a_gifted_item_stays_when_an_account_is_erased() {
    let dir = Dir::new();
    let day = MONDAY + 7 * DAY;
    let mut l = dir.ledger();
    for id in ["donneur", "receveur"] {
        open(&mut l, id, MONDAY);
        l.adjust(id, 300, "", MONDAY).unwrap();
    }
    gift(&mut l, "donneur", "receveur", (1, 2)).unwrap();
    l.act("donneur", Action::Erase, day).unwrap();
    let told = open(&mut l, "receveur", day).presents;
    assert_eq!((told[0].item, told[0].from.as_str()), ((1, 2), ""));
    assert_eq!(l.unlocked("receveur").items, vec![(1, 2)]);
    // Et dans l'autre sens : ce qui a été payé ne revient pas.
    open(&mut l, "donneur", MONDAY);
    gift(&mut l, "receveur", "donneur", (1, 2)).unwrap();
    l.act("donneur", Action::Erase, day).unwrap();
    assert_eq!(balance(&mut l, "receveur"), 200);
    l.act("receveur", Action::Erase, day).unwrap();
    drop(l);
    let text = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!text.contains("gifted"), "{text}");
}

#[test]
fn new_accounts_wait_a_week_and_the_first_ones_do_not() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let since = SEND_AT_ONCE_BEFORE;
    for (id, opened) in [("ancien", since - 1), ("nouveau", since)] {
        open(&mut l, id, opened);
        l.adjust(id, 100, "", opened).unwrap();
    }
    let from = |l: &mut Ledger, id: &str| open(l, id, since).sending.unwrap().from;
    assert!(from(&mut l, "ancien") <= since);
    assert_eq!(from(&mut l, "nouveau"), since + 7 * DAY);
    assert!(give(&mut l, "ancien", "nouveau", 10, since).is_ok());
    let early = give(&mut l, "nouveau", "ancien", 10, since + 7 * DAY - 1);
    assert_eq!(early, Err(Refusal::TooSoon));
    assert!(give(&mut l, "nouveau", "ancien", 10, since + 7 * DAY).is_ok());
    // Un vieux compte effacé puis rouvert est un nouveau compte.
    l.act("ancien", Action::Erase, since).unwrap();
    open(&mut l, "ancien", since);
    assert_eq!(from(&mut l, "ancien"), since + 7 * DAY);
}

#[test]
fn gifts_have_a_daily_limit_on_both_sides() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let ids = ["a", "b", "c"];
    let (send, receive) = (500, 500);
    l.set_limits(SendLimits { send, receive }, MONDAY).unwrap();
    for id in ids {
        open(&mut l, id, MONDAY);
        l.adjust(id, 2_000, "", MONDAY).unwrap();
    }
    let day = MONDAY + 7 * DAY;
    give(&mut l, "a", "c", 400, day).unwrap();
    // « a » a donné 400, « c » a reçu 400.
    let a = give(&mut l, "a", "b", 101, day);
    assert_eq!(a, Err(Refusal::SentEnough));
    let b = give(&mut l, "b", "c", 101, day);
    assert_eq!(b, Err(Refusal::ReceivedEnough));
    assert_eq!(give(&mut l, "a", "b", 100, day).unwrap().balance, 1_500);
    // Le lendemain, tout le monde repart de zéro.
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(give(&mut l, "b", "c", 1, day), Ok(open(&mut l, "b", day)));
    give(&mut l, "b", "c", 500, day + DAY).unwrap();
}

#[test]
fn daily_limits_change_for_everyone_or_for_one_account() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    for id in ["a", "b", "c"] {
        open(&mut l, id, MONDAY);
        l.adjust(id, 9_000, "", MONDAY).unwrap();
    }
    let day = MONDAY + 7 * DAY;
    let (send, receive) = (500, 500);
    l.set_limits(SendLimits { send, receive }, day).unwrap();
    let still = |l: &mut Ledger, id: &str| open(l, id, day).sending.unwrap().left;
    give(&mut l, "a", "c", 500, day).unwrap();
    assert_eq!(give(&mut l, "a", "c", 1, day), Err(Refusal::SentEnough));
    // Relevée pour « a » : il repart aussitôt, même vers « c » qui a déjà reçu
    // tout ce que la limite de tous permet.
    let sheet = l.set_send_limit("a", Some(2_000), day).unwrap();
    assert_eq!(sheet.send_limit, Some(2_000));
    assert_eq!(sheet.sent, (day / DAY, 500));
    assert_eq!(still(&mut l, "a"), 1_500);
    give(&mut l, "a", "c", 1_500, day).unwrap();
    let more = give(&mut l, "a", "c", 1, day);
    assert_eq!(more, Err(Refusal::SentEnough));
    // Les autres gardent la leur, des deux côtés.
    assert_eq!(still(&mut l, "b"), 500);
    let full = give(&mut l, "b", "c", 1, day);
    assert_eq!(full, Err(Refusal::ReceivedEnough));

    let (send, receive) = (800, 3_000);
    let limits = SendLimits { send, receive };
    l.set_limits(limits, day).unwrap();
    // Une limite abaissée à la main ne donne aucun passe-droit.
    l.set_send_limit("b", Some(0), day).unwrap();
    // Tout est relu du journal, aussi quand un compte s'efface.
    l.act("a", Action::Erase, day).unwrap();
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(l.limits(), limits);
    assert_eq!((still(&mut l, "b"), still(&mut l, "c")), (0, 800));
    let none = give(&mut l, "b", "c", 1, day);
    assert_eq!(none, Err(Refusal::SentEnough));
    l.set_send_limit("b", None, day).unwrap();
    give(&mut l, "b", "c", 800, day).unwrap();

    let over = SendLimits {
        send: 100_001,
        receive,
    };
    assert_eq!(l.set_limits(over, day), Err(Refusal::BadRequest));
    assert!(l.set_send_limit("b", Some(100_001), day).is_err());
    assert!(l.set_send_limit("inconnu", None, day).is_err());
}

#[test]
fn everyone_chooses_how_much_they_can_send() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    for id in ["a", "b"] {
        open(&mut l, id, MONDAY);
        l.adjust(id, 9_000, "", MONDAY).unwrap();
    }
    let day = MONDAY + 7 * DAY;
    let choose = |l: &mut Ledger, limit| {
        let state = l.act("a", Action::SendLimit(limit), day)?;
        Ok::<_, Refusal>(state.sending.unwrap())
    };
    give(&mut l, "a", "b", 500, day).unwrap();
    assert_eq!(give(&mut l, "a", "b", 1, day), Err(Refusal::SentEnough));
    // Plus haut, sans attendre le lendemain ; et rien ne bloque de l'autre côté.
    let sending = choose(&mut l, 5_000).unwrap();
    assert_eq!(
        (sending.left, sending.limit),
        (4_500, Some((5_000, 100_000)))
    );
    give(&mut l, "a", "b", 4_500, day).unwrap();
    // Plus bas que ce qui est déjà parti : plus rien aujourd'hui.
    assert_eq!(choose(&mut l, 100).unwrap().left, 0);
    assert_eq!(choose(&mut l, 100_001), Err(Refusal::BadRequest));
    choose(&mut l, 100_000).unwrap();

    // Le panneau garde le dernier mot : son plafond, et ce que l'autre reçoit.
    l.set_send_limit("a", Some(6_000), day).unwrap();
    assert_eq!(choose(&mut l, 6_001), Err(Refusal::BadRequest));
    drop(l);
    let mut l = dir.ledger();
    let limit = |l: &mut Ledger| open(l, "a", day).sending.unwrap().limit;
    assert_eq!(limit(&mut l), Some((6_000, 6_000)));
    l.set_send_limit("a", None, day).unwrap();
    assert_eq!(limit(&mut l), Some((100_000, 100_000)));
    let (send, receive) = (500, 5_000);
    l.set_limits(SendLimits { send, receive }, day).unwrap();
    let full = give(&mut l, "a", "b", 1, day);
    assert_eq!(full, Err(Refusal::ReceivedEnough));
}

#[test]
fn a_gift_stays_when_the_other_account_is_erased() {
    let dir = Dir::new();
    let day = MONDAY + 7 * DAY;
    let mut l = dir.ledger();
    for id in ["donneur", "receveur"] {
        open(&mut l, id, MONDAY);
    }
    l.adjust("donneur", 100, "", MONDAY).unwrap();
    give(&mut l, "donneur", "receveur", 60, day).unwrap();
    l.act("donneur", Action::Erase, day).unwrap();
    let state = open(&mut l, "receveur", day);
    assert_eq!((state.balance, state.received[0].from.as_str()), (60, ""));
    give(&mut l, "receveur", "donneur", 5, day).unwrap_err();
    // Et dans l'autre sens : ce qui a été donné ne revient pas.
    open(&mut l, "donneur", day);
    give(&mut l, "receveur", "donneur", 20, day).unwrap();
    l.act("donneur", Action::Erase, day).unwrap();
    assert_eq!(balance(&mut l, "receveur"), 40);
    // Les deux effacés, il ne reste rien du don.
    l.act("receveur", Action::Erase, day).unwrap();
    drop(l);
    let text = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!text.contains("sent"), "{text}");
}

#[test]
fn an_erased_account_leaves_no_trace() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let sponsor = open(&mut l, "parrain", MONDAY).sponsor_code;
    open(&mut l, "filleul", MONDAY + 1);
    let given = Action::Sponsor(sponsor.clone());
    l.act("filleul", given, MONDAY + 2).unwrap();
    let code = l.make_code(Tier::Alpha, 1, None, "", MONDAY).unwrap();
    let gift = l.make_gift(70, 1, None, "", MONDAY).unwrap();
    for code in [&code, &gift] {
        let redeem = Action::Redeem(code.clone());
        l.act("parrain", redeem, MONDAY).unwrap();
    }
    l.act("parrain", Action::Buy((1, 2)), MONDAY).unwrap();
    talk(&mut l, &[("parrain", 1), ("filleul", 1)], MONDAY, 10, false);
    let before = balance(&mut l, "filleul");

    let after = l.act("parrain", Action::Erase, MONDAY + DAY).unwrap();
    assert_eq!((after.balance, after.sponsor_code.as_str()), (0, ""));
    for fresh in [false, true] {
        if fresh {
            // Windows ne laisse pas lire un journal ouvert.
            drop(l);
            let text = std::fs::read_to_string(dir.journal()).unwrap();
            assert!(!text.contains("parrain") && !text.contains(&sponsor));
            l = dir.ledger();
        }
        assert!(!l.is_open("parrain"));
        assert_eq!(l.unlocked("parrain").items, vec![]);
        assert_eq!(balance(&mut l, "filleul"), before);
        let again = l.act("parrain", Action::Erase, MONDAY + DAY);
        assert_eq!(again, Err(Refusal::NotOpened));
        // Les codes à usage unique restent utilisés.
        for code in [&code, &gift] {
            let redeem = Action::Redeem(code.clone());
            let spent = l.act("filleul", redeem, MONDAY + DAY);
            assert_eq!(spent, Err(Refusal::CodeSpent));
        }
    }
    // Le filleul garde sa récompense, et personne n'est payé à la place du parrain.
    let new = open(&mut l, "parrain", MONDAY + DAY);
    assert_eq!((new.balance, new.tier), (0, None));
    l.act("parrain", Action::Erase, MONDAY + DAY).unwrap();
    assert_eq!(l.overview(MONDAY + DAY).accounts, 1);
}

#[test]
fn gift_codes_pay_the_difference_and_run_out() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    for id in ["a", "b", "c"] {
        open(&mut l, id, MONDAY);
    }
    let alpha = l
        .make_code(Tier::Alpha, 2, Some(MONDAY + DAY), "testeurs", MONDAY)
        .unwrap();
    let vip = l.make_code(Tier::Vip, 1, None, "Tim", MONDAY).unwrap();
    let redeem = |l: &mut Ledger, id: &str, code: &str, now| {
        l.act(id, Action::Redeem(code.into()), now)
            .map(|s| (s.balance, s.gains))
    };
    let typed = alpha.to_lowercase().replace('-', " ");
    assert_eq!(redeem(&mut l, "a", &typed, MONDAY).unwrap().0, 500);
    let again = redeem(&mut l, "a", &alpha, MONDAY);
    assert_eq!(again, Err(Refusal::TierReached));
    let up = redeem(&mut l, "a", &vip, MONDAY).unwrap();
    assert_eq!(up, (1_000, vec![(Gain::Code(Tier::Vip), 500)]));
    assert_eq!(redeem(&mut l, "b", &vip, MONDAY), Err(Refusal::CodeSpent));
    let late = redeem(&mut l, "b", &alpha, MONDAY + DAY);
    assert_eq!(late, Err(Refusal::CodeExpired));
    // Le refus fait à « a » n'a pas consommé la deuxième utilisation.
    assert_eq!(redeem(&mut l, "b", &alpha, MONDAY).unwrap().0, 500);
    assert_eq!(redeem(&mut l, "c", &alpha, MONDAY), Err(Refusal::CodeSpent));
    let guess = redeem(&mut l, "c", "ADMIN", MONDAY);
    assert_eq!(guess, Err(Refusal::UnknownCode));

    let gone = l.make_code(Tier::Vip, 1, None, "perdu", MONDAY).unwrap();
    let id = l
        .codes()
        .into_iter()
        .find(|c| c.note == "perdu")
        .unwrap()
        .id;
    l.revoke_code(&id, MONDAY).unwrap();
    assert_eq!(
        redeem(&mut l, "c", &gone, MONDAY),
        Err(Refusal::CodeExpired)
    );
}

#[test]
fn the_admin_code_unlocks_everything() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let code = l.make_code(Tier::Admin, 1, None, "", MONDAY).unwrap();
    assert_eq!(l.act("a", Action::Redeem(code), MONDAY).unwrap().balance, 0);
    assert!(l.unlocked("a").all);
    assert!(!l.unlocked("b").all);
}

#[test]
fn everything_survives_a_restart_and_a_cut() {
    let dir = Dir::new();
    let code;
    {
        let mut l = dir.ledger();
        open(&mut l, "a", MONDAY);
        code = l.make_code(Tier::Alpha, 1, None, "", MONDAY).unwrap();
        l.act("a", Action::Redeem(code.clone()), MONDAY).unwrap();
        l.act("a", Action::Buy((1, 2)), MONDAY).unwrap();
        talk(&mut l, &[("a", 1)], MONDAY, 11, false);
        // Un deuxième registre ne peut pas écrire dans le même journal.
        assert!(Ledger::open(&dir.journal(), Catalogue::default()).is_err());
    }
    // Le journal ne contient pas le code lui-même.
    let text = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!text.contains(&code) && !text.contains(&code.replace('-', "")));
    // Coupure de courant au milieu d'une ligne.
    std::fs::write(dir.journal(), text.clone() + r#"{"at":1,"eve"#).unwrap();
    {
        let mut l = dir.ledger();
        assert_eq!(balance(&mut l, "a"), 410);
        assert_eq!(l.unlocked("a").items, vec![(1, 2)]);
        // Le gain du jour n'est pas versé une deuxième fois.
        talk(&mut l, &[("a", 1)], MONDAY + 3600, 11, false);
        assert_eq!(balance(&mut l, "a"), 410);
        l.act("a", Action::First(First::Flame), MONDAY).unwrap();
    }
    assert_eq!(balance(&mut dir.ledger(), "a"), 430);
    // Une ligne abîmée au milieu arrête tout, plutôt que de fausser un solde.
    std::fs::write(dir.journal(), format!("abîmé\n{text}")).unwrap();
    assert!(Ledger::open(&dir.journal(), Catalogue::default()).is_err());
}

#[test]
fn corrections_never_go_below_zero_and_survive_a_restart() {
    let dir = Dir::new();
    {
        let mut l = dir.ledger();
        open(&mut l, "a", MONDAY);
        assert_eq!(l.adjust("a", 300, "cadeau", MONDAY).unwrap().balance, 300);
        let sheet = l.adjust("a", -1_000, "triche", MONDAY + 1).unwrap();
        let applied: Vec<_> = sheet.corrections.iter().map(|c| c.change).collect();
        assert_eq!((sheet.balance, applied), (0, vec![300, -300]));
        let refused = |l: &mut Ledger, id: &str, by| l.adjust(id, by, "", MONDAY).err();
        assert_eq!(refused(&mut l, "a", -1), Some(Refusal::BadRequest));
        assert_eq!(refused(&mut l, "a", 100_001), Some(Refusal::BadRequest));
        assert_eq!(refused(&mut l, "a", i64::MIN), Some(Refusal::BadRequest));
        assert_eq!(refused(&mut l, "b", 10), Some(Refusal::NotOpened));
        l.adjust("a", 40, "", MONDAY).unwrap();
        l.give("a", (1, 2), MONDAY).unwrap();
        assert!(l.give("a", (1, 2), MONDAY).is_err());
        assert!(l.give("a", (9, 9), MONDAY).is_err());
        l.give("a", (3, 1), MONDAY).unwrap();
        l.take("a", (3, 1), MONDAY).unwrap();
        assert!(l.take("a", (3, 1), MONDAY).is_err());
    }
    let l = dir.ledger();
    let sheet = &l.find("a")[0];
    assert_eq!((sheet.balance, &sheet.items), (40, &vec![(1, 2)]));
    assert_eq!(sheet.corrections.len(), 3);
}

#[test]
fn a_given_item_is_told_to_its_owner() {
    let dir = Dir::new();
    {
        let mut l = dir.ledger();
        open(&mut l, "a", MONDAY);
        assert_eq!(open(&mut l, "a", MONDAY).presents, vec![]);
        l.give("a", (1, 2), MONDAY).unwrap();
        l.give("a", (3, 1), MONDAY + 1).unwrap();
        // Repris puis offert de nouveau : un nouveau numéro, sans doublon.
        l.take("a", (1, 2), MONDAY + 2).unwrap();
        l.give("a", (1, 2), MONDAY + 3).unwrap();
    }
    let mut l = dir.ledger();
    let told = open(&mut l, "a", MONDAY + 4).presents;
    let told: Vec<_> = told.iter().map(|p| (p.n, p.at, p.item)).collect();
    assert_eq!(told, vec![(2, MONDAY + 1, (3, 1)), (3, MONDAY + 3, (1, 2))]);
}

#[test]
fn a_cleared_tier_is_not_paid_twice() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let redeem = |l: &mut Ledger, tier| {
        let code = l.make_code(tier, 1, None, "", MONDAY).unwrap();
        l.act("a", Action::Redeem(code), MONDAY).unwrap().balance
    };
    assert_eq!(redeem(&mut l, Tier::Vip), 1_000);
    assert_eq!(redeem(&mut l, Tier::Admin), 1_000);
    assert!(l.unlocked("a").all);
    assert_eq!(l.clear_tier("a", MONDAY).unwrap().tier, None);
    assert!(!l.unlocked("a").all);
    assert!(l.clear_tier("a", MONDAY).is_err());
    assert_eq!(redeem(&mut l, Tier::Alpha), 1_000);
    assert_eq!(redeem(&mut l, Tier::Ambassadeur), 2_000);
}

#[test]
fn a_custom_code_adds_its_sparks_once_per_person() {
    let dir = Dir::new();
    let code;
    {
        let mut l = dir.ledger();
        for id in ["a", "b", "c"] {
            open(&mut l, id, MONDAY);
        }
        let make = |l: &mut Ledger, amount| l.make_gift(amount, 2, None, "Concours", MONDAY);
        assert_eq!(make(&mut l, 0), Err(Refusal::BadRequest));
        assert_eq!(make(&mut l, 100_001), Err(Refusal::BadRequest));
        code = make(&mut l, 750).unwrap();
        let state = l.act("a", Action::Redeem(code.clone()), MONDAY).unwrap();
        // L'application publiée sait lire ce gain.
        assert_eq!(state.gains, vec![(Gain::Code(Tier::Alpha), 750)]);
        assert_eq!((state.balance, state.tier), (750, None));
        // Il s'ajoute à un palier, dans les deux sens.
        let vip = l.make_code(Tier::Vip, 1, None, "", MONDAY).unwrap();
        let state = l.act("a", Action::Redeem(vip), MONDAY).unwrap();
        assert_eq!(state.balance, 1_750);
        let more = make(&mut l, 20).unwrap();
        let state = l.act("a", Action::Redeem(more), MONDAY).unwrap();
        assert_eq!((state.balance, state.tier), (1_770, Some(Tier::Vip)));
    }
    let mut l = dir.ledger();
    assert_eq!(balance(&mut l, "a"), 1_770);
    let mut redeem = |id: &str| l.act(id, Action::Redeem(code.clone()), MONDAY).err();
    assert_eq!(redeem("a"), Some(Refusal::CodeSpent));
    assert_eq!(redeem("b"), None);
    assert_eq!(redeem("c"), Some(Refusal::CodeSpent));
    let codes = l.codes();
    let gift = codes.iter().find(|c| c.amount == 750).unwrap();
    assert_eq!((gift.tier, gift.used), (None, 2));
    assert_eq!(l.redeemers(&gift.id).unwrap().len(), 2);
    l.revoke_code(&gift.id, MONDAY).unwrap();
}

#[test]
fn accounts_are_found_by_code_tag_or_identity() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let id = "5f".repeat(32);
    let code = open(&mut l, &id, MONDAY).sponsor_code;
    open(&mut l, "b", MONDAY);
    let tag = zogmate_proto::tag_of(&id);
    for asked in [&id, &code.to_lowercase(), &tag, &format!("#{tag}")] {
        let found: Vec<_> = l.find(asked).into_iter().map(|s| s.id).collect();
        assert_eq!(found, vec![id.clone()], "{asked}");
    }
    assert!(l.find("").is_empty() && l.find("ZZZZZZZZ").is_empty());
}

#[test]
fn the_overview_counts_days_and_who_used_a_code() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    open(&mut l, "b", MONDAY + DAY);
    talk(&mut l, &[("a", 1)], MONDAY + DAY, 11, false);
    let code = l.make_code(Tier::Alpha, 5, None, "", MONDAY).unwrap();
    l.act("b", Action::Redeem(code), MONDAY + DAY).unwrap();
    l.act("b", Action::Buy((1, 2)), MONDAY + DAY).unwrap();
    let o = l.overview(MONDAY + DAY);
    assert_eq!((o.accounts, o.active, o.held, o.items), (2, 1, 410, 1));
    assert_eq!(o.tiers, vec![(Tier::Alpha, 1)]);
    assert_eq!(o.days.len(), 30);
    let last = &o.days[29].1;
    assert_eq!((last.opened, last.earned, last.spent), (1, 510, 100));
    assert_eq!(o.days[28].1.opened, 1);
    // Huit jours plus tard, plus personne n'est actif.
    assert_eq!(l.overview(MONDAY + 9 * DAY).active, 0);
    let short = l.codes()[0].id.clone();
    let who = l.redeemers(&short).unwrap();
    assert_eq!((who.len(), who[0].id.as_str()), (1, "b"));
    assert!(l.redeemers("00000000").is_err());
}

struct Person {
    cert: Vec<u8>,
    key: Vec<u8>,
}

impl Person {
    /// Même fabrication que l'identité de l'application.
    fn new() -> Self {
        let ck = rcgen::generate_simple_self_signed(vec!["zogmate".to_string()]).unwrap();
        Self {
            cert: ck.cert.der().to_vec(),
            key: ck.signing_key.serialize_der(),
        }
    }
    fn sign(&self, now: u64, action: Action) -> Request {
        Request::sign(&self.cert, &self.key, now, action).unwrap()
    }
}

fn service(dir: &Dir) -> (Service, Vec<u8>) {
    let seal = Seal::load_or_generate(&dir.0).unwrap();
    let public = seal.public();
    // La clé reste la même d'un lancement à l'autre.
    assert_eq!(Seal::load_or_generate(&dir.0).unwrap().public(), public);
    (Service::new(dir.ledger(), seal, "cle".into()), public)
}

fn send(s: &Service, r: &Request, now: u64) -> (u16, serde_json::Value) {
    s.ask(&serde_json::to_vec(r).unwrap(), HOME, now)
}

#[test]
fn only_an_admin_account_opens_an_alias_at_once() {
    let dir = Dir::new();
    let code = dir.ledger().make_code(Tier::Admin, 1, None, "", MONDAY);
    let code = code.unwrap();
    let (s, _) = service(&dir);
    let (boss, eve) = (Person::new(), Person::new());
    let server = "ab".repeat(32);
    let trust = || Action::TrustServer(server.clone());
    for p in [&boss, &eve] {
        assert_eq!(send(&s, &p.sign(MONDAY, Action::Open), MONDAY).0, 200);
    }
    let (status, answer) = send(&s, &boss.sign(MONDAY, trust()), MONDAY);
    assert_eq!((status, &answer["error"]), (403, &"not_admin".into()));
    assert_eq!(
        send(&s, &boss.sign(MONDAY, Action::Redeem(code)), MONDAY).0,
        200
    );
    assert_eq!(send(&s, &eve.sign(MONDAY, trust()), MONDAY).0, 403);
    // La réponse est celle que l'application attend après chaque demande.
    let (status, answer) = send(&s, &boss.sign(MONDAY, trust()), MONDAY);
    assert_eq!(status, 200, "{answer}");
    serde_json::from_value::<Answer>(answer).unwrap();
    let bad = boss.sign(MONDAY, Action::TrustServer("ici".into()));
    assert_eq!(send(&s, &bad, MONDAY).0, 400);
}

#[test]
fn signed_requests_and_receipts() {
    let dir = Dir::new();
    let (s, public) = service(&dir);
    let (tim, eve) = (Person::new(), Person::new());
    let id = zogmate_proto::identity_of(&tim.cert);

    let open = tim.sign(MONDAY, Action::Open);
    let (status, answer) = send(&s, &open, MONDAY);
    assert_eq!(status, 200, "{answer}");
    let answer: Answer = serde_json::from_value(answer).unwrap();
    let unlocked = answer.receipt.check(&public, &id).unwrap();
    assert!(!unlocked.all && unlocked.items.is_empty());

    // Le reçu ne vaut ni pour un autre, ni retouché, ni signé par un autre.
    let other = zogmate_proto::identity_of(&eve.cert);
    assert!(answer.receipt.check(&public, &other).is_none());
    let mut forged = answer.receipt.clone();
    forged.body = forged.body.replace("false", "true");
    assert!(forged.check(&public, &id).is_none());
    let elsewhere = Dir::new();
    let fake = Seal::load_or_generate(&elsewhere.0).unwrap();
    assert!(fake.receipt(&unlocked).check(&public, &id).is_none());

    // Demande rejouée, trop vieille, retouchée, ou faite au nom d'un autre.
    assert_eq!(send(&s, &open, MONDAY).1["error"], "replayed");
    let (status, late) = send(&s, &tim.sign(MONDAY, Action::Open), MONDAY + 121);
    assert_eq!((status, &late["time"]), (409, &(MONDAY + 121).into()));
    let mut changed = tim.sign(MONDAY, Action::First(First::Flame));
    changed.body = changed.body.replace("flame", "host");
    assert_eq!(send(&s, &changed, MONDAY).0, 403);
    let mut stolen = eve.sign(MONDAY, Action::Open);
    stolen.cert = zogmate_registre::hex(&tim.cert);
    assert_eq!(send(&s, &stolen, MONDAY).0, 403);
    assert_eq!(s.ask(b"{}", HOME, MONDAY).0, 400);

    // Sans avoir activé les points, rien n'est compté.
    let first = eve.sign(MONDAY, Action::First(First::Flame));
    assert_eq!(send(&s, &first, MONDAY).1["error"], "not_opened");
}

#[test]
fn one_address_cannot_open_accounts_forever() {
    let dir = Dir::new();
    let (s, _) = service(&dir);
    let open = |now| {
        let request = Person::new().sign(now, Action::Open);
        send(&s, &request, now).0
    };
    assert!((0..20).all(|_| open(MONDAY) == 200));
    assert_eq!(open(MONDAY), 429);
    assert_eq!(open(MONDAY + DAY), 200);

    // En IPv6, changer d'adresse chez soi n'y fait rien.
    let from = |n: u32| {
        let request = Person::new().sign(MONDAY + DAY, Action::Open);
        let body = serde_json::to_vec(&request).unwrap();
        let home = std::net::Ipv6Addr::from_bits((0x2001_0db8 << 96) + u128::from(n));
        s.ask(&body, home.into(), MONDAY + DAY).0
    };
    assert!((0..20).all(|n| from(n) == 200));
    assert_eq!(from(20), 429);
}

#[test]
fn both_kinds_of_identity_can_sign() {
    for alg in [
        &rcgen::PKCS_ECDSA_P256_SHA256,
        &rcgen::PKCS_ECDSA_P384_SHA384,
    ] {
        let key = rcgen::KeyPair::generate_for(alg).unwrap();
        let names = vec!["zogmate-user".to_string()];
        let cert = rcgen::CertificateParams::new(names)
            .unwrap()
            .self_signed(&key)
            .unwrap();
        let signed = Request::sign(cert.der(), &key.serialize_der(), MONDAY, Action::Open);
        let checked = signed.unwrap().check().unwrap();
        assert_eq!(checked.identity, zogmate_proto::identity_of(cert.der()));
    }
}

const TABLE: &str = "0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a0a";

fn stake(table: &str, amount: u32) -> Action {
    let table = table.to_string();
    Action::Stake { table, amount }
}

fn playing(players: u8) -> Action {
    let table = TABLE.to_string();
    Action::Playing { table, players }
}

fn concede() -> Action {
    Action::Concede {
        table: TABLE.into(),
    }
}

fn claim() -> Action {
    Action::Claim {
        table: TABLE.into(),
    }
}

fn fate(l: &mut Ledger, id: &str, action: Action, now: u64) -> Option<Fate> {
    l.act(id, action, now).unwrap().stake.map(|s| s.fate)
}

/// Des comptes d'une semaine avec 100 Sparks chacun, et leur mise de 50.
fn staked(l: &mut Ledger, ids: &[&str]) {
    for id in ids {
        open(l, id, MONDAY - 7 * DAY);
        l.adjust(id, 100, "", MONDAY).unwrap();
        assert_eq!(fate(l, id, stake(TABLE, 50), MONDAY), Some(Fate::Open));
        assert_eq!(balance(l, id), 50);
    }
}

#[test]
fn the_pot_goes_to_the_last_one_standing() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b", "c"]);
    // Redemander sa preuve ne mise pas deux fois.
    l.act("a", stake(TABLE, 50), MONDAY).unwrap();
    assert_eq!(balance(&mut l, "a"), 50);
    assert_eq!(fate(&mut l, "a", playing(3), MONDAY), Some(Fate::Playing));
    // Une fois la partie commencée, la mise ne se reprend plus.
    let table = TABLE.to_string();
    l.act("b", Action::Unstake { table }, MONDAY).unwrap();
    assert_eq!(balance(&mut l, "b"), 50);
    l.act("b", concede(), MONDAY + 60).unwrap();
    assert_eq!(fate(&mut l, "a", claim(), MONDAY + 61), Some(Fate::Playing));
    // Relu au démarrage, le pot est toujours là.
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(fate(&mut l, "c", concede(), MONDAY + 90), Some(Fate::Lost));
    assert_eq!(fate(&mut l, "a", claim(), MONDAY + 91), Some(Fate::Won));
    for (id, has) in [("a", 200), ("b", 50), ("c", 50)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
    drop(l);
    assert_eq!(balance(&mut dir.ledger(), "a"), 200);
}

#[test]
fn nobody_takes_the_stake_of_someone_still_playing() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    l.act("a", playing(2), MONDAY).unwrap();
    // « a » réclame dès le début ; « b » joue toujours.
    for m in 0..15 {
        let now = MONDAY + m * 60;
        assert_eq!(fate(&mut l, "a", claim(), now), Some(Fate::Playing));
        assert_eq!(fate(&mut l, "b", playing(2), now), Some(Fate::Playing));
    }
    let end = MONDAY + 15 * 60;
    assert_eq!(fate(&mut l, "a", claim(), end), Some(Fate::Refunded));
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (100, 100));
}

#[test]
fn a_loser_who_vanishes_does_not_block_the_winner() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    l.act("a", playing(2), MONDAY).unwrap();
    l.act("b", playing(2), MONDAY + 60).unwrap();
    assert_eq!(
        fate(&mut l, "a", claim(), MONDAY + 120),
        Some(Fate::Playing)
    );
    assert_eq!(
        fate(&mut l, "a", claim(), MONDAY + 359),
        Some(Fate::Playing)
    );
    assert_eq!(fate(&mut l, "a", claim(), MONDAY + 360), Some(Fate::Won));
}

#[test]
fn a_registry_restart_silences_nobody() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    l.act("a", playing(2), MONDAY).unwrap();
    drop(l);
    let mut l = dir.ledger();
    // Une heure d'arrêt : « b » n'a pas eu le temps de se manifester.
    let back = MONDAY + 3600;
    assert_eq!(fate(&mut l, "a", claim(), back), Some(Fate::Playing));
    assert_eq!(fate(&mut l, "a", claim(), back + 300), Some(Fate::Won));
}

#[test]
fn stakes_come_back_when_the_game_does_not_happen() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b", "c"]);
    let table = TABLE.to_string();
    l.act("c", Action::Unstake { table }, MONDAY + 60).unwrap();
    assert_eq!(balance(&mut l, "c"), 100);
    // « c » a repris sa mise sans le dire : personne ne joue pour rien.
    let now = MONDAY + 90;
    assert_eq!(fate(&mut l, "a", playing(3), now), Some(Fate::Refunded));
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (100, 100));
    let again = l.act("a", stake(TABLE, 50), now);
    assert_eq!(again, Err(Refusal::PotClosed));
    // Personne ne commence jamais.
    let other = TABLE.replace('a', "b");
    l.act("a", stake(&other, 50), now).unwrap();
    assert_eq!(balance(&mut l, "a"), 50);
    open(&mut l, "b", now + 600);
    assert_eq!(balance(&mut l, "a"), 100);
}

/// Une partie à 50 Sparks la place, dont les `places` premiers se partagent le pot.
fn shared(dir: &Dir, ids: &[&str], places: u8) -> Ledger {
    let mut l = dir.ledger();
    for id in ids {
        open(&mut l, id, MONDAY - 7 * DAY);
        l.adjust(id, 100, "", MONDAY).unwrap();
        let stake = stake_for(places);
        assert_eq!(fate(&mut l, id, stake, MONDAY), Some(Fate::Open));
    }
    l.act(ids[0], playing(ids.len() as u8), MONDAY).unwrap();
    l
}

fn stake_for(places: u8) -> Action {
    Action::StakeShared {
        table: TABLE.into(),
        amount: 50,
        places,
    }
}

fn ranking(order: &[&str]) -> Action {
    Action::Ranking {
        table: TABLE.into(),
        order: order.iter().map(|id| id.to_string()).collect(),
    }
}

#[test]
fn the_first_three_share_the_pot() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b", "c", "d"], 3);
    l.act("d", concede(), MONDAY + 60).unwrap();
    let order = ["a", "b", "c"];
    assert_eq!(
        fate(&mut l, "a", ranking(&order), MONDAY + 90),
        Some(Fate::Playing)
    );
    l.act("b", ranking(&order), MONDAY + 91).unwrap();
    // « c » regarde encore : on attend son avis.
    assert_eq!(balance(&mut l, "a"), 50);
    let won = l.act("c", ranking(&order), MONDAY + 92).unwrap();
    let won = won.stake.unwrap();
    assert_eq!((won.fate, won.pot, won.won), (Fate::Won, 200, 40));
    assert_eq!(fate(&mut l, "d", concede(), MONDAY + 93), Some(Fate::Lost));
    // Relu au démarrage, le partage est le même.
    drop(l);
    let mut l = dir.ledger();
    for (id, has) in [("a", 150), ("b", 110), ("c", 90), ("d", 50)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
}

#[test]
fn a_paid_player_who_left_still_gets_a_share() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b", "c", "d"], 3);
    // « c » et « d » s'en vont, « b » ne donne plus de nouvelles.
    l.act("b", playing(4), MONDAY + 1).unwrap();
    l.act("c", concede(), MONDAY + 60).unwrap();
    l.act("d", concede(), MONDAY + 60).unwrap();
    let order = ["a", "b", "c"];
    let mut at = |s| fate(&mut l, "a", ranking(&order), MONDAY + s);
    assert_eq!(at(120), Some(Fate::Playing));
    assert_eq!(at(301), Some(Fate::Won));
    for (id, has) in [("a", 150), ("b", 110), ("c", 90), ("d", 50)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
}

#[test]
fn a_disputed_ranking_returns_every_stake() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b", "c", "d"], 2);
    for s in [0, 300, 600, 899] {
        l.act("a", ranking(&["a", "b"]), MONDAY + s).unwrap();
        l.act("b", ranking(&["a", "b"]), MONDAY + s).unwrap();
        l.act("c", concede(), MONDAY + s).unwrap();
        // « d » a perdu, et se met à la place de « b ».
        l.act("d", ranking(&["a", "d"]), MONDAY + s).unwrap();
        assert_eq!(balance(&mut l, "a"), 50);
    }
    let end = l.act("a", ranking(&["a", "b"]), MONDAY + 900).unwrap();
    assert_eq!(end.stake.unwrap().fate, Fate::Refunded);
    for id in ["a", "b", "c", "d"] {
        assert_eq!(balance(&mut l, id), 100, "{id}");
    }
}

#[test]
fn a_false_ranking_pays_nobody() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b", "c"], 2);
    l.act("b", concede(), MONDAY).unwrap();
    l.act("c", concede(), MONDAY).unwrap();
    // Trop court, deux fois le même, un inconnu.
    for order in [&["a"][..], &["a", "a"], &["a", "z"], &[]] {
        l.act("a", ranking(order), MONDAY + 1).unwrap();
        assert_eq!(balance(&mut l, "a"), 50, "{order:?}");
    }
    // Réclamer tout le pot non plus : il était à partager.
    l.act("a", claim(), MONDAY + 2).unwrap();
    assert_eq!(balance(&mut l, "a"), 50);
    l.act("a", ranking(&["a", "b"]), MONDAY + 3).unwrap();
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (148, 102));
}

#[test]
fn everyone_stakes_for_the_same_split() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b"], 3);
    open(&mut l, "c", MONDAY - 7 * DAY);
    l.adjust("c", 100, "", MONDAY).unwrap();
    for wrong in [stake(TABLE, 50), stake_for(2)] {
        let answer = l.act("c", wrong, MONDAY + 1);
        assert_eq!(answer, Err(Refusal::PotClosed));
    }
    let wrong = l.act("c", stake_for(5), MONDAY + 1);
    assert_eq!(wrong, Err(Refusal::BadRequest));
    assert_eq!(balance(&mut l, "c"), 100);
    // À deux, un seul gagne, même avec trois places payées.
    l.act("b", concede(), MONDAY + 2).unwrap();
    l.act("a", ranking(&["a", "b"]), MONDAY + 3).unwrap();
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (150, 50));
}

#[test]
fn an_erased_account_leaves_its_share() {
    let dir = Dir::new();
    let mut l = shared(&dir, &["a", "b", "c"], 2);
    l.act("c", concede(), MONDAY).unwrap();
    l.act("b", Action::Erase, MONDAY + 1).unwrap();
    l.act("a", ranking(&["a", "b"]), MONDAY + 2).unwrap();
    assert_eq!(balance(&mut l, "a"), 148);
    drop(l);
    assert_eq!(balance(&mut dir.ledger(), "a"), 148);
}

fn wager(amount: u32) -> Action {
    Action::Wager {
        table: TABLE.into(),
        amount,
    }
}

/// Une partie hors poker, à 50 Sparks la place.
fn wagered(dir: &Dir, ids: &[&str]) -> Ledger {
    let mut l = dir.ledger();
    for id in ids {
        open(&mut l, id, MONDAY - 7 * DAY);
        l.adjust(id, 100, "", MONDAY).unwrap();
        assert_eq!(fate(&mut l, id, wager(50), MONDAY), Some(Fate::Open));
    }
    l.act(ids[0], playing(ids.len() as u8), MONDAY).unwrap();
    l
}

#[test]
fn a_winning_team_shares_everything() {
    let dir = Dir::new();
    // Plus de monde qu'à une table de poker.
    let ids = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let mut l = wagered(&dir, &ids);
    // « j » s'en va en cours de partie.
    l.act("j", concede(), MONDAY + 60).unwrap();
    let team = ["a", "b", "c"];
    for id in &ids[..8] {
        l.act(id, ranking(&team), MONDAY + 90).unwrap();
        assert_eq!(balance(&mut l, "a"), 50);
    }
    // Le dernier perdant est d'accord lui aussi.
    let lost = l.act("i", ranking(&team), MONDAY + 91).unwrap();
    assert_eq!(lost.stake.unwrap().fate, Fate::Lost);
    drop(l);
    let mut l = dir.ledger();
    for (id, has) in [("a", 217), ("b", 217), ("c", 216), ("d", 50), ("j", 50)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
}

#[test]
fn a_cancelled_game_returns_the_stakes() {
    let dir = Dir::new();
    let mut l = wagered(&dir, &["a", "b", "c"]);
    l.act("a", ranking(&[]), MONDAY + 60).unwrap();
    // Un tricheur ne profite pas de la fermeture.
    l.act("b", ranking(&["b"]), MONDAY + 60).unwrap();
    l.act("c", ranking(&[]), MONDAY + 60).unwrap();
    assert_eq!(balance(&mut l, "b"), 50);
    let end = l.act("b", ranking(&[]), MONDAY + 61).unwrap();
    assert_eq!(end.stake.unwrap().fate, Fate::Refunded);
    for id in ["a", "b", "c"] {
        assert_eq!(balance(&mut l, id), 100, "{id}");
    }
}

#[test]
fn a_loser_who_lies_only_cancels_the_game() {
    let dir = Dir::new();
    let mut l = wagered(&dir, &["a", "b", "c"]);
    for s in [0, 300, 600, 899] {
        l.act("a", ranking(&["a"]), MONDAY + s).unwrap();
        l.act("b", ranking(&["a"]), MONDAY + s).unwrap();
        l.act("c", ranking(&["c"]), MONDAY + s).unwrap();
        assert_eq!(balance(&mut l, "a"), 50);
    }
    let end = l.act("a", ranking(&["a"]), MONDAY + 900).unwrap();
    assert_eq!(end.stake.unwrap().fate, Fate::Refunded);
}

#[test]
fn a_silent_loser_does_not_hold_the_pot() {
    let dir = Dir::new();
    let mut l = wagered(&dir, &["a", "b"]);
    l.act("b", playing(2), MONDAY + 1).unwrap();
    let mut at = |s| fate(&mut l, "a", ranking(&["a"]), MONDAY + s);
    assert_eq!(at(120), Some(Fate::Playing));
    assert_eq!(at(301), Some(Fate::Won));
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (150, 50));
}

#[test]
fn a_game_believed_over_goes_on() {
    let dir = Dir::new();
    let mut l = wagered(&dir, &["a", "b"]);
    l.act("a", ranking(&[]), MONDAY + 1).unwrap();
    // Longtemps après, la partie dure encore : rien n'est rendu.
    for m in 1..=30 {
        for id in ["a", "b"] {
            l.act(id, playing(2), MONDAY + m * 60).unwrap();
        }
    }
    assert_eq!(balance(&mut l, "a"), 50);
    l.act("b", ranking(&["b"]), MONDAY + 1860).unwrap();
    l.act("a", ranking(&["b"]), MONDAY + 1860).unwrap();
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (50, 150));
}

#[test]
fn wagers_stay_small_and_apart() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    for id in ["a", "b"] {
        open(&mut l, id, MONDAY - 7 * DAY);
        l.adjust(id, 500, "", MONDAY).unwrap();
    }
    for wrong in [wager(0), wager(101), stake_for(0)] {
        assert_eq!(l.act("a", wrong, MONDAY), Err(Refusal::BadRequest));
    }
    l.act("a", wager(100), MONDAY).unwrap();
    // Personne ne mise pour un autre partage, ni une fois la partie commencée.
    let other = l.act("b", stake(TABLE, 100), MONDAY);
    assert_eq!(other, Err(Refusal::PotClosed));
    l.act("b", wager(100), MONDAY).unwrap();
    l.act("a", playing(2), MONDAY).unwrap();
    open(&mut l, "c", MONDAY - 7 * DAY);
    l.adjust("c", 500, "", MONDAY).unwrap();
    assert_eq!(l.act("c", wager(100), MONDAY), Err(Refusal::PotClosed));
}

fn rebuy(entry: u8) -> Action {
    Action::Rebuy {
        table: TABLE.into(),
        entry,
    }
}

#[test]
fn a_rebuy_grows_the_pot() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    // Pas avant le début, ni en sautant une recave.
    assert_eq!(l.act("b", rebuy(2), MONDAY), Err(Refusal::PotClosed));
    l.act("a", playing(2), MONDAY).unwrap();
    assert_eq!(l.act("b", rebuy(3), MONDAY), Err(Refusal::PotClosed));
    // Redemander la même ne la paie qu'une fois.
    for _ in 0..2 {
        let stake = l.act("b", rebuy(2), MONDAY).unwrap().stake.unwrap();
        assert_eq!((stake.pot, stake.mine), (150, 100));
        assert_eq!(balance(&mut l, "b"), 0);
    }
    assert_eq!(l.act("b", rebuy(3), MONDAY), Err(Refusal::NotEnough));
    drop(l);
    let mut l = dir.ledger();
    l.act("b", concede(), MONDAY + 60).unwrap();
    assert_eq!(l.act("b", rebuy(3), MONDAY + 60), Err(Refusal::PotClosed));
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (200, 0));
}

#[test]
fn a_refund_returns_every_rebuy() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    l.act("a", playing(2), MONDAY).unwrap();
    l.act("b", rebuy(2), MONDAY).unwrap();
    open(&mut l, "a", MONDAY + 900);
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (100, 100));
}

/// La partie de « a » et « b » a commencé ; « c » a de quoi miser.
fn begun(dir: &Dir) -> Ledger {
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    l.act("a", playing(2), MONDAY).unwrap();
    open(&mut l, "c", MONDAY - 7 * DAY);
    l.adjust("c", 100, "", MONDAY).unwrap();
    l
}

#[test]
fn a_late_player_joins_the_pot() {
    let dir = Dir::new();
    let mut l = begun(&dir);
    // Redemander sa preuve ne mise pas deux fois.
    for _ in 0..2 {
        let state = l.act("c", stake(TABLE, 50), MONDAY + 60).unwrap();
        assert_eq!(state.stake.unwrap().pot, 100);
        assert_eq!(balance(&mut l, "c"), 50);
    }
    // Il ne se confirme pas lui-même.
    l.act("c", playing(3), MONDAY + 61).unwrap();
    assert_eq!(l.act("c", rebuy(2), MONDAY + 61), Err(Refusal::PotClosed));
    // « b » s'en va avant qu'« a » ait vu « c » : la partie continue.
    l.act("b", concede(), MONDAY + 62).unwrap();
    assert_eq!(balance(&mut l, "a"), 50);
    let pot = |s: State| s.stake.unwrap().pot;
    assert_eq!(pot(l.act("a", playing(3), MONDAY + 63).unwrap()), 150);
    // Relu au démarrage, il en fait toujours partie.
    drop(l);
    let mut l = dir.ledger();
    l.act("a", concede(), MONDAY + 300).unwrap();
    assert_eq!(fate(&mut l, "c", claim(), MONDAY + 301), Some(Fate::Won));
    for (id, has) in [("a", 50), ("b", 50), ("c", 200)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
}

#[test]
fn a_stranger_never_weighs_on_the_pot() {
    // Personne ne l'a vu à la table : sa mise lui revient.
    let dir = Dir::new();
    let mut l = begun(&dir);
    l.act("c", stake(TABLE, 50), MONDAY).unwrap();
    for m in 1..=3 {
        l.act("a", playing(2), MONDAY + m * 60).unwrap();
        l.act("b", playing(2), MONDAY + m * 60).unwrap();
    }
    assert_eq!(balance(&mut l, "c"), 100);
    // Il revient et réclame : le vainqueur n'attend pas.
    let now = MONDAY + 200;
    l.act("c", stake(TABLE, 50), now).unwrap();
    l.act("c", claim(), now).unwrap();
    l.act("b", concede(), now).unwrap();
    assert_eq!(fate(&mut l, "a", claim(), now), Some(Fate::Won));
    for (id, has) in [("a", 150), ("b", 50), ("c", 100)] {
        assert_eq!(balance(&mut l, id), has, "{id}");
    }
}

#[test]
fn a_late_stake_comes_back_until_it_counts() {
    let dir = Dir::new();
    let mut l = begun(&dir);
    l.act("c", stake(TABLE, 50), MONDAY).unwrap();
    l.act("c", concede(), MONDAY + 1).unwrap();
    assert_eq!(balance(&mut l, "c"), 100);
    // Comptée, elle reste dans le pot, et qui a perdu ne revient pas avec la même.
    l.act("c", stake(TABLE, 50), MONDAY + 2).unwrap();
    l.act("a", playing(3), MONDAY + 3).unwrap();
    l.act("c", concede(), MONDAY + 4).unwrap();
    assert_eq!(balance(&mut l, "c"), 50);
    let again = l.act("c", stake(TABLE, 50), MONDAY + 5);
    assert_eq!(again, Err(Refusal::PotClosed));
}

fn bring(amount: u32, before: u32) -> Action {
    Action::Bring {
        table: TABLE.into(),
        amount,
        before,
    }
}

fn nets(list: &[(&str, i64)]) -> Vec<(String, i64)> {
    list.iter().map(|(id, n)| (id.to_string(), *n)).collect()
}

fn books(hand: u32, list: &[(&str, i64)]) -> Action {
    Action::Books {
        table: TABLE.into(),
        hand,
        nets: nets(list),
    }
}

fn cash_out(hand: u32, list: &[(&str, i64)]) -> Action {
    Action::CashOut {
        table: TABLE.into(),
        hand,
        nets: nets(list),
    }
}

/// Des comptes de 100 Sparks, qui en apportent 60 à la même table.
fn seated(l: &mut Ledger, ids: &[&str]) {
    for id in ids {
        open(l, id, MONDAY - 7 * DAY);
        l.adjust(id, 100, "", MONDAY).unwrap();
        l.act(id, bring(60, 0), MONDAY).unwrap();
        assert_eq!(balance(l, id), 40);
    }
}

fn has(l: &mut Ledger, all: &[(&str, u32)]) {
    for (id, sparks) in all {
        assert_eq!(balance(l, id), *sparks, "{id}");
    }
}

#[test]
fn a_play_limit_stops_what_i_can_lose_in_a_day() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b"]);
    for id in ["a", "b"] {
        l.adjust(id, 1_000, "", MONDAY).unwrap();
    }
    let play = |l: &mut Ledger, now| open(l, "a", now).play.unwrap();
    assert_eq!(play(&mut l, MONDAY), Default::default());
    // Baisser vaut tout de suite, et la mise déjà posée compte.
    let limit = |n| Action::PlayLimit(n);
    l.act("a", limit(Some(80)), MONDAY).unwrap();
    assert_eq!(play(&mut l, MONDAY).left, Some(30));
    let other = Action::Bring {
        table: "cd".repeat(32),
        amount: 40,
        before: 0,
    };
    let refused = l.act("a", other.clone(), MONDAY);
    assert_eq!(refused, Err(Refusal::PlayedEnough));
    // Une recave aussi est une mise.
    l.act("a", playing(2), MONDAY).unwrap();
    l.act("b", playing(2), MONDAY).unwrap();
    let (table, entry) = (TABLE.to_string(), 2);
    let again = l.act("a", Action::Rebuy { table, entry }, MONDAY);
    assert_eq!(again, Err(Refusal::PlayedEnough));
    // Relever, ou enlever, attend le lendemain ; y renoncer est immédiat.
    l.act("a", limit(None), MONDAY).unwrap();
    let waiting = play(&mut l, MONDAY);
    assert_eq!(waiting.next, Some((None, MONDAY + DAY)));
    assert_eq!(waiting.limit, Some(80));
    l.act("a", limit(Some(60)), MONDAY).unwrap();
    assert_eq!(
        (play(&mut l, MONDAY).limit, play(&mut l, MONDAY).next),
        (Some(60), None)
    );
    l.act("a", limit(Some(500)), MONDAY).unwrap();
    // « b » s'en va : le pot me revient, je n'ai rien perdu. Relu du journal.
    let table = TABLE.to_string();
    l.act("b", Action::Concede { table }, MONDAY).unwrap();
    let table = TABLE.to_string();
    l.act("a", Action::Claim { table }, MONDAY).unwrap();
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(play(&mut l, MONDAY).left, Some(60));
    l.act("a", other, MONDAY).unwrap();
    assert_eq!(play(&mut l, MONDAY).left, Some(20));
    let next = play(&mut l, MONDAY + DAY);
    assert_eq!(
        (next.limit, next.left, next.next),
        (Some(500), Some(500), None)
    );
}

#[test]
fn a_cash_table_pays_what_everyone_confirms() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    seated(&mut l, &["a", "b", "c"]);
    // Une preuve perdue se redonne sans payer deux fois.
    let again = l.act("a", bring(60, 0), MONDAY).unwrap().stake.unwrap();
    assert_eq!((again.mine, again.pot), (60, 60));
    let one = [("a", 25), ("b", -20), ("c", -5)];
    l.act("a", books(1, &one), MONDAY + 10).unwrap();
    // « a » part aussitôt : ses gains attendent l'accord des autres.
    let leaves = |l: &mut Ledger, now| fate(l, "a", cash_out(1, &one), now);
    assert_eq!(leaves(&mut l, MONDAY + 11), Some(Fate::Playing));
    l.act("b", books(1, &one), MONDAY + 12).unwrap();
    has(&mut l, &[("a", 40)]);
    l.act("c", books(1, &one), MONDAY + 13).unwrap();
    assert_eq!(leaves(&mut l, MONDAY + 14), Some(Fate::Cashed));
    has(&mut l, &[("a", 125), ("b", 40), ("c", 40)]);
    // La suite se joue sans lui, avec les mêmes comptes, même après un redémarrage.
    drop(l);
    let mut l = dir.ledger();
    let two = [("a", 25), ("b", 35), ("c", -60)];
    l.act("b", books(2, &two), MONDAY + 20).unwrap();
    l.act("c", cash_out(2, &two), MONDAY + 21).unwrap();
    l.act("b", cash_out(2, &two), MONDAY + 22).unwrap();
    has(&mut l, &[("a", 125), ("b", 135), ("c", 40)]);
    // « c » se recave : la table compte déjà 60 pour lui.
    let stake = l.act("c", bring(40, 60), MONDAY + 30).unwrap().stake;
    assert_eq!(stake.map(|s| (s.mine, s.pot)), Some((100, 40)));
    l.act("c", cash_out(2, &two), MONDAY + 31).unwrap();
    has(&mut l, &[("c", 40)]);
}

#[test]
fn nobody_takes_the_sparks_of_a_cash_table() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    seated(&mut l, &["a", "b"]);
    // « a » invente un gain. « b » dit autre chose, puis plus rien n'avance.
    let lie = [("a", 60), ("b", -60)];
    l.act("a", cash_out(1, &lie), MONDAY + 10).unwrap();
    for m in 0..15 {
        l.act("b", books(1, &[]), MONDAY + 10 + m * 60).unwrap();
        has(&mut l, &[("a", 40), ("b", 40)]);
    }
    // Chacun repart avec ce qui était confirmé.
    l.act("b", books(1, &[]), MONDAY + 910).unwrap();
    has(&mut l, &[("a", 100)]);
    l.act("b", cash_out(0, &[]), MONDAY + 911).unwrap();
    l.act("b", books(1, &[]), MONDAY + 1900).unwrap();
    has(&mut l, &[("a", 100), ("b", 100)]);
}

#[test]
fn impossible_books_are_ignored() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    seated(&mut l, &["a", "b"]);
    // Plus que ce qu'il a, des Sparks sortis de nulle part, un inconnu.
    let wrong: [&[(&str, i64)]; 3] = [
        &[("a", 61), ("b", -61)],
        &[("a", 10), ("b", -5)],
        &[("a", 10), ("z", -10)],
    ];
    for (n, list) in wrong.into_iter().enumerate() {
        for id in ["a", "b"] {
            l.act(id, books(n as u32 + 1, list), MONDAY).unwrap();
        }
    }
    assert_eq!(l.act("a", bring(0, 60), MONDAY), Err(Refusal::BadRequest));
    assert_eq!(l.act("a", bring(41, 60), MONDAY), Err(Refusal::NotEnough));
    assert_eq!(l.act("a", bring(10, 70), MONDAY), Err(Refusal::PotClosed));
    let stake = l.act("a", books(4, &[]), MONDAY).unwrap().stake;
    assert_eq!(stake.map(|s| s.pot), Some(60));
}

#[test]
fn a_player_who_vanishes_gets_the_rest_back() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    seated(&mut l, &["a", "b", "c"]);
    let one = [("a", 30), ("b", -30)];
    for id in ["a", "b", "c"] {
        l.act(id, books(1, &one), MONDAY).unwrap();
    }
    // « b » ne répond plus : les autres continuent, puis il est remboursé.
    let two = [("a", 20), ("b", -30), ("c", 10)];
    for m in 1..=15 {
        for id in ["a", "c"] {
            l.act(id, books(2, &two), MONDAY + m * 60).unwrap();
        }
    }
    has(&mut l, &[("b", 70)]);
    l.act("a", cash_out(2, &two), MONDAY + 960).unwrap();
    l.act("c", cash_out(2, &two), MONDAY + 960).unwrap();
    has(&mut l, &[("a", 120), ("b", 70), ("c", 110)]);
}

#[test]
fn erasing_an_account_keeps_the_cash_table_fair() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    seated(&mut l, &["a", "b", "c"]);
    let one = [("a", 30), ("b", -30)];
    for id in ["a", "b", "c"] {
        l.act(id, books(1, &one), MONDAY).unwrap();
    }
    l.act("b", Action::Erase, MONDAY + 5).unwrap();
    let two = [("a", 35), ("b", -40), ("c", 5)];
    l.act("a", books(2, &two), MONDAY + 6).unwrap();
    l.act("c", cash_out(2, &two), MONDAY + 7).unwrap();
    l.act("a", cash_out(2, &two), MONDAY + 8).unwrap();
    has(&mut l, &[("a", 135), ("c", 105)]);
}

#[test]
fn a_new_account_stakes_what_it_wants() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    l.adjust("a", 5000, "", MONDAY).unwrap();
    let ask = |l: &mut Ledger, n: u8, amount| l.act("a", stake(&room(n), amount), MONDAY);
    assert_eq!(ask(&mut l, 1, 0), Err(Refusal::BadRequest));
    assert_eq!(l.act("a", stake("x", 50), MONDAY), Err(Refusal::BadRequest));
    // Dès le premier jour, sans plafond, à autant de tables qu'on veut.
    for (n, amount) in [(1, 33), (2, 4000), (3, 1), (4, 900), (5, 60)] {
        ask(&mut l, n, amount).unwrap();
    }
    // Il ne reste que six Sparks : on ne mise que ce qu'on a.
    assert_eq!(ask(&mut l, 6, 7), Err(Refusal::NotEnough));
    ask(&mut l, 6, 6).unwrap();
    assert_eq!(balance(&mut l, "a"), 0);
}

#[test]
fn erasing_an_account_leaves_the_pot_to_the_others() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    staked(&mut l, &["a", "b", "c"]);
    l.act("a", playing(3), MONDAY).unwrap();
    l.act("b", Action::Erase, MONDAY + 60).unwrap();
    l.act("c", concede(), MONDAY + 90).unwrap();
    assert_eq!(fate(&mut l, "a", claim(), MONDAY + 91), Some(Fate::Won));
    assert_eq!(balance(&mut l, "a"), 200);
    // Windows ne laisse pas lire un journal ouvert.
    drop(l);
    let journal = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!journal.contains("\"b\""), "{journal}");
    let mut l = dir.ledger();
    l.act("a", Action::Erase, MONDAY + 120).unwrap();
    assert_eq!(balance(&mut l, "c"), 50);
}

fn feedback(text: &str) -> Action {
    Action::Feedback {
        topic: Topic::Idea,
        text: text.into(),
        version: "0.30.0".into(),
        name: "Zoé".into(),
        picture: None,
    }
}

fn illustrated(text: &str, jpeg: &[u8]) -> Action {
    Action::Feedback {
        topic: Topic::Bug,
        text: text.into(),
        version: "0.39.0".into(),
        name: "Tim".into(),
        picture: Some(pack(jpeg)),
    }
}

/// Un JPEG de ce poids, ou ce qui y ressemble assez.
fn jpeg(size: usize) -> Vec<u8> {
    let mut jpeg = vec![0xFF; size];
    jpeg[1] = 0xD8;
    jpeg
}

#[test]
fn a_feedback_pays_once_when_accepted_and_again_when_done() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let state = l
        .act("a", feedback(" Un thème violet, vite ! "), MONDAY)
        .unwrap();
    let mine = &state.feedbacks.unwrap()[0];
    assert_eq!((mine.n, mine.status, state.balance), (1, Status::New, 0));
    assert_eq!(mine.excerpt, "Un thème violet, vite !");
    let mut judge = |status| {
        l.judge(1, status, MONDAY + 60).unwrap();
        l.act("a", Action::Open, MONDAY).unwrap().balance
    };
    assert_eq!(judge(Status::Ignored), 0);
    assert_eq!(judge(Status::Accepted), 50);
    // Un aller-retour ne reprend rien et ne paie pas deux fois.
    assert_eq!(judge(Status::Ignored), 50);
    assert_eq!(judge(Status::Accepted), 50);
    assert_eq!(judge(Status::Done), 150);
    let again = l.judge(1, Status::Done, MONDAY);
    assert_eq!(again.unwrap_err(), Refusal::BadRequest);
    assert!(l.judge(1, Status::New, MONDAY).is_err());
    assert!(l.judge(2, Status::Done, MONDAY).is_err());
    // Traité sans passer par « retenu » : les deux gains d'un coup.
    l.act("a", feedback("Le son grésille"), MONDAY).unwrap();
    l.judge(2, Status::Done, MONDAY + 90).unwrap();
    drop(l);
    let mut l = dir.ledger();
    let state = open(&mut l, "a", MONDAY);
    assert_eq!(state.balance, 300);
    let mine = state.feedbacks.unwrap();
    assert_eq!(mine[0].gains, [(MONDAY + 90, 150)]);
    assert_eq!(mine[1].gains, [(MONDAY + 60, 50), (MONDAY + 60, 100)]);
    let done = l.feedbacks(Status::Done);
    assert_eq!((done.list.len(), done.counts[&Status::Done]), (2, 2));
}

#[test]
fn feedbacks_are_limited_and_never_counted_twice() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let refused = l.act("a", feedback("Sans compte Sparks"), MONDAY);
    assert_eq!(refused, Err(Refusal::NotOpened));
    open(&mut l, "a", MONDAY);
    let long = "é".repeat(FEEDBACK_MAX + 1);
    for bad in ["", "   court   ", "avec un \u{7} caractère", &long] {
        assert_eq!(l.act("a", feedback(bad), MONDAY), Err(Refusal::BadRequest));
    }
    for i in 0..FEEDBACK_DAILY {
        l.act("a", feedback(&format!("Mon idée n° {i}")), MONDAY)
            .unwrap();
    }
    // Le même, renvoyé faute de réponse.
    let state = l.act("a", feedback("Mon idée n° 0"), MONDAY).unwrap();
    assert_eq!(state.feedbacks.unwrap().len(), 10);
    assert_eq!(l.feedbacks(Status::New).list.len(), FEEDBACK_DAILY);
    let more = l.act("a", feedback("Une de trop"), MONDAY);
    assert_eq!(more, Err(Refusal::FeedbackEnough));
    l.act("a", feedback("Une de trop"), MONDAY + DAY).unwrap();
}

#[test]
fn the_top_ranks_useful_feedbacks_before_many() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    assert!(l.feedbacks(Status::New).top.is_empty());
    for id in ["a", "b", "c"] {
        open(&mut l, id, MONDAY);
    }
    // 1 à 3 : a. 4 et 5 : b. 6 : c.
    for (id, n) in [("a", 3), ("b", 2), ("c", 1)] {
        for i in 0..n {
            l.act(id, feedback(&format!("Mon idée n° {i}")), MONDAY)
                .unwrap();
        }
    }
    l.judge(1, Status::Ignored, MONDAY).unwrap();
    l.judge(4, Status::Accepted, MONDAY).unwrap();
    l.judge(6, Status::Done, MONDAY).unwrap();
    // Le même classement sur chaque onglet.
    for status in [Status::New, Status::Done] {
        let top = l.feedbacks(status).top;
        let seen: Vec<_> = top
            .iter()
            .map(|p| (p.id.as_str(), p.sent, p.kept, p.done, p.paid))
            .collect();
        assert_eq!(
            seen,
            [("c", 1, 1, 1, 150), ("b", 2, 1, 0, 50), ("a", 3, 0, 0, 0)]
        );
    }
    // Qui efface son compte quitte le classement.
    l.act("c", Action::Erase, MONDAY).unwrap();
    let top = l.feedbacks(Status::New).top;
    assert_eq!((top.len(), top[0].id.as_str()), (2, "b"));
    // Dix personnes au plus.
    for i in 0..12 {
        let id = format!("d{i}");
        open(&mut l, &id, MONDAY);
        l.act(&id, feedback("Une idée de plus"), MONDAY).unwrap();
    }
    assert_eq!(l.feedbacks(Status::New).top.len(), 10);
}

#[test]
fn erasing_an_account_erases_its_feedbacks() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    open(&mut l, "b", MONDAY);
    l.act("b", feedback("Une idée de b"), MONDAY).unwrap();
    l.act("a", feedback("Mon secret à moi"), MONDAY).unwrap();
    l.judge(2, Status::Accepted, MONDAY).unwrap();
    l.act("a", Action::Erase, MONDAY).unwrap();
    assert!(l.judge(2, Status::Done, MONDAY).is_err());
    // Le numéro effacé ne resservira pas.
    let state = l.act("b", feedback("Une autre idée"), MONDAY).unwrap();
    assert_eq!(state.feedbacks.unwrap()[0].n, 3);
    drop(l);
    let journal = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!journal.contains("secret"), "{journal}");
    assert!(!journal.contains("\"a\""), "{journal}");
    assert_eq!(journal.matches("Zoé").count(), 2, "{journal}");
}

#[test]
fn a_feedback_says_who_wrote_it() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    let mut send = |text: &str, called: &str| {
        let mut action = feedback(text);
        let Action::Feedback { name, .. } = &mut action else {
            unreachable!()
        };
        *name = called.into();
        l.act("a", action, MONDAY).unwrap();
    };
    send("Une première idée", " Zoé\n\u{202E} ");
    send("Une deuxième idée", &"é".repeat(40));
    // Une application d'avant ne dit pas son pseudo : le dernier connu reste au top.
    send("Une troisième idée", "");
    drop(l);
    let seen = dir.ledger().feedbacks(Status::New);
    let names: Vec<&str> = seen.list.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["", &"é".repeat(32), "Zoé"]);
    assert_eq!(seen.top[0].name, "é".repeat(32));
}

#[test]
fn the_longest_feedback_fits_in_a_request() {
    let tim = Person::new();
    for text in ["🔥", "\"", "\n"] {
        let text = format!("a{}z", text.repeat(FEEDBACK_MAX - 2));
        let sent = serde_json::to_vec(&tim.sign(MONDAY, feedback(&text))).unwrap();
        assert!(sent.len() < 16 * 1024, "{}", sent.len());
    }
}

#[test]
fn a_picture_comes_with_a_feedback_and_leaves_with_the_account() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    open(&mut l, "b", MONDAY);
    let png = [b"\x89PNG".as_slice(), &[0; 50]].concat();
    for bad in [png, jpeg(PICTURE_MAX + 1), vec![]] {
        let refused = l.act("a", illustrated("Une capture refusée", &bad), MONDAY);
        assert_eq!(refused, Err(Refusal::BadRequest));
    }
    l.act("a", feedback("Le bouton dépasse"), MONDAY).unwrap();
    assert_eq!(l.picture(1), Err(Refusal::UnknownPicture));
    // Le même texte, avec la capture oubliée : elle ne se perd pas.
    let with = || illustrated("Le bouton dépasse", &jpeg(90));
    l.act("a", with(), MONDAY).unwrap();
    // Renvoyé faute de réponse.
    let state = l.act("a", with(), MONDAY).unwrap();
    assert_eq!(state.feedbacks.unwrap().len(), 2);
    l.act("b", illustrated("La capture de b", &jpeg(80)), MONDAY)
        .unwrap();
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(l.picture(2), Ok(pack(&jpeg(90))));
    l.act("a", Action::Erase, MONDAY).unwrap();
    assert_eq!(l.picture(2), Err(Refusal::UnknownPicture));
    assert_eq!(l.picture(3), Ok(pack(&jpeg(80))));
    let files = std::fs::read_dir(dir.0.join("captures")).unwrap();
    assert_eq!(files.count(), 1);
}

#[test]
fn only_the_latest_pictures_are_kept() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "a", MONDAY);
    for i in 0..=PICTURES_KEPT as u64 {
        let text = format!("Capture n° {i}");
        l.act("a", illustrated(&text, &jpeg(10)), MONDAY + i * DAY)
            .unwrap();
    }
    assert_eq!(l.picture(1), Err(Refusal::UnknownPicture));
    assert!(l.picture(2).is_ok());
    let files = std::fs::read_dir(dir.0.join("captures")).unwrap();
    assert_eq!(files.count(), PICTURES_KEPT);
}

/// Par une vraie connexion : la plus lourde des captures passe par son adresse, et
/// par elle seulement.
#[test]
fn the_heaviest_picture_fits_in_its_request() {
    use std::io::{Read, Write};
    let dir = Dir::new();
    let mut ledger = dir.ledger();
    let tim = Person::new();
    let now = zogmate_registre::now();
    open(&mut ledger, &zogmate_proto::identity_of(&tim.cert), now);
    let seal = Seal::load_or_generate(&dir.0).unwrap();
    let service = std::sync::Arc::new(Service::new(ledger, seal, "x".into()));
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = runtime
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let at = listener.local_addr().unwrap();
    runtime.spawn(zogmate_registre::http::serve(listener, service));
    let text = format!("a{}z", "🔥".repeat(FEEDBACK_MAX - 2));
    let action = illustrated(&text, &jpeg(PICTURE_MAX));
    let body = serde_json::to_vec(&tim.sign(now, action)).unwrap();
    assert!(body.len() < 1_000_000, "{}", body.len());
    let send = |path: &str| {
        let mut stream = std::net::TcpStream::connect(at).unwrap();
        let head = format!(
            "POST {path} HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        // Refusée dès l'en-tête : la suite ne part pas forcément.
        let _ = stream.write_all(&body);
        let mut answer = vec![];
        let _ = stream.read_to_end(&mut answer);
        String::from_utf8_lossy(&answer).into_owned()
    };
    assert!(!send("/sparks/v1").starts_with("HTTP/1.1 200"));
    let answer = send("/sparks/feedback");
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
}

/// Le jour d'ouverture part dans la preuve, sans l'heure. Il ne bouge plus, et une
/// preuve d'avant se lit toujours.
#[test]
fn the_proof_says_since_when() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    assert_eq!(l.unlocked("a").since, None);
    open(&mut l, "a", MONDAY + 5 * 3600);
    let day = Some(MONDAY / DAY);
    assert_eq!(l.unlocked("a").since, day);
    open(&mut l, "a", MONDAY + 400 * DAY);
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(l.unlocked("a").since, day);
    l.act("a", Action::Erase, MONDAY + 401 * DAY).unwrap();
    assert_eq!(l.unlocked("a").since, None);
    let old = r#"{"identity":"a","all":false,"items":[]}"#;
    let old: zogmate_registre::signed::Unlocked = serde_json::from_str(old).unwrap();
    assert_eq!(old.since, None);
}

/// Le badge des premiers va aux comptes ouverts avant l'heure dite, et à eux seuls.
#[test]
fn the_first_accounts_keep_their_badge() {
    use zogmate_registre::rules::ALPHA_UNTIL;
    let dir = Dir::new();
    let mut l = dir.ledger();
    assert!(!l.unlocked("ancien").alpha);
    open(&mut l, "ancien", ALPHA_UNTIL);
    open(&mut l, "nouveau", ALPHA_UNTIL + 1);
    // Revenir plus tard, ou redémarrer le registre, n'y change rien.
    open(&mut l, "ancien", ALPHA_UNTIL + 400 * DAY);
    drop(l);
    let mut l = dir.ledger();
    assert!(l.unlocked("ancien").alpha);
    assert!(!l.unlocked("nouveau").alpha);
    // Effacé puis rouvert, c'est un nouveau compte.
    l.act("ancien", Action::Erase, ALPHA_UNTIL + 401 * DAY)
        .unwrap();
    open(&mut l, "ancien", ALPHA_UNTIL + 402 * DAY);
    assert!(!l.unlocked("ancien").alpha);
    // Une preuve d'avant se lit toujours.
    let old = r#"{"identity":"a","all":false,"items":[]}"#;
    let old: zogmate_registre::signed::Unlocked = serde_json::from_str(old).unwrap();
    assert!(!old.alpha);
}

/// Passé le dernier palier, les étoiles rapportent encore.
#[test]
fn a_season_goes_on_after_the_last_tier() {
    let dir = Dir::new();
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    let mut state = open(&mut l, "a", SEASON);
    let last = rules::TIERS as u32 * rules::TIER_STARS;
    let mut spent = 0;
    for d in 0..rules::SEASON_WEEKS * 7 {
        let before = state.season.unwrap();
        state = challenges(&mut l, "a", SEASON + d * DAY);
        let season = state.season.clone().unwrap();
        let got = u32::from(season.beyond.unwrap().got);
        let due = season.stars.saturating_sub(last) / rules::TIER_STARS;
        assert_eq!(got, due, "{} étoiles", season.stars);
        spent += (got - u32::from(before.beyond.unwrap().got)) * rules::BEYOND;
    }
    let season = state.season.clone().unwrap();
    assert!(season.beyond.unwrap().got > 3);
    assert!(season.rewards.iter().all(|r| r.got));
    let tiers: u32 = season.rewards.iter().map(|r| r.amount).sum();
    let quests = SEASON_DAYS * 3 * rules::QUEST;
    assert_eq!(state.balance, quests + tiers + spent);
    // Rien ne se paie deux fois, même après un redémarrage.
    drop(l);
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    let again = open(&mut l, "a", rules::season_end(0) * DAY - 1);
    assert_eq!((again.balance, again.season), (state.balance, state.season));
    // La saison suivante repart sans rien.
    let next = open(&mut l, "a", rules::season_end(0) * DAY);
    assert_eq!(next.season.unwrap().beyond.unwrap().got, 0);
}

const SEASON_DAYS: u32 = rules::SEASON_WEEKS as u32 * 7;

#[test]
fn the_shop_changes_every_day_and_shows_everything_in_turn() {
    let all = Catalogue::builtin();
    let mut seen = std::collections::BTreeSet::new();
    for day in 20_815..20_815 + 365 {
        let shop = all.shop(day);
        assert_eq!(shop, all.shop(day));
        assert_ne!(shop, all.shop(day + 1));
        assert_eq!(shop.len(), 6);
        assert_eq!(
            shop.iter().collect::<std::collections::BTreeSet<_>>().len(),
            6
        );
        for (family, n) in &shop {
            assert!(zogmate_proto::skin::offered((*family).into(), *n));
            assert!(!zogmate_proto::skin::seasonal((*family).into(), *n));
            assert!(all.price((*family, *n)).unwrap() > 0);
        }
        seen.extend(shop);
    }
    // En un an, tout ce qui se porte et se vend est passé au moins une fois.
    let worn = |(f, _): &(u8, u8)| usize::from(*f) < zogmate_proto::skin::SLOTS.len();
    let sold = all.prices().into_iter().filter(|(i, p)| *p > 0 && worn(i));
    let sold = sold.filter(|((f, n), _)| zogmate_proto::skin::offered((*f).into(), *n));
    for (item, _) in sold {
        assert!(seen.contains(&item), "{item:?}");
    }
}

#[test]
fn the_shop_sells_for_less_and_never_for_more_than_shown() {
    let dir = Dir::new();
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    let all = Catalogue::builtin();
    let shop = open(&mut l, "a", MONDAY).shop.unwrap();
    open(&mut l, "b", MONDAY);
    l.adjust("a", 50_000, "", MONDAY).unwrap();
    assert_eq!(shop.day, MONDAY / DAY);
    let deal = |(item, price), to: Option<&str>| Action::Deal {
        item,
        price,
        to: to.map(String::from),
    };
    let (first, second) = (shop.items[0], shop.items[2]);
    for (item, price) in &shop.items {
        let full = all.price(*item).unwrap();
        assert!(*price < full && *price * 100 >= full * 65, "{price} {full}");
    }
    // Minuit est passé : le prix de la veille ne vaut plus, et rien n'est débité.
    let late = l.act("a", deal(first, None), MONDAY + DAY);
    assert_eq!(late, Err(Refusal::PriceChanged));
    let paid = l.act("a", deal(first, None), MONDAY).unwrap();
    assert_eq!(paid.balance, 50_000 - first.1);
    // Une application d'avant demande sans prix : elle paie celui du jour.
    let paid = l.act("a", Action::Buy(second.0), MONDAY).unwrap();
    assert_eq!(paid.balance, 50_000 - first.1 - second.1);
    // Pour quelqu'un d'autre, le même prix.
    let paid = l.act("a", deal(first, Some("b")), MONDAY).unwrap();
    assert_eq!(paid.balance, 50_000 - 2 * first.1 - second.1);
    assert!(l.unlocked("b").items.contains(&first.0));
    assert_eq!(
        l.act("a", deal(first, Some("b")), MONDAY),
        Err(Refusal::TheyOwnIt)
    );
}

#[test]
fn a_wish_list_is_short_and_forgets_what_is_owned() {
    let dir = Dir::new();
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    open(&mut l, "a", MONDAY);
    let wish = |item, on| Action::Wish { item, on };
    let sold = Catalogue::builtin().prices().into_iter();
    let sold: Vec<_> = sold.filter(|(_, p)| *p > 0).map(|(i, _)| i).collect();
    for item in &sold[..rules::WISHES] {
        l.act("a", wish(*item, true), MONDAY).unwrap();
        l.act("a", wish(*item, true), MONDAY).unwrap();
    }
    assert_eq!(l.unlocked("a").wishes, sold[..rules::WISHES]);
    let more = sold[rules::WISHES];
    assert_eq!(
        l.act("a", wish(more, true), MONDAY),
        Err(Refusal::WishesFull)
    );
    // Reçu : il quitte la liste, et laisse sa place.
    l.give("a", sold[0], MONDAY).unwrap();
    assert_eq!(l.unlocked("a").wishes, sold[1..rules::WISHES]);
    assert_eq!(
        l.act("a", wish(sold[0], true), MONDAY),
        Ok(open(&mut l, "a", MONDAY))
    );
    l.act("a", wish(more, true), MONDAY).unwrap();
    l.act("a", wish(sold[1], false), MONDAY).unwrap();
    // Un objet gratuit, ou inconnu, ne se souhaite pas.
    assert_eq!(
        l.act("a", wish((0, 1), true), MONDAY),
        Err(Refusal::AlreadyOwned)
    );
    assert_eq!(
        l.act("a", wish((0, 250), true), MONDAY),
        Err(Refusal::UnknownItem)
    );
    let kept = l.unlocked("a").wishes;
    drop(l);
    let mut l = Ledger::open(&dir.journal(), Catalogue::builtin()).unwrap();
    assert_eq!(l.unlocked("a").wishes, kept);
    l.act("a", Action::Erase, MONDAY).unwrap();
    // Windows refuse de lire un journal que le registre tient encore.
    drop(l);
    assert!(std::fs::read_to_string(dir.journal()).unwrap().is_empty());
}

fn history(l: &mut Ledger, id: &str, now: u64) -> Vec<(i64, What)> {
    let moves = l.act(id, Action::History, now).unwrap().moves;
    moves.into_iter().map(|m| (m.change, m.what)).collect()
}

#[test]
fn the_history_tells_every_move_and_adds_up() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    let later = MONDAY + 8 * DAY;
    for id in ["a", "b"] {
        open(&mut l, id, MONDAY);
        l.adjust(id, 1_000, "", MONDAY).unwrap();
    }
    talk(&mut l, &[("a", 1)], MONDAY, 10, false);
    l.act("a", Action::Buy((2, 1)), later).unwrap();
    give(&mut l, "a", "b", 30, later).unwrap();
    give(&mut l, "b", "a", 7, later).unwrap();
    let to = "b".to_string();
    l.act("a", Action::Gift { to, item: (1, 2) }, later)
        .unwrap();
    l.act("a", stake(TABLE, 20), later).unwrap();
    let table = TABLE.to_string();
    l.act("a", Action::Unstake { table }, later).unwrap();
    let mine = history(&mut l, "a", later);
    let price = |item| {
        let prices = l.prices();
        i64::from(prices.iter().find(|(i, _)| *i == item).unwrap().1)
    };
    let offered = What::Offered {
        to: "b".into(),
        items: vec![(1, 2)],
    };
    assert_eq!(
        mine,
        [
            (1_000, What::Adjusted),
            (10, What::Gain(Gain::Voice)),
            (-price((2, 1)), What::Bought((2, 1))),
            (-30, What::Sent("b".into())),
            (7, What::Received("b".into())),
            (-price((1, 2)), offered),
            (-20, What::Bet),
            (20, What::Refunded),
        ]
    );
    let state = open(&mut l, "a", later);
    let sum: i64 = mine.iter().map(|(n, _)| n).sum();
    assert_eq!(sum, i64::from(state.balance));
    // Il ne voyage que si on le demande.
    assert!(state.history && state.moves.is_empty());
    // Relu depuis le journal, il est le même.
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(history(&mut l, "a", later), mine);
    // L'autre personne efface son compte : le don reste, sans son identité.
    l.act("b", Action::Erase, later).unwrap();
    let after = history(&mut l, "a", later);
    assert_eq!(after.len(), mine.len());
    assert_eq!(after[3], (-30, What::Sent(String::new())));
    assert_eq!(after[4], (7, What::Received(String::new())));
}

fn invite(code: &str, from: Origin) -> Action {
    let code = code.to_string();
    Action::Invite { code, from }
}

/// Un créateur, son code TOMAZKI, et un nouveau qui le donne.
fn with_creator(l: &mut Ledger, monthly: u32) {
    open(l, "star", MONDAY);
    l.make_creator("Tomazki", "star", (1, 2), monthly, MONDAY)
        .unwrap();
}

#[test]
fn a_creator_code_pays_both_once_the_newcomer_stays() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 100);
    open(&mut l, "new", MONDAY);
    let s = l
        .act("new", invite("tomazki", Origin::Store), MONDAY)
        .unwrap();
    // L'objet tout de suite, et aucun Spark.
    assert_eq!((s.balance, s.presents.len()), (0, 1));
    assert!(l.unlocked("new").items.contains(&(1, 2)));
    assert_eq!(s.invited.unwrap().name, "TOMAZKI");
    let again = l.act("new", invite("TOMAZKI", Origin::Store), MONDAY);
    assert_eq!(again, Err(Refusal::AlreadyInvited));
    for d in 0..2 {
        talk(&mut l, &[("new", 1)], MONDAY + d * DAY, 12, false);
    }
    assert_eq!(balance(&mut l, "star"), 0);
    // Le troisième jour, sans jamais croiser le créateur.
    talk(&mut l, &[("new", 1)], MONDAY + 2 * DAY, 12, false);
    assert_eq!(balance(&mut l, "star"), 150);
    assert_eq!(balance(&mut l, "new"), 3 * 10 + 150);
    talk(&mut l, &[("new", 1)], MONDAY + 3 * DAY, 12, false);
    assert_eq!(balance(&mut l, "star"), 150);
    drop(l);
    // Tout se retrouve en relisant le journal.
    let mut l = dir.ledger();
    let state = open(&mut l, "star", MONDAY + 3 * DAY);
    let mine = &state.creator[0];
    assert_eq!((mine.total.joined, mine.total.stayed), (1, 1));
    assert_eq!((mine.total.store, mine.total.creator), (1, 150));
    assert!(open(&mut l, "new", MONDAY).invited.unwrap().paid);
    let all = l.creators(MONDAY + 3 * DAY);
    assert_eq!((all[0].active, all[0].months.len()), (1, 1));
    // Un nouveau qui part ne fausse pas les chiffres, et son nom disparaît.
    l.act("new", Action::Erase, MONDAY + 4 * DAY).unwrap();
    assert_eq!(l.creators(MONDAY)[0].total.stayed, 1);
    // Le créateur non plus : son code se ferme de lui-même.
    l.act("star", Action::Erase, MONDAY + 4 * DAY).unwrap();
    assert!(!l.shares("TOMAZKI"));
    // Sous Windows, le journal ne se lit pas tant que le registre le tient.
    drop(l);
    let written = std::fs::read_to_string(dir.journal()).unwrap();
    assert!(!written.contains("\"star\""));
    assert!(!dir.ledger().shares("TOMAZKI"));
}

#[test]
fn a_creator_code_and_a_sponsor_add_up() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 100);
    let friend = open(&mut l, "ami", MONDAY).sponsor_code;
    open(&mut l, "new", MONDAY + 60);
    for code in ["TOMAZKI", &friend] {
        l.act("new", invite(code, Origin::Other), MONDAY + 60)
            .unwrap();
    }
    for d in 0..3 {
        let both = [("ami", 1), ("new", 1)];
        talk(&mut l, &both, MONDAY + 120 + d * DAY, 12, false);
    }
    assert_eq!(balance(&mut l, "new"), 30 + 150 + 100);
    assert_eq!(balance(&mut l, "ami"), 30 + 150);
    assert_eq!(balance(&mut l, "star"), 150);
}

#[test]
fn a_creator_is_capped_each_month_but_newcomers_are_not() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 1);
    for id in ["a", "b"] {
        open(&mut l, id, MONDAY);
        l.act(id, invite("TOMAZKI", Origin::Direct), MONDAY)
            .unwrap();
    }
    for d in 0..3 {
        let both = [("a", 1), ("b", 2)];
        talk(&mut l, &both, MONDAY + d * DAY, 12, false);
    }
    assert_eq!(balance(&mut l, "star"), 150);
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "b")), (180, 180));
    let total = l.creators(MONDAY)[0].total;
    assert_eq!((total.stayed, total.rewarded, total.direct), (2, 1, 2));
}

#[test]
fn a_creator_code_closes_then_stops() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 100);
    for id in ["a", "b", "late"] {
        open(&mut l, id, MONDAY);
    }
    let code = || invite("TOMAZKI", Origin::Other);
    l.act("a", code(), MONDAY).unwrap();
    let own = l.act("star", code(), MONDAY);
    assert_eq!(own, Err(Refusal::UnknownCode));
    let late = l.act("late", code(), MONDAY + 8 * DAY);
    assert_eq!(late, Err(Refusal::TooLateForSponsor));
    l.set_creator("TOMAZKI", Door::Stopped, 100, MONDAY)
        .unwrap();
    assert_eq!(l.act("b", code(), MONDAY), Err(Refusal::CodeExpired));
    for d in 0..3 {
        talk(&mut l, &[("a", 1)], MONDAY + d * DAY, 12, false);
    }
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "star")), (30, 0));
    // Fermé : ceux déjà inscrits touchent leur gain au vocal suivant.
    l.set_creator("TOMAZKI", Door::Closed, 100, MONDAY).unwrap();
    talk(&mut l, &[("a", 1)], MONDAY + 3 * DAY, 12, false);
    // Avec le bonus des quatre jours de la semaine.
    assert_eq!((balance(&mut l, "a"), balance(&mut l, "star")), (220, 150));
}

#[test]
fn creator_names_are_plain_and_unique() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 100);
    let sponsor = open(&mut l, "b", MONDAY).sponsor_code;
    let mut make = |name: &str, item| l.make_creator(name, "b", item, 100, MONDAY);
    // « O » et « 0 » se lisent pareil : un seul des deux noms existe.
    for taken in ["TOMAZKI", "T0MAZK1", &sponsor] {
        assert_eq!(make(taken, (1, 2)), Err(Refusal::NameTaken), "{taken}");
    }
    for bad in ["ab", "nom trop long pour tenir", "été26", "a-b-c"] {
        assert_eq!(make(bad, (1, 2)), Err(Refusal::BadRequest), "{bad}");
    }
    // Ni gratuit, ni trop cher.
    for item in [(1, 1), (3, 1)] {
        assert_eq!(make("BRAISE", item), Err(Refusal::UnknownItem));
    }
    make("BRAISE", (1, 2)).unwrap();
    assert_eq!(make("BRAISE2", (1, 2)), Err(Refusal::HasCreatorCode));
}

#[test]
fn the_site_counts_a_visitor_once_a_day() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    with_creator(&mut l, 100);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let seal = || Seal::load_or_generate(&dir.0).unwrap();
    let start = |l: Ledger| {
        let service = std::sync::Arc::new(Service::new(l, seal(), "cle".into()));
        let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"));
        let listener = listener.unwrap();
        let at = listener.local_addr().unwrap();
        let held = std::sync::Arc::downgrade(&service);
        (
            at,
            held,
            runtime.spawn(zogmate_registre::http::serve(listener, service)),
        )
    };
    let click = |at, code: &str, to: &str, browser: &str| {
        use std::io::{Read, Write};
        let body = format!(r#"{{"code":"{code}","to":"{to}"}}"#);
        let mut stream = std::net::TcpStream::connect(at).unwrap();
        let length = body.len();
        write!(
            stream,
            "POST /sparks/clic HTTP/1.1\r\nUser-Agent: {browser}\r\nContent-Length: {length}\r\n\r\n{body}"
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        assert!(answer.contains("Access-Control-Allow-Origin: *"));
        answer.split(' ').nth(1).unwrap().to_string()
    };
    let (at, held, task) = start(l);
    for (to, browser) in [
        ("visit", "a"),
        ("visit", "a"),
        ("visit", "b"),
        ("store", "a"),
        ("browser", "b"),
    ] {
        assert_eq!(click(at, "tomazki", to, browser), "200");
    }
    assert_eq!(click(at, "INCONNU", "visit", "a"), "404");
    assert_eq!(click(at, "TOMAZKI", "ailleurs", "a"), "400");
    task.abort();
    let _ = runtime.block_on(task);
    // Une dernière connexion peut encore tenir le journal.
    while held.strong_count() > 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // Les totaux survivent à un redémarrage, sans adresse ni navigateur.
    let written = std::fs::read_to_string(dir.0.join("clics.json")).unwrap();
    assert!(!written.contains("127.0.0.1"));
    let (at, _held, _task) = start(dir.ledger());
    let (status, all) =
        zogmate_registre::http::order(at, "cle", &zogmate_registre::http::Admin::Creators).unwrap();
    let months = all[0]["months"].as_array().unwrap();
    let clicks = &months.last().unwrap()["clicks"];
    assert_eq!(status, 200);
    assert_eq!(
        (clicks["visit"].as_u64(), clicks["store"].as_u64()),
        (Some(2), Some(1))
    );
    assert_eq!(clicks["browser"].as_u64(), Some(1));
}

/// Un compte avec de quoi acheter.
fn rich(l: &mut Ledger, now: u64) {
    open(l, "a", now);
    l.adjust("a", 5_000, "", now).unwrap();
}

fn give_back(l: &mut Ledger, item: (u8, u8), now: u64) -> Result<u32, Refusal> {
    l.act("a", Action::Return(item), now).map(|s| s.balance)
}

#[test]
fn an_unworn_purchase_is_returned_for_fourteen_days() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    rich(&mut l, MONDAY);
    let s = l.act("a", Action::Buy((1, 2)), MONDAY).unwrap();
    let returns = s.returns.unwrap();
    assert_eq!((returns.left, returns.purchases.len()), (3, 1));
    assert_eq!(returns.purchases[0].until, MONDAY + 14 * DAY);
    l.act("a", Action::Buy((2, 1)), MONDAY).unwrap();
    let last = MONDAY + 14 * DAY - 1;
    // Relu depuis le journal, il se rend toujours.
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(l.overview(last).days.last().unwrap().1.spent, 0);
    let before = balance(&mut l, "a");
    assert_eq!(give_back(&mut l, (1, 2), last), Ok(before + 100));
    assert_eq!(l.unlocked("a").items, vec![(2, 1)]);
    // Ni deux fois, ni un jour trop tard, ni ce qui n'a jamais été acheté.
    let refused = Err(Refusal::NotReturnable);
    assert_eq!(give_back(&mut l, (1, 2), last), refused);
    assert_eq!(give_back(&mut l, (2, 1), last + 1), refused);
    assert_eq!(give_back(&mut l, (9, 9), last), refused);
    let s = open(&mut l, "a", last + 1);
    assert!(s.returns.unwrap().purchases.is_empty());
    let mine = history(&mut l, "a", last);
    assert_eq!(mine.last(), Some(&(100, What::Returned(vec![(1, 2)]))));
    // Le jour de l'achat, il ne reste que l'autre objet de dépensé.
    let days = l.overview(last).days;
    let spent: u64 = days.iter().map(|(_, t)| t.spent).sum();
    assert_eq!(spent, 250);
    let (now, items) = (balance(&mut l, "a"), l.unlocked("a").items);
    drop(l);
    let mut l = dir.ledger();
    assert_eq!((balance(&mut l, "a"), l.unlocked("a").items), (now, items));
}

#[test]
fn a_worn_purchase_is_returned_within_the_hour() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    rich(&mut l, MONDAY);
    let worn = |l: &mut Ledger, items: &[(u8, u8)], now| {
        let s = l.act("a", Action::Worn(items.to_vec()), now).unwrap();
        s.returns.unwrap().purchases
    };
    l.act("a", Action::Buy((1, 2)), MONDAY).unwrap();
    // Ce qui n'est pas un achat ne compte pas, et n'écrit rien.
    let size = || std::fs::metadata(dir.journal()).unwrap().len();
    let before = size();
    assert!(!worn(&mut l, &[(2, 1), (9, 9)], MONDAY)[0].worn);
    assert_eq!(size(), before);
    let seen = worn(&mut l, &[(1, 2)], MONDAY + 60);
    assert_eq!((seen[0].worn, seen[0].until), (true, MONDAY + 3_600));
    let after = size();
    worn(&mut l, &[(1, 2)], MONDAY + 120);
    assert_eq!(size(), after);
    drop(l);
    let mut l = dir.ledger();
    assert!(give_back(&mut l, (1, 2), MONDAY + 3_599).is_ok());
    // Racheté, il est de nouveau jamais porté.
    l.act("a", Action::Buy((1, 2)), MONDAY + DAY).unwrap();
    let two = MONDAY + 3 * DAY;
    assert!(worn(&mut l, &[(1, 2)], two).is_empty());
    let refused = Err(Refusal::NotReturnable);
    assert_eq!(give_back(&mut l, (1, 2), two), refused);
}

#[test]
fn a_pack_is_returned_whole_at_the_price_paid() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    rich(&mut l, MONDAY);
    let before = balance(&mut l, "a");
    let s = l.act("a", Action::Pack(1), MONDAY).unwrap();
    let pack = &s.returns.unwrap().purchases[0];
    assert_eq!((pack.items.len(), pack.price), (2, 250));
    drop(l);
    let mut l = dir.ledger();
    // Porter un seul de ses objets suffit.
    l.act("a", Action::Worn(vec![(2, 1)]), MONDAY).unwrap();
    let late = MONDAY + 3_600;
    assert_eq!(give_back(&mut l, (1, 2), late), Err(Refusal::NotReturnable));
    assert_eq!(give_back(&mut l, (1, 2), late - 1), Ok(before));
    assert!(l.unlocked("a").items.is_empty());
}

#[test]
fn returns_stop_at_three_a_month_and_skip_gifts() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    rich(&mut l, MONDAY);
    for left in (0..3).rev() {
        l.act("a", Action::Buy((1, 2)), MONDAY).unwrap();
        let s = l.act("a", Action::Return((1, 2)), MONDAY).unwrap();
        assert_eq!(s.returns.unwrap().left, left);
    }
    l.act("a", Action::Buy((1, 2)), MONDAY).unwrap();
    let refused = Err(Refusal::ReturnedEnough);
    assert_eq!(give_back(&mut l, (1, 2), MONDAY), refused);
    // Le mois suivant repart de zéro.
    let month = rules::month_of(MONDAY / DAY);
    let next = (1..32).map(|d| MONDAY + d * DAY);
    let mut next = next.filter(|t| rules::month_of(t / DAY) != month);
    let next = next.next().unwrap();
    l.act("a", Action::Buy((2, 1)), next).unwrap();
    assert!(give_back(&mut l, (2, 1), next).is_ok());
    // Un cadeau ne se rend d'aucun côté, ni un objet repris par l'administrateur.
    let later = next + 8 * DAY;
    open(&mut l, "b", later);
    gift_at(&mut l, "b", (2, 1), later);
    let refused = Err(Refusal::NotReturnable);
    assert_eq!(give_back(&mut l, (2, 1), later), refused);
    let theirs = l.act("b", Action::Return((2, 1)), later);
    assert_eq!(theirs, Err(Refusal::NotReturnable));
    l.act("a", Action::Buy((2, 1)), later).unwrap();
    l.take("a", (2, 1), later).unwrap();
    assert_eq!(give_back(&mut l, (2, 1), later), refused);
}

fn gift_at(l: &mut Ledger, to: &str, item: (u8, u8), now: u64) {
    let to = to.to_string();
    l.act("a", Action::Gift { to, item }, now).unwrap();
}

/// Les badges suivent ce que le registre compte, et rien ne se perd au redémarrage.
#[test]
fn badges_follow_what_is_counted() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    assert!(open(&mut l, "ana", MONDAY).badges);
    open(&mut l, "bob", MONDAY);
    assert!(l.unlocked("ana").badges.is_empty());
    for first in [First::Server, First::Flame, First::Friend, First::Call] {
        l.act("ana", Action::First(first), MONDAY).unwrap();
    }
    assert_eq!(l.unlocked("ana").badges, [12, 13, 14, 15]);
    for first in [First::Backup, First::Host] {
        l.act("ana", Action::First(first), MONDAY).unwrap();
    }
    // Les six premiers donnent le septième.
    assert_eq!(l.unlocked("ana").badges, [12, 13, 14, 15, 16, 17, 18]);

    // Dix jours de vocal, à cinq.
    for day in 0..10 {
        let from = MONDAY + day * DAY;
        for minute in 0..12 {
            let beat = beat(1, false, false, 5);
            l.act("bob", beat, from + minute * 60).unwrap();
        }
    }
    assert_eq!(l.unlocked("bob").badges, [19, 23]);

    // Un feedback envoyé ne suffit pas : il faut qu'il soit retenu.
    let idea = Action::Feedback {
        topic: Topic::Idea,
        text: "Une idée qui tient debout".into(),
        version: "1".into(),
        name: String::new(),
        picture: None,
    };
    l.act("bob", idea, MONDAY).unwrap();
    assert!(!l.unlocked("bob").badges.contains(&38));
    l.judge(1, Status::Accepted, MONDAY).unwrap();
    assert!(l.unlocked("bob").badges.contains(&38));

    let before = [l.unlocked("ana"), l.unlocked("bob")];
    drop(l);
    let l = dir.ledger();
    assert_eq!([l.unlocked("ana"), l.unlocked("bob")], before);
}

/// Une partie ne compte qu'une fois, et le registre n'en garde pas plus qu'il n'en faut.
#[test]
fn wins_count_once_per_game() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "ana", MONDAY);
    let won = |game, n: usize| Action::Won {
        game,
        table: format!("{n:064x}"),
    };
    for _ in 0..WINS + 5 {
        l.act("ana", won(Game::Poker, 1), MONDAY).unwrap();
    }
    assert!(l.unlocked("ana").badges.is_empty());
    for n in 0..WINS {
        l.act("ana", won(Game::Poker, n), MONDAY).unwrap();
    }
    assert_eq!(l.unlocked("ana").badges, [34]);
    let size = std::fs::metadata(dir.journal()).unwrap().len();
    l.act("ana", won(Game::Poker, 99), MONDAY).unwrap();
    assert_eq!(std::fs::metadata(dir.journal()).unwrap().len(), size);
    // Une victoire à chacun des quatre jeux.
    for game in [Game::Draw, Game::Refuge, Game::Wolves] {
        l.act("ana", won(game, 1), MONDAY).unwrap();
    }
    assert_eq!(l.unlocked("ana").badges, [34, 37]);
    let odd = Action::Won {
        game: Game::Draw,
        table: "chez moi".into(),
    };
    assert_eq!(l.act("ana", odd, MONDAY), Err(Refusal::BadRequest));
}

/// Je choisis six badges au plus, et la preuve les donne dans mon ordre.
#[test]
fn everyone_chooses_the_badges_they_show() {
    let dir = Dir::new();
    let mut l = dir.ledger();
    open(&mut l, "ana", MONDAY);
    for wrong in [vec![1; 2], vec![0], vec![55], (1..=7).collect()] {
        let refused = l.act("ana", Action::Show(wrong), MONDAY);
        assert_eq!(refused, Err(Refusal::BadRequest));
    }
    l.act("ana", Action::Show(vec![54, 12, 3]), MONDAY).unwrap();
    drop(l);
    let mut l = dir.ledger();
    assert_eq!(l.unlocked("ana").shown, [54, 12, 3]);
    l.act("ana", Action::Show(vec![]), MONDAY).unwrap();
    assert!(l.unlocked("ana").shown.is_empty());
    // Mon compte effacé, le journal n'en garde rien.
    l.act("ana", Action::Show(vec![54]), MONDAY).unwrap();
    l.act("ana", Action::Erase, MONDAY).unwrap();
    // Windows ne laisse pas lire un journal ouvert.
    drop(l);
    assert!(
        !std::fs::read_to_string(dir.journal())
            .unwrap()
            .contains("ana")
    );
}

/// La preuve la plus longue possible passe encore par les serveurs.
#[test]
fn the_longest_proof_still_fits() {
    let items = (Catalogue::builtin().prices().into_iter()).map(|(i, _)| i);
    let owned = zogmate_registre::signed::Unlocked {
        identity: "f".repeat(64),
        all: false,
        items: items.collect(),
        since: Some(20_811),
        alpha: true,
        badges: (12..54).collect(),
        shown: (48..54).collect(),
        wishes: vec![],
    };
    let body = serde_json::to_string(&owned).unwrap();
    assert!(
        body.len() <= zogmate_proto::sparks::MAX_PROOF,
        "{}",
        body.len()
    );
}

fn keep(place: u8, sealed: &[u8], fresh: bool) -> Action {
    Action::KeepRescue {
        place: room(place),
        sealed: rescue::pack(sealed),
        fresh,
    }
}

fn seek(s: &Service, place: u8, from: IpAddr) -> (u16, serde_json::Value) {
    let place = room(place);
    let asked = serde_json::to_vec(&rescue::Seek { place }).unwrap();
    let (status, mut reply) = s.seek(&asked, from, MONDAY);
    (status, reply["sealed"].take())
}

#[test]
fn a_rescue_copy_comes_back_without_any_account() {
    let dir = Dir::new();
    let (s, _) = service(&dir);
    let (tim, eve) = (Person::new(), Person::new());
    assert_eq!(seek(&s, 1, HOME).0, 404);
    // Sans compte Sparks : qui les refuse y a droit aussi.
    assert_eq!(
        send(&s, &tim.sign(MONDAY, keep(1, b"un", true)), MONDAY).0,
        200
    );
    assert_eq!(seek(&s, 1, HOME), (200, rescue::pack(b"un").into()));
    // Remise à jour, puis relue par un registre relancé.
    assert_eq!(
        send(&s, &tim.sign(MONDAY, keep(1, b"deux", false)), MONDAY).0,
        200
    );
    drop(s);
    let (s, _) = service(&dir);
    assert_eq!(seek(&s, 1, HOME), (200, rescue::pack(b"deux").into()));
    // La place d'un autre ne se prend pas.
    assert_eq!(
        send(&s, &eve.sign(MONDAY, keep(1, b"eve", true)), MONDAY).0,
        400
    );
    assert_eq!(seek(&s, 1, HOME), (200, rescue::pack(b"deux").into()));
}

#[test]
fn a_new_rescue_code_replaces_the_old_one_everywhere() {
    let dir = Dir::new();
    let (s, _) = service(&dir);
    let tim = Person::new();
    let put = |s: &Service, action| {
        let (status, reply) = send(s, &tim.sign(MONDAY, action), MONDAY);
        (status, reply["error"].as_str().map(str::to_string))
    };
    let replaced = (409, Some("rescue_replaced".to_string()));
    assert_eq!(put(&s, keep(1, b"un", true)).0, 200);
    assert_eq!(put(&s, keep(2, b"deux", true)).0, 200);
    assert_eq!(seek(&s, 1, HOME).0, 404);
    // Un appareil resté à l'ancien code ne le remet pas.
    assert_eq!(put(&s, keep(1, b"un", false)), replaced);
    assert_eq!(seek(&s, 2, HOME).0, 200);
    // Supprimée, elle ne revient pas non plus, même après un redémarrage.
    assert_eq!(put(&s, Action::DropRescue).0, 200);
    assert_eq!(seek(&s, 2, HOME).0, 404);
    drop(s);
    let (s, _) = service(&dir);
    assert_eq!(put(&s, keep(2, b"deux", false)), replaced);
    assert_eq!(std::fs::read_dir(dir.0.join("secours")).unwrap().count(), 1);
    assert_eq!(put(&s, keep(3, b"trois", true)).0, 200);
    assert_eq!(seek(&s, 3, HOME).0, 200);
}

#[test]
fn rescue_codes_cannot_be_guessed_nor_fill_the_disk() {
    let dir = Dir::new();
    let (s, _) = service(&dir);
    let tim = Person::new();
    let heavy = vec![7; rescue::WEIGHT + 1];
    assert_eq!(
        send(&s, &tim.sign(MONDAY, keep(1, &heavy, true)), MONDAY).0,
        400
    );
    let bad = Action::KeepRescue {
        place: "../journal.jsonl".into(),
        sealed: rescue::pack(b"x"),
        fresh: true,
    };
    assert_eq!(send(&s, &tim.sign(MONDAY, bad), MONDAY).0, 400);
    for _ in 0..rescue::NEW_PER_DAY {
        let one = Person::new();
        let place = zogmate_proto::identity_of(&one.cert);
        let (sealed, fresh) = (rescue::pack(b"x"), true);
        let action = Action::KeepRescue {
            place,
            sealed,
            fresh,
        };
        assert_eq!(send(&s, &one.sign(MONDAY, action), MONDAY).0, 200);
    }
    assert_eq!(
        send(&s, &tim.sign(MONDAY, keep(1, b"x", true)), MONDAY).0,
        429
    );
    for _ in 0..rescue::MISSES_PER_DAY {
        assert_eq!(seek(&s, 9, HOME).0, 404);
    }
    assert_eq!(seek(&s, 9, HOME).0, 429);
    let other = IpAddr::V4(Ipv4Addr::new(198, 51, 100, 1));
    assert_eq!(seek(&s, 9, other).0, 404);
}

#[test]
fn a_full_size_rescue_copy_goes_through() {
    use std::io::{Read, Write};
    let dir = Dir::new();
    let (s, _) = service(&dir);
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let listener = runtime.block_on(tokio::net::TcpListener::bind("127.0.0.1:0"));
    let listener = listener.unwrap();
    let at = listener.local_addr().unwrap();
    runtime.spawn(zogmate_registre::http::serve(
        listener,
        std::sync::Arc::new(s),
    ));
    let copy = keep(1, &vec![7; rescue::WEIGHT], true);
    let signed = Person::new().sign(zogmate_registre::now(), copy);
    let post = |path: &str, body: &[u8]| {
        let mut stream = std::net::TcpStream::connect(at).unwrap();
        let length = body.len();
        write!(
            stream,
            "POST {path} HTTP/1.1\r\nContent-Length: {length}\r\n\r\n"
        )
        .unwrap();
        let _ = stream.write_all(body);
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    };
    let sent = post("/sparks/secours", &serde_json::to_vec(&signed).unwrap());
    assert!(sent.starts_with("HTTP/1.1 200"), "{sent}");
    let asked = format!(r#"{{"place":"{}"}}"#, room(1));
    let found = post("/sparks/secours/ouvrir", asked.as_bytes());
    assert!(found.contains(&rescue::pack(&vec![7; rescue::WEIGHT])));
}

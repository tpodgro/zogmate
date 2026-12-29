//! Les bruitages d'un jeu : ce qui vient de se passer à la table, en comparant ce
//! qu'on voyait et ce qu'on voit. `web/styles.js` fait la même chose, avec les mêmes
//! noms, ceux de `assets/jeux/styles.json`.

use std::cmp::Ordering;
use zogmate_proto::games::{
    Card, DrawPhase, DrawView, Felt, HIDDEN, Move, PokerView, Stage, Status, Table,
};
use zogmate_proto::refuge::{RefugePhase, RefugeView, Trick};
use zogmate_proto::wolves::{Fate, WolfPhase, WolvesView};

/// Les dernières secondes s'entendent.
const LAST: u32 = 5;
/// Au poker, le timer part plus tôt : dix secondes avant la fin, ou à la moitié du
/// temps quand il est court.
const TIMER: u32 = 10;
/// Son battement double tout à la fin.
const URGENT: u32 = 2;

/// Une table, avec ce que le poker y ajoute.
pub type Seen<'a> = (&'a Table, &'a Felt);

/// Ce qu'on entend en passant d'une vue à l'autre, dans l'ordre.
pub fn heard((before, then): Seen, (now, felt): Seen) -> Vec<&'static str> {
    let me = now.me.map(usize::from);
    let started = before.stage == Stage::Waiting && now.stage != Stage::Waiting;
    let mut out = vec![];
    if started {
        out.push("debut");
    }
    match (&before.stage, &now.stage) {
        (Stage::Waiting, Stage::Waiting) => {
            if now.seats.len() > before.seats.len() {
                out.push("rejoint");
            } else if now.seats.len() < before.seats.len() {
                out.push("quitte");
            }
            let paid = |t: &Table| t.seats.iter().filter(|s| s.paid).count();
            if paid(now) > paid(before) || felt.brought > then.brought {
                out.push("jetons");
            }
        }
        (Stage::Over(_), Stage::Over(_)) => {}
        (_, Stage::Over(order)) => {
            let won = me.is_some() && order.first().map(|i| usize::from(*i)) == me;
            out.push(if won { "victoire" } else { "fin" });
        }
        (Stage::Draw(b), Stage::Draw(n)) => draw(Some(b), n, me, &mut out),
        (_, Stage::Draw(n)) => draw(None, n, me, &mut out),
        (Stage::Poker(b), Stage::Poker(n)) => {
            let sum = |f: &Felt| f.coming.iter().sum::<u32>();
            if felt.brought > then.brought || sum(felt) > sum(then) {
                out.push("jetons");
            }
            poker(b, n, me, &mut out);
        }
        (_, Stage::Poker(n)) => {
            out.push("distribue");
            if n.turn.is_some() && n.turn == now.me {
                out.push("a_toi");
            }
        }
        (Stage::Refuge(b), Stage::Refuge(n)) => refuge(Some(b), n, now.me, &mut out),
        (_, Stage::Refuge(n)) => refuge(None, n, now.me, &mut out),
        (Stage::Wolves(b), Stage::Wolves(n)) => village(Some(b), n, now.me, &mut out),
        (_, Stage::Wolves(n)) => village(None, n, now.me, &mut out),
        _ => {}
    }
    out
}

fn refuge(before: Option<&RefugeView>, now: &RefugeView, me: Option<u8>, out: &mut Vec<&str>) {
    let mine = |all: &[u8]| me.is_some_and(|m| all.contains(&m));
    let Some(before) = before.filter(|b| b.phase == now.phase) else {
        if now.phase == RefugePhase::Verdict {
            // Un roulement, puis ce qu'on apprend.
            out.push("verdict");
        }
        out.extend(match now.phase {
            RefugePhase::Roles if mine(&now.blowers) => Some("souffleur"),
            RefugePhase::Roles => me.map(|_| "flamme"),
            RefugePhase::Night => None,
            RefugePhase::Meeting if now.found.is_some() => Some("cendres"),
            RefugePhase::Meeting => Some("cloche"),
            RefugePhase::Verdict => match (now.chased, now.was_blower) {
                (None, _) => Some("personne"),
                (_, Some(true)) => Some("demasque"),
                (_, Some(false)) => Some("innocent"),
                _ => None,
            },
            RefugePhase::Over => Some(if won(now, me) { "victoire" } else { "fin" }),
        });
        return;
    };
    match now.phase {
        RefugePhase::Night => {
            if mine(&now.gone) && !mine(&before.gone) {
                out.push("eteinte");
                return;
            }
            // Mon délai repart : je viens de souffler quelqu'un.
            if mine(&before.blowers) && now.breath > before.breath + 1000 {
                out.push("souffle");
            }
            if now.flue != before.flue {
                out.push("conduit");
            }
            // Une corvée finie s'entend déjà dans sa carte (`chores`).
            match (before.trouble, now.trouble) {
                (None, Some(Trick::Storm)) => out.push("tempete"),
                (None, Some(Trick::Gust)) => out.push("bourrasque"),
                (Some(_), None) => out.push("rallume"),
                (Some(Trick::Storm), Some(Trick::Storm)) => {
                    let held = |v: &RefugeView| u8::from(v.held.0) + u8::from(v.held.1);
                    match held(now).cmp(&held(before)) {
                        Ordering::Greater => out.push("volet"),
                        Ordering::Less => out.push("lache"),
                        Ordering::Equal => {}
                    }
                }
                _ => {}
            }
        }
        RefugePhase::Meeting if now.voted.len() > before.voted.len() => out.push("vote"),
        _ => {}
    }
}

fn village(before: Option<&WolvesView>, now: &WolvesView, me: Option<u8>, out: &mut Vec<&str>) {
    let same = |b: &&WolvesView| (b.phase, b.day) == (now.phase, now.day);
    if let Some(before) = before.filter(same) {
        let votes = matches!(now.phase, WolfPhase::Election | WolfPhase::Vote);
        if votes && now.voted.len() > before.voted.len() {
            out.push("vote");
        }
        return;
    }
    let slept = |b: &WolvesView| b.phase.is_night() && b.phase != WolfPhase::Roles;
    if now.phase.is_night() && now.phase != WolfPhase::Roles && !before.is_some_and(slept) {
        out.push("nuit");
    }
    out.extend(match now.phase {
        WolfPhase::Roles => me.map(|_| "carte"),
        WolfPhase::Wolves => Some("loups"),
        p if p.is_night() => now.may.then_some("reveil"),
        WolfPhase::News if now.news.iter().any(|n| n.1 == Fate::Shot) => Some("tir"),
        WolfPhase::News if now.news.is_empty() => Some("aube"),
        WolfPhase::News | WolfPhase::Hunter => Some("mort"),
        WolfPhase::Election | WolfPhase::Vote => Some("cloche"),
        WolfPhase::Elected => Some("maire"),
        WolfPhase::Verdict => Some("verdict"),
        WolfPhase::Over if me.is_some_and(|m| now.winners.contains(&m)) => Some("victoire"),
        WolfPhase::Over => Some("fin"),
        _ => None,
    });
}

/// Mon camp a-t-il gagné la nuit ?
pub fn won(v: &RefugeView, me: Option<u8>) -> bool {
    match (v.ending, me) {
        (Some(end), Some(m)) => end.flames_won() != v.blowers.contains(&m),
        _ => false,
    }
}

fn draw(before: Option<&DrawView>, now: &DrawView, me: Option<usize>, out: &mut Vec<&str>) {
    let same = |b: &&DrawView| (b.round, b.artist, b.phase) == (now.round, now.artist, now.phase);
    let Some(before) = before.filter(same) else {
        let mine = me == Some(usize::from(now.artist));
        out.push(match now.phase {
            DrawPhase::Choosing if mine => "a_toi",
            DrawPhase::Choosing => "choisit",
            DrawPhase::Drawing => "crayon",
            DrawPhase::Reveal if now.gains.is_empty() => "personne",
            DrawPhase::Reveal => "reponse",
        });
        return;
    };
    // Une lettre s'est dévoilée. Quand je trouve, c'est tout le mot.
    let blanks = |d: &DrawView| d.word.chars().filter(|c| *c == '_').count();
    let knows = me.is_some_and(|m| now.found.contains(&(m as u8)));
    if now.phase == DrawPhase::Drawing && !knows && blanks(now) < blanks(before) {
        out.push("indice");
    }
}

fn poker(before: &PokerView, now: &PokerView, me: Option<usize>, out: &mut Vec<&str>) {
    let mine = |v: &PokerView| me.is_some_and(|m| v.turn == Some(m as u8));
    if now.number != before.number {
        if now.blinds.0 > before.blinds.0 {
            out.push("blindes");
        }
        out.push("distribue");
        if mine(now) {
            out.push("a_toi");
        }
        return;
    }
    // Ce que vient de faire celui dont c'était le tour.
    let actor = before.turn.filter(|t| now.turn != Some(*t) || now.over);
    if let Some(i) = actor.map(usize::from)
        && let (Some(was), Some(is)) = (before.hands.get(i), now.hands.get(i))
    {
        let act = match (is.status, is.last) {
            (Status::Folded, _) if was.status != Status::Folded => Some("couche"),
            (Status::AllIn, _) if was.status == Status::Playing => Some("tapis"),
            (_, Some(Move::Check)) => Some("parole"),
            (_, Some(Move::Call)) => Some("suit"),
            (_, Some(Move::Raise(_))) => Some("relance"),
            _ => None,
        };
        out.extend(act);
    }
    let more = now.board.len().saturating_sub(before.board.len());
    if more > 0 {
        out.push(if more >= 3 { "flop" } else { "carte" });
    }
    let open = |cards: &[Card]| cards.first().is_some_and(|c| *c != HIDDEN);
    let shown = (before.hands.iter().zip(&now.hands).enumerate())
        .any(|(i, (was, is))| Some(i) != me && open(&is.cards) && !open(&was.cards));
    if shown {
        out.push("montre");
    }
    if now.over && !before.over {
        let won = me.and_then(|m| now.hands.get(m)).is_some_and(|h| h.won > 0);
        out.push(if won { "gagne" } else { "ramasse" });
    }
    let gone =
        |v: &PokerView| me.and_then(|m| v.hands.get(m)).map(|h| h.status) == Some(Status::Out);
    if gone(now) && !gone(before) {
        out.push("elimine");
    }
    if mine(now) && !mine(before) {
        out.push("a_toi");
    }
}

/// Le temps presse-t-il pour moi : qui dessine ou devine, qui doit jouer.
pub fn hurries(t: &Table) -> bool {
    match &t.stage {
        Stage::Draw(d) => d.phase == DrawPhase::Drawing,
        Stage::Poker(p) => p.turn.is_some() && p.turn == t.me,
        Stage::Refuge(r) => {
            let votes = |m: u8| !r.gone.contains(&m) && !r.voted.contains(&m);
            r.phase == RefugePhase::Meeting && t.me.is_some_and(votes)
        }
        Stage::Wolves(w) => w.may && !matches!(w.phase, WolfPhase::Roles | WolfPhase::Debate),
        _ => false,
    }
}

/// Ce que fait entendre l'horloge quand il ne reste plus que `secs` secondes, après
/// `before`. `timerSound` fait de même dans le client web.
pub fn timer(t: &Table, before: u32, secs: u32) -> Option<&'static str> {
    if secs == 0 || !hurries(t) {
        return None;
    }
    if !matches!(t.stage, Stage::Poker(_)) {
        return (secs <= LAST).then_some("tic");
    }
    let from = TIMER.min(t.total / 2000);
    match secs {
        _ if secs > from => None,
        _ if before > from => Some("chrono"),
        _ if secs <= URGENT => Some("urgence"),
        _ if secs <= LAST => Some("presse"),
        _ => Some("tic"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::styles;
    use zogmate_proto::games::{Hand, Kind, Seat, Setup};

    fn seat(name: &str) -> Seat {
        Seat {
            identity: name.into(),
            name: name.into(),
            here: true,
            paid: false,
            score: 0,
        }
    }

    fn table(kind: Kind, me: u8, stage: Stage) -> Table {
        Table {
            id: "t".into(),
            channel: 1,
            setup: Setup::new(kind),
            custom: 0,
            host: "Ana".into(),
            seats: vec![seat("Ana"), seat("Bob")],
            me: Some(me),
            stage,
            left: 0,
            total: 0,
        }
    }

    fn drawing(phase: DrawPhase, word: &str) -> DrawView {
        DrawView {
            phase,
            round: 1,
            artist: 0,
            word: word.into(),
            choices: vec![],
            found: vec![],
            gains: vec![],
        }
    }

    fn hand(chips: u32) -> Hand {
        Hand {
            chips,
            bet: 0,
            status: Status::Playing,
            cards: vec![HIDDEN, HIDDEN],
            last: None,
            won: 0,
            rank: None,
            away: false,
        }
    }

    fn play(turn: Option<u8>) -> PokerView {
        PokerView {
            number: 1,
            button: 0,
            blinds: (10, 20),
            raise_in: 0,
            board: vec![],
            pot: 30,
            hands: vec![hand(1500), hand(1500)],
            turn,
            call: 0,
            raise: (0, 0),
            over: false,
            best: vec![],
        }
    }

    /// Ce qu'on entend entre ces deux moments, sans rien inventer quand rien ne bouge.
    fn between(kind: Kind, me: u8, before: Stage, now: Stage) -> Vec<&'static str> {
        let felt = Felt::default();
        let (before, now) = (table(kind, me, before), table(kind, me, now));
        let out = heard((&before, &felt), (&now, &felt));
        for name in &out {
            assert!(styles::of(kind).has(name), "{name}");
        }
        assert!(heard((&now, &felt), (&now, &felt)).is_empty());
        out
    }

    #[test]
    fn a_drawing_is_heard_from_start_to_end() {
        let of = |me, a, b| between(Kind::Draw, me, a, b);
        let choosing = || Stage::Draw(drawing(DrawPhase::Choosing, ""));
        let word = |w: &str| Stage::Draw(drawing(DrawPhase::Drawing, w));
        assert_eq!(of(0, Stage::Waiting, choosing()), ["debut", "a_toi"]);
        assert_eq!(of(1, Stage::Waiting, choosing()), ["debut", "choisit"]);
        assert_eq!(of(1, choosing(), word("____")), ["crayon"]);
        assert_eq!(of(1, word("____"), word("_h__")), ["indice"]);
        // J'ai trouvé : le mot entier s'affiche, ce n'est pas un indice.
        let mut found = drawing(DrawPhase::Drawing, "chat");
        found.found = vec![1];
        assert!(of(1, word("_h__"), Stage::Draw(found.clone())).is_empty());
        found.phase = DrawPhase::Reveal;
        let nobody = of(1, word("chat"), Stage::Draw(found.clone()));
        assert_eq!(nobody, ["personne"]);
        found.gains = vec![(1, 90)];
        assert_eq!(of(1, word("chat"), Stage::Draw(found)), ["reponse"]);
        assert_eq!(of(1, word("chat"), Stage::Over(vec![1, 0])), ["victoire"]);
        assert_eq!(of(0, word("chat"), Stage::Over(vec![1, 0])), ["fin"]);
    }

    #[test]
    fn every_poker_move_has_its_sound() {
        let of =
            |a: PokerView, b: PokerView| between(Kind::Poker, 1, Stage::Poker(a), Stage::Poker(b));
        let after = |change: &dyn Fn(&mut PokerView)| {
            let mut now = play(Some(1));
            change(&mut now);
            of(play(Some(0)), now)
        };
        let last = |act| after(&|p: &mut PokerView| p.hands[0].last = Some(act));
        assert_eq!(last(Move::Check), ["parole", "a_toi"]);
        assert_eq!(last(Move::Call), ["suit", "a_toi"]);
        assert_eq!(last(Move::Raise(60)), ["relance", "a_toi"]);
        let all_in = after(&|p| p.hands[0].status = Status::AllIn);
        assert_eq!(all_in, ["tapis", "a_toi"]);
        let folds = after(&|p| {
            p.hands[0].status = Status::Folded;
            (p.turn, p.over, p.hands[1].won) = (None, true, 30);
        });
        assert_eq!(folds, ["couche", "gagne"]);
        let flop = after(&|p| {
            p.hands[0].last = Some(Move::Check);
            p.board = vec![1, 2, 3];
        });
        assert_eq!(flop, ["parole", "flop", "a_toi"]);

        let mut now = play(None);
        now.board = vec![1];
        assert_eq!(of(play(None), now), ["carte"]);
        let mut now = play(None);
        (now.over, now.hands[0].won) = (true, 30);
        now.hands[0].cards = vec![1, 2];
        now.hands[1].status = Status::Out;
        assert_eq!(of(play(None), now), ["montre", "ramasse", "elimine"]);
        let mut now = play(Some(1));
        (now.number, now.blinds) = (2, (15, 30));
        assert_eq!(of(play(None), now), ["blindes", "distribue", "a_toi"]);
    }

    #[test]
    fn a_night_is_heard_by_each_side() {
        use zogmate_proto::refuge::Ending;
        let night = |phase| RefugeView {
            phase,
            blowers: vec![],
            count: 1,
            gone: vec![],
            chores: vec![(0, false)],
            done: 0,
            total: 5,
            caller: None,
            found: None,
            voted: vec![],
            ballots: vec![],
            chased: None,
            was_blower: None,
            breath: 0,
            trick: 0,
            trouble: None,
            storm: 0,
            held: (false, false),
            bell: true,
            flue: None,
            ending: None,
        };
        let stage = |v: &RefugeView| Stage::Refuge(Box::new(v.clone()));
        let of = |me, a: &RefugeView, b: &RefugeView| between(Kind::Refuge, me, stage(a), stage(b));
        let with = |phase, change: &dyn Fn(&mut RefugeView)| {
            let mut v = night(phase);
            change(&mut v);
            v
        };
        let roles = with(RefugePhase::Roles, &|v| v.blowers = vec![1]);
        let start = |me| between(Kind::Refuge, me, Stage::Waiting, stage(&roles));
        assert_eq!(start(1), ["debut", "souffleur"]);
        assert_eq!(start(0), ["debut", "flamme"]);
        let calm = night(RefugePhase::Night);
        let then = |change| of(0, &calm, &with(RefugePhase::Night, change));
        assert!(of(0, &roles, &calm).is_empty());
        assert!(then(&|v| v.chores[0].1 = true).is_empty());
        assert_eq!(then(&|v| v.flue = Some(2)), ["conduit"]);
        let ready = with(RefugePhase::Night, &|v| v.blowers = vec![0]);
        let spent = with(RefugePhase::Night, &|v| {
            (v.blowers, v.breath) = (vec![0], 25_000)
        });
        assert_eq!(of(0, &ready, &spent), ["souffle"]);
        // En mode test, devenir Souffleur ne souffle personne.
        assert!(of(0, &calm, &spent).is_empty());
        assert_eq!(then(&|v| v.trouble = Some(Trick::Gust)), ["bourrasque"]);
        assert_eq!(then(&|v| v.trouble = Some(Trick::Storm)), ["tempete"]);
        let storm = |held| {
            with(RefugePhase::Night, &|v| {
                (v.trouble, v.held) = (Some(Trick::Storm), held)
            })
        };
        let (open, half) = (storm((false, false)), storm((true, false)));
        assert_eq!(of(0, &open, &half), ["volet"]);
        assert_eq!(of(0, &half, &open), ["lache"]);
        assert_eq!(then(&|v| v.gone = vec![0]), ["eteinte"]);
        assert!(then(&|v| v.gone = vec![1]).is_empty());
        let gust = with(RefugePhase::Night, &|v| v.trouble = Some(Trick::Gust));
        assert_eq!(of(0, &gust, &calm), ["rallume"]);
        let meeting = night(RefugePhase::Meeting);
        assert_eq!(of(0, &calm, &meeting), ["cloche"]);
        let found = with(RefugePhase::Meeting, &|v| v.found = Some(1));
        assert_eq!(of(0, &calm, &found), ["cendres"]);
        let voted = with(RefugePhase::Meeting, &|v| v.voted = vec![0]);
        assert_eq!(of(0, &meeting, &voted), ["vote"]);
        let said = |chased, was| {
            let change = |v: &mut RefugeView| (v.chased, v.was_blower) = (chased, was);
            of(0, &meeting, &with(RefugePhase::Verdict, &change))
        };
        assert_eq!(said(None, None), ["verdict", "personne"]);
        assert_eq!(said(Some(1), Some(true)), ["verdict", "demasque"]);
        assert_eq!(said(Some(1), Some(false)), ["verdict", "innocent"]);
        assert_eq!(said(Some(1), None), ["verdict"]);
        let over = with(RefugePhase::Over, &|v| {
            (v.blowers, v.ending) = (vec![1], Some(Ending::Chased))
        });
        assert_eq!(of(0, &meeting, &over), ["victoire"]);
        assert_eq!(of(1, &meeting, &over), ["fin"]);
        // Qui n'a pas encore voté entend les dernières secondes.
        let hurried = |v: &RefugeView| hurries(&table(Kind::Refuge, 0, stage(v)));
        assert!(hurried(&meeting) && !hurried(&voted) && !hurried(&calm));
    }

    #[test]
    fn a_slow_poker_player_hears_the_timer() {
        let heard = |turn, total: u32| -> Vec<_> {
            let mut t = table(Kind::Poker, 1, Stage::Poker(play(turn)));
            t.total = total * 1000;
            let sounds = (0..total).rev().map(|s| (s, timer(&t, s + 1, s)));
            sounds.filter_map(|(s, name)| Some((s, name?))).collect()
        };
        let all = heard(Some(1), 30);
        assert_eq!(
            all[..6],
            [
                (10, "chrono"),
                (9, "tic"),
                (8, "tic"),
                (7, "tic"),
                (6, "tic"),
                (5, "presse")
            ]
        );
        assert_eq!(all.last(), Some(&(1, "urgence")));
        // Un tour court : à la moitié. Un absent, dont le tour file : rien.
        assert_eq!(heard(Some(1), 10)[0], (5, "chrono"));
        assert!(heard(Some(1), 1).is_empty());
        // Le tour d'un autre ne me presse pas.
        assert!(heard(Some(0), 30).is_empty());
        // À Gribouille, seules les dernières secondes s'entendent.
        let word = Stage::Draw(drawing(DrawPhase::Drawing, "____"));
        let draws = table(Kind::Draw, 1, word);
        assert_eq!(timer(&draws, 7, 6), None);
        assert_eq!(timer(&draws, 6, 5), Some("tic"));
    }

    #[test]
    fn a_village_is_heard_by_night_and_by_day() {
        let at = |phase| WolvesView {
            phase,
            day: 1,
            role: None,
            known: vec![],
            dead: vec![],
            lovers: None,
            mayor: None,
            acting: None,
            may: false,
            shown: None,
            victim: None,
            heal: false,
            poison: false,
            healed: false,
            marks: vec![],
            glimpse: None,
            voted: vec![],
            ballots: vec![],
            news: vec![],
            chased: None,
            ending: None,
            winners: vec![],
        };
        let stage = |v: &WolvesView| Stage::Wolves(Box::new(v.clone()));
        let of = |a: &WolvesView, b: &WolvesView| between(Kind::Wolves, 0, stage(a), stage(b));
        let with = |phase, change: &dyn Fn(&mut WolvesView)| {
            let mut v = at(phase);
            change(&mut v);
            v
        };
        let roles = at(WolfPhase::Roles);
        let start = between(Kind::Wolves, 0, Stage::Waiting, stage(&roles));
        assert_eq!(start, ["debut", "carte"]);
        let seer = with(WolfPhase::Seer, &|v| v.may = true);
        assert_eq!(of(&roles, &seer), ["nuit", "reveil"]);
        let wolves = at(WolfPhase::Wolves);
        assert_eq!(of(&seer, &wolves), ["loups"]);
        assert_eq!(of(&wolves, &at(WolfPhase::News)), ["aube"]);
        let dead = with(WolfPhase::News, &|v| v.news = vec![(1, Fate::Night)]);
        assert_eq!(of(&wolves, &dead), ["mort"]);
        let shot = with(WolfPhase::News, &|v| v.news = vec![(1, Fate::Shot)]);
        assert_eq!(of(&at(WolfPhase::Hunter), &shot), ["tir"]);
        let election = at(WolfPhase::Election);
        assert_eq!(of(&dead, &election), ["cloche"]);
        assert_eq!(of(&election, &at(WolfPhase::Elected)), ["maire"]);
        let vote = with(WolfPhase::Vote, &|v| v.may = true);
        let voted = with(WolfPhase::Vote, &|v| v.voted = vec![0]);
        assert_eq!(of(&vote, &voted), ["vote"]);
        assert_eq!(of(&voted, &at(WolfPhase::Verdict)), ["verdict"]);
        let over = with(WolfPhase::Over, &|v| v.winners = vec![0]);
        assert_eq!(of(&voted, &over), ["victoire"]);
        assert_eq!(of(&voted, &at(WolfPhase::Over)), ["fin"]);
        let hurried = |v: &WolvesView| hurries(&table(Kind::Wolves, 0, stage(v)));
        assert!(hurried(&vote) && hurried(&seer) && !hurried(&voted));
    }

    #[test]
    fn the_waiting_room_hears_who_comes_and_pays() {
        let felt = Felt::default();
        let room = || table(Kind::Poker, 0, Stage::Waiting);
        let (alone, mut paid) = (
            Table {
                seats: vec![seat("Ana")],
                ..room()
            },
            room(),
        );
        assert_eq!(heard((&alone, &felt), (&room(), &felt)), ["rejoint"]);
        assert_eq!(heard((&room(), &felt), (&alone, &felt)), ["quitte"]);
        paid.seats[1].paid = true;
        assert_eq!(heard((&room(), &felt), (&paid, &felt)), ["jetons"]);
    }

    /// Les bruitages que le refuge et ses corvées jouent eux-mêmes.
    #[test]
    fn effects_of_the_refuge_exist() {
        let sources = [
            include_str!("refuge.rs"),
            include_str!("chores.rs"),
            include_str!("toys.rs"),
        ]
        .concat();
        let said = sources.split("self.effects(&[\"").skip(1);
        let said = said.chain(sources.split(".push(\"").skip(1));
        let said = said.chain(sources.split("c.say(\"").skip(1));
        let names: Vec<&str> = said.filter_map(|s| s.split('"').next()).collect();
        assert!(names.len() >= 10, "{names:?}");
        let scales = ["note1", "note6", "grelot5", "frotte3", "pose", "prend"];
        for name in names.into_iter().chain(scales) {
            assert!(styles::of(Kind::Refuge).has(name), "{name}");
        }
    }

    #[test]
    fn effects_played_by_hand_exist() {
        for name in [
            "trouve",
            "trouve_moi",
            "presque",
            "remplit",
            "efface",
            "tic",
        ] {
            assert!(styles::of(Kind::Draw).render(name).is_some(), "{name}");
        }
        for kind in [Kind::Poker, Kind::Refuge, Kind::Wolves] {
            assert!(styles::of(kind).has("tic"));
            assert!(styles::of(kind).render("lance").is_some());
        }
        for name in ["chrono", "presse", "urgence"] {
            assert!(styles::of(Kind::Poker).render(name).is_some(), "{name}");
        }
    }
}

//! Du Texas Hold'em sans limite. En tournoi, chacun reçoit les mêmes jetons, les
//! blindes montent, et le dernier qui en a gagne. En cashgame, chacun apporte les
//! siens et repart quand il veut.

use std::cmp::Reverse;
use zogmate_proto::games::{BLINDS, Card, Move, Status};

pub fn blinds(level: usize) -> (u32, u32) {
    BLINDS[level.min(BLINDS.len() - 1)]
}

#[derive(Debug, Clone)]
pub struct Player {
    pub chips: u32,
    /// Mise de ce tour, et de tout le coup.
    pub bet: u32,
    pub put: u32,
    pub status: Status,
    pub cards: Vec<Card>,
    pub last: Option<Move>,
    pub won: u32,
    /// A joué depuis la dernière vraie relance : il peut suivre, pas relancer.
    acted: bool,
    /// Parti pour de bon : ses jetons quittent la table à la fin du coup.
    pub gone: bool,
    /// Jetons au début du coup, pour départager ceux qui sortent ensemble.
    before: u32,
    /// Jetons qui entrent en jeu au prochain coup : une recave, ou une arrivée.
    pub coming: u32,
    /// Ce que ce coup lui a rapporté ou coûté, une fois fini.
    pub gain: i64,
    /// Arrivé à un cashgame déjà lancé : il paie la grosse blinde de son premier coup.
    /// Sinon, partir et revenir à chaque tour éviterait de la payer.
    fresh: bool,
}

impl Player {
    fn new(chips: u32) -> Self {
        Self {
            chips,
            bet: 0,
            put: 0,
            status: Status::Playing,
            cards: vec![],
            last: None,
            won: 0,
            acted: false,
            gone: false,
            before: chips,
            coming: 0,
            gain: 0,
            fresh: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// À quelqu'un de jouer.
    Turn,
    /// Le tour de mise est fini : il faut retourner les cartes suivantes.
    Street,
    /// Le coup est fini.
    Over,
}

#[derive(Debug, Clone)]
pub struct Holdem {
    pub players: Vec<Player>,
    pub board: Vec<Card>,
    pub number: u32,
    pub button: usize,
    pub blinds: (u32, u32),
    pub turn: Option<usize>,
    /// Les cartes de ceux qui restent sont montrées.
    pub shown: bool,
    pub over: bool,
    pub best: Vec<Card>,
    /// Ceux qui sont sortis, du premier au dernier.
    pub ranking: Vec<usize>,
    /// Blindes d'un cashgame. Rien : un tournoi.
    cash: Option<(u32, u32)>,
    deck: Vec<Card>,
    /// Mise à égaler, et plus petite relance.
    current: u32,
    step: u32,
}

impl Holdem {
    pub fn new(players: usize, chips: u32) -> Self {
        Self {
            players: vec![Player::new(chips); players],
            board: vec![],
            number: 0,
            button: super::below(players),
            blinds: BLINDS[0],
            turn: None,
            shown: false,
            over: true,
            best: vec![],
            ranking: vec![],
            cash: None,
            deck: vec![],
            current: 0,
            step: 0,
        }
    }

    /// Une table de cashgame, où chacun arrive avec ses jetons.
    pub fn cash(stacks: &[u32], blinds: (u32, u32)) -> Self {
        let mut table = Self::new(0, 0);
        table.cash = Some(blinds);
        table.blinds = blinds;
        for stack in stacks {
            table.sit(*stack);
        }
        table.button = super::below(stacks.len());
        table
    }

    /// Une place de plus, qui joue au prochain coup si elle a des jetons.
    pub fn sit(&mut self, chips: u32) {
        let mut one = Player::new(0);
        (one.status, one.coming) = (Status::Out, chips);
        one.fresh = self.cash.is_some() && self.number > 0;
        self.players.push(one);
    }

    /// Quelqu'un prend cette place, dont l'occupant est parti et ne joue plus. Les
    /// cartes de l'ancien ne se voient pas.
    pub fn reseat(&mut self, i: usize) {
        let p = &mut self.players[i];
        (p.gone, p.coming) = (false, 0);
        p.cards.clear();
    }

    /// Enlève une place vide, entre deux coups. Les suivantes se décalent.
    pub fn unseat(&mut self, i: usize) {
        self.players.remove(i);
        if i <= self.button {
            // Le bouton passera au suivant, comme si rien n'avait bougé.
            let last = self.players.len().saturating_sub(1);
            self.button = self.button.checked_sub(1).unwrap_or(last);
        }
    }

    /// Ceux qui joueront le prochain coup.
    pub fn alive(&self) -> usize {
        let plays = |p: &&Player| p.status != Status::Out || p.coming > 0;
        self.players.iter().filter(plays).count()
    }

    pub fn pot(&self) -> u32 {
        self.players.iter().map(|p| p.put).sum()
    }

    /// Le prochain, après `from`, qui remplit cette condition.
    fn after(&self, from: usize, ok: impl Fn(&Player) -> bool) -> Option<usize> {
        let n = self.players.len();
        (1..=n)
            .map(|i| (from + i) % n)
            .find(|i| ok(&self.players[*i]))
    }

    /// Distribue un nouveau coup.
    pub fn deal(&mut self, level: usize) -> Next {
        let mut deck: Vec<Card> = (0..52).collect();
        super::shuffle(&mut deck);
        self.deal_from(deck, level)
    }

    /// Avec ce paquet, dont les cartes se prennent par la fin.
    fn deal_from(&mut self, deck: Vec<Card>, level: usize) -> Next {
        self.deck = deck;
        self.number += 1;
        self.blinds = self.cash.unwrap_or_else(|| blinds(level));
        self.board.clear();
        self.best.clear();
        (self.shown, self.over) = (false, false);
        for (i, p) in self.players.iter_mut().enumerate() {
            if p.coming > 0 {
                p.chips += std::mem::take(&mut p.coming);
                p.status = Status::Playing;
                self.ranking.retain(|out| *out != i);
            }
            (p.bet, p.put, p.won, p.gain) = (0, 0, 0, 0);
            (p.acted, p.last, p.before) = (false, None, p.chips);
            p.cards.clear();
            if p.status != Status::Out {
                p.status = Status::Playing;
            }
        }
        let inside = |p: &Player| p.status != Status::Out;
        self.button = self.after(self.button, inside).unwrap_or(0);
        for _ in 0..2 {
            let mut at = self.button;
            for _ in 0..self.alive() {
                at = self.after(at, inside).unwrap_or(at);
                let card = self.deck.pop().expect("un paquet de 52 cartes");
                self.players[at].cards.push(card);
            }
        }
        // À deux, celui qui donne paie la petite blinde et parle en premier.
        let small = if self.alive() == 2 {
            self.button
        } else {
            self.after(self.button, inside).unwrap_or(0)
        };
        let big = self.after(small, inside).unwrap_or(0);
        self.pay(small, self.blinds.0);
        self.pay(big, self.blinds.1);
        for i in 0..self.players.len() {
            if inside(&self.players[i]) && std::mem::take(&mut self.players[i].fresh) {
                self.pay(i, self.blinds.1.saturating_sub(self.players[i].bet));
            }
        }
        (self.current, self.step) = (self.blinds.1, self.blinds.1);
        self.turn = Some(big);
        self.advance()
    }

    /// Avance ces jetons, ou tout ce qui reste.
    fn pay(&mut self, i: usize, amount: u32) {
        let p = &mut self.players[i];
        let paid = amount.min(p.chips);
        p.chips -= paid;
        p.bet += paid;
        p.put += paid;
        if p.chips == 0 {
            p.status = Status::AllIn;
        }
    }

    /// Ce qu'il manque pour suivre, et les totaux de relance permis.
    pub fn options(&self, i: usize) -> (u32, (u32, u32)) {
        let p = &self.players[i];
        let call = self.current.saturating_sub(p.bet).min(p.chips);
        let most = p.bet + p.chips;
        // Seul encore à pouvoir miser, une relance ne servirait à rien.
        let mut others = self.players.iter().enumerate();
        let alone = !others.any(|(j, o)| j != i && o.status == Status::Playing);
        // Plusieurs petits tapis peuvent, ensemble, valoir une vraie relance.
        let closed = p.acted && self.current.saturating_sub(p.bet) < self.step;
        if closed || most <= self.current || alone {
            return (call, (0, 0));
        }
        (call, ((self.current + self.step).min(most), most))
    }

    /// Joue pour celui dont c'est le tour.
    pub fn play(&mut self, play: Move) -> Result<Next, &'static str> {
        let i = self.turn.ok_or("ce n'est pas le moment de jouer")?;
        let (call, (least, most)) = self.options(i);
        match play {
            Move::Fold => self.players[i].status = Status::Folded,
            Move::Check if call > 0 => return Err("il faut suivre, relancer ou se coucher"),
            Move::Check => {}
            Move::Call => self.pay(i, call),
            Move::Raise(to) => {
                if most == 0 || to < least || to > most {
                    return Err("cette relance n'est pas permise");
                }
                self.pay(i, to - self.players[i].bet);
                // Un tapis trop petit se suit, mais ne rouvre pas les relances.
                if to >= self.current + self.step {
                    self.step = to - self.current;
                    for p in &mut self.players {
                        p.acted = false;
                    }
                }
                self.current = self.current.max(to);
            }
        }
        let p = &mut self.players[i];
        p.acted = true;
        p.last = Some(match play {
            Move::Call if call == 0 => Move::Check,
            other => other,
        });
        Ok(self.advance())
    }

    /// Quelqu'un s'en va pour de bon.
    pub fn leave(&mut self, i: usize) -> Next {
        let p = &mut self.players[i];
        if p.status == Status::Out {
            (p.gone, p.coming) = (true, 0);
            return self.state();
        }
        p.gone = true;
        p.coming = 0;
        if self.over {
            self.retire();
            return Next::Over;
        }
        if p.status != Status::Playing {
            // Un tapis reste en jeu jusqu'au bout.
            return self.state();
        }
        p.status = Status::Folded;
        if self.turn == Some(i) || self.standing() == 1 {
            return self.advance();
        }
        self.state()
    }

    fn state(&self) -> Next {
        match self.turn {
            _ if self.over => Next::Over,
            Some(_) => Next::Turn,
            None => Next::Street,
        }
    }

    /// Ceux qui peuvent encore gagner ce coup.
    fn standing(&self) -> usize {
        let open = |p: &&Player| matches!(p.status, Status::Playing | Status::AllIn);
        self.players.iter().filter(open).count()
    }

    fn advance(&mut self) -> Next {
        if self.standing() <= 1 {
            self.finish();
            return Next::Over;
        }
        let playing = |p: &Player| p.status == Status::Playing;
        let able = self.players.iter().filter(|p| playing(p)).count();
        if able == 1 {
            // Face à des tapis plus petits que la grosse blinde, il ne doit rien de
            // plus : sans cela, laisser passer son tour lui ferait perdre le coup.
            let others = self.players.iter().filter(|p| !playing(p));
            let most = others.map(|p| p.bet).max().unwrap_or(0);
            self.current = self.current.min(most);
        }
        let current = self.current;
        let owes = |p: &Player| playing(p) && (p.bet < current || !p.acted && able > 1);
        let from = self.turn.unwrap_or(self.button);
        self.turn = self.after(from, owes);
        if self.turn.is_some() {
            return Next::Turn;
        }
        // Plus personne ne peut miser : les cartes se montrent tout de suite.
        self.shown = able <= 1;
        Next::Street
    }

    /// Retourne les cartes suivantes, ou finit le coup.
    pub fn street(&mut self) -> Next {
        if self.over || self.turn.is_some() {
            return self.state();
        }
        for p in &mut self.players {
            (p.bet, p.acted, p.last) = (0, false, None);
        }
        (self.current, self.step) = (0, self.blinds.1);
        let count = match self.board.len() {
            0 => 3,
            5 => {
                self.finish();
                return Next::Over;
            }
            _ => 1,
        };
        // Une carte est brûlée avant chaque tour, comme à une vraie table.
        self.deck.pop();
        for _ in 0..count {
            self.board.extend(self.deck.pop());
        }
        self.advance()
    }

    /// Partage les jetons misés.
    fn finish(&mut self) {
        (self.turn, self.over) = (None, true);
        let open = |p: &Player| matches!(p.status, Status::Playing | Status::AllIn);
        // Ce que personne n'a suivi revient à celui qui l'a misé.
        let mut puts: Vec<(u32, usize)> = (self.players.iter().enumerate())
            .map(|(i, p)| (p.put, i))
            .collect();
        puts.sort_by_key(|p| Reverse(p.0));
        if let [(most, i), (second, _), ..] = puts[..]
            && most > second
        {
            let extra = most - second;
            let p = &mut self.players[i];
            p.put -= extra;
            p.bet = p.bet.saturating_sub(extra);
            p.chips += extra;
        }
        self.shown = self.standing() > 1;
        let values: Vec<Option<(u32, Vec<Card>)>> = (self.players.iter())
            .map(|p| {
                let rated = open(p) && self.shown;
                rated.then(|| best_of(&[&p.cards[..], &self.board[..]].concat()))
            })
            .collect();
        let mut levels: Vec<u32> = self.players.iter().map(|p| p.put).collect();
        levels.sort_unstable();
        levels.dedup();
        let mut under = 0;
        // Chaque pot, et ceux qui le gagnent.
        let mut pots: Vec<(u32, Vec<usize>)> = vec![];
        for level in levels.into_iter().filter(|l| *l > 0) {
            let part = |p: &Player| p.put.min(level).saturating_sub(under);
            let amount: u32 = self.players.iter().map(part).sum();
            under = level;
            let can = |i: &usize| open(&self.players[*i]) && self.players[*i].put >= level;
            let mut runners: Vec<usize> = (0..self.players.len()).filter(can).collect();
            if runners.is_empty() {
                // Tous ceux de ce niveau se sont couchés : aux autres.
                let left = |i: &usize| open(&self.players[*i]);
                runners = (0..self.players.len()).filter(left).collect();
            }
            let value = |i: usize| values[i].as_ref().map_or(0, |v| v.0);
            let top = runners.iter().map(|i| value(*i)).max().unwrap_or(0);
            runners.retain(|i| value(*i) == top);
            // Les mêmes gagnants : un seul pot, pour que les jetons impairs de
            // chaque niveau n'aillent pas tous au même.
            match pots.last_mut() {
                Some((pot, same)) if *same == runners => *pot += amount,
                _ => pots.push((amount, runners)),
            }
        }
        for (amount, mut runners) in pots {
            // Les jetons qui ne se partagent pas vont aux premiers après le
            // donneur.
            let n = self.players.len();
            runners.sort_by_key(|i| (i + n - self.button - 1) % n);
            let (each, rest) = (amount / runners.len() as u32, amount % runners.len() as u32);
            for (k, i) in runners.iter().enumerate() {
                self.players[*i].won += each + u32::from((k as u32) < rest);
            }
        }
        for p in &mut self.players {
            p.chips += p.won;
            p.gain = i64::from(p.chips) - i64::from(p.before);
        }
        let top = values.iter().flatten().max_by_key(|v| v.0);
        self.best = top.map(|v| v.1.clone()).unwrap_or_default();
        self.retire();
    }

    /// Sort de la table ceux qui n'ont plus de jetons ou qui sont partis.
    fn retire(&mut self) {
        let leaves = |p: &Player| p.status != Status::Out && (p.chips == 0 || p.gone);
        let mut out: Vec<usize> = (0..self.players.len())
            .filter(|i| leaves(&self.players[*i]))
            .collect();
        out.sort_by_key(|i| (!self.players[*i].gone, self.players[*i].before));
        // Un tournoi a toujours un gagnant.
        if self.cash.is_none() && out.len() == self.alive() {
            out.pop();
        }
        for i in out {
            let p = &mut self.players[i];
            (p.status, p.chips) = (Status::Out, 0);
            self.ranking.push(i);
        }
    }

    /// Ce que valent les cartes de quelqu'un avec celles de la table.
    pub fn rank(&self, i: usize) -> Option<u8> {
        let cards = &self.players[i].cards;
        let known = [&cards[..], &self.board[..]].concat();
        (cards.len() == 2 && known.len() >= 5).then(|| (best_of(&known).0 >> 20) as u8)
    }
}

/// La meilleure main de cinq cartes parmi celles-ci, et sa valeur : la
/// combinaison sur les bits du haut, puis les hauteurs qui départagent.
pub fn best_of(cards: &[Card]) -> (u32, Vec<Card>) {
    let n = cards.len();
    let mut best = (0, vec![]);
    for mask in 0u32..1 << n {
        if mask.count_ones() != 5 {
            continue;
        }
        let five: Vec<Card> = (0..n)
            .filter(|i| mask >> i & 1 == 1)
            .map(|i| cards[i])
            .collect();
        let value = value_of(&five);
        if best.1.is_empty() || value > best.0 {
            best = (value, five);
        }
    }
    best
}

fn value_of(five: &[Card]) -> u32 {
    let mut count = [0u8; 13];
    for c in five {
        count[usize::from(c / 4)] += 1;
    }
    // Les plus nombreuses d'abord, puis les plus hautes.
    let mut heights: Vec<usize> = (0..13).filter(|h| count[*h] > 0).collect();
    heights.sort_by_key(|h| Reverse((count[*h], *h)));
    let flush = five.iter().all(|c| c % 4 == five[0] % 4);
    let mut top = 0;
    if heights.len() == 5 {
        if heights[0] - heights[4] == 4 {
            top = heights[0];
        } else if heights == [12, 3, 2, 1, 0] {
            // L'as compte aussi pour un.
            top = 3;
            heights = vec![3, 2, 1, 0, 0];
        }
    }
    let rank = match (flush, top, count[heights[0]], heights.len()) {
        (true, 12, ..) => 9,
        (true, 1.., ..) => 8,
        (_, _, 4, _) => 7,
        (_, _, 3, 2) => 6,
        (true, ..) => 5,
        (_, 1.., ..) => 4,
        (_, _, 3, _) => 3,
        (_, _, 2, 3) => 2,
        (_, _, 2, _) => 1,
        _ => 0,
    };
    let mut value = rank;
    for i in 0..5 {
        value = value << 4 | heights.get(i).copied().unwrap_or(0) as u32;
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    /// « As » : as de pique. Couleurs : s pique, h cœur, d carreau, c trèfle.
    fn card(text: &str) -> Card {
        let (h, s) = text.split_at(1);
        let find = |all: &str, c: &str| all.find(c).unwrap() as u8;
        find("23456789TJQKA", h) * 4 + find("shdc", s)
    }

    fn cards(text: &str) -> Vec<Card> {
        text.split(' ').map(card).collect()
    }

    fn rank(text: &str) -> u32 {
        best_of(&cards(text)).0 >> 20
    }

    #[test]
    fn hands_are_ranked() {
        assert_eq!(rank("As Kd 9h 7c 5s 3d 2h"), 0);
        assert_eq!(rank("As Ad 9h 7c 5s 3d 2h"), 1);
        assert_eq!(rank("As Ad 9h 9c 5s 5d 2h"), 2);
        assert_eq!(rank("As Ad Ah 9c 5s 4d 2h"), 3);
        assert_eq!(rank("As 2d 3h 4c 5s 9d Kh"), 4);
        assert_eq!(rank("As Ks 9s 4s 2s Ad Ah"), 5);
        assert_eq!(rank("As Ad Ah 9c 9s 4d 2h"), 6);
        assert_eq!(rank("As Ad Ah Ac 9s 9d 9h"), 7);
        assert_eq!(rank("5s 6s 7s 8s 9s As Ah"), 8);
        assert_eq!(rank("As 2s 3s 4s 5s Kd Qd"), 8);
        assert_eq!(rank("Ts Js Qs Ks As 2d 3d"), 9);
        // La roue est la plus petite suite, et le reste départage.
        let value = |t| best_of(&cards(t)).0;
        assert!(value("2d 3h 4c 5s 6d") > value("As 2d 3h 4c 5s"));
        assert!(value("As Ad Kh 7c 5s") > value("Ah Ac Qh Jc Ts"));
        assert_eq!(value("As Ad Kh 7c 5s"), value("Ah Ac Kd 7d 5c"));
        assert!(value("Ks Kd 4h 4c As") > value("Ks Kd 4h 4c Qs"));
    }

    /// Joue le coup jusqu'au bout sans plus rien miser.
    fn check_down(t: &mut Holdem) {
        while !t.over {
            match t.turn {
                Some(i) if t.options(i).0 > 0 => t.play(Move::Call).unwrap(),
                Some(_) => t.play(Move::Check).unwrap(),
                None => t.street(),
            };
        }
    }

    /// Une table prête, avec ces jetons, où la place 0 va donner.
    fn table(chips: &[u32]) -> Holdem {
        let mut t = Holdem::new(chips.len(), 0);
        for (p, c) in t.players.iter_mut().zip(chips) {
            (p.chips, p.before) = (*c, *c);
        }
        t.button = chips.len() - 1;
        t
    }

    /// Un paquet qui donne ces cartes dans l'ordre de la distribution.
    fn deck(first: &str) -> Vec<Card> {
        let first = cards(first);
        let mut deck: Vec<Card> = (0..52).filter(|c| !first.contains(c)).collect();
        deck.extend(first.iter().rev());
        deck
    }

    fn chips(t: &Holdem) -> Vec<u32> {
        t.players.iter().map(|p| p.chips).collect()
    }

    #[test]
    fn a_round_of_bets() {
        let mut t = table(&[1500; 4]);
        assert_eq!(t.deal(0), Next::Turn);
        // Donneur 0, blindes 1 et 2, la parole à 3.
        assert_eq!((t.button, t.turn), (0, Some(3)));
        assert_eq!(t.options(3), (20, (40, 1500)));
        assert!(t.play(Move::Check).is_err());
        assert!(t.play(Move::Raise(39)).is_err());
        assert_eq!(t.play(Move::Raise(60)), Ok(Next::Turn));
        assert_eq!(t.options(0), (60, (100, 1500)));
        t.play(Move::Fold).unwrap();
        t.play(Move::Call).unwrap();
        assert_eq!(t.play(Move::Call), Ok(Next::Street));
        assert_eq!(t.pot(), 180);
        assert_eq!(t.street(), Next::Turn);
        assert_eq!((t.board.len(), t.turn), (3, Some(1)));
        for _ in 0..2 {
            assert_eq!(t.play(Move::Check), Ok(Next::Turn));
        }
        assert_eq!(t.play(Move::Check), Ok(Next::Street));
        // Tout le monde se couche devant une mise.
        t.street();
        t.play(Move::Raise(100)).unwrap();
        t.play(Move::Fold).unwrap();
        assert_eq!(t.play(Move::Fold), Ok(Next::Over));
        assert_eq!(chips(&t), [1500, 1620, 1440, 1440]);
        assert!(!t.shown);
    }

    #[test]
    fn the_big_blind_may_raise() {
        let mut t = table(&[1500; 3]);
        t.deal(0);
        t.play(Move::Call).unwrap();
        assert_eq!(t.play(Move::Call), Ok(Next::Turn));
        assert_eq!(t.turn, Some(2));
        assert_eq!(t.options(2), (0, (40, 1500)));
        assert_eq!(t.play(Move::Check), Ok(Next::Street));
    }

    #[test]
    fn two_players_swap_the_blinds() {
        let mut t = table(&[1500; 2]);
        t.deal(0);
        assert_eq!((t.button, t.turn), (0, Some(0)));
        assert_eq!((t.players[0].bet, t.players[1].bet), (10, 20));
        t.play(Move::Call).unwrap();
        t.play(Move::Check).unwrap();
        // Après les cartes, l'autre parle en premier.
        t.street();
        assert_eq!(t.turn, Some(1));
    }

    #[test]
    fn all_in_makes_side_pots() {
        let mut t = table(&[1000, 200, 500]);
        // La distribution commence après le donneur : 1, 2, 0, 1, 2, 0, puis une
        // carte brûlée avant chaque tour.
        let d = deck("As Ks Qs Ah Kh Qh 2c 3d 7c 8h 2d 9s 2h 4d");
        assert_eq!(t.deal_from(d, 0), Next::Turn);
        assert_eq!(t.turn, Some(0));
        t.play(Move::Raise(1000)).unwrap();
        t.play(Move::Call).unwrap();
        assert_eq!(t.play(Move::Call), Ok(Next::Street));
        assert!(t.shown);
        while t.street() != Next::Over {}
        // Les as gagnent 600, les rois 600, et 500 non suivis reviennent.
        assert_eq!(chips(&t), [500, 600, 600]);
        assert_eq!(t.players[1].won, 600);
        assert_eq!(t.alive(), 3);
    }

    #[test]
    fn a_short_all_in_does_not_reopen_the_raises() {
        let mut t = table(&[1500, 1500, 130]);
        t.deal(0);
        t.play(Move::Raise(100)).unwrap();
        t.play(Move::Call).unwrap();
        t.play(Move::Raise(130)).unwrap();
        assert_eq!(t.turn, Some(0));
        assert_eq!(t.options(0), (30, (0, 0)));
        t.play(Move::Call).unwrap();
        assert_eq!(t.play(Move::Call), Ok(Next::Street));
        assert_eq!(t.pot(), 390);
    }

    #[test]
    fn short_all_ins_add_up_to_a_raise() {
        let mut t = table(&[1500, 150, 200, 1500]);
        t.deal(0);
        assert_eq!(t.turn, Some(3));
        t.play(Move::Raise(100)).unwrap();
        t.play(Move::Call).unwrap();
        t.play(Move::Raise(150)).unwrap();
        // 50 de plus, puis encore 50 : à eux deux, plus que la relance de 80.
        t.play(Move::Raise(200)).unwrap();
        assert_eq!((t.turn, t.options(3)), (Some(3), (100, (280, 1500))));
    }

    #[test]
    fn a_blind_covers_a_shorter_all_in() {
        // La grosse blinde n'a que 5 jetons : la petite, à 10, n'a rien à ajouter.
        let mut t = table(&[1500, 5]);
        assert_eq!(t.deal(0), Next::Street);
        assert!(t.shown);
        check_down(&mut t);
        assert_eq!(chips(&t).iter().sum::<u32>(), 1505);
        assert!(t.players[0].chips >= 1495);
    }

    #[test]
    fn odd_chips_are_shared() {
        let mut t = table(&[1500; 5]);
        let d = deck("2s 3s 4h Ah Ad 7s 8d 9c Kh Kd 2c Qh Qd Qs 3c Ts 3d 9d");
        t.deal_from(d, 0);
        // 3 et 0 ont la même main ; 4, 1 et 2 se couchent après avoir misé 23, 10 et 20.
        t.players[0].cards = cards("Ad Kd");
        t.players[3].cards = cards("Ah Kh");
        for (p, put) in t.players.iter_mut().zip([40, 11, 20, 40, 24]) {
            (p.bet, p.put, p.chips) = (put, put, 1500 - put);
        }
        for i in [1, 2, 4] {
            t.players[i].status = Status::Folded;
        }
        (t.current, t.turn) = (40, None);
        check_down(&mut t);
        // 135 jetons : un seul est impair, même avec cinq mises différentes.
        assert_eq!((t.players[3].won, t.players[0].won), (68, 67));
    }

    /// Partir et revenir ne fait pas éviter la grosse blinde.
    #[test]
    fn a_newcomer_posts_the_big_blind() {
        let mut t = Holdem::cash(&[100; 4], (1, 2));
        t.button = 3;
        t.deal(0);
        assert_eq!(t.pot(), 3, "personne n'arrive au premier coup");
        check_down(&mut t);
        // Le donneur suivant est 1, les blindes 2 et 3.
        t.sit(100);
        t.sit(0);
        t.deal(0);
        assert_eq!((t.button, t.players[4].bet, t.pot()), (1, 2, 5));
        // Il a déjà payé, et peut encore relancer.
        assert_eq!((t.turn, t.options(4).0), (Some(4), 0));
        assert!(t.options(4).1.1 > 0);
        check_down(&mut t);
        t.deal(0);
        assert_eq!((t.button, t.pot()), (2, 3));
        // Celui qui attendait sans jetons paie à son premier coup.
        check_down(&mut t);
        t.players[5].coming = 100;
        t.deal(0);
        assert!(t.players[5].bet >= 1);
    }

    #[test]
    fn ties_share_the_pot() {
        let mut t = table(&[1500; 3]);
        let d = deck("As Ks Ah Kd Kh Ac 2c 3d 7c 8h 2d 9s 2h Td");
        t.deal_from(d, 0);
        // 0 et 1 ont un as chacun... et un roi : même main.
        t.players[0].cards = cards("Ac Kc");
        t.players[1].cards = cards("Ad Kd");
        t.play(Move::Raise(101)).unwrap();
        t.play(Move::Call).unwrap();
        t.play(Move::Fold).unwrap();
        while !t.over {
            if t.street() == Next::Turn {
                t.play(Move::Check).unwrap();
                t.play(Move::Check).unwrap();
            }
        }
        // 222 jetons à deux : 111 chacun.
        assert_eq!(chips(&t), [1510, 1510, 1480]);
    }

    #[test]
    fn leaving_gives_up() {
        let mut t = table(&[1500; 3]);
        t.deal(0);
        assert_eq!(t.leave(2), Next::Turn);
        assert_eq!(t.play(Move::Fold), Ok(Next::Over));
        assert_eq!((t.alive(), t.ranking.as_slice()), (2, &[2][..]));
        assert_eq!(t.leave(1), Next::Over);
        assert_eq!((t.alive(), t.ranking.as_slice()), (1, &[2, 1][..]));
        // Le dernier ne peut pas sortir.
        t.leave(0);
        assert_eq!(t.alive(), 1);
    }

    #[test]
    fn a_rebuy_plays_the_next_hand() {
        let mut t = table(&[1500, 20, 1500]);
        let d = deck("2s As Ks 7d Ah Kh 3c 3d 8c 9h 4d Js 5h Qd");
        t.deal_from(d, 0);
        // La place 1 a tout mis en petite blinde ou presque, et perd.
        while !t.over {
            match t.turn {
                Some(i) if t.options(i).0 > 0 => t.play(Move::Call).unwrap(),
                Some(_) => t.play(Move::Check).unwrap(),
                None => t.street(),
            };
        }
        assert_eq!((t.players[1].status, t.alive()), (Status::Out, 2));
        assert_eq!(t.ranking, [1]);
        t.players[1].coming = 1500;
        assert_eq!(t.alive(), 3);
        t.deal(0);
        assert_eq!(t.players[1].cards.len(), 2);
        assert!(t.ranking.is_empty());
        assert_eq!(t.players[1].chips + t.players[1].put, 1500);
    }

    /// Un cashgame où l'on arrive, se recave et repart au hasard : les gains de
    /// chaque coup s'annulent, et aucun jeton n'apparaît ni ne se perd.
    #[test]
    fn a_cash_table_balances() {
        for _ in 0..60 {
            let mut t = Holdem::cash(&[40, 100, 400], (1, 2));
            for _ in 0..80 {
                if t.alive() < 2 {
                    break;
                }
                let mut next = t.deal(9);
                assert_eq!(t.blinds, (1, 2));
                let total: u32 = t.players.iter().map(|p| p.chips + p.put).sum();
                let goes = super::super::below(t.players.len() * 3);
                if t.players.get(goes).is_some_and(|p| !p.cards.is_empty()) {
                    next = t.leave(goes);
                }
                while next != Next::Over {
                    next = match t.turn {
                        None => t.street(),
                        Some(i) => {
                            let (call, (least, most)) = t.options(i);
                            t.play(match super::super::below(6) {
                                0 if call > 0 => Move::Fold,
                                1 if most > 0 => Move::Raise(least),
                                2 if most > 0 => Move::Raise(most),
                                _ if call > 0 => Move::Call,
                                _ => Move::Check,
                            })
                            .unwrap()
                        }
                    };
                }
                assert_eq!(t.players.iter().map(|p| p.gain).sum::<i64>(), 0);
                let after = |p: &Player| i64::from(p.before) + p.gain;
                assert_eq!(t.players.iter().map(after).sum::<i64>(), i64::from(total));
                for i in (0..t.players.len()).rev() {
                    let p = &t.players[i];
                    if p.gone {
                        assert_eq!((p.status, p.chips), (Status::Out, 0));
                        t.unseat(i);
                    } else {
                        assert_eq!(i64::from(p.chips), after(p));
                    }
                }
                if t.players.len() < 5 {
                    t.sit(80);
                }
                assert!(t.button < t.players.len());
            }
        }
    }

    /// Des centaines de tournois joués au hasard finissent tous, sans créer ni
    /// perdre un jeton.
    #[test]
    fn random_games_keep_every_chip() {
        for game in 0..300 {
            let n = 2 + game % 7;
            let mut t = Holdem::new(n, 1500);
            let total = 1500 * n as u32;
            for hand in 0.. {
                assert!(hand < 2000, "partie sans fin");
                let mut next = t.deal(hand / 6);
                while next != Next::Over {
                    let sum: u32 = t.players.iter().map(|p| p.chips + p.put).sum();
                    assert_eq!(sum, total);
                    next = if next == Next::Street {
                        t.street()
                    } else {
                        let (call, (least, most)) = t.options(t.turn.unwrap());
                        let play = match super::super::below(10) {
                            0 | 1 if call > 0 => Move::Fold,
                            2 | 3 if most > 0 => Move::Raise(least),
                            4 if most > 0 => {
                                let more = super::super::below((most - least + 1) as usize);
                                Move::Raise(least + more as u32)
                            }
                            _ if call > 0 => Move::Call,
                            _ => Move::Check,
                        };
                        t.play(play).unwrap()
                    };
                }
                assert_eq!(chips(&t).iter().sum::<u32>(), total);
                if t.alive() == 1 {
                    break;
                }
            }
            assert_eq!(t.ranking.len(), n - 1);
        }
    }
}

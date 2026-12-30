//! Mon coup de poker choisi d'avance, pendant que les autres jouent. Il part tout
//! seul quand mon tour arrive, s'il vaut encore. Mêmes règles que `poker.js`.

use zogmate_proto::games::{Move, PokerView, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Fold,
    /// Parole, ou suivre exactement ce qui est demandé maintenant.
    Follow,
    /// Suivre, quelle que soit la mise.
    Any,
    /// La plus petite relance permise.
    Raise,
}

/// Un choix, et ce qu'il y avait à payer quand je l'ai fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Premove {
    pub wish: Wish,
    number: u32,
    street: usize,
    owed: u32,
}

/// Ce que devient le choix quand mon tour arrive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Play(Move),
    /// Se coucher alors que parole est gratuite : à confirmer.
    Confirm,
    /// Il ne vaut plus : je joue moi-même.
    Lapsed,
}

/// Ce qu'il me faudrait ajouter pour suivre, même hors de mon tour.
pub fn owed(v: &PokerView, me: usize) -> u32 {
    if v.turn == Some(me as u8) {
        return v.call;
    }
    let most = v.hands.iter().map(|h| h.bet).max().unwrap_or(0);
    // Une grosse blinde à tapis peut valoir moins que ce qu'il faut suivre.
    let least = if v.board.is_empty() { v.blinds.1 } else { 0 };
    let hand = &v.hands[me];
    most.max(least).saturating_sub(hand.bet).min(hand.chips)
}

/// Ce que je peux choisir d'avance : rien si je n'ai plus à jouer.
pub fn offers(v: &PokerView, me: usize) -> &'static [Wish] {
    let hand = &v.hands[me];
    let waiting = v.turn.is_some_and(|t| usize::from(t) != me);
    if !waiting || v.over || hand.away || hand.status != Status::Playing {
        return &[];
    }
    let owed = owed(v, me);
    if hand.last.is_some() && owed == 0 {
        // J'ai déjà joué : mon tour ne revient que si quelqu'un relance.
        return &[Wish::Fold, Wish::Any];
    }
    let mut others = v.hands.iter().enumerate();
    let rival = others.any(|(i, h)| i != me && h.status == Status::Playing);
    if rival && hand.chips > owed {
        &[Wish::Fold, Wish::Follow, Wish::Any, Wish::Raise]
    } else {
        &[Wish::Fold, Wish::Follow, Wish::Any]
    }
}

impl Premove {
    pub fn new(wish: Wish, v: &PokerView, me: usize) -> Self {
        Self {
            wish,
            number: v.number,
            street: v.board.len(),
            owed: owed(v, me),
        }
    }

    /// Vaut-il encore ? Une carte de plus l'annule, et une mise de plus aussi,
    /// sauf pour qui se couche ou suit tout.
    pub fn stands(&self, v: &PokerView, me: usize) -> bool {
        let same = (v.number, v.board.len()) == (self.number, self.street);
        let hand = &v.hands[me];
        same && !v.over
            && !hand.away
            && hand.status == Status::Playing
            && (matches!(self.wish, Wish::Fold | Wish::Any) || owed(v, me) == self.owed)
    }

    /// Mon tour est là.
    pub fn settle(&self, v: &PokerView, me: usize) -> Outcome {
        if !self.stands(v, me) {
            return Outcome::Lapsed;
        }
        match self.wish {
            Wish::Fold if v.call == 0 => Outcome::Confirm,
            Wish::Fold => Outcome::Play(Move::Fold),
            Wish::Raise if v.raise.1 == 0 => Outcome::Lapsed,
            Wish::Raise => Outcome::Play(Move::Raise(v.raise.0)),
            Wish::Follow | Wish::Any if v.call == 0 => Outcome::Play(Move::Check),
            Wish::Follow | Wish::Any => Outcome::Play(Move::Call),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_proto::games::Hand;

    /// Trois joueurs après le flop, je suis le dernier à parler.
    fn view() -> PokerView {
        let hand = Hand {
            chips: 1000,
            bet: 0,
            status: Status::Playing,
            cards: vec![1, 2],
            last: None,
            won: 0,
            rank: None,
            away: false,
        };
        PokerView {
            number: 4,
            button: 2,
            blinds: (10, 20),
            raise_in: 0,
            board: vec![10, 20, 30],
            pot: 60,
            hands: vec![hand.clone(), hand.clone(), hand],
            turn: Some(0),
            call: 0,
            raise: (0, 0),
            over: false,
            best: vec![],
        }
    }

    /// Le joueur 0 mise, puis c'est à moi.
    fn after_bet(bet: u32) -> PokerView {
        let mut v = view();
        v.hands[0].bet = bet;
        (v.turn, v.call, v.raise) = (Some(2), bet, ((bet * 2).max(20), 1000));
        v
    }

    fn settle(wish: Wish, now: &PokerView) -> Outcome {
        Premove::new(wish, &view(), 2).settle(now, 2)
    }

    #[test]
    fn nothing_to_pay() {
        let now = after_bet(0);
        assert_eq!(settle(Wish::Fold, &now), Outcome::Confirm);
        assert_eq!(settle(Wish::Follow, &now), Outcome::Play(Move::Check));
        assert_eq!(settle(Wish::Any, &now), Outcome::Play(Move::Check));
        assert_eq!(settle(Wish::Raise, &now), Outcome::Play(Move::Raise(20)));
    }

    #[test]
    fn a_bet_cancels_what_it_changes() {
        let now = after_bet(100);
        assert_eq!(settle(Wish::Fold, &now), Outcome::Play(Move::Fold));
        assert_eq!(settle(Wish::Follow, &now), Outcome::Lapsed);
        assert_eq!(settle(Wish::Raise, &now), Outcome::Lapsed);
        assert_eq!(settle(Wish::Any, &now), Outcome::Play(Move::Call));
    }

    #[test]
    fn a_known_bet_is_called() {
        let mut then = after_bet(100);
        (then.turn, then.call, then.raise) = (Some(1), 0, (0, 0));
        assert_eq!(owed(&then, 2), 100);
        let mut now = after_bet(100);
        let call = Premove::new(Wish::Follow, &then, 2);
        assert_eq!(call.settle(&now, 2), Outcome::Play(Move::Call));
        // Je ne peux que suivre : la relance choisie tombe.
        now.raise = (0, 0);
        let raise = Premove::new(Wish::Raise, &then, 2);
        assert_eq!(raise.settle(&now, 2), Outcome::Lapsed);
    }

    #[test]
    fn a_new_card_or_hand_cancels() {
        for wish in [Wish::Fold, Wish::Follow, Wish::Any, Wish::Raise] {
            let mut now = after_bet(0);
            now.board.push(40);
            assert_eq!(settle(wish, &now), Outcome::Lapsed);
            let mut now = after_bet(0);
            now.number += 1;
            assert_eq!(settle(wish, &now), Outcome::Lapsed);
        }
    }

    #[test]
    fn a_short_big_blind_still_costs_the_blind() {
        let mut v = view();
        v.board.clear();
        (v.hands[1].bet, v.hands[1].chips) = (5, 0);
        v.hands[1].status = Status::AllIn;
        assert_eq!(owed(&v, 2), 20);
        v.hands[2].chips = 15;
        assert_eq!(owed(&v, 2), 15);
        // À tapis pour suivre : pas de relance.
        assert!(!offers(&v, 2).contains(&Wish::Raise));
    }

    #[test]
    fn offers_follow_the_hand() {
        let mut v = view();
        assert_eq!(offers(&v, 2).len(), 4);
        v.hands[2].last = Some(Move::Check);
        assert_eq!(offers(&v, 2), [Wish::Fold, Wish::Any]);
        v.hands[0].bet = 50;
        assert_eq!(offers(&v, 2).len(), 4);
        v.hands[2].status = Status::Folded;
        assert!(offers(&v, 2).is_empty());
        assert!(offers(&view(), 0).is_empty());
    }
}

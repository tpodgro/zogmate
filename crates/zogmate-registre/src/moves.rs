//! L'historique d'un compte : ce qui a fait monter ou descendre son solde. Il se
//! recalcule en relisant le journal, comme les soldes.

use crate::ledger::Gain;
use crate::rules::Item;
use serde::{Deserialize, Deserializer, Serialize};

/// Mouvements gardés en mémoire pour chaque compte, dans chaque famille : les
/// gains de tous les jours ne chassent pas un vieux don.
pub const KEPT: usize = 200;

/// Un mouvement de mes Sparks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Move {
    pub at: u64,
    /// Ce que le solde a gagné ou perdu, jamais zéro.
    pub change: i64,
    #[serde(deserialize_with = "known")]
    pub what: What,
}

/// D'où vient un mouvement. Une identité vide : ce compte a été effacé depuis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum What {
    Gain(Gain),
    /// Un palier de la saison.
    Season,
    Feedback,
    /// Code cadeau sans palier.
    Code,
    /// Solde corrigé par l'administrateur.
    Adjusted,
    /// Don reçu de cette personne, ou envoyé à elle.
    Received(String),
    Sent(String),
    /// Objets achetés pour quelqu'un.
    Offered {
        to: String,
        items: Vec<Item>,
    },
    Bought(Item),
    /// Un achat rendu : un objet, ou un pack entier.
    Returned(Vec<Item>),
    /// Mise d'une partie, ou Sparks apportés à un cashgame.
    Bet,
    Won,
    /// La partie n'a pas eu lieu, ou je l'ai quittée avant le début.
    Refunded,
    /// Ce que j'ai repris en quittant un cashgame.
    CashedOut,
    /// Le registre est plus récent que cette application.
    Unknown,
}

/// Une raison que cette version ne connaît pas n'empêche pas de lire le reste.
fn known<'de, D: Deserializer<'de>>(from: D) -> Result<What, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or(What::Unknown))
}

/// Les familles de mouvements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Gagné en utilisant Zogmate.
    Earned,
    /// Donné par quelqu'un, ou par un code.
    Received,
    Sent,
    Spent,
    /// Parties où l'on mise.
    Played,
}

impl Move {
    pub fn kind(&self) -> Kind {
        match &self.what {
            What::Gain(Gain::Code(_)) | What::Code | What::Received(_) => Kind::Received,
            What::Gain(_) | What::Season | What::Feedback => Kind::Earned,
            What::Sent(_) | What::Offered { .. } => Kind::Sent,
            What::Bought(_) | What::Returned(_) => Kind::Spent,
            What::Bet | What::Won | What::Refunded | What::CashedOut => Kind::Played,
            What::Adjusted | What::Unknown if self.change < 0 => Kind::Spent,
            What::Adjusted | What::Unknown => Kind::Received,
        }
    }
}

/// Ajoute un mouvement, et oublie le plus vieux de sa famille s'il y en a trop.
pub(crate) fn keep(moves: &mut Vec<Move>, new: Move) {
    let kind = new.kind();
    moves.push(new);
    let mut same = moves.iter().enumerate().filter(|(_, m)| m.kind() == kind);
    let oldest = same.next().map(|(i, _)| i);
    if same.count() >= KEPT
        && let Some(oldest) = oldest
    {
        moves.remove(oldest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_gains_do_not_push_out_a_gift() {
        let mut moves = vec![];
        let sent = What::Sent("b".into());
        let new = |at, change, what| Move { at, change, what };
        keep(&mut moves, new(0, -5, sent.clone()));
        for at in 1..=(KEPT as u64 + 3) {
            keep(&mut moves, new(at, 10, What::Gain(Gain::Voice)));
        }
        assert_eq!(moves.len(), KEPT + 1);
        assert_eq!(moves[0].what, sent);
        assert_eq!(moves[1].at, 4);
    }

    #[test]
    fn a_reason_from_the_future_is_still_read() {
        for what in [r#""later""#, r#"{"gain":"later"}"#, r#"{"later":{"a":1}}"#] {
            let text = format!(r#"{{"at":1,"change":-2,"what":{what}}}"#);
            let read: Move = serde_json::from_str(&text).unwrap();
            assert_eq!((read.change, read.what), (-2, What::Unknown));
        }
    }
}

//! Sondages et évènements : un message qui attend des réponses (protocole 14).
//!
//! Le message garde un texte qui les résume : c'est lui que lisent les versions
//! plus anciennes, les citations et les notifications.

use serde::{Deserialize, Serialize};

/// Nombre de réponses d'un sondage.
pub const MIN_ANSWERS: usize = 2;
pub const MAX_ANSWERS: usize = 10;
/// Longueurs maximales, en caractères.
pub const MAX_QUESTION: usize = 300;
pub const MAX_ANSWER: usize = 80;
pub const MAX_EVENT_NAME: usize = 100;
pub const MAX_EVENT_ABOUT: usize = 1000;
pub const MAX_EVENT_PLACE: usize = 150;
/// Durée la plus longue d'un sondage : 32 jours.
pub const MAX_POLL_SECS: u32 = 32 * 24 * 3600;
/// Réponses à un évènement : je viens, peut-être, je ne viens pas.
pub const EVENT_CHOICES: usize = 3;
pub const GOING: u8 = 0;
pub const MAYBE: u8 = 1;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Poll {
    pub question: String,
    pub answers: Vec<String>,
    /// Chacun peut choisir plusieurs réponses.
    pub multiple: bool,
    /// Secondes pendant lesquelles on peut voter (0 = sans limite).
    pub duration: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Meeting {
    pub name: String,
    pub about: String,
    /// Début et fin, en secondes Unix (fin à 0 = non précisée).
    pub start: u64,
    pub end: u64,
    pub place: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum CardBody {
    Poll(Poll),
    Event(Meeting),
}

/// Ceux qui ont choisi une réponse, dans l'ordre d'arrivée.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Votes {
    pub by: Vec<String>,
    /// Pseudos correspondants.
    pub names: Vec<String>,
}

/// Un sondage ou un évènement, et ses réponses.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Card {
    pub body: CardBody,
    /// Fin des votes, en secondes Unix (0 = sans limite).
    pub ends: u64,
    /// Une liste par réponse possible.
    pub votes: Vec<Votes>,
}

/// Une ligne courte et propre.
fn line(text: &str, max: usize) -> String {
    super::clean_text(&text.replace('\n', " "), max)
}

impl CardBody {
    /// Remet ce qu'un client a envoyé dans des bornes raisonnables. `None` si
    /// l'essentiel manque.
    pub fn sanitized(self) -> Option<Self> {
        match self {
            CardBody::Poll(p) => {
                let answers: Vec<String> = p
                    .answers
                    .iter()
                    .map(|a| line(a, MAX_ANSWER))
                    .filter(|a| !a.is_empty())
                    .take(MAX_ANSWERS)
                    .collect();
                let question = line(&p.question, MAX_QUESTION);
                (!question.is_empty() && answers.len() >= MIN_ANSWERS).then_some(CardBody::Poll(
                    Poll {
                        question,
                        answers,
                        multiple: p.multiple,
                        duration: p.duration.min(MAX_POLL_SECS),
                    },
                ))
            }
            CardBody::Event(e) => {
                let name = line(&e.name, MAX_EVENT_NAME);
                // Au-delà de l'an 9999, plus aucune date ne s'affiche.
                let dated = (1..253_402_300_800).contains(&e.start) && e.end < 253_402_300_800;
                (!name.is_empty() && dated).then(|| {
                    CardBody::Event(Meeting {
                        name,
                        about: super::clean_text(&e.about, MAX_EVENT_ABOUT),
                        start: e.start,
                        end: if e.end > e.start { e.end } else { 0 },
                        place: line(&e.place, MAX_EVENT_PLACE),
                    })
                })
            }
        }
    }

    /// Nombre de réponses possibles.
    pub fn choices(&self) -> usize {
        match self {
            CardBody::Poll(p) => p.answers.len(),
            CardBody::Event(_) => EVENT_CHOICES,
        }
    }

    pub fn multiple(&self) -> bool {
        matches!(self, CardBody::Poll(p) if p.multiple)
    }

    /// Texte du message qui porte le sondage ou l'évènement.
    pub fn summary(&self) -> String {
        match self {
            CardBody::Poll(p) => {
                let mut text = format!("📊 {}", p.question);
                for a in &p.answers {
                    text.push_str("\n• ");
                    text.push_str(a);
                }
                text
            }
            CardBody::Event(e) => {
                let mut text = format!("📅 {}", e.name);
                if !e.place.is_empty() {
                    text.push_str(&format!("\n📍 {}", e.place));
                }
                if !e.about.is_empty() {
                    text.push('\n');
                    text.push_str(&e.about);
                }
                text
            }
        }
    }
}

impl Card {
    pub fn new(body: CardBody, now: u64) -> Self {
        let ends = match &body {
            CardBody::Poll(p) if p.duration > 0 => now + u64::from(p.duration),
            _ => 0,
        };
        let votes = vec![Votes::default(); body.choices()];
        Self { body, ends, votes }
    }

    /// Les votes sont-ils terminés ?
    pub fn closed(&self, now: u64) -> bool {
        self.ends > 0 && now >= self.ends
    }

    /// Remplace les choix d'une personne (aucun = elle retire sa réponse).
    pub fn vote(&mut self, identity: &str, name: &str, choices: &[u8]) {
        let single = !self.body.multiple();
        let mut taken = false;
        for (i, v) in self.votes.iter_mut().enumerate() {
            let wanted = choices.iter().any(|c| usize::from(*c) == i) && !(single && taken);
            taken |= wanted;
            let at = v.by.iter().position(|b| b == identity);
            match (at, wanted) {
                (None, true) => {
                    v.by.push(identity.to_string());
                    v.names.push(name.to_string());
                }
                (Some(j), false) => {
                    v.by.remove(j);
                    if j < v.names.len() {
                        v.names.remove(j);
                    }
                }
                _ => {}
            }
        }
    }

    /// Cette personne a-t-elle déjà voté à ce sondage ? Un vote est définitif ;
    /// la réponse à un évènement, elle, peut changer.
    pub fn locked(&self, identity: &str) -> bool {
        matches!(self.body, CardBody::Poll(_)) && !self.choices_of(identity).is_empty()
    }

    /// Réponses déjà choisies par cette personne.
    pub fn choices_of(&self, identity: &str) -> Vec<u8> {
        self.votes
            .iter()
            .enumerate()
            .filter(|(_, v)| v.by.iter().any(|b| b == identity))
            .map(|(i, _)| i as u8)
            .collect()
    }

    /// Nombre de personnes qui ont répondu.
    pub fn voters(&self) -> usize {
        let mut all: Vec<&String> = self.votes.iter().flat_map(|v| &v.by).collect();
        all.sort_unstable();
        all.dedup();
        all.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn poll(multiple: bool) -> CardBody {
        CardBody::Poll(Poll {
            question: "On joue\nà quoi ?".into(),
            answers: vec!["Échecs".into(), "  ".into(), "Dames".into(), "Go".into()],
            multiple,
            duration: 3600,
        })
    }

    #[test]
    fn drafts_are_cleaned() {
        let Some(CardBody::Poll(p)) = poll(false).sanitized() else {
            panic!("refusé");
        };
        assert_eq!(p.question, "On joue à quoi ?");
        assert_eq!(p.answers, ["Échecs", "Dames", "Go"]);
        let lonely = CardBody::Poll(Poll {
            question: "?".into(),
            answers: vec!["oui".into()],
            ..Default::default()
        });
        assert!(lonely.sanitized().is_none());
        let event = |start, end| {
            CardBody::Event(Meeting {
                name: "Tournoi".into(),
                start,
                end,
                ..Default::default()
            })
            .sanitized()
        };
        assert!(event(0, 0).is_none());
        assert!(event(u64::MAX, 0).is_none());
        // Une fin avant le début est oubliée.
        assert!(matches!(event(100, 50), Some(CardBody::Event(e)) if e.end == 0));
    }

    #[test]
    fn one_answer_replaces_the_other() {
        let mut card = Card::new(poll(false).sanitized().unwrap(), 1000);
        card.vote("a", "Zoé", &[0]);
        card.vote("a", "Zoé", &[2, 1]);
        assert_eq!(card.choices_of("a"), [1]);
        card.vote("b", "Jean", &[1, 9]);
        assert_eq!((card.votes[1].by.len(), card.voters()), (2, 2));
        card.vote("a", "Zoé", &[]);
        assert_eq!(card.votes[1].names, ["Jean"]);
        assert!(!card.closed(4599) && card.closed(4600));
    }

    #[test]
    fn a_poll_vote_is_final_but_not_an_event_answer() {
        let mut card = Card::new(poll(true).sanitized().unwrap(), 0);
        assert!(!card.locked("a"));
        card.vote("a", "Zoé", &[2]);
        assert!(card.locked("a") && !card.locked("b"));
        let mut party = Card::new(CardBody::Event(Meeting::default()), 0);
        party.vote("a", "Zoé", &[GOING]);
        assert!(!party.locked("a"));
    }

    #[test]
    fn several_answers_when_allowed() {
        let mut card = Card::new(poll(true).sanitized().unwrap(), 0);
        card.vote("a", "Zoé", &[0, 2]);
        assert_eq!(card.choices_of("a"), [0, 2]);
        assert_eq!(card.voters(), 1);
    }
}

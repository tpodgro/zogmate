//! Le dessin à deviner : chacun son tour dessine un mot, les autres le cherchent.
//! Plus on trouve vite, plus on marque ; le dessinateur marque avec eux.

use super::{below, shuffle};
use std::collections::HashSet;
use zogmate_proto::games::{DrawPhase, DrawSetup, Ink, plain};

const FRENCH: &str = include_str!("../../../../assets/jeux/mots-fr.txt");
const ENGLISH: &str = include_str!("../../../../assets/jeux/mots-en.txt");

/// Secondes pour choisir un mot, et pour lire la réponse.
pub const CHOOSE: u32 = 15;
pub const REVEAL: u32 = 6;

/// Au-delà, la feuille est pleine : il faut effacer.
const MAX_STROKES: usize = 6000;
const MAX_SHEET_POINTS: usize = 60_000;

/// Les mots d'une langue.
fn dictionary(english: bool) -> impl Iterator<Item = &'static str> {
    let list = if english { ENGLISH } else { FRENCH };
    list.lines().map(str::trim).filter(|w| !w.is_empty())
}

/// Ce que donne une proposition.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Found,
    /// À une lettre près.
    Near,
    /// Une autre proposition. Vrai : entre ceux qui savent déjà.
    Talk(bool),
}

pub struct Sketch {
    pub setup: DrawSetup,
    pub round: u8,
    pub artist: usize,
    pub phase: DrawPhase,
    pub word: String,
    pub choices: Vec<String>,
    pub found: Vec<usize>,
    pub gains: Vec<(usize, u32)>,
    pub sheet: Vec<Ink>,
    points: usize,
    /// Lettres montrées, dans l'ordre où elles le sont.
    hints: Vec<usize>,
    /// Qui a dessiné pendant cette manche.
    drawn: HashSet<usize>,
    /// Mots déjà proposés.
    used: HashSet<String>,
}

impl Sketch {
    pub fn new(setup: DrawSetup) -> Self {
        Self {
            setup,
            round: 1,
            artist: 0,
            phase: DrawPhase::Reveal,
            word: String::new(),
            choices: vec![],
            found: vec![],
            gains: vec![],
            sheet: vec![],
            points: 0,
            hints: vec![],
            drawn: HashSet::new(),
            used: HashSet::new(),
        }
    }

    /// Passe au dessinateur suivant parmi ceux qui sont là. Faux : la partie est
    /// finie.
    pub fn next_artist(&mut self, here: &[bool]) -> bool {
        let find =
            |drawn: &HashSet<usize>| (0..here.len()).find(|i| here[*i] && !drawn.contains(i));
        let next = match find(&self.drawn) {
            Some(next) => next,
            None => {
                self.round += 1;
                self.drawn.clear();
                match find(&self.drawn) {
                    Some(next) if self.round <= self.setup.rounds => next,
                    _ => return false,
                }
            }
        };
        self.drawn.insert(next);
        self.artist = next;
        self.phase = DrawPhase::Choosing;
        self.word.clear();
        self.choices = self.three_words();
        self.found.clear();
        self.gains.clear();
        self.hints.clear();
        self.clear();
        true
    }

    fn three_words(&mut self) -> Vec<String> {
        let mine = self.setup.words.iter().map(String::as_str);
        let common = dictionary(self.setup.english).filter(|_| !self.setup.only_mine);
        // Les mots ajoutés sont peu nombreux à côté du dictionnaire : une place
        // sur trois leur revient tant qu'il en reste.
        let fresh = |w: &&str| !self.used.contains(&plain(w));
        let mut mine: Vec<&str> = mine.filter(fresh).collect();
        let mut common: Vec<&str> = common.filter(fresh).collect();
        if mine.len() + common.len() < 3 {
            // Tous sont passés : on les remet dans le sac.
            self.used.clear();
            mine = self.setup.words.iter().map(String::as_str).collect();
            if !self.setup.only_mine {
                common = dictionary(self.setup.english).collect();
            }
        }
        shuffle(&mut mine);
        let mut out: Vec<String> = vec![];
        let wanted = if common.is_empty() { 3 } else { 1 };
        out.extend(mine.into_iter().take(wanted).map(String::from));
        while out.len() < 3 && !common.is_empty() {
            let word = common.swap_remove(below(common.len()));
            if out.iter().all(|w| plain(w) != plain(word)) {
                out.push(word.to_string());
            }
        }
        shuffle(&mut out);
        self.used.extend(out.iter().map(|w| plain(w)));
        out
    }

    /// Le mot est choisi, on dessine.
    pub fn pick(&mut self, n: usize) -> bool {
        if self.phase != DrawPhase::Choosing || n >= self.choices.len() {
            return false;
        }
        self.word = self.choices.swap_remove(n);
        self.choices.clear();
        self.phase = DrawPhase::Drawing;
        let letters = self.word.chars().enumerate();
        let mut letters: Vec<usize> = letters
            .filter(|(_, c)| c.is_alphanumeric())
            .map(|(i, _)| i)
            .collect();
        shuffle(&mut letters);
        letters.truncate(match letters.len() {
            0..=3 => 0,
            n => (n / 3).min(4),
        });
        self.hints = letters;
        true
    }

    /// Le mot avec ses lettres cachées. Les indices arrivent peu à peu dans la
    /// seconde moitié du temps ; `spent` : la part écoulée, de 0 à 1.
    pub fn masked(&self, spent: f32) -> String {
        let shown = &self.hints[..self.hint_count(spent)];
        let hide = |(i, c): (usize, char)| {
            if c.is_alphanumeric() && !shown.contains(&i) {
                '_'
            } else {
                c
            }
        };
        self.word.chars().enumerate().map(hide).collect()
    }

    pub fn hint_count(&self, spent: f32) -> usize {
        let n = self.hints.len();
        let step = 0.5 / (n + 1) as f32;
        (((spent - 0.5) / step).max(0.0) as usize).min(n)
    }

    pub fn ink(&mut self, ink: Ink) -> Result<(), &'static str> {
        if !ink.valid() {
            return Err("ce trait ne peut pas être dessiné");
        }
        // Un trait se poursuit, il ne commence pas au milieu.
        let follows = matches!(self.sheet.last(), Some(Ink::Line { .. }));
        if matches!(ink, Ink::Line { start: false, .. }) && !follows {
            return Err("ce trait ne peut pas être dessiné");
        }
        if let Ink::Line { points, .. } = &ink {
            if self.points + points.len() > MAX_SHEET_POINTS || self.sheet.len() >= MAX_STROKES {
                return Err("la feuille est pleine : efface pour continuer");
            }
            self.points += points.len();
        }
        if ink == Ink::Clear {
            self.points = 0;
        }
        ink.add_to(&mut self.sheet);
        Ok(())
    }

    fn clear(&mut self) {
        self.sheet.clear();
        self.points = 0;
    }

    /// Une proposition de `seat`, avec `left` du temps restant, de 0 à 1.
    pub fn guess(&mut self, seat: Option<usize>, text: &str, left: f32) -> Answer {
        if self.phase != DrawPhase::Drawing {
            return Answer::Talk(false);
        }
        let Some(seat) = seat else {
            return Answer::Talk(false);
        };
        if seat == self.artist || self.found.contains(&seat) {
            return Answer::Talk(true);
        }
        let (said, word) = (plain(text), plain(&self.word));
        if said == word {
            self.found.push(seat);
            let first = if self.found.len() == 1 { 50 } else { 0 };
            let points = 50 + first + (200.0 * left.clamp(0.0, 1.0)).round() as u32;
            self.gains.push((seat, points));
            return Answer::Found;
        }
        if word.chars().count() > 3 && close(&said, &word) {
            Answer::Near
        } else {
            Answer::Talk(false)
        }
    }

    /// Tous ceux qui cherchaient ont-ils trouvé ?
    pub fn all_found(&self, here: &[bool]) -> bool {
        let seeks = |i: &usize| here[*i] && *i != self.artist;
        let mut seekers = (0..here.len()).filter(seeks).peekable();
        seekers.peek().is_some() && seekers.all(|i| self.found.contains(&i))
    }

    /// Montre le mot, et compte les points du dessinateur : la moyenne de ce
    /// qu'ont marqué les autres, ceux qui n'ont rien trouvé compris.
    pub fn reveal(&mut self, here: &[bool]) {
        if self.phase == DrawPhase::Drawing && !self.found.is_empty() {
            let away = |i: &usize| *i != self.artist && (here[*i] || self.found.contains(i));
            let seekers = (0..here.len()).filter(away).count().max(1) as u32;
            let sum: u32 = self.gains.iter().map(|(_, n)| n).sum();
            self.gains.push((self.artist, sum / seekers));
        }
        self.phase = DrawPhase::Reveal;
        self.choices.clear();
    }
}

/// Une seule lettre d'écart : ajoutée, oubliée, changée, ou deux inversées.
fn close(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[same..], &b[same..]);
    match (x.len(), y.len()) {
        (0, 0) => false,
        (n, m) if n == m => {
            x[1..] == y[1..] || n > 1 && x[0] == y[1] && x[1] == y[0] && x[2..] == y[2..]
        }
        (n, m) if n == m + 1 => x[1..] == *y,
        (n, m) if n + 1 == m => *x == y[1..],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_lists_are_clean() {
        for english in [false, true] {
            let mut seen = HashSet::new();
            for w in dictionary(english) {
                assert!(w.chars().count() <= zogmate_proto::games::MAX_WORD, "{w}");
                assert!(plain(w).len() > 1, "{w}");
                assert!(seen.insert(plain(w)), "en double : {w}");
            }
            assert!(seen.len() >= 300, "{}", seen.len());
        }
    }

    #[test]
    fn one_letter_away_is_close() {
        for (a, b) in [
            ("maisn", "maison"),
            ("maisson", "maison"),
            ("maizon", "maison"),
            ("miason", "maison"),
            ("aison", "maison"),
            ("maiso", "maison"),
        ] {
            assert!(close(a, b), "{a} {b}");
        }
        for (a, b) in [("maison", "maison"), ("raisin", "maison"), ("", "maison")] {
            assert!(!close(a, b), "{a} {b}");
        }
    }

    fn started(word: &str) -> Sketch {
        let mut s = Sketch::new(DrawSetup::default());
        assert!(s.next_artist(&[true; 3]));
        assert_eq!(s.choices.len(), 3);
        s.choices[1] = word.into();
        assert!(s.pick(1));
        s
    }

    #[test]
    fn a_turn_scores_the_fast_and_the_artist() {
        let mut s = started("Arc-en-ciel");
        assert_eq!(s.guess(Some(1), "arc en siel", 0.9), Answer::Near);
        assert_eq!(s.guess(Some(1), "pluie", 0.9), Answer::Talk(false));
        assert_eq!(s.guess(Some(0), "arc en ciel", 0.9), Answer::Talk(true));
        assert_eq!(s.guess(Some(2), "ARC EN CIEL", 0.5), Answer::Found);
        assert!(!s.all_found(&[true; 3]));
        assert!(s.all_found(&[true, false, true]));
        assert_eq!(s.guess(Some(2), "facile", 0.5), Answer::Talk(true));
        assert_eq!(s.guess(Some(1), "arcenciel", 0.1), Answer::Found);
        s.reveal(&[true; 3]);
        assert_eq!(s.gains, [(2, 200), (1, 70), (0, 135)]);
    }

    #[test]
    fn hints_come_late_and_never_tell_all() {
        let s = started("Tour Eiffel");
        assert_eq!(s.masked(0.0), "____ ______");
        assert_eq!(s.masked(0.5), "____ ______");
        let hidden = s.masked(1.0).chars().filter(|c| *c == '_').count();
        assert_eq!(hidden, 10 - 3);
        assert_eq!(started("Clé").masked(1.0), "___");
    }

    #[test]
    fn everybody_draws_in_each_round() {
        let mut s = Sketch::new(DrawSetup {
            rounds: 2,
            ..Default::default()
        });
        let mut order = vec![];
        let mut words = HashSet::new();
        while s.next_artist(&[true, false, true]) {
            order.push((s.round, s.artist));
            for w in &s.choices {
                assert!(words.insert(w.clone()), "proposé deux fois : {w}");
            }
        }
        assert_eq!(order, [(1, 0), (1, 2), (2, 0), (2, 2)]);
    }

    #[test]
    fn my_words_alone_are_enough() {
        let mut s = Sketch::new(DrawSetup {
            rounds: 10,
            words: (0..10).map(|i| format!("mot {i}")).collect(),
            only_mine: true,
            ..Default::default()
        });
        while s.next_artist(&[true; 2]) {
            assert_eq!(s.choices.len(), 3);
            assert!(s.choices.iter().all(|w| w.starts_with("mot")));
        }
    }

    #[test]
    fn the_sheet_refuses_nonsense() {
        let mut s = started("Chat");
        let line = |start| Ink::Line {
            start,
            ink: 1,
            width: 5,
            points: vec![(1, 1)],
        };
        assert!(s.ink(line(false)).is_err());
        assert!(s.ink(line(true)).is_ok());
        assert!(s.ink(line(false)).is_ok());
        assert_eq!(s.sheet.len(), 2);
        s.ink(Ink::Undo).unwrap();
        assert!(s.sheet.is_empty());
    }
}

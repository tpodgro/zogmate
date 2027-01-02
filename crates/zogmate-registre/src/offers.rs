//! Les serveurs offerts : qui en demande un, et ce qu'on lui répond.
//!
//! L'application signe sa demande comme pour les Sparks, mais n'a pas besoin d'un
//! compte Sparks. L'administrateur répond depuis son panel. La clé du serveur ne
//! sort d'ici que vers l'identité qui l'a demandé, et s'efface une fois reçue.
//!
//! Le fichier garde les demandes, jamais d'adresse.

use crate::census::home;
use crate::rules::DAY;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;

pub const NAME_MAX: usize = 40;
pub const ABOUT_MIN: usize = 10;
pub const ABOUT_MAX: usize = 300;
pub const PEOPLE_MAX: u16 = 50;
/// Demandes reçues d'un même foyer en un jour.
const PER_ADDRESS: u32 = 3;
/// Demandes sans réponse, pour tout le monde.
const WAITING_MAX: usize = 200;
/// Un refus se lit un mois, puis s'efface.
const REFUSED: u64 = 30 * DAY;

/// Ce que l'application envoie.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wish {
    /// Nom du serveur voulu.
    pub name: String,
    pub people: u16,
    /// Le groupe, en une phrase.
    pub about: String,
    pub nickname: String,
}

/// Où en est ma demande.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    Waiting,
    Refused,
    Ready {
        /// Ce qu'il faut taper pour entrer.
        address: String,
        /// Fait de moi son administrateur, une seule fois. Rien : déjà reçue.
        key: Option<String>,
    },
}

/// Ce que l'application apprend de l'offre.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seen {
    /// L'offre est ouverte, même s'il ne reste rien.
    pub open: bool,
    pub left: u32,
    /// Ma demande : le nom du serveur, et où elle en est.
    pub mine: Option<(String, Standing)>,
}

/// Une demande, telle que le panel la voit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Ask {
    pub n: u32,
    pub identity: String,
    pub at: u64,
    pub wish: Wish,
    pub standing: Standing,
    /// L'identifiant du serveur chez l'hébergeur, une fois créé.
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub answered: u64,
}

/// Pourquoi une demande est refusée d'office.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum No {
    BadRequest,
    /// Plus de place, ou offre fermée.
    Full,
    /// Une demande est déjà en cours.
    Already,
    TooMany,
    Unavailable,
}

impl No {
    pub fn code(self) -> &'static str {
        match self {
            Self::BadRequest => "bad_request",
            Self::Full => "offer_full",
            Self::Already => "offer_already",
            Self::TooMany => "too_many",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct Book {
    /// Serveurs offerts en tout. Zéro : l'offre est fermée.
    places: u32,
    last: u32,
    asks: Vec<Ask>,
}

/// Ce que le panel affiche.
#[derive(Debug, Serialize, Deserialize)]
pub struct Desk {
    pub places: u32,
    pub left: u32,
    pub asks: Vec<Ask>,
}

pub(crate) struct Offers {
    path: PathBuf,
    book: Book,
    /// Demandes du jour, par foyer. En mémoire seulement.
    day: u64,
    asked: HashMap<IpAddr, u32>,
}

/// Le texte tient sur une ligne et ne sort pas d'une configuration.
fn plain(text: &str, least: usize, most: usize) -> bool {
    let odd = |c: char| c.is_control() || c == '"' || c == '\\';
    (least..=most).contains(&text.chars().count()) && text.trim() == text && !text.contains(odd)
}

impl Offers {
    /// Un fichier illisible est mis de côté : les Sparks continuent sans lui.
    pub fn open(path: PathBuf) -> Self {
        let book = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|e| {
                tracing::error!("serveurs offerts illisibles, mis de côté : {e}");
                let _ = std::fs::rename(&path, path.with_extension("illisible"));
                Book::default()
            }),
            Err(_) => Book::default(),
        };
        Self {
            path,
            book,
            day: 0,
            asked: HashMap::new(),
        }
    }

    /// Écrit `book`, puis l'adopte : rien n'est promis sans être gardé.
    fn keep(&mut self, book: Book) -> Result<(), No> {
        let write = || -> Result<()> {
            let new = self.path.with_extension("nouveau");
            let _ = std::fs::remove_file(&new);
            // Une clé de serveur peut s'y trouver.
            crate::signed::write_private(&new, &serde_json::to_vec(&book)?)?;
            std::fs::rename(&new, &self.path).context("remplacement des serveurs offerts")
        };
        write().map_err(|e| {
            tracing::error!("serveurs offerts non écrits : {e:#}");
            No::Unavailable
        })?;
        self.book = book;
        Ok(())
    }

    fn left(&self) -> u32 {
        let given = self.book.asks.iter();
        let given = given.filter(|a| matches!(a.standing, Standing::Ready { .. }));
        self.book.places.saturating_sub(given.count() as u32)
    }

    pub fn seen(&self, identity: &str) -> Seen {
        let mine = self.book.asks.iter().rev().find(|a| a.identity == identity);
        Seen {
            open: self.book.places > 0,
            left: self.left(),
            mine: mine.map(|a| (a.wish.name.clone(), a.standing.clone())),
        }
    }

    pub fn ask(&mut self, identity: &str, wish: Wish, from: IpAddr, now: u64) -> Result<(), No> {
        if !plain(&wish.name, 2, NAME_MAX)
            || !plain(&wish.nickname, 1, 32)
            || !(1..=PEOPLE_MAX).contains(&wish.people)
            || !(ABOUT_MIN..=ABOUT_MAX).contains(&wish.about.trim().chars().count())
            || wish.about.contains(|c: char| c.is_control() && c != '\n')
        {
            return Err(No::BadRequest);
        }
        if self.left() == 0 {
            return Err(No::Full);
        }
        let mut book = self.book.clone();
        // Après un refus, on peut redemander.
        book.asks.retain(|a| match a.standing {
            Standing::Refused => a.identity != identity && now < a.answered + REFUSED,
            _ => true,
        });
        if book.asks.iter().any(|a| a.identity == identity) {
            return Err(No::Already);
        }
        if self.day != now / DAY {
            self.day = now / DAY;
            self.asked.clear();
        }
        let waiting = |a: &&Ask| a.standing == Standing::Waiting;
        let near = self.asked.entry(home(from)).or_default();
        if *near >= PER_ADDRESS || book.asks.iter().filter(waiting).count() >= WAITING_MAX {
            return Err(No::TooMany);
        }
        *near += 1;
        book.last += 1;
        book.asks.push(Ask {
            n: book.last,
            identity: identity.into(),
            at: now,
            wish,
            standing: Standing::Waiting,
            server: String::new(),
            answered: 0,
        });
        self.keep(book)
    }

    /// Retire ma demande, tant qu'aucun serveur n'existe.
    pub fn cancel(&mut self, identity: &str) -> Result<(), No> {
        let mut book = self.book.clone();
        let given = |a: &Ask| matches!(a.standing, Standing::Ready { .. });
        book.asks.retain(|a| a.identity != identity || given(a));
        self.keep(book)
    }

    /// Le serveur a fait de moi son administrateur : sa clé ne sert plus.
    pub fn taken(&mut self, identity: &str) -> Result<(), No> {
        let mut book = self.book.clone();
        for a in book.asks.iter_mut().filter(|a| a.identity == identity) {
            if let Standing::Ready { key, .. } = &mut a.standing {
                *key = None;
            }
        }
        self.keep(book)
    }

    /// Le compte s'efface : il ne reste que la place occupée par son serveur.
    pub fn forget(&mut self, identity: &str) {
        if !self.book.asks.iter().any(|a| a.identity == identity) {
            return;
        }
        let _ = self.cancel(identity);
        let mut book = self.book.clone();
        for a in book.asks.iter_mut().filter(|a| a.identity == identity) {
            a.identity.clear();
            a.wish.about.clear();
            a.wish.nickname.clear();
            if let Standing::Ready { key, .. } = &mut a.standing {
                *key = None;
            }
        }
        let _ = self.keep(book);
    }

    pub fn desk(&mut self, now: u64) -> Desk {
        let old = |a: &Ask| a.standing == Standing::Refused && now >= a.answered + REFUSED;
        if self.book.asks.iter().any(old) {
            let mut book = self.book.clone();
            book.asks.retain(|a| !old(a));
            let _ = self.keep(book);
        }
        let mut asks = self.book.asks.clone();
        for a in &mut asks {
            // Le panel vient de la donner, il n'a pas à la relire.
            if let Standing::Ready { key, .. } = &mut a.standing {
                *key = None;
            }
        }
        Desk {
            places: self.book.places,
            left: self.left(),
            asks,
        }
    }

    pub fn set_places(&mut self, places: u32) -> Result<(), No> {
        let mut book = self.book.clone();
        book.places = places;
        self.keep(book)
    }

    /// Répond à une demande qui attend. `server` : l'identifiant du serveur créé.
    pub fn answer(&mut self, n: u32, server: &str, standing: Standing, now: u64) -> Result<(), No> {
        let mut book = self.book.clone();
        let mut asks = book.asks.iter_mut();
        let ask = asks.find(|a| a.n == n && a.standing == Standing::Waiting);
        let ask = ask.ok_or(No::BadRequest)?;
        ask.standing = standing;
        ask.server = server.into();
        ask.answered = now;
        self.keep(book)
    }

    /// Ce serveur n'existe plus : sa place se libère.
    pub fn end(&mut self, server: &str) -> Result<(), No> {
        let mut book = self.book.clone();
        book.asks
            .retain(|a| a.server.is_empty() || a.server != server);
        self.keep(book)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(name: &str) -> Wish {
        Wish {
            name: name.into(),
            people: 8,
            about: "On joue ensemble le soir.".into(),
            nickname: "Zoé".into(),
        }
    }

    fn ready() -> Standing {
        Standing::Ready {
            address: "Potes#K7QF2M9XTB".into(),
            key: Some("secrete".into()),
        }
    }

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn offers() -> (Dir, Offers) {
        let dir = std::env::temp_dir().join(crate::random_code(20));
        std::fs::create_dir_all(&dir).unwrap();
        let offers = Offers::open(dir.join("offres.json"));
        (Dir(dir), offers)
    }

    #[test]
    fn a_wish_becomes_a_server() {
        let (dir, mut o) = offers();
        let ip = "192.0.2.1".parse().unwrap();
        assert_eq!(o.seen("a"), Seen::default());
        assert_eq!(o.ask("a", wish("Potes"), ip, 1), Err(No::Full));
        o.set_places(1).unwrap();
        o.ask("a", wish("Potes"), ip, 1).unwrap();
        assert_eq!(o.ask("a", wish("Autre"), ip, 1), Err(No::Already));
        o.ask("b", wish("Club"), ip, 1).unwrap();
        o.answer(1, "potes", ready(), 2).unwrap();
        // On ne répond qu'une fois.
        assert_eq!(o.answer(1, "", Standing::Refused, 2), Err(No::BadRequest));
        // Un redémarrage n'oublie rien, et la clé ne va qu'à la bonne personne.
        let mut o = Offers::open(dir.0.join("offres.json"));
        assert_eq!(o.seen("a").mine, Some(("Potes".into(), ready())));
        let b = o.seen("b");
        assert_eq!((b.open, b.left), (true, 0));
        assert_eq!(b.mine, Some(("Club".into(), Standing::Waiting)));
        assert!(
            !serde_json::to_string(&o.desk(3))
                .unwrap()
                .contains("secrete")
        );
        // Annuler ne rend pas la place d'un serveur qui tourne.
        o.cancel("a").unwrap();
        o.taken("a").unwrap();
        assert!(
            !std::fs::read_to_string(dir.0.join("offres.json"))
                .unwrap()
                .contains("secrete")
        );
        assert_eq!(o.seen("c").left, 0);
        o.end("potes").unwrap();
        assert_eq!((o.seen("a").left, o.seen("a").mine), (1, None));
    }

    #[test]
    fn a_refusal_lets_people_ask_again() {
        let (_dir, mut o) = offers();
        let ip = "192.0.2.1".parse().unwrap();
        o.set_places(3).unwrap();
        o.ask("a", wish("Potes"), ip, 1).unwrap();
        o.answer(1, "", Standing::Refused, 2).unwrap();
        assert_eq!(o.seen("a").mine.unwrap().1, Standing::Refused);
        o.ask("a", wish("Potes"), ip, 3).unwrap();
        o.answer(2, "", Standing::Refused, 4).unwrap();
        assert!(o.desk(5 + REFUSED).asks.is_empty());
    }

    #[test]
    fn wishes_are_bounded() {
        let (_dir, mut o) = offers();
        let ip = "192.0.2.1".parse().unwrap();
        o.set_places(3).unwrap();
        for name in ["", "a", " Potes", "a\"b", "a\\b", "a\nb", &"a".repeat(41)] {
            assert_eq!(
                o.ask("a", wish(name), ip, 1),
                Err(No::BadRequest),
                "{name:?}"
            );
        }
        let short = Wish {
            about: "court".into(),
            ..wish("Potes")
        };
        assert_eq!(o.ask("a", short, ip, 1), Err(No::BadRequest));
        let crowd = Wish {
            people: PEOPLE_MAX + 1,
            ..wish("Potes")
        };
        assert_eq!(o.ask("a", crowd, ip, 1), Err(No::BadRequest));
        for id in ["a", "b", "c"] {
            o.ask(id, wish("Potes"), ip, 1).unwrap();
        }
        assert_eq!(o.ask("d", wish("Potes"), ip, 1), Err(No::TooMany));
        o.ask("d", wish("Potes"), ip, DAY).unwrap();
        o.answer(1, "potes", ready(), 2).unwrap();
        o.forget("a");
        o.forget("b");
        let kept = serde_json::to_string(&o.desk(2).asks).unwrap();
        assert!(!kept.contains(r#""identity":"a""#) && !kept.contains(r#""identity":"b""#));
        assert_eq!(o.seen("z").left, 2);
    }
}

//! Les jeux d'un canal : un dessin à deviner (« Gribouille »), un poker, et une
//! veillée où des Souffleurs se cachent parmi les flammes (« Qui a soufflé ? »,
//! dans [`crate::refuge`]), et un village à défendre des Loups-garous
//! (« Loup-garou », dans [`crate::wolves`]).
//!
//! Le serveur tient la partie. Chacun reçoit sa vue de la table, sans ce qu'il ne
//! doit pas savoir : le mot à trouver, les cartes des autres.

use crate::refuge::{MAX_FLAMES, MIN_FLAMES, RefugeAct, RefugeSetup, RefugeTest, RefugeView};
use crate::wolves::{MAX_VILLAGE, MIN_VILLAGE, WolfAct, WolfTest, WolvesSetup, WolvesView};
use crate::{ChannelId, clean_text};
use serde::{Deserialize, Serialize};

/// Places autour d'une table.
pub const MAX_ARTISTS: usize = 12;
pub const MAX_POKER: usize = 8;
/// Salles où jouer au poker. La première, le salon, est celle de départ.
pub const ROOMS: u8 = 5;

/// La mise par joueur, en Sparks, est au choix du gérant. Zéro : partie gratuite.
/// Cette borne ne sert qu'à garder des comptes justes : huit mises tiennent dans
/// un `u32`.
pub const MAX_STAKE: u32 = 100_000_000;
/// Ce que reçoit chaque place payée d'un tournoi, en pour cent du pot, selon le
/// nombre de places payées. La première ligne : le gagnant emporte tout.
pub const PRIZES: [&[u32]; 4] = [&[100], &[65, 35], &[50, 30, 20], &[40, 30, 20, 10]];

/// Places vraiment payées : toujours moins que de joueurs, pour que quelqu'un perde.
pub fn paid_places(places: u8, players: usize) -> usize {
    let most = players.saturating_sub(1).min(PRIZES.len());
    usize::from(places).min(most).max(1)
}

/// Le partage du pot entre les places payées, de la première à la dernière. Ce qui ne
/// se divise pas va au premier.
pub fn prizes(pot: u32, places: u8, players: usize) -> Vec<u32> {
    let parts = PRIZES[paid_places(places, players) - 1];
    let part = |p: &u32| (u64::from(pot) * u64::from(*p) / 100) as u32;
    let mut won: Vec<u32> = parts.iter().map(part).collect();
    won[0] += pot - won.iter().sum::<u32>();
    won
}

/// La plus grande mise des jeux hors poker, en Sparks. Deux amis peuvent s'y entendre
/// en se parlant ailleurs : elle reste petite.
pub const MAX_WAGER: u32 = 100;

/// La cagnotte en parts égales. Ce qui ne se divise pas va aux premiers, un Spark
/// chacun.
pub fn even(pot: u32, winners: usize) -> Vec<u32> {
    let n = winners as u32;
    let part = |i| pot / n + u32::from(i < pot % n);
    (0..n).map(part).collect()
}

/// Jetons donnés à chacun au début d'une partie de poker.
pub const CHIPS: u32 = 1500;

/// Petite et grosse blindes d'un tournoi, niveau par niveau.
pub const BLINDS: [(u32, u32); 14] = [
    (10, 20),
    (15, 30),
    (25, 50),
    (50, 100),
    (75, 150),
    (100, 200),
    (150, 300),
    (200, 400),
    (300, 600),
    (500, 1000),
    (750, 1500),
    (1000, 2000),
    (2000, 4000),
    (4000, 8000),
];
/// Une cave de cashgame, en grosses blindes : la plus petite et la plus grande.
pub const CAVES: (u32, u32) = (20, 200);
/// Plus grande petite blinde d'un cashgame, en Sparks.
pub const MAX_SMALL: u32 = 10_000;

/// Mots ajoutés par celui qui propose la partie.
pub const MAX_WORDS: usize = 200;
pub const MAX_WORD: usize = 30;
/// Longueur d'une proposition.
pub const MAX_GUESS: usize = 60;

/// Les réactions d'un joueur, au-dessus de sa flamme. La liste est fermée : avec
/// tous les émojis, le dessinateur montrerait son mot au lieu de le dessiner.
pub const CHEERS: [&str; 12] = [
    "😂", "😍", "😮", "😱", "😭", "😡", "🤔", "🙄", "👏", "👍", "👎", "🎉",
];
/// Millisecondes entre deux réactions d'une même personne.
pub const CHEER_EVERY: u64 = 2000;
/// Millisecondes pendant lesquelles une réaction reste affichée.
pub const CHEER_SHOWN: u64 = 3000;

/// Ce qu'un joueur peut lancer sur un autre. La liste est fermée, comme `CHEERS`.
pub const THROWS: [&str; 12] = [
    "🍌", "🍅", "🥚", "🥧", "💩", "🐟", "🧦", "🪣", "💣", "🌹", "💋", "🍺",
];
/// Millisecondes entre deux objets lancés par une même personne.
pub const THROW_EVERY: u64 = 15_000;

/// Taille de la feuille, en points.
pub const SHEET: (u16, u16) = (1200, 900);
/// Couleurs du pinceau, 0xRRGGBB. La première est celle de la feuille.
pub const INKS: [u32; 20] = [
    0xffffff, 0x141518, 0x6d6f7a, 0xc6c6cf, 0x8a4b2a, 0xe0a070, 0xffd9b8, 0xd9263a, 0xff502b,
    0xf2b84b, 0xffe45c, 0x2f8f4e, 0x7ed069, 0x6db3a4, 0x1f6fd6, 0x7cc4ff, 0x2b2f8f, 0x8a4fd0,
    0xf08fc0, 0x7a1f3d,
];
/// Largeurs du trait, en points de la feuille.
pub const WIDTHS: [u8; 5] = [5, 12, 24, 44, 80];
/// Durée d'un tour de Gribouille, en secondes : au moins et au plus.
pub const TURN: (u16, u16) = (10, 900);
/// Points d'un trait envoyés d'un coup.
pub const MAX_POINTS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    Draw,
    Poker,
    // ---- Protocole 35 ----
    Refuge,
    // ---- Protocole 43 ----
    Wolves,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawSetup {
    pub rounds: u8,
    /// Secondes pour dessiner et deviner, dans les bornes de [`TURN`].
    pub seconds: u16,
    pub english: bool,
    /// Mots ajoutés. Seul le gérant les reçoit.
    pub words: Vec<String>,
    /// Ne jouer qu'avec les mots ajoutés.
    pub only_mine: bool,
}

impl Default for DrawSetup {
    fn default() -> Self {
        Self {
            rounds: 3,
            seconds: 80,
            english: false,
            words: Vec::new(),
            only_mine: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PokerSetup {
    /// Sparks misés par chacun. Le gagnant prend tout, ou partage (voir [`PRIZES`]).
    pub stake: u32,
    /// Secondes pour jouer.
    pub seconds: u8,
    /// Minutes avant que les blindes montent.
    pub level: u8,
}

impl Default for PokerSetup {
    fn default() -> Self {
        Self {
            stake: 0,
            seconds: 30,
            level: 4,
        }
    }
}

/// Ce qui complète les réglages du poker (protocole 34).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct House {
    /// Recave possible pendant ces premiers niveaux de blindes. Zéro : jamais.
    pub rebuy: u8,
    /// Cashgame : la petite blinde, en Sparks. Zéro : un tournoi.
    pub cash: u32,
}

impl House {
    pub fn sanitize(&mut self) {
        self.rebuy = self.rebuy.min(BLINDS.len() as u8);
        self.cash = self.cash.min(MAX_SMALL);
    }

    pub fn is_cash(&self) -> bool {
        self.cash > 0
    }

    /// Blindes d'un cashgame : elles ne montent pas.
    pub fn blinds(&self) -> (u32, u32) {
        (self.cash, self.cash * 2)
    }

    /// Ce qu'on apporte à une table de cashgame, au moins et au plus.
    pub fn caves(&self) -> (u32, u32) {
        let big = self.blinds().1;
        (big * CAVES.0, big * CAVES.1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Setup {
    Draw(DrawSetup),
    Poker(PokerSetup),
    // ---- Protocole 35 ----
    Refuge(RefugeSetup),
    // ---- Protocole 43 ----
    Wolves(WolvesSetup),
}

impl Setup {
    pub fn new(kind: Kind) -> Self {
        match kind {
            Kind::Draw => Self::Draw(DrawSetup::default()),
            Kind::Poker => Self::Poker(PokerSetup::default()),
            Kind::Refuge => Self::Refuge(RefugeSetup::default()),
            Kind::Wolves => Self::Wolves(WolvesSetup::default()),
        }
    }

    pub fn kind(&self) -> Kind {
        match self {
            Self::Draw(_) => Kind::Draw,
            Self::Poker(_) => Kind::Poker,
            Self::Refuge(_) => Kind::Refuge,
            Self::Wolves(_) => Kind::Wolves,
        }
    }

    pub fn stake(&self) -> u32 {
        match self {
            Self::Draw(_) | Self::Refuge(_) | Self::Wolves(_) => 0,
            Self::Poker(p) => p.stake,
        }
    }

    pub fn seats(&self) -> usize {
        match self {
            Self::Draw(_) => MAX_ARTISTS,
            Self::Poker(_) => MAX_POKER,
            Self::Refuge(_) => MAX_FLAMES,
            Self::Wolves(_) => MAX_VILLAGE,
        }
    }

    /// Des robots savent-ils y jouer ?
    pub fn robots(&self) -> bool {
        matches!(self, Self::Refuge(_) | Self::Wolves(_))
    }

    /// Joueurs qu'il faut pour commencer.
    pub fn least(&self) -> usize {
        match self {
            Self::Draw(_) | Self::Poker(_) => 2,
            Self::Refuge(_) => MIN_FLAMES,
            Self::Wolves(_) => MIN_VILLAGE,
        }
    }

    /// Remet les réglages dans des bornes raisonnables.
    pub fn sanitize(&mut self) {
        match self {
            Self::Draw(d) => {
                d.rounds = d.rounds.clamp(1, 10);
                d.seconds = d.seconds.clamp(TURN.0, TURN.1);
                let mut seen = std::collections::HashSet::new();
                d.words = std::mem::take(&mut d.words)
                    .into_iter()
                    .map(|w| clean_text(&w.replace(['\n', '_'], " "), MAX_WORD))
                    .filter(|w| !plain(w).is_empty() && seen.insert(plain(w)))
                    .take(MAX_WORDS)
                    .collect();
                // Trois mots au choix à chaque tour : il en faut un peu plus.
                d.only_mine &= d.words.len() >= 10;
            }
            Self::Poker(p) => {
                p.stake = p.stake.min(MAX_STAKE);
                p.seconds = p.seconds.clamp(10, 90);
                p.level = p.level.clamp(1, 20);
            }
            Self::Refuge(r) => r.sanitize(),
            Self::Wolves(w) => w.sanitize(),
        }
    }
}

/// Une durée écrite à la main, en secondes : « 90 », « 2 min », « 1 min 30 »,
/// « 1:30 », « 1,5 min ». Un nombre seul compte des secondes. `readTurn` dans
/// `web/games.js` lit pareil.
pub fn read_turn(text: &str) -> Option<u16> {
    let text = text.trim().to_lowercase().replace(',', ".");
    let (mut rest, mut total) = (text.as_str(), 0f32);
    while !rest.is_empty() {
        let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.');
        let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
        let number: f32 = number.parse().ok()?;
        let after = after.trim_start();
        let end = after.find(|c: char| c.is_ascii_digit());
        let (unit, next) = after.split_at(end.unwrap_or(after.len()));
        total += match unit.trim_end().trim_end_matches('.') {
            "m" | "mn" | "min" | "mins" | "minute" | "minutes" | ":" => number * 60.0,
            "" | "s" | "sec" | "secs" | "seconde" | "secondes" | "second" | "seconds" => number,
            _ => return None,
        };
        rest = next;
    }
    let (least, most) = (f32::from(TURN.0), f32::from(TURN.1));
    (total > 0.0).then(|| total.round().clamp(least, most) as u16)
}

/// Cette durée, à lire : « 80 s », « 2 min », « 2 min 30 ».
pub fn turn_label(seconds: u16) -> String {
    match (seconds / 60, seconds % 60) {
        (0 | 1, _) => format!("{seconds} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s:02}"),
    }
}

/// Un mot réduit à ses lettres : ni accent, ni majuscule, ni espace, ni trait
/// d'union. Deux mots égaux ainsi sont le même mot.
pub fn plain(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars().flat_map(char::to_lowercase) {
        out.push_str(match c {
            'à' | 'á' | 'â' | 'ä' | 'ã' | 'å' => "a",
            'ç' => "c",
            'è' | 'é' | 'ê' | 'ë' => "e",
            'ì' | 'í' | 'î' | 'ï' => "i",
            'ñ' => "n",
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => "o",
            'ù' | 'ú' | 'û' | 'ü' => "u",
            'ÿ' | 'ý' => "y",
            'œ' => "oe",
            'æ' => "ae",
            c if c.is_alphanumeric() => {
                out.push(c);
                continue;
            }
            _ => continue,
        });
    }
    out
}

/// Un coup de pinceau. Les points sont ceux de la feuille ([`SHEET`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ink {
    /// `start` : un nouveau trait. Sinon, la suite du précédent, qui reprend son
    /// dernier point.
    Line {
        start: bool,
        ink: u8,
        width: u8,
        points: Vec<(u16, u16)>,
    },
    Fill {
        ink: u8,
        at: (u16, u16),
    },
    /// Retire le dernier trait ou remplissage.
    Undo,
    Clear,
}

impl Ink {
    pub fn valid(&self) -> bool {
        let known = |ink: &u8| usize::from(*ink) < INKS.len();
        let inside = |(x, y): &(u16, u16)| *x < SHEET.0 && *y < SHEET.1;
        match self {
            Self::Line {
                ink, width, points, ..
            } => {
                known(ink)
                    && WIDTHS.contains(width)
                    && (1..=MAX_POINTS).contains(&points.len())
                    && points.iter().all(inside)
            }
            Self::Fill { ink, at } => known(ink) && inside(at),
            Self::Undo | Self::Clear => true,
        }
    }

    /// Range ce coup de pinceau à la suite des autres.
    pub fn add_to(self, sheet: &mut Vec<Ink>) {
        match self {
            Self::Clear => sheet.clear(),
            Self::Undo => {
                while let Some(last) = sheet.pop() {
                    if !matches!(last, Self::Line { start: false, .. }) {
                        break;
                    }
                }
            }
            ink => sheet.push(ink),
        }
    }
}

/// Un coup au poker. `Raise` donne le total de la mise de ce tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Move {
    Fold,
    Check,
    Call,
    Raise(u32),
}

/// Ce que quelqu'un demande à la partie de son canal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Act {
    /// Propose un jeu. Celui qui propose gère la partie.
    Open(Setup),
    Join,
    Leave,
    /// Change les réglages (gérant, avant le début).
    Setup(Setup),
    Start,
    /// Ferme la partie (gérant, ou qui règle le canal).
    Close,
    /// Enlève un joueur, par son identité (gérant).
    Remove(String),
    /// Ma mise en Sparks est déposée : preuve signée par le registre.
    Ticket {
        body: String,
        signature: String,
    },
    /// Choisit un des mots proposés.
    Pick(u8),
    Ink(Vec<Ink>),
    Guess(String),
    Play(Move),
    /// Une autre partie avec les mêmes joueurs (gérant).
    Again,
    // ---- Protocole 34 ----
    /// Tournoi ou cashgame, et recaves (gérant, avant le début).
    House(House),
    /// Éliminé, je veux revenir. Avec une mise, une place m'est gardée le temps
    /// que je la dépose.
    Rebuy,
    /// J'ai gagné sans montrer mes cartes : je les montre.
    Show,
    // ---- Protocole 35 ----
    Refuge(RefugeAct),
    // ---- Protocole 39 ----
    /// Met la partie en pause, ou la reprend (`false`). Le gérant le fait tout de
    /// suite ; un autre joueur le propose, et les joueurs votent.
    Pause(bool),
    /// Ma voix dans ce vote.
    Ballot(bool),
    // ---- Protocole 42 ----
    Test(Test),
    // ---- Protocole 43 ----
    Wolves(WolfAct),
    // ---- Protocole 44 ----
    /// Je m'assois avec les spectateurs, ou je me lève (`false`).
    Watch(bool),
    // ---- Protocole 49 ----
    /// La salle où l'on jouera au poker (gérant, avant le début). Elle ne change
    /// que le décor : même avec des mises déposées, on peut en changer.
    Room(u8),
    // ---- Protocole 50 ----
    /// Combien de joueurs se partagent le pot d'un tournoi (gérant, avant le début).
    Winners(u8),
    // ---- Protocole 52 ----
    /// La mise de chacun dans un jeu hors poker, en Sparks (gérant, avant le début).
    /// Zéro : partie gratuite.
    Wager(u32),
}

/// S'entraîner avec des robots : ouvert à tout gérant. Le reste déclenche ce qu'on
/// veut voir du jeu : le serveur le réserve au compte administrateur de Zogmate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Test {
    /// Avant de commencer : tant de places tenues par des robots.
    Robots(u8),
    /// Les robots ne bougent plus, ou repartent.
    Freeze(bool),
    /// Ce qui se déclenche dans « Qui a soufflé ? », s'il y a des robots.
    Refuge(RefugeTest),
    // ---- Protocole 43 ----
    Wolves(WolfTest),
}

/// Début de l'identité d'un robot. Aucune personne n'en a une pareille : la sienne
/// est l'empreinte de sa clé.
pub const ROBOT: &str = "robot:";

/// Une partie en cours sur le serveur, telle que tout le monde la voit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Brief {
    pub channel: ChannelId,
    pub kind: Kind,
    pub host: String,
    pub players: u8,
    pub running: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Seat {
    pub identity: String,
    pub name: String,
    /// Dans le canal en ce moment.
    pub here: bool,
    /// Sa mise en Sparks est déposée.
    pub paid: bool,
    pub score: u32,
}

impl Seat {
    /// Cette place est tenue par un robot.
    pub fn robot(&self) -> bool {
        self.identity.starts_with(ROBOT)
    }
}

/// La table, vue par quelqu'un.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Table {
    /// Désigne cette partie, aussi auprès du registre des Sparks.
    pub id: String,
    pub channel: ChannelId,
    pub setup: Setup,
    /// Nombre de mots ajoutés, que seul le gérant peut lire.
    pub custom: u16,
    pub host: String,
    pub seats: Vec<Seat>,
    /// Ma place, si je joue.
    pub me: Option<u8>,
    pub stage: Stage,
    /// Temps restant et durée de ce qui se passe, en millisecondes (0 : sans limite).
    pub left: u32,
    pub total: u32,
}

impl Table {
    /// Cette place a perdu au poker : plus de jetons, ou une partie finie sans la
    /// gagner. Qui attend le prochain coup, ou n'a pas encore payé son arrivée, n'a
    /// rien perdu.
    pub fn lost(&self, felt: &Felt, seat: usize) -> bool {
        match &self.stage {
            Stage::Poker(p) => {
                let out = p.hands.get(seat).is_some_and(|h| h.status == Status::Out);
                let coming = felt.coming.get(seat).is_some_and(|n| *n > 0);
                let arrives = !felt.house.is_cash() && felt.entries.get(seat) == Some(&0);
                out && !coming && !arrives
            }
            Stage::Over(order) => {
                let first = order.first().map(|i| usize::from(*i));
                self.setup.kind() == Kind::Poker && first != Some(seat)
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    /// On attend les joueurs.
    Waiting,
    Draw(DrawView),
    Poker(PokerView),
    /// Fini : les places, du premier au dernier.
    Over(Vec<u8>),
    // ---- Protocole 35 ----
    /// La veillée au refuge, sa fin comprise.
    Refuge(Box<RefugeView>),
    // ---- Protocole 43 ----
    /// Le village et ses Loups-garous, leur fin comprise.
    Wolves(Box<WolvesView>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawPhase {
    /// Le dessinateur choisit son mot.
    Choosing,
    Drawing,
    /// Le mot est montré.
    Reveal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawView {
    pub phase: DrawPhase,
    pub round: u8,
    pub artist: u8,
    /// Le mot, ou ce qu'on en montre : « _ » pour une lettre cachée.
    pub word: String,
    /// Les mots au choix, pour le dessinateur seul.
    pub choices: Vec<String>,
    /// Qui a trouvé, dans l'ordre.
    pub found: Vec<u8>,
    /// Points gagnés à ce tour, une fois le mot montré.
    pub gains: Vec<(u8, u32)>,
}

/// Une carte : hauteur (0 pour le deux, 12 pour l'as) fois quatre, plus la
/// couleur (pique, cœur, carreau, trèfle).
pub type Card = u8;
/// Une carte de dos.
pub const HIDDEN: Card = 255;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    Playing,
    Folded,
    AllIn,
    /// Plus de jetons, ou parti.
    Out,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hand {
    pub chips: u32,
    /// Mise de ce tour.
    pub bet: u32,
    pub status: Status,
    /// Deux cartes, ou aucune.
    pub cards: Vec<Card>,
    pub last: Option<Move>,
    /// Jetons gagnés à ce coup.
    pub won: u32,
    /// Ce que valent ses cartes ([`RANKS`]), une fois montrées, ou pour moi.
    pub rank: Option<u8>,
    /// N'a pas joué à temps : son tour passe vite.
    pub away: bool,
}

/// Les combinaisons, de la plus faible à la plus forte.
pub const RANKS: [&str; 10] = [
    "Carte haute",
    "Paire",
    "Double paire",
    "Brelan",
    "Suite",
    "Couleur",
    "Full",
    "Carré",
    "Quinte flush",
    "Quinte flush royale",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PokerView {
    /// Numéro du coup.
    pub number: u32,
    pub button: u8,
    pub blinds: (u32, u32),
    /// Millisecondes avant que les blindes montent.
    pub raise_in: u32,
    pub board: Vec<Card>,
    /// Tout ce qui est misé sur ce coup.
    pub pot: u32,
    pub hands: Vec<Hand>,
    pub turn: Option<u8>,
    /// Ce qu'il me faut ajouter pour suivre, et les totaux de relance permis
    /// (zéro : je ne peux pas relancer). Vides hors de mon tour.
    pub call: u32,
    pub raise: (u32, u32),
    /// Les cartes sont montrées, ou le coup est gagné.
    pub over: bool,
    /// Les cinq cartes gagnantes.
    pub best: Vec<Card>,
}

/// Puis-je me recaver ? Pour qui n'est pas assis : puis-je entrer dans ce tournoi ?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Rebuy {
    #[default]
    No,
    Open,
    /// On m'attend : il reste à déposer ma mise.
    Asked,
}

/// Le reste d'une table de poker, vu par quelqu'un (protocole 34).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Felt {
    pub house: House,
    /// Niveau des blindes, à partir de zéro.
    pub level: u8,
    /// Mises de chaque place en tournoi : une, plus ses recaves.
    pub entries: Vec<u8>,
    pub rebuy: Rebuy,
    /// La partie attend une dernière recave avant de finir.
    pub last_call: bool,
    /// J'ai gagné et mes cartes sont cachées : je peux les montrer.
    pub may_show: bool,
    /// Jetons de chaque place qui n'entrent en jeu qu'au prochain coup.
    pub coming: Vec<u32>,
    /// Je pars à la fin de ce coup (cashgame).
    pub leaving: bool,
    /// Tout ce que j'ai apporté à cette table de cashgame, d'après mes preuves.
    pub brought: u32,
    /// Les comptes d'un cashgame après ce nombre de coups : ce que chacun a gagné
    /// ou perdu depuis son arrivée. Leur somme est nulle.
    pub hand: u32,
    pub nets: Vec<(String, i64)>,
}

/// La mise d'un jeu hors poker (protocole 52).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wager {
    /// Sparks misés par chacun. Zéro : partie gratuite.
    pub stake: u32,
    /// Les identités de ceux qui se partagent la cagnotte, une fois la partie finie.
    /// Personne n'a gagné : la liste est vide, et chacun retrouve sa mise.
    pub winners: Option<Vec<String>>,
}

/// Secondes pour voter une pause ou une reprise.
pub const BALLOT: u64 = 30;

/// La pause d'une partie (protocole 39).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recess {
    /// La partie est en pause : rien n'y avance.
    pub paused: Option<Paused>,
    pub ballot: Option<Ballot>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    /// Qui l'a décidée, ou proposée.
    pub by: String,
    pub voted: bool,
    /// Millisecondes depuis son début.
    pub since: u32,
}

/// Un vote en cours. Il passe avec plus de la moitié des joueurs présents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ballot {
    /// Pour une pause, ou pour reprendre.
    pub pause: bool,
    pub by: String,
    pub yes: u8,
    pub no: u8,
    /// Joueurs présents.
    pub voters: u8,
    /// Ce que j'ai voté.
    pub mine: Option<bool>,
    /// Millisecondes qui restent.
    pub left: u32,
}

/// Ce qui se dit pendant un dessin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Said {
    /// `secret` : entre ceux qui ont trouvé.
    Guess {
        seat: u8,
        text: String,
        secret: bool,
    },
    Found {
        seat: u8,
    },
    /// Pour moi seul : j'y suis presque.
    Near {
        text: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_compare_by_their_letters() {
        assert_eq!(plain("  Arc-en-Ciel "), "arcenciel");
        assert_eq!(plain("Œuf à la coque"), "oeufalacoque");
        assert_eq!(plain("--"), "");
    }

    #[test]
    fn a_turn_is_written_in_seconds_or_minutes() {
        for (text, seconds) in [
            ("90", 90),
            (" 45 s ", 45),
            ("100 secondes", 100),
            ("2 min", 120),
            ("2 min 30", 150),
            ("1m30s", 90),
            ("1:05", 65),
            ("1,5 min", 90),
            ("3", TURN.0),
            ("2000 min", TURN.1),
        ] {
            assert_eq!(read_turn(text), Some(seconds), "{text}");
        }
        for text in ["", "0", "abc", "2 h", "min", "1..5"] {
            assert_eq!(read_turn(text), None, "{text}");
        }
        // Ce qui s'affiche dans le champ se relit pareil.
        for seconds in TURN.0..=TURN.1 {
            assert_eq!(read_turn(&turn_label(seconds)), Some(seconds));
        }
    }

    #[test]
    fn settings_stay_reasonable() {
        let mut s = Setup::Draw(DrawSetup {
            rounds: 0,
            seconds: 9999,
            words: vec!["Été".into(), "ete".into(), " ".into()],
            only_mine: true,
            english: false,
        });
        s.sanitize();
        let Setup::Draw(d) = s else { panic!() };
        assert_eq!((d.rounds, d.seconds), (1, TURN.1));
        assert_eq!(d.words, ["Été"]);
        assert!(!d.only_mine);
        let mut s = Setup::Poker(PokerSetup {
            stake: u32::MAX,
            ..Default::default()
        });
        s.sanitize();
        assert_eq!(s.stake(), MAX_STAKE);
        assert!(MAX_STAKE.checked_mul(MAX_POKER as u32).is_some());
        let mut house = House {
            rebuy: 99,
            cash: u32::MAX,
        };
        house.sanitize();
        assert_eq!((house.rebuy, house.cash), (14, MAX_SMALL));
        assert_eq!(house.caves(), (400_000, 4_000_000));
    }

    #[test]
    fn the_pot_is_shared_to_the_last_spark() {
        assert!(PRIZES.iter().all(|p| p.iter().sum::<u32>() == 100));
        assert_eq!(prizes(150, 1, 3), [150]);
        assert_eq!(prizes(200, 3, 4), [100, 60, 40]);
        assert_eq!(prizes(7, 3, 8), [4, 2, 1]);
        // Il reste toujours au moins un perdant.
        assert_eq!(prizes(150, 3, 3), [98, 52]);
        assert_eq!(prizes(100, 4, 2), [100]);
        for places in 0..=9 {
            for players in 0..=MAX_POKER {
                for pot in [0, 1, 99, u32::MAX] {
                    let won = prizes(pot, places, players);
                    assert_eq!(won.iter().sum::<u32>(), pot);
                    assert!(won.is_sorted_by(|a, b| a >= b));
                }
            }
        }
    }

    #[test]
    fn winners_get_even_parts() {
        assert_eq!(even(300, 1), [300]);
        assert_eq!(even(100, 3), [34, 33, 33]);
        assert_eq!(even(2, 3), [1, 1, 0]);
        assert!(even(100, 0).is_empty());
    }

    #[test]
    fn undo_takes_a_whole_line() {
        let line = |start| Ink::Line {
            start,
            ink: 1,
            width: 5,
            points: vec![(0, 0)],
        };
        let mut sheet = vec![];
        for i in [line(true), line(true), line(false), line(false), Ink::Undo] {
            assert!(i.valid());
            i.add_to(&mut sheet);
        }
        assert_eq!(sheet, [line(true)]);
        Ink::Clear.add_to(&mut sheet);
        Ink::Undo.add_to(&mut sheet);
        assert!(sheet.is_empty());
        assert!(
            !Ink::Fill {
                ink: 99,
                at: (0, 0)
            }
            .valid()
        );
        assert!(
            !Ink::Fill {
                ink: 1,
                at: (1200, 0)
            }
            .valid()
        );
    }
}

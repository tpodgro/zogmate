//! « Qui a soufflé ? » : une nuit dans un refuge de montagne. Les flammes y font
//! leurs corvées pour nourrir le grand feu ; parmi elles, un ou plusieurs
//! Souffleurs éteignent les autres sans se faire voir. Quand on trouve des cendres
//! ou qu'on sonne la cloche, tout le monde se réunit, parle et vote.
//!
//! Le serveur tient la partie. Personne ne reçoit ce qu'il ne doit pas savoir : ni
//! qui souffle, ni qui vient d'être éteint, ni où sont ceux qu'il ne voit pas.

use serde::{Deserialize, Serialize};

pub const MIN_FLAMES: usize = 4;
pub const MAX_FLAMES: usize = 12;

/// Cases parcourues par seconde.
pub const SPEED: f32 = 4.4;
/// Demi-largeur d'une flamme, contre les murs et les meubles.
pub const GIRTH: f32 = 0.3;
/// Jusqu'où voit une flamme, un Souffleur, et une flamme pendant la bourrasque.
pub const SIGHT: f32 = 7.0;
pub const KEEN_SIGHT: f32 = 8.5;
pub const DIM_SIGHT: f32 = 2.6;
/// Jusqu'où l'on s'entend, avec les voix de proximité.
pub const EARSHOT: f32 = 6.0;
/// À portée de main : une corvée, une cheminée, la cloche, un volet.
pub const REACH: f32 = 1.5;
/// Assez près pour souffler quelqu'un, et pour signaler ses cendres.
pub const BREATH: f32 = 1.7;
pub const NOTICE: f32 = 2.6;

/// Un point de la carte, en centièmes de case.
pub type Spot = (u16, u16);

/// Qui entend qui pendant qu'on se promène.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Voices {
    /// Ceux qui sont près de soi.
    Near,
    /// Personne avant la réunion.
    Meetings,
    /// Tout le monde, tout le temps.
    Always,
}

/// Les cartes. Le refuge est venu en premier ; les autres, avec le protocole 42.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Place {
    #[default]
    Refuge,
    Lighthouse,
    Station,
}

impl Place {
    pub const ALL: [Self; 3] = [Self::Refuge, Self::Lighthouse, Self::Station];

    /// Le nom de ses fichiers.
    pub fn file(self) -> &'static str {
        match self {
            Self::Refuge => "refuge",
            Self::Lighthouse => "phare",
            Self::Station => "gare",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Sent", into = "Sent")]
pub struct RefugeSetup {
    pub place: Place,
    /// Souffleurs. Zéro : selon le nombre de joueurs.
    pub blowers: u8,
    /// Corvées de chacun. Zéro : [`RefugeSetup::chores`].
    pub chores: u8,
    /// Secondes pour parler et voter.
    pub talk: u16,
    /// Secondes entre deux souffles. Zéro : selon le nombre de joueurs.
    pub breath: u8,
    pub voices: Voices,
    /// Dire si la personne chassée était un Souffleur.
    pub reveal: bool,
}

/// Ce qui voyage. Avant les cartes, il n'y avait que ces six valeurs : la carte se
/// glisse au-dessus du nombre de Souffleurs, pour que les versions d'avant lisent
/// toujours les parties du refuge.
#[derive(Clone, Serialize, Deserialize)]
struct Sent {
    blowers: u8,
    chores: u8,
    talk: u16,
    breath: u8,
    voices: Voices,
    reveal: bool,
}

impl From<Sent> for RefugeSetup {
    fn from(s: Sent) -> Self {
        let place = Place::ALL.get(usize::from(s.blowers >> 4));
        Self {
            place: place.copied().unwrap_or_default(),
            blowers: s.blowers & 15,
            chores: s.chores,
            talk: s.talk,
            breath: s.breath,
            voices: s.voices,
            reveal: s.reveal,
        }
    }
}

impl From<RefugeSetup> for Sent {
    fn from(s: RefugeSetup) -> Self {
        Self {
            blowers: s.blowers & 15 | (s.place as u8) << 4,
            chores: s.chores,
            talk: s.talk,
            breath: s.breath,
            voices: s.voices,
            reveal: s.reveal,
        }
    }
}

impl Default for RefugeSetup {
    fn default() -> Self {
        Self {
            place: Place::Refuge,
            blowers: 0,
            chores: 0,
            talk: 90,
            breath: 0,
            voices: Voices::Near,
            reveal: true,
        }
    }
}

impl RefugeSetup {
    pub fn sanitize(&mut self) {
        self.blowers = self.blowers.min(3);
        if self.chores > 0 {
            self.chores = self.chores.clamp(2, 14);
        }
        self.talk = self.talk.clamp(20, 300);
        if self.breath > 0 {
            self.breath = self.breath.clamp(10, 120);
        }
    }

    /// Corvées de chacun. Elles se font tous en même temps : ce nombre dit combien
    /// dure une nuit que rien n'interrompt.
    pub fn chores_each(&self) -> u8 {
        match self.chores {
            0 => 10,
            n => n,
        }
    }

    /// Secondes entre deux souffles, pour ce nombre de joueurs. Moins il y a de
    /// flammes, plus chaque souffle rapproche de la fin : ils sont plus rares.
    pub fn breath_for(&self, players: usize) -> u8 {
        match self.breath {
            0 if players <= 6 => 75,
            0 if players <= 8 => 60,
            0 => 50,
            n => n,
        }
    }

    /// Souffleurs pour ce nombre de joueurs. Il reste toujours assez de flammes
    /// pour que la partie ne soit pas finie avant de commencer.
    pub fn blowers_for(&self, players: usize) -> usize {
        let wanted = match self.blowers {
            0 if players >= 8 => 2,
            0 => 1,
            n => usize::from(n),
        };
        wanted.clamp(1, (players.saturating_sub(1) / 3).max(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trick {
    /// Les lanternes s'éteignent : les flammes n'y voient plus à deux pas.
    Gust,
    /// Les volets claquent : à deux de les tenir, ou le grand feu s'éteint.
    Storm,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefugeAct {
    /// Je suis là. `leap` : le dernier déplacement imposé que j'ai suivi.
    Walk {
        at: Spot,
        leap: u8,
    },
    /// J'ai fini cette corvée.
    Chore(u8),
    /// Je souffle cette place.
    Blow(u8),
    /// J'ai trouvé les cendres de cette place.
    Report(u8),
    Bell,
    /// Mon vote : une place, ou personne.
    Vote(Option<u8>),
    Trick(Trick),
    /// Je rallume les lanternes.
    Relight,
    /// Je tiens ce volet, ou je le lâche.
    Hold(Option<u8>),
    /// J'entre dans cette cheminée, ou j'y passe ; `None` : j'en sors.
    Flue(Option<u8>),
}

/// Ce que le gérant déclenche en mode test, sans attendre ni être à côté.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefugeTest {
    /// Je deviens Souffleur, ou une flamme. Un robot prend le rôle que je laisse.
    Blower(bool),
    /// Plus rien à attendre avant de souffler ou de jouer un tour.
    Ready,
    Trick(Trick),
    /// Je suis éteint, ou je reviens.
    Out(bool),
    /// Réunit tout le monde, comme la cloche.
    Meet,
    /// Passe à la suite : la fin des rôles, du vote ou du verdict.
    Skip,
    End(Ending),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefugePhase {
    /// Chacun découvre son rôle.
    Roles,
    Night,
    Meeting,
    /// Le résultat du vote.
    Verdict,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ending {
    /// Toutes les corvées sont faites.
    Chores,
    /// Plus aucun Souffleur.
    Chased,
    /// Les Souffleurs sont aussi nombreux que les flammes.
    Outnumbered,
    /// Personne n'a tenu les volets.
    Storm,
}

impl Ending {
    pub fn flames_won(self) -> bool {
        matches!(self, Self::Chores | Self::Chased)
    }
}

/// La veillée, vue par quelqu'un.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefugeView {
    pub phase: RefugePhase,
    /// Les Souffleurs que je connais : tous si j'en suis un, ou à la fin.
    pub blowers: Vec<u8>,
    /// Combien ils étaient au départ.
    pub count: u8,
    /// Ceux dont je sais qu'ils sont éteints ou partis.
    pub gone: Vec<u8>,
    /// Mes corvées, et si elles sont faites. Celles d'un Souffleur sont pour la forme.
    pub chores: Vec<(u8, bool)>,
    /// Corvées faites par tous, et à faire.
    pub done: u16,
    pub total: u16,
    /// Qui a réuni tout le monde, et les cendres trouvées (`None` : la cloche).
    pub caller: Option<u8>,
    pub found: Option<u8>,
    /// Qui a déjà voté, et pour qui une fois le vote fini.
    pub voted: Vec<u8>,
    pub ballots: Vec<(u8, Option<u8>)>,
    /// Chassé par le vote, et s'il soufflait (`None` : on ne le dit pas).
    pub chased: Option<u8>,
    pub was_blower: Option<bool>,
    /// Millisecondes avant de pouvoir souffler, puis de pouvoir jouer un tour.
    pub breath: u32,
    pub trick: u32,
    /// Le tour en cours, et ce qui reste avant que la tempête l'emporte.
    pub trouble: Option<Trick>,
    pub storm: u32,
    /// Volets tenus en ce moment.
    pub held: (bool, bool),
    /// Je peux encore sonner la cloche.
    pub bell: bool,
    /// La cheminée où je me cache.
    pub flue: Option<u8>,
    pub ending: Option<Ending>,
}

/// Ce que je vois bouger.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Steps {
    /// Ma place telle que le serveur la tient, et le nombre de fois où il me l'a
    /// imposée : si ce nombre change, je m'y mets.
    pub me: Spot,
    pub leap: u8,
    /// Les autres, par place.
    pub seen: Vec<(u8, Spot)>,
    /// Les cendres.
    pub ashes: Vec<(u8, Spot)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une partie au refuge se lit et s'écrit comme avant les cartes.
    #[test]
    fn the_place_travels_with_the_blowers() {
        for place in Place::ALL {
            let setup = RefugeSetup {
                place,
                blowers: 2,
                ..Default::default()
            };
            let sent = postcard::to_stdvec(&setup).unwrap();
            assert_eq!(sent.len(), 6);
            assert_eq!(sent[0], 2 + 16 * place as u8);
            let back: RefugeSetup = postcard::from_bytes(&sent).unwrap();
            assert_eq!(back, setup);
        }
    }

    #[test]
    fn blowers_never_win_from_the_start() {
        for wanted in 0..=3 {
            let setup = RefugeSetup {
                blowers: wanted,
                ..Default::default()
            };
            for players in MIN_FLAMES..=MAX_FLAMES {
                let n = setup.blowers_for(players);
                assert!(n >= 1 && n < players - n, "{wanted} {players} {n}");
            }
        }
        let auto = RefugeSetup::default();
        assert_eq!([4, 7, 8, 12].map(|n| auto.blowers_for(n)), [1, 1, 2, 2]);
    }
}

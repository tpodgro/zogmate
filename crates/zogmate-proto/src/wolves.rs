//! « Loup-garou » : la nuit, les Loups-garous dévorent quelqu'un et les autres rôles
//! se réveillent chacun leur tour ; le jour, le village débat et vote.
//!
//! Le serveur mène la partie. Personne ne reçoit ce qu'il ne doit pas savoir : ni le
//! rôle des autres, ni qui agit la nuit.

use serde::{Deserialize, Serialize};

pub const MIN_VILLAGE: usize = 5;
pub const MAX_VILLAGE: usize = 18;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Villager,
    Wolf,
    /// Découvre un rôle chaque nuit.
    Seer,
    /// Une potion de vie, une potion de mort.
    Witch,
    /// Emporte quelqu'un en mourant.
    Hunter,
    /// Unit deux amoureux la première nuit.
    Cupid,
    /// Peut espionner les Loups-garous.
    Girl,
}

/// Les rôles, dans l'ordre de leurs images (`village-roles.webp`).
pub const ROLES: [Role; 7] = [
    Role::Villager,
    Role::Wolf,
    Role::Seer,
    Role::Witch,
    Role::Hunter,
    Role::Cupid,
    Role::Girl,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WolvesSetup {
    /// Loups-garous. Zéro : selon le nombre de joueurs.
    pub wolves: u8,
    pub seer: bool,
    pub witch: bool,
    pub hunter: bool,
    pub cupid: bool,
    pub girl: bool,
    /// Le village élit un maire, dont la voix compte double.
    pub mayor: bool,
    /// Montrer le rôle de qui meurt.
    pub reveal: bool,
    /// Secondes de débat.
    pub talk: u16,
}

impl Default for WolvesSetup {
    fn default() -> Self {
        Self {
            wolves: 0,
            seer: true,
            witch: true,
            hunter: true,
            cupid: true,
            girl: true,
            mayor: true,
            reveal: true,
            talk: 120,
        }
    }
}

impl WolvesSetup {
    pub fn sanitize(&mut self) {
        self.wolves = self.wolves.min(5);
        self.talk = self.talk.clamp(30, 600);
    }

    /// Loups-garous pour ce nombre de joueurs : jamais plus d'un pour deux autres.
    pub fn wolves_for(&self, players: usize) -> usize {
        let wanted = match self.wolves {
            0 if players >= 16 => 4,
            0 if players >= 12 => 3,
            0 if players >= 7 => 2,
            0 => 1,
            n => usize::from(n),
        };
        wanted.clamp(1, (players.saturating_sub(1) / 3).max(1))
    }

    /// Les rôles distribués à ce nombre de joueurs. Il reste toujours au moins un
    /// simple Villageois : à peu de joueurs, les derniers rôles ne servent pas.
    /// `villageCast` dans `web/wolves.js` compte pareil.
    pub fn cast(&self, players: usize) -> Vec<Role> {
        let wolves = self.wolves_for(players);
        let mut out = vec![Role::Wolf; wolves.min(players)];
        let special = [
            (self.seer, Role::Seer),
            (self.witch, Role::Witch),
            (self.hunter, Role::Hunter),
            (self.cupid, Role::Cupid),
            (self.girl, Role::Girl),
        ];
        let room = players.saturating_sub(wolves + 1);
        let kept = special.iter().filter(|(on, _)| *on).take(room);
        out.extend(kept.map(|(_, role)| *role));
        out.resize(players, Role::Villager);
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WolfAct {
    /// Je suis prêt : j'ai lu ma carte, ou le débat peut finir.
    Ready,
    /// Cupidon unit ces deux places.
    Pair(u8, u8),
    /// La Voyante découvre ce rôle.
    See(u8),
    /// Un Loup-garou montre sa victime, ou change d'avis.
    Mark(u8),
    /// La Petite fille entrouvre les yeux.
    Spy,
    /// La Sorcière sauve la victime.
    Heal,
    Poison(u8),
    /// La Sorcière se rendort.
    Sleep,
    /// Ma voix, pour le maire ou contre un suspect. `None` : un vote blanc.
    Vote(Option<u8>),
    /// Le Chasseur tire, ou non.
    Shoot(Option<u8>),
    /// Le maire désigne son successeur.
    Heir(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WolfPhase {
    /// Chacun découvre son rôle.
    Roles,
    Cupid,
    /// Les amoureux se reconnaissent.
    Lovers,
    Seer,
    Wolves,
    Witch,
    /// Qui vient de mourir, au réveil ou après un tir.
    News,
    Election,
    /// Qui est maire.
    Elected,
    Debate,
    Vote,
    Verdict,
    /// Le Chasseur vise.
    Hunter,
    /// Le maire désigne son successeur.
    Heir,
    Over,
}

impl WolfPhase {
    /// Tout le monde dort, ou découvre son rôle.
    pub fn is_night(self) -> bool {
        matches!(
            self,
            Self::Roles | Self::Cupid | Self::Lovers | Self::Seer | Self::Wolves | Self::Witch
        )
    }
}

/// De quoi quelqu'un est mort, tel que le village le sait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fate {
    /// Dévoré ou empoisonné : on ne dit pas lequel.
    Night,
    Vote,
    Shot,
    /// Son amoureux est mort.
    Grief,
    /// A quitté la partie.
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WolfEnding {
    Village,
    Wolves,
    /// Deux amoureux de camps opposés restent seuls.
    Lovers,
    /// Il ne reste personne.
    Nobody,
}

/// Ce que la Petite fille a vu en espionnant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Glimpse {
    Nothing,
    Wolf(u8),
    /// Les Loups-garous l'ont vue.
    Caught,
}

/// Une chance sur trois de reconnaître un Loup-garou, une sur six d'être vue.
pub const GLIMPSE: (usize, usize, usize) = (2, 1, 6);

/// Le village, vu par quelqu'un.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WolvesView {
    pub phase: WolfPhase,
    /// Numéro de la nuit, ou du jour qui la suit.
    pub day: u8,
    pub role: Option<Role>,
    /// Les rôles que je connais, le mien compris.
    pub known: Vec<(u8, Role)>,
    pub dead: Vec<u8>,
    /// Les amoureux, si j'en suis, si je suis Cupidon, ou à la fin.
    pub lovers: Option<(u8, u8)>,
    pub mayor: Option<u8>,
    /// Qui tient tout le monde en haleine : le Chasseur, ou le maire qui s'en va.
    pub acting: Option<u8>,
    /// C'est à moi d'agir.
    pub may: bool,
    /// Le rôle que la Voyante vient de découvrir.
    pub shown: Option<u8>,
    /// Pour la Sorcière : qui va mourir, si elle peut encore le sauver, et ses potions.
    pub victim: Option<u8>,
    pub heal: bool,
    pub poison: bool,
    /// Elle vient de sauver la victime.
    pub healed: bool,
    /// Qui chaque Loup-garou montre (pour eux seuls).
    pub marks: Vec<(u8, u8)>,
    /// Pour la Petite fille : ce qu'elle a vu cette nuit.
    pub glimpse: Option<Glimpse>,
    /// Qui est prêt ou a voté, puis pour qui, une fois le vote fini.
    pub voted: Vec<u8>,
    pub ballots: Vec<(u8, Option<u8>)>,
    /// Les derniers morts.
    pub news: Vec<(u8, Fate)>,
    /// Éliminé par le vote.
    pub chased: Option<u8>,
    pub ending: Option<WolfEnding>,
    pub winners: Vec<u8>,
}

/// Ce que le gérant déclenche en mode test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WolfTest {
    /// Il prend cette carte. Qui l'avait reçoit la sienne.
    Role(Role),
    /// Ce moment se termine tout de suite.
    Skip,
    End(WolfEnding),
}

/// Un joueur automatique : ce qu'il fait de cette vue, s'il doit agir. Il ne sait
/// rien de plus que quelqu'un assis à sa place. `dice(n)` rend un nombre sous `n`.
pub fn robot(
    v: &WolvesView,
    me: u8,
    seats: usize,
    mut dice: impl FnMut(usize) -> usize,
) -> Option<WolfAct> {
    let role = |i: u8| v.known.iter().find(|k| k.0 == i).map(|k| k.1);
    let alive: Vec<u8> = (0..seats as u8).filter(|i| !v.dead.contains(i)).collect();
    let mut among = |keep: &dyn Fn(u8) -> bool| {
        let list: Vec<u8> = alive.iter().copied().filter(|i| keep(*i)).collect();
        (!list.is_empty()).then(|| list[dice(list.len())])
    };
    let love = v.lovers.and_then(|(a, b)| match me {
        _ if me == a => Some(b),
        _ if me == b => Some(a),
        _ => None,
    });
    let wolf = v.role == Some(Role::Wolf);
    let other = |i: u8| i != me && love != Some(i);
    if !v.may {
        return None;
    }
    // Un suspect : un Loup-garou connu, ou n'importe qui hors de mon camp.
    let mut suspect = || {
        let sure = among(&|i| other(i) && !wolf && role(i) == Some(Role::Wolf));
        sure.or_else(|| among(&|i| other(i) && !(wolf && role(i) == Some(Role::Wolf))))
    };
    match v.phase {
        WolfPhase::Roles | WolfPhase::Debate => Some(WolfAct::Ready),
        WolfPhase::Cupid => {
            let a = among(&|_| true)?;
            Some(WolfAct::Pair(a, among(&|i| i != a)?))
        }
        WolfPhase::Seer => among(&|i| i != me && role(i).is_none()).map(WolfAct::See),
        WolfPhase::Wolves if wolf => {
            // Le premier de la meute mène, les autres le suivent : ils finissent d'accord.
            let led = v.marks.iter().min_by_key(|m| m.0).map(|m| m.1);
            let to = led.or_else(|| among(&|i| other(i) && role(i) != Some(Role::Wolf)))?;
            (!v.marks.contains(&(me, to))).then_some(WolfAct::Mark(to))
        }
        WolfPhase::Wolves => Some(WolfAct::Spy),
        WolfPhase::Witch if v.heal && v.victim.is_some() => Some(WolfAct::Heal),
        WolfPhase::Witch => {
            let sure = among(&|i| other(i) && role(i) == Some(Role::Wolf));
            Some(match sure.filter(|_| v.poison) {
                Some(i) => WolfAct::Poison(i),
                None => WolfAct::Sleep,
            })
        }
        WolfPhase::Election => Some(WolfAct::Vote(among(&|_| true))),
        WolfPhase::Vote => Some(WolfAct::Vote(suspect())),
        WolfPhase::Hunter => Some(WolfAct::Shoot(suspect())),
        // Le maire laisse sa place à son camp, autant qu'il le sache.
        WolfPhase::Heir => among(&|i| wolf && role(i) == Some(Role::Wolf))
            .or_else(|| among(&|i| role(i) != Some(Role::Wolf)))
            .or_else(|| among(&|_| true))
            .map(WolfAct::Heir),
        WolfPhase::Lovers
        | WolfPhase::News
        | WolfPhase::Elected
        | WolfPhase::Verdict
        | WolfPhase::Over => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_robot_mayor_leaves_the_seat_to_its_side() {
        for (mine, heir) in [(Role::Wolf, 1), (Role::Seer, 2)] {
            let v = WolvesView {
                phase: WolfPhase::Heir,
                day: 2,
                role: Some(mine),
                known: vec![(0, mine), (1, Role::Wolf)],
                dead: vec![0],
                lovers: None,
                mayor: Some(0),
                acting: Some(0),
                may: true,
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
            assert_eq!(robot(&v, 0, 3, |_| 0), Some(WolfAct::Heir(heir)));
        }
    }

    #[test]
    fn every_village_is_fair_from_the_start() {
        for wanted in 0..=5 {
            let setup = WolvesSetup {
                wolves: wanted,
                ..Default::default()
            };
            for players in MIN_VILLAGE..=MAX_VILLAGE {
                let cast = setup.cast(players);
                let wolves = cast.iter().filter(|r| **r == Role::Wolf).count();
                assert_eq!(cast.len(), players);
                assert!(wolves >= 1 && wolves * 2 < players, "{wanted} {players}");
                assert!(cast.contains(&Role::Villager));
            }
        }
        let auto = WolvesSetup::default();
        let counts = [5, 6, 7, 11, 12, 15, 16, 18].map(|n| auto.wolves_for(n));
        assert_eq!(counts, [1, 1, 2, 2, 3, 3, 4, 4]);
        // À cinq : Cupidon et la Petite fille attendent d'être plus nombreux.
        assert_eq!(
            auto.cast(5),
            [
                Role::Wolf,
                Role::Seer,
                Role::Witch,
                Role::Hunter,
                Role::Villager
            ]
        );
    }
}

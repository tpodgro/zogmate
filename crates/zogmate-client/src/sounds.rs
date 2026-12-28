//! Sons de notification, synthétisés au lancement (aucun fichier audio à
//! embarquer) et mélangés à la sortie voix.

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;
use zogmate_proto::SAMPLE_RATE;

/// Comment une notification se fait entendre.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Notice {
    Voice,
    #[default]
    Sound,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Connexion au serveur réussie.
    Connected,
    /// Je ne suis plus sur le serveur : parti, expulsé ou connexion perdue.
    Disconnected,
    /// Quelqu'un entre dans mon canal.
    Join,
    /// Quelqu'un quitte mon canal.
    Leave,
    /// J'ai changé de canal (ou on m'a déplacé).
    Moved,
    /// Nouveau message dans un canal.
    Message,
    /// Nouveau message privé.
    Private,
    /// On m'a tagué dans un message.
    Mention,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    /// Un partage d'écran démarre dans mon canal.
    ShareStart,
    /// Un partage d'écran de mon canal s'arrête.
    ShareStop,
    /// Quelqu'un de mon canal passe en direct sur Twitch.
    Live,
    /// Un ami se connecte au serveur.
    Friend,
    /// Un ami quitte le serveur.
    FriendGone,
    /// Quelqu'un se connecte au serveur, dans un autre canal que le mien.
    Online,
    /// Quelqu'un quitte le serveur depuis un autre canal.
    Offline,
    /// On me demande en ami.
    Request,
    /// Ma demande d'ami est acceptée.
    Accepted,
    /// On m'offre un objet. Dans l'application seulement : le client web n'a pas
    /// de compte Sparks.
    Gift,
    /// Connexion coupée : Zogmate essaie de revenir.
    Lost,
    /// La connexion est revenue.
    Back,
    /// On m'a renvoyé du serveur.
    Kicked,
    /// Un modérateur me rend muet, ou me rend la parole.
    MicBlocked,
    MicFreed,
    /// Quelqu'un va me chuchoter : juste avant sa voix.
    Whisper,
    /// Quelqu'un me poke : volontairement insistant.
    Poke,
    /// Appel direct entrant (répété tant que ça sonne).
    Ring,
    /// Fin d'un appel direct.
    CallEnd,
    /// Un appel a sonné sans réponse.
    Missed,
    /// Quelqu'un propose une partie dans mon canal.
    GameNew,
    /// Au poker, c'est à moi de jouer.
    GameTurn,
    /// À Gribouille, c'est à moi de dessiner.
    GameDraw,
    /// À Gribouille, quelqu'un a trouvé le mot.
    GameFound,
    /// La partie est finie.
    GameOver,
    /// Ce que j'ai demandé n'a pas marché.
    Error,
}

impl Sound {
    /// Parle de moi (micro, son, canal, connexion) : ce n'est pas une
    /// notification, on l'entend toujours.
    pub fn is_my_own(self) -> bool {
        use Sound::*;
        matches!(
            self,
            Mute | Unmute
                | Deafen
                | Undeafen
                | MicBlocked
                | MicFreed
                | Moved
                | Connected
                | Disconnected
                | Lost
                | Back
                | Kicked
                | CallEnd
        )
    }

    /// Quelqu'un arrive ou s'en va.
    pub fn is_presence(self) -> bool {
        use Sound::*;
        matches!(self, Join | Leave | Online | Offline | Friend | FriendGone)
    }

    /// La voix sait-elle le dire ? Une phrase ferait attendre qui me chuchote :
    /// là, c'est un son ou rien. Un cadeau n'a pas de phrase enregistrée.
    pub fn is_spoken(self) -> bool {
        !matches!(self, Sound::Whisper | Sound::Gift)
    }

    /// Temps minimal avant de rejouer ce son. Quand un serveur redémarre, tout
    /// le monde y revient d'un coup : un seul son pour la rafale.
    pub fn pause(self) -> Duration {
        Duration::from_millis(match self {
            Sound::Online | Sound::Offline => 4000,
            _ if self.is_presence() => 500,
            _ => 0,
        })
    }

    pub const ALL: [Sound; 38] = [
        Sound::Connected,
        Sound::Disconnected,
        Sound::Join,
        Sound::Leave,
        Sound::Moved,
        Sound::Message,
        Sound::Private,
        Sound::Mention,
        Sound::Mute,
        Sound::Unmute,
        Sound::Deafen,
        Sound::Undeafen,
        Sound::ShareStart,
        Sound::ShareStop,
        Sound::Live,
        Sound::Friend,
        Sound::FriendGone,
        Sound::Online,
        Sound::Offline,
        Sound::Request,
        Sound::Accepted,
        Sound::Gift,
        Sound::Lost,
        Sound::Back,
        Sound::Kicked,
        Sound::MicBlocked,
        Sound::MicFreed,
        Sound::Whisper,
        Sound::Poke,
        Sound::Ring,
        Sound::CallEnd,
        Sound::Missed,
        Sound::GameNew,
        Sound::GameTurn,
        Sound::GameDraw,
        Sound::GameFound,
        Sound::GameOver,
        Sound::Error,
    ];

    /// Chaque son a sa matière en plus de sa mélodie : on le reconnaît même
    /// d'une oreille distraite. `beep` du client web (`app.js`) joue les mêmes.
    fn layers(self) -> &'static [Layer] {
        use Timbre::*;
        match self {
            // Trois cloches qui montent et restent : « c'est ouvert ».
            Sound::Connected => &[
                Layer(Soft, 261.63, 261.63, 0, 620, 0.55),
                Layer(Bell, 523.25, 523.25, 0, 420, 0.7),
                Layer(Bell, 783.99, 783.99, 120, 420, 0.7),
                Layer(Bell, 1046.5, 1046.5, 240, 560, 0.8),
            ],
            // Les cloches de l'arrivée, à l'envers, qui finissent dans le grave.
            Sound::Disconnected => &[
                Layer(Bell, 783.99, 783.99, 0, 300, 0.75),
                Layer(Bell, 523.25, 523.25, 130, 320, 0.75),
                Layer(Bell, 349.23, 349.23, 260, 520, 0.8),
                Layer(Soft, 174.61, 130.81, 260, 560, 0.8),
            ],
            // On toque puis ça s'éclaire.
            Sound::Join => &[
                Layer(Wood, 392.0, 392.0, 0, 90, 1.0),
                Layer(Wood, 659.25, 659.25, 110, 190, 1.0),
            ],
            // Une porte qui se referme : du souffle vers le grave, puis un choc sourd.
            Sound::Leave => &[
                Layer(Air, 1500.0, 320.0, 0, 240, 0.8),
                Layer(Soft, 170.0, 95.0, 190, 210, 1.3),
            ],
            // Un déplacement : le souffle seul, vers l'aigu.
            Sound::Moved => &[
                Layer(Air, 500.0, 3800.0, 0, 230, 1.0),
                Layer(Wood, 880.0, 880.0, 200, 90, 0.6),
            ],
            // Une goutte d'eau.
            Sound::Message => &[
                Layer(Drop, 520.0, 1250.0, 0, 90, 1.0),
                Layer(Drop, 780.0, 1750.0, 95, 90, 0.7),
            ],
            // Une goutte grave, puis un mot tout bas.
            Sound::Private => &[
                Layer(Drop, 300.0, 700.0, 0, 110, 1.0),
                Layer(Soft, 587.33, 587.33, 130, 110, 0.8),
                Layer(Soft, 880.0, 880.0, 250, 260, 0.8),
            ],
            // La goutte, puis une cloche claire : un message, mais pour moi.
            Sound::Mention => &[
                Layer(Drop, 520.0, 1250.0, 0, 90, 0.9),
                Layer(Bell, 1174.7, 1174.7, 110, 130, 0.7),
                Layer(Bell, 1760.0, 1760.0, 230, 380, 0.8),
            ],
            // Un interrupteur : un cran grave pour couper, deux crans aigus pour rouvrir.
            Sound::Mute => &[Layer(Wood, 233.08, 185.0, 0, 130, 1.3)],
            Sound::Unmute => &[
                Layer(Wood, 932.33, 932.33, 0, 50, 1.2),
                Layer(Wood, 1244.5, 1244.5, 65, 90, 1.2),
            ],
            // Le monde s'éloigne, ou revient.
            Sound::Deafen => &[Layer(Soft, 620.0, 130.0, 0, 330, 1.1)],
            Sound::Undeafen => &[Layer(Soft, 130.0, 620.0, 0, 330, 1.1)],
            // Un écran qui s'allume : un accord tenu, bourdonnant.
            Sound::ShareStart => &[
                Layer(Buzz, 220.0, 220.0, 0, 380, 0.55),
                Layer(Buzz, 329.63, 329.63, 60, 340, 0.5),
                Layer(Buzz, 440.0, 440.0, 120, 420, 0.5),
            ],
            // Un souffle qui s'ouvre sur une antenne.
            Sound::Live => &[
                Layer(Air, 700.0, 3000.0, 0, 200, 0.9),
                Layer(Buzz, 659.25, 659.25, 180, 110, 0.6),
                Layer(Buzz, 987.77, 987.77, 300, 380, 0.6),
            ],
            // Une petite boîte à musique.
            Sound::Friend => &[
                Layer(Bell, 1568.0, 1568.0, 0, 160, 0.6),
                Layer(Bell, 1318.5, 1318.5, 110, 160, 0.6),
                Layer(Bell, 2093.0, 2093.0, 220, 420, 0.7),
            ],
            // Le même écran qui s'éteint.
            Sound::ShareStop => &[
                Layer(Buzz, 440.0, 440.0, 0, 120, 0.5),
                Layer(Buzz, 329.63, 329.63, 110, 120, 0.5),
                Layer(Buzz, 220.0, 110.0, 220, 300, 0.7),
            ],
            // La boîte à musique se referme.
            Sound::FriendGone => &[
                Layer(Bell, 2093.0, 2093.0, 0, 140, 0.6),
                Layer(Bell, 1318.5, 1318.5, 110, 160, 0.6),
                Layer(Bell, 1046.5, 1046.5, 220, 420, 0.7),
            ],
            // Au loin, deux notes rondes qui montent, ou qui descendent.
            Sound::Online => &[
                Layer(Soft, 349.23, 349.23, 0, 150, 0.8),
                Layer(Soft, 523.25, 523.25, 150, 300, 0.8),
            ],
            Sound::Offline => &[
                Layer(Soft, 523.25, 523.25, 0, 150, 0.8),
                Layer(Soft, 349.23, 349.23, 150, 300, 0.8),
            ],
            // Une question : deux cloches, la seconde plus haute et tenue.
            Sound::Request => &[
                Layer(Bell, 987.77, 987.77, 0, 200, 0.7),
                Layer(Bell, 1480.0, 1480.0, 200, 460, 0.7),
            ],
            // La réponse : trois pas, puis une cloche.
            Sound::Accepted => &[
                Layer(Wood, 523.25, 523.25, 0, 90, 0.9),
                Layer(Wood, 659.25, 659.25, 80, 90, 0.9),
                Layer(Wood, 783.99, 783.99, 160, 90, 0.9),
                Layer(Bell, 1046.5, 1046.5, 240, 420, 0.8),
            ],
            // Le papier qu'on déchire, puis ça scintille en montant.
            Sound::Gift => &[
                Layer(Paper, 1800.0, 3600.0, 0, 240, 1.0),
                Layer(Bell, 1568.0, 1568.0, 220, 160, 0.6),
                Layer(Bell, 2093.0, 2093.0, 320, 160, 0.6),
                Layer(Bell, 2637.0, 2637.0, 420, 440, 0.7),
            ],
            // Un appareil qui perd son courant.
            Sound::Lost => &[
                Layer(Buzz, 392.0, 98.0, 0, 520, 0.8),
                Layer(Soft, 196.0, 65.0, 120, 560, 0.9),
            ],
            // Il le retrouve.
            Sound::Back => &[
                Layer(Buzz, 98.0, 196.0, 0, 140, 0.8),
                Layer(Bell, 659.25, 659.25, 130, 160, 0.8),
                Layer(Bell, 987.77, 987.77, 260, 420, 0.8),
            ],
            // Une porte qui claque.
            Sound::Kicked => &[
                Layer(Air, 300.0, 1400.0, 0, 130, 0.9),
                Layer(Wood, 130.0, 90.0, 120, 160, 1.6),
                Layer(Buzz, 98.0, 73.4, 130, 420, 0.8),
            ],
            // Le cran du micro, tenu par quelqu'un d'autre.
            Sound::MicBlocked => &[
                Layer(Wood, 233.08, 185.0, 0, 110, 1.3),
                Layer(Buzz, 185.0, 185.0, 110, 260, 0.7),
            ],
            Sound::MicFreed => &[
                Layer(Buzz, 185.0, 370.0, 0, 160, 0.6),
                Layer(Wood, 1244.5, 1244.5, 160, 110, 1.2),
            ],
            // La tonalité d'une ligne raccrochée.
            Sound::CallEnd => &[
                Layer(Soft, 480.0, 480.0, 0, 130, 0.9),
                Layer(Soft, 480.0, 480.0, 220, 130, 0.9),
                Layer(Soft, 480.0, 480.0, 440, 130, 0.9),
            ],
            // Un bout de sonnerie qui retombe.
            Sound::Missed => &[
                Layer(Bell, 880.0, 880.0, 0, 200, 0.65),
                Layer(Bell, 698.46, 698.46, 0, 200, 0.65),
                Layer(Bell, 587.33, 587.33, 240, 200, 0.7),
                Layer(Bell, 440.0, 440.0, 460, 440, 0.8),
            ],
            // « Psst » : un souffle bref, puis une note. Court, car la voix l'attend.
            Sound::Whisper => &[
                Layer(Air, 4200.0, 2400.0, 0, 110, 1.2),
                Layer(Bell, 1396.9, 1396.9, 80, 140, 0.8),
            ],
            // Trois coups francs à la porte, puis un appel : on ne peut pas le rater.
            Sound::Poke => &[
                Layer(Wood, 311.13, 280.0, 0, 90, 1.5),
                Layer(Wood, 311.13, 280.0, 120, 90, 1.5),
                Layer(Wood, 311.13, 280.0, 240, 90, 1.5),
                Layer(Buzz, 740.0, 1108.7, 380, 240, 0.8),
            ],
            // La sonnerie d'un téléphone : deux fréquences proches qui battent.
            Sound::Ring => &[
                Layer(Bell, 880.0, 880.0, 0, 330, 0.65),
                Layer(Bell, 698.46, 698.46, 0, 330, 0.65),
                Layer(Bell, 880.0, 880.0, 380, 420, 0.65),
                Layer(Bell, 698.46, 698.46, 380, 420, 0.65),
            ],
            // Des dés qu'on jette, puis une cloche.
            Sound::GameNew => &[
                Layer(Wood, 587.33, 523.25, 0, 60, 1.0),
                Layer(Wood, 440.0, 392.0, 80, 60, 1.0),
                Layer(Wood, 698.46, 659.25, 150, 60, 1.0),
                Layer(Bell, 880.0, 880.0, 240, 380, 0.7),
            ],
            // Un jeton posé deux fois sur la table.
            Sound::GameTurn => &[
                Layer(Wood, 1568.0, 1568.0, 0, 70, 1.1),
                Layer(Wood, 1046.5, 1046.5, 120, 160, 1.2),
            ],
            // Un trait de crayon, puis deux gouttes.
            Sound::GameDraw => &[
                Layer(Air, 2600.0, 1400.0, 0, 180, 0.9),
                Layer(Air, 1400.0, 2600.0, 180, 180, 0.9),
                Layer(Drop, 700.0, 1400.0, 360, 140, 1.0),
            ],
            // Une goutte qui bondit.
            Sound::GameFound => &[
                Layer(Drop, 330.0, 990.0, 0, 110, 1.0),
                Layer(Soft, 1318.5, 1318.5, 110, 240, 0.8),
            ],
            // Une petite fanfare.
            Sound::GameOver => &[
                Layer(Buzz, 392.0, 392.0, 0, 110, 0.6),
                Layer(Buzz, 392.0, 392.0, 130, 80, 0.6),
                Layer(Buzz, 523.25, 523.25, 230, 160, 0.6),
                Layer(Buzz, 659.25, 659.25, 400, 420, 0.6),
            ],
            // Deux grognements graves.
            Sound::Error => &[
                Layer(Buzz, 155.56, 155.56, 0, 120, 0.9),
                Layer(Buzz, 116.54, 116.54, 150, 220, 0.9),
            ],
        }
    }

    /// Place de la phrase que dit la voix à la place du son, quand on l'a
    /// choisie (même ordre que `PHRASES` dans `tools/gen-voix.py`). Ce qui ne se
    /// dit pas ([`Sound::is_spoken`]) vient après.
    pub fn phrase(self) -> usize {
        match self {
            Sound::Connected => 0,
            Sound::Disconnected => 1,
            Sound::Join => 2,
            Sound::Leave => 3,
            Sound::Moved => 4,
            Sound::Mute => 5,
            Sound::Unmute => 6,
            Sound::Deafen => 7,
            Sound::Undeafen => 8,
            Sound::ShareStart => 9,
            Sound::Friend => 10,
            Sound::FriendGone => 11,
            Sound::Online => 12,
            Sound::Offline => 13,
            Sound::ShareStop => 14,
            Sound::Lost => 15,
            Sound::Back => 16,
            Sound::Request => 17,
            Sound::Accepted => 18,
            Sound::Kicked => 19,
            Sound::CallEnd => 20,
            Sound::Missed => 21,
            Sound::MicBlocked => 22,
            Sound::MicFreed => 23,
            Sound::GameNew => 24,
            Sound::GameTurn => 25,
            Sound::GameDraw => 26,
            Sound::GameFound => 27,
            Sound::GameOver => 28,
            Sound::Message => 29,
            Sound::Private => 30,
            Sound::Mention => 31,
            Sound::Poke => 32,
            Sound::Ring => 33,
            Sound::Live => 34,
            Sound::Error => 35,
            Sound::Whisper => 36,
            Sound::Gift => 37,
        }
    }

    /// Son nom dans les réglages. Le client web a les mêmes.
    pub fn key(self) -> &'static str {
        match self {
            Sound::Connected => "connect",
            Sound::Disconnected => "disconnect",
            Sound::Join => "join",
            Sound::Leave => "leave",
            Sound::Moved => "moved",
            Sound::Message => "message",
            Sound::Private => "private",
            Sound::Mention => "mention",
            Sound::Mute => "mute",
            Sound::Unmute => "unmute",
            Sound::Deafen => "deafen",
            Sound::Undeafen => "undeafen",
            Sound::ShareStart => "share",
            Sound::ShareStop => "shareend",
            Sound::Live => "live",
            Sound::Friend => "friend",
            Sound::FriendGone => "friendgone",
            Sound::Online => "online",
            Sound::Offline => "offline",
            Sound::Request => "request",
            Sound::Accepted => "accepted",
            Sound::Gift => "gift",
            Sound::Lost => "lost",
            Sound::Back => "back",
            Sound::Kicked => "kicked",
            Sound::MicBlocked => "micblocked",
            Sound::MicFreed => "micfreed",
            Sound::Whisper => "whisper",
            Sound::Poke => "poke",
            Sound::Ring => "ring",
            Sound::CallEnd => "callend",
            Sound::Missed => "missed",
            Sound::GameNew => "gamenew",
            Sound::GameTurn => "gameturn",
            Sound::GameDraw => "gamedraw",
            Sound::GameFound => "gamefound",
            Sound::GameOver => "gameover",
            Sound::Error => "error",
        }
    }

    /// Calcule les échantillons (mono, 48 kHz).
    pub fn render(self) -> Arc<[f32]> {
        compose(self.layers()).into()
    }
}

/// Mélange des matières : les notifications, et les bruitages des jeux
/// (`styles.rs`). `renderSound` fait de même dans le client web.
pub(crate) fn compose(layers: &[Layer]) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let total_ms = layers.iter().map(|l| l.3 + l.4).max().unwrap_or(0) + 60;
    let mut out = vec![0f32; (total_ms as f32 / 1000.0 * rate) as usize];
    for &Layer(timbre, from, to, start_ms, dur_ms, gain) in layers {
        let start = (start_ms as f32 / 1000.0 * rate) as usize;
        let len = (dur_ms as f32 / 1000.0 * rate) as usize;
        let (partials, attack_ms, fall) = timbre.shape();
        let attack = attack_ms / 1000.0 * rate;
        let (mut phase, mut seed, mut low, mut band) = (0f32, 0x2545_f491u32, 0f32, 0f32);
        // Le papier gratte : sa force change tous les trois millièmes de seconde.
        let (grain, mut rough) = ((rate * 0.003) as usize, 1f32);
        for i in 0..len.min(out.len() - start) {
            let t = i as f32 / len as f32;
            let freq = from * (to / from).powf(t);
            // L'extinction finit exactement à zéro : pas de clic au bout.
            let end = ((1.0 - t) / 0.2).min(1.0);
            let env = (i as f32 / attack).min(1.0) * (-t * fall).exp() * end;
            let s = if matches!(timbre, Timbre::Air | Timbre::Paper) {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                // Filtre passe-bande dont le centre suit `freq`.
                let f = 2.0 * (std::f32::consts::PI * freq / rate).sin();
                low += f * band;
                band += f * (noise - low - 0.35 * band);
                // Un souffle enfle puis retombe.
                if timbre == Timbre::Paper && i % grain == 0 {
                    rough = 0.25 + 0.75 * (noise * 0.5 + 0.5);
                }
                band * 1.5 * rough * (std::f32::consts::PI * t).sin()
            } else {
                phase += freq / rate;
                let turn = std::f32::consts::TAU * phase;
                // Les harmoniques hautes d'une cloche ou du bois meurent d'abord.
                let tone = |&(ratio, amp): &(f32, f32)| {
                    amp * (turn * ratio).sin() * (-t * fall * (ratio - 1.0) * 0.4).exp()
                };
                partials.iter().map(tone).sum()
            };
            out[start + i] += s * env * gain * 0.1;
        }
    }
    out
}

/// Matière d'un son.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Timbre {
    /// Rond et doux.
    Soft,
    /// Cloche : partiels inharmoniques, longue résonance.
    Bell,
    /// Bois frappé, très bref.
    Wood,
    /// Goutte : presque pure, la hauteur glisse.
    Drop,
    /// Bourdonnant, comme un appareil.
    Buzz,
    /// Souffle, sans note.
    Air,
    /// Jeton d'argile : un claquement sec, sans note claire.
    Clay,
    /// Corde pincée, grave et boisée.
    Pluck,
    /// Cuivre en sourdine, qui s'ouvre avant de tenir.
    Brass,
    /// Papier ou crayon : un souffle qui gratte.
    Paper,
}

impl Timbre {
    /// Partiels (rapport, force), montée en ms, vitesse d'extinction.
    fn shape(self) -> (&'static [(f32, f32)], f32, f32) {
        match self {
            Timbre::Soft => (&[(1.0, 1.0), (2.0, 0.2)], 12.0, 2.0),
            Timbre::Bell => (&[(1.0, 0.8), (2.76, 0.4), (5.4, 0.2)], 2.0, 4.0),
            Timbre::Wood => (&[(1.0, 1.0), (3.93, 0.5), (9.2, 0.15)], 1.5, 6.0),
            Timbre::Drop => (&[(1.0, 1.0)], 4.0, 1.5),
            Timbre::Buzz => (
                &[
                    (1.0, 0.6),
                    (3.0, 0.35),
                    (5.0, 0.22),
                    (7.0, 0.15),
                    (9.0, 0.1),
                ],
                10.0,
                1.2,
            ),
            Timbre::Air => (&[], 5.0, 0.5),
            Timbre::Clay => (
                &[(1.0, 0.8), (1.47, 0.6), (2.09, 0.5), (2.9, 0.25)],
                0.4,
                7.0,
            ),
            Timbre::Pluck => (
                &[(1.0, 1.0), (2.0, 0.5), (3.0, 0.3), (4.0, 0.2), (5.0, 0.12)],
                1.5,
                3.5,
            ),
            Timbre::Brass => (
                &[(1.0, 0.7), (2.0, 0.5), (3.0, 0.4), (4.0, 0.22), (5.0, 0.12)],
                28.0,
                0.7,
            ),
            Timbre::Paper => (&[], 2.0, 0.8),
        }
    }
}

/// Matière, fréquence de départ et d'arrivée (Hz), début et durée (ms), force.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Layer(pub Timbre, pub f32, pub f32, pub u32, pub u32, pub f32);

/// Bibliothèque des sons, calculée une seule fois.
pub struct SoundBank {
    sounds: Vec<(Sound, Arc<[f32]>)>,
}

impl Default for SoundBank {
    fn default() -> Self {
        Self {
            sounds: Sound::ALL.iter().map(|s| (*s, s.render())).collect(),
        }
    }
}

impl SoundBank {
    pub fn get(&self, sound: Sound) -> Arc<[f32]> {
        self.sounds
            .iter()
            .find(|(s, _)| *s == sound)
            .map(|(_, d)| d.clone())
            .unwrap_or_else(|| Arc::from(Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_short_and_never_clip() {
        for s in Sound::ALL {
            let data = s.render();
            let secs = data.len() as f32 / SAMPLE_RATE as f32;
            assert!((0.1..1.0).contains(&secs), "{s:?} dure {secs} s");
            let peak = data.iter().fold(0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.03 && peak < 0.35, "{s:?} crête {peak}");
            // Pas de clic à la fin : le son s'éteint.
            assert!(data[data.len() - 1].abs() < 0.01, "{s:?}");
        }
    }

    /// Deux sons ne doivent pas se confondre : on compare leur contenu en
    /// fréquences, tranche par tranche.
    #[test]
    fn sounds_do_not_look_alike() {
        let prints: Vec<_> = Sound::ALL
            .iter()
            .map(|s| (*s, print(&s.render())))
            .collect();
        for (i, (a, x)) in prints.iter().enumerate() {
            for (b, y) in &prints[i + 1..] {
                let dot: f32 = x.iter().zip(y).map(|(p, q)| p * q).sum();
                assert!(dot < 0.8, "{a:?} et {b:?} se ressemblent ({dot:.2})");
            }
        }
    }

    /// Énergie de 24 bandes (de 100 Hz à 6 kHz) sur 8 tranches de 100 ms.
    fn print(data: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        for slice in 0..8 {
            let from = (slice * 4800).min(data.len());
            let part = &data[from..(from + 4800).min(data.len())];
            for band in 0..24 {
                let freq = 100.0 * 60f32.powf(band as f32 / 23.0);
                // Fenêtre courte : la bande est assez large pour ne rien manquer.
                let mut power = 0f32;
                for chunk in part.chunks(480) {
                    let (mut re, mut im) = (0f32, 0f32);
                    for (i, s) in chunk.iter().enumerate() {
                        let a = std::f32::consts::TAU * freq * i as f32 / SAMPLE_RATE as f32;
                        re += s * a.cos();
                        im += s * a.sin();
                    }
                    power += re * re + im * im;
                }
                out.push(power.sqrt());
            }
        }
        let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        out.iter().map(|v| v / norm).collect()
    }
}

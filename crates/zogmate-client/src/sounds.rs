//! Sons de notification, synthétisés au lancement (aucun fichier audio à
//! embarquer) et mélangés à la sortie voix.

use std::sync::Arc;
use zogmate_proto::SAMPLE_RATE;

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
    /// Nouveau message.
    Message,
    /// On m'a tagué dans un message.
    Mention,
    Mute,
    Unmute,
    Deafen,
    Undeafen,
    /// Un partage d'écran démarre dans mon canal.
    ShareStart,
    /// Un ami se connecte ou envoie une demande.
    Friend,
    /// Quelqu'un me poke : volontairement insistant.
    Poke,
    /// Appel direct entrant (répété tant que ça sonne).
    Ring,
    Error,
}

impl Sound {
    /// Confirme mon propre geste (micro, son) : ce n'est pas une notification.
    pub fn is_my_own(self) -> bool {
        matches!(
            self,
            Sound::Mute | Sound::Unmute | Sound::Deafen | Sound::Undeafen
        )
    }

    pub const ALL: [Sound; 16] = [
        Sound::Connected,
        Sound::Disconnected,
        Sound::Join,
        Sound::Leave,
        Sound::Moved,
        Sound::Message,
        Sound::Mention,
        Sound::Mute,
        Sound::Unmute,
        Sound::Deafen,
        Sound::Undeafen,
        Sound::ShareStart,
        Sound::Friend,
        Sound::Poke,
        Sound::Ring,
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
            // Une petite boîte à musique.
            Sound::Friend => &[
                Layer(Bell, 1568.0, 1568.0, 0, 160, 0.6),
                Layer(Bell, 1318.5, 1318.5, 110, 160, 0.6),
                Layer(Bell, 2093.0, 2093.0, 220, 420, 0.7),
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
            // Deux grognements graves.
            Sound::Error => &[
                Layer(Buzz, 155.56, 155.56, 0, 120, 0.9),
                Layer(Buzz, 116.54, 116.54, 150, 220, 0.9),
            ],
        }
    }

    /// Ce que dit la voix à la place du son, quand on l'a choisie. Les autres
    /// sons n'ont pas de phrase : ils reviennent trop souvent.
    pub fn spoken(self, english: bool) -> Option<&'static str> {
        let (fr, en) = match self {
            Sound::Connected => ("Connecté", "Connected"),
            Sound::Disconnected => ("Déconnecté", "Disconnected"),
            Sound::Join => ("Quelqu'un arrive", "Someone joined"),
            Sound::Leave => ("Quelqu'un est parti", "Someone left"),
            Sound::Moved => ("Canal changé", "Channel switched"),
            Sound::Mute => ("Micro coupé", "Microphone muted"),
            Sound::Unmute => ("Micro activé", "Microphone activated"),
            Sound::Deafen => ("Son coupé", "Sound muted"),
            Sound::Undeafen => ("Son activé", "Sound resumed"),
            Sound::ShareStart => ("Partage d'écran", "Screen sharing started"),
            _ => return None,
        };
        Some(if english { en } else { fr })
    }

    /// Calcule les échantillons (mono, 48 kHz).
    pub fn render(self) -> Arc<[f32]> {
        let rate = SAMPLE_RATE as f32;
        let layers = self.layers();
        let total_ms = layers.iter().map(|l| l.3 + l.4).max().unwrap_or(0) + 60;
        let mut out = vec![0f32; (total_ms as f32 / 1000.0 * rate) as usize];
        for &Layer(timbre, from, to, start_ms, dur_ms, gain) in layers {
            let start = (start_ms as f32 / 1000.0 * rate) as usize;
            let len = (dur_ms as f32 / 1000.0 * rate) as usize;
            let (partials, attack_ms, fall) = timbre.shape();
            let attack = attack_ms / 1000.0 * rate;
            let (mut phase, mut seed, mut low, mut band) = (0f32, 0x2545_f491u32, 0f32, 0f32);
            for i in 0..len.min(out.len() - start) {
                let t = i as f32 / len as f32;
                let freq = from * (to / from).powf(t);
                // L'extinction finit exactement à zéro : pas de clic au bout.
                let end = ((1.0 - t) / 0.2).min(1.0);
                let env = (i as f32 / attack).min(1.0) * (-t * fall).exp() * end;
                let s = if timbre == Timbre::Air {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    let noise = seed as f32 / u32::MAX as f32 * 2.0 - 1.0;
                    // Filtre passe-bande dont le centre suit `freq`.
                    let f = 2.0 * (std::f32::consts::PI * freq / rate).sin();
                    low += f * band;
                    band += f * (noise - low - 0.35 * band);
                    // Un souffle enfle puis retombe.
                    band * 1.5 * (std::f32::consts::PI * t).sin()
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
        out.into()
    }
}

/// Matière d'un son.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Timbre {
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
        }
    }
}

/// Matière, fréquence de départ et d'arrivée (Hz), début et durée (ms), force.
struct Layer(Timbre, f32, f32, u32, u32, f32);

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

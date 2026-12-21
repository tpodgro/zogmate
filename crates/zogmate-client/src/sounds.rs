//! Sons de notification, synthétisés au lancement (aucun fichier audio à
//! embarquer) et mélangés à la sortie voix.

use std::sync::Arc;
use zogmate_proto::SAMPLE_RATE;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Connexion au serveur réussie.
    Connected,
    /// Quelqu'un entre dans mon canal.
    Join,
    /// Quelqu'un quitte mon canal.
    Leave,
    /// J'ai changé de canal (ou on m'a déplacé).
    Moved,
    /// Nouveau message.
    Message,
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
    pub const ALL: [Sound; 14] = [
        Sound::Connected,
        Sound::Join,
        Sound::Leave,
        Sound::Moved,
        Sound::Message,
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

    /// Notes (fréquence en Hz, début en ms, durée en ms).
    fn notes(self) -> &'static [(f32, u32, u32)] {
        match self {
            Sound::Connected => &[(523.25, 0, 160), (659.25, 90, 160), (783.99, 180, 260)],
            Sound::Join => &[(587.33, 0, 120), (880.0, 85, 200)],
            Sound::Leave => &[(880.0, 0, 120), (587.33, 85, 200)],
            Sound::Moved => &[(659.25, 0, 100), (659.25, 110, 160)],
            Sound::Message => &[(987.77, 0, 70), (1318.5, 60, 150)],
            Sound::Mute => &[(440.0, 0, 90), (349.23, 70, 130)],
            Sound::Unmute => &[(349.23, 0, 90), (440.0, 70, 130)],
            Sound::Deafen => &[(329.63, 0, 100), (220.0, 80, 180)],
            Sound::Undeafen => &[(220.0, 0, 100), (329.63, 80, 180)],
            Sound::ShareStart => &[(523.25, 0, 90), (783.99, 70, 90), (1046.5, 140, 200)],
            Sound::Friend => &[(783.99, 0, 110), (1046.5, 95, 110), (1318.5, 190, 260)],
            Sound::Poke => &[
                (880.0, 0, 70),
                (1174.7, 70, 70),
                (880.0, 140, 70),
                (1174.7, 210, 70),
                (1568.0, 280, 220),
            ],
            Sound::Ring => &[
                (659.25, 0, 180),
                (783.99, 170, 180),
                (987.77, 340, 180),
                (783.99, 510, 320),
            ],
            Sound::Error => &[(311.13, 0, 140), (233.08, 120, 260)],
        }
    }

    /// Calcule les échantillons (mono, 48 kHz) : notes douces, proches d'un
    /// carillon, avec attaque courte et extinction progressive.
    pub fn render(self) -> Arc<[f32]> {
        let rate = SAMPLE_RATE as f32;
        let notes = self.notes();
        let total_ms = notes.iter().map(|(_, s, d)| s + d).max().unwrap_or(0) + 60;
        let mut out = vec![0f32; (total_ms as f32 / 1000.0 * rate) as usize];
        for &(freq, start_ms, dur_ms) in notes {
            let start = (start_ms as f32 / 1000.0 * rate) as usize;
            let len = ((dur_ms + 60) as f32 / 1000.0 * rate) as usize;
            let attack = 0.004 * rate;
            let decay = dur_ms as f32 / 1000.0 * rate / 3.5;
            for i in 0..len.min(out.len().saturating_sub(start)) {
                let t = i as f32;
                let env = (t / attack).min(1.0) * (-t / decay).exp();
                let phase = std::f32::consts::TAU * freq * t / rate;
                // Fondamentale + deux harmoniques légères pour un timbre plus chaud.
                let s = phase.sin() + 0.28 * (2.0 * phase).sin() + 0.09 * (3.0 * phase).sin();
                out[start + i] += s * env * 0.16;
            }
        }
        out.into()
    }
}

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
            assert!(peak > 0.05 && peak < 0.6, "{s:?} crête {peak}");
            // Pas de clic à la fin : le son s'éteint.
            assert!(data[data.len() - 1].abs() < 0.01, "{s:?}");
        }
    }
}

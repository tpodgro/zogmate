//! La voix qui annonce les évènements : elle joue des phrases enregistrées
//! d'avance (`zogmate_server::voices`), gardées en mémoire seulement pour la
//! voix choisie.

use crate::dsp::Resampler;
use crate::sounds::Sound;
use std::sync::Arc;
use std::time::{Duration, Instant};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use zogmate_proto::SAMPLE_RATE;
use zogmate_server::voices::{self, PHRASES, SLOT, Voice};

pub struct Announcer {
    voice: &'static Voice,
    phrases: Vec<Arc<[f32]>>,
    /// Fin de la phrase en cours : une seule à la fois.
    until: Option<Instant>,
}

impl Announcer {
    pub fn load(voice: &str, english: bool) -> Option<Self> {
        let voice = voices::chosen(voice, english);
        let Some(all) = decode(voice.recording) else {
            tracing::warn!("voix illisible : {}", voice.id);
            return None;
        };
        let slot = SLOT * SAMPLE_RATE as usize;
        let phrases = all.chunks(slot).take(PHRASES).map(trim).collect();
        Some(Self {
            voice,
            phrases,
            until: None,
        })
    }

    /// Est-ce déjà la voix demandée ?
    pub fn is(&self, voice: &str, english: bool) -> bool {
        self.voice.id == voices::chosen(voice, english).id
    }

    /// La phrase de cet évènement. Un enregistrement plus ancien ne les a pas toutes.
    pub fn phrase(&self, sound: Sound) -> Option<Arc<[f32]>> {
        let phrase = self.phrases.get(sound.phrase())?;
        (!phrase.is_empty()).then(|| phrase.clone())
    }

    /// La même, si la voix est libre.
    pub fn say(&mut self, sound: Sound) -> Option<Arc<[f32]>> {
        let phrase = self.phrase(sound)?;
        let now = Instant::now();
        if self.until.is_some_and(|t| now < t) {
            return None;
        }
        let secs = phrase.len() as f32 / SAMPLE_RATE as f32;
        self.until = Some(now + Duration::from_secs_f32(secs));
        Some(phrase)
    }
}

/// Retire le silence autour d'une phrase.
fn trim(slot: &[f32]) -> Arc<[f32]> {
    let loud = |v: &f32| v.abs() > 0.001;
    let from = slot.iter().position(loud).unwrap_or(0);
    let to = slot.iter().rposition(loud).map_or(0, |n| n + 1);
    slot[from.min(to)..to].into()
}

/// Décode un MP3 mono en échantillons à 48 kHz.
fn decode(mp3: &'static [u8]) -> Option<Vec<f32>> {
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(mp3)), Default::default());
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut format = symphonia::default::get_probe()
        .format(&Default::default(), source, &options, &Default::default())
        .ok()?
        .format;
    let params = format.default_track()?.codec_params.clone();
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &Default::default())
        .ok()?;
    let mut resampler = Resampler::new(params.sample_rate?, SAMPLE_RATE);
    let mut out = Vec::new();
    while let Ok(packet) = format.next_packet() {
        let Ok(decoded) = decoder.decode(&packet) else {
            continue;
        };
        let mut buf = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        buf.copy_interleaved_ref(decoded);
        resampler.process(buf.samples(), &mut out);
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque voix dit chaque phrase, entière et à un volume raisonnable.
    #[test]
    fn every_voice_says_every_phrase() {
        for v in &voices::VOICES {
            let a = Announcer::load(v.id, v.english).expect(v.id);
            assert!(a.is(v.id, v.english) && !a.is(v.id, !v.english));
            assert_eq!(a.phrases.len(), PHRASES);
            for (n, p) in a.phrases.iter().enumerate() {
                let secs = p.len() as f32 / SAMPLE_RATE as f32;
                assert!((0.3..1.9).contains(&secs), "{} {n} dure {secs} s", v.id);
                let peak = p.iter().fold(0f32, |m, v| m.max(v.abs()));
                assert!((0.15..0.9).contains(&peak), "{} {n} crête {peak}", v.id);
            }
        }
    }

    #[test]
    fn one_phrase_at_a_time() {
        let mut a = Announcer::load("", false).unwrap();
        assert!(a.say(Sound::Join).is_some());
        assert!(a.say(Sound::Leave).is_none());
        // Un essai demandé dans les réglages n'attend pas.
        assert!(a.phrase(Sound::Leave).is_some());
    }

    #[test]
    fn spoken_sounds_fill_the_recording() {
        let said = Sound::ALL.iter().filter(|s| s.is_spoken());
        let mut all: Vec<_> = said.map(|s| s.phrase()).collect();
        all.sort();
        // Les phrases 10 à 13 sont enregistrées, mais ne servent plus.
        let used = (0..PHRASES).filter(|n| !(10..14).contains(n));
        assert_eq!(all, used.collect::<Vec<_>>());
        assert!(Sound::Whisper.phrase() >= PHRASES);
    }
}

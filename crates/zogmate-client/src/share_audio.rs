//! Son d'un partage d'écran.
//!
//! Écran entier : tout ce que joue l'ordinateur, sauf Zogmate lui-même (pour
//! ne pas renvoyer aux autres leur propre voix). Fenêtre : uniquement le son
//! du programme partagé. Le son part dans des datagrammes voix marqués
//! [`VOICE_FLAG_SHARE`], que le serveur ne relaie qu'aux spectateurs.

use crate::opus::Encoder;
use anyhow::Result;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU16, Ordering};
use std::time::{Duration, Instant};
use zogmate_proto::{
    FRAME_MS, FRAME_SAMPLES, MAX_OPUS_PACKET, SAMPLE_RATE, VOICE_FLAG_END, VOICE_FLAG_SHARE,
    VoiceUp,
};

/// Ce qu'on écoute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Tout l'ordinateur, sauf Zogmate.
    Desktop,
    /// Un programme (et ceux qu'il a lancés).
    Process(u32),
    /// Son de test (robots, essais automatiques).
    Tone,
}

/// Débit du son partagé : musique et vidéos, pas seulement de la voix.
const BITRATE: i32 = 96_000;
/// Trames de silence avant d'arrêter d'émettre (0,5 s).
const SILENCE_FRAMES: u32 = 25;

enum Capture {
    System(platform::Loopback),
    Tone { phase: f32, next: Instant },
}

impl Capture {
    /// Ajoute à `out` les échantillons disponibles (mono, 48 kHz), en
    /// attendant au plus quelques dizaines de millisecondes.
    fn read(&mut self, out: &mut Vec<f32>) -> Result<()> {
        match self {
            Capture::System(l) => l.read(out),
            Capture::Tone { phase, next } => {
                let now = Instant::now();
                if now < *next {
                    std::thread::sleep((*next - now).min(Duration::from_millis(20)));
                    return Ok(());
                }
                *next += Duration::from_millis(FRAME_MS as u64);
                if now > *next + Duration::from_millis(200) {
                    *next = now;
                }
                for _ in 0..FRAME_SAMPLES {
                    *phase = (*phase + 660.0 / SAMPLE_RATE as f32).fract();
                    out.push((*phase * std::f32::consts::TAU).sin() * 0.2);
                }
                Ok(())
            }
        }
    }
}

/// Capture et envoie le son jusqu'à ce que `stop` passe à vrai.
/// Une erreur signifie que le son n'a pas pu démarrer ou s'est interrompu ;
/// le partage de l'image continue sans lui. `seq` numérote les paquets et
/// survit à un changement de source : ceux qui écoutent n'entendent pas de
/// retour en arrière.
pub fn run(
    target: Target,
    conn: quinn::Connection,
    stop: Arc<AtomicBool>,
    seq: Arc<AtomicU16>,
) -> Result<()> {
    let mut capture = match target {
        Target::Tone => Capture::Tone {
            phase: 0.0,
            next: Instant::now(),
        },
        other => Capture::System(platform::Loopback::open(other)?),
    };
    let mut encoder = Encoder::music(BITRATE)?;
    let mut pending: Vec<f32> = Vec::with_capacity(FRAME_SAMPLES * 8);
    let mut pcm = [0i16; FRAME_SAMPLES];
    let mut packet = [0u8; MAX_OPUS_PACKET];
    let mut silent = SILENCE_FRAMES;
    let mut sending = false;

    while !stop.load(Ordering::Relaxed) {
        capture.read(&mut pending)?;
        // Retard accumulé (machine surchargée) : on repart du présent.
        if pending.len() > FRAME_SAMPLES * 25 {
            let excess = pending.len() - FRAME_SAMPLES * 2;
            pending.drain(..excess);
        }
        while pending.len() >= FRAME_SAMPLES {
            let mut peak = 0f32;
            for (p, s) in pcm.iter_mut().zip(&pending[..FRAME_SAMPLES]) {
                peak = peak.max(s.abs());
                *p = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            pending.drain(..FRAME_SAMPLES);
            silent = if peak < 1e-4 { silent + 1 } else { 0 };
            let send = silent < SILENCE_FRAMES;
            if send || sending {
                let n = encoder.encode(&pcm, &mut packet)?;
                let flags = VOICE_FLAG_SHARE | if send { 0 } else { VOICE_FLAG_END };
                let _ = conn.send_datagram(
                    VoiceUp {
                        seq: seq.fetch_add(1, Ordering::Relaxed),
                        flags,
                        opus: &packet[..n],
                    }
                    .encode(),
                );
                if !send {
                    encoder.reset();
                }
            }
            sending = send;
        }
    }
    // Fin nette pour ceux qui écoutent encore (partage qui continue sans son).
    if sending {
        let n = encoder.encode(&[0i16; FRAME_SAMPLES], &mut packet)?;
        let _ = conn.send_datagram(
            VoiceUp {
                seq: seq.fetch_add(1, Ordering::Relaxed),
                flags: VOICE_FLAG_SHARE | VOICE_FLAG_END,
                opus: &packet[..n],
            }
            .encode(),
        );
    }
    Ok(())
}

#[cfg(windows)]
mod platform {
    use super::Target;
    use anyhow::{Result, anyhow};
    use std::collections::VecDeque;
    use wasapi::{AudioCaptureClient, AudioClient, Direction, Handle, SampleType, StreamMode};

    /// Écoute de ce que jouent des programmes (« process loopback » de
    /// WASAPI, Windows 10 version 2004 et suivantes).
    pub struct Loopback {
        client: AudioClient,
        capture: AudioCaptureClient,
        event: Handle,
        queue: VecDeque<u8>,
    }

    const CHANNELS: usize = 2;

    impl Loopback {
        pub fn open(target: Target) -> Result<Self> {
            let fail = |e: wasapi::WasapiError| {
                anyhow!("capture du son impossible sur cette version de Windows ({e})")
            };
            // COM pour ce thread ; sans effet s'il est déjà prêt.
            let _ = wasapi::initialize_mta();
            let (pid, include) = match target {
                Target::Process(pid) => (pid, true),
                // Tout sauf nous : exclut Zogmate et ses processus.
                _ => (std::process::id(), false),
            };
            let mut client =
                AudioClient::new_application_loopback_client(pid, include).map_err(fail)?;
            let format = wasapi::WaveFormat::new(
                32,
                32,
                SampleType::Float,
                super::SAMPLE_RATE as usize,
                CHANNELS,
                None,
            );
            let mode = StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: 0,
            };
            client
                .initialize_client(&format, Direction::Capture, mode, None)
                .map_err(fail)?;
            let event = client.set_get_eventhandle().map_err(fail)?;
            let capture = client.get_audiocaptureclient().map_err(fail)?;
            client.start_stream().map_err(fail)?;
            Ok(Self {
                client,
                capture,
                event,
                queue: VecDeque::new(),
            })
        }

        pub fn read(&mut self, out: &mut Vec<f32>) -> Result<()> {
            // Pas d'événement = aucun programme ne joue de son : c'est normal.
            let _ = self.event.wait_for_event(20);
            let gone = |e: wasapi::WasapiError| anyhow!("la capture du son s'est arrêtée ({e})");
            while self
                .capture
                .get_next_packet_size()
                .map_err(gone)?
                .is_some_and(|n| n > 0)
            {
                self.capture
                    .read_from_device_to_deque(&mut self.queue)
                    .map_err(gone)?;
            }
            // Stéréo en flottants 32 bits -> mono.
            let block = 4 * CHANNELS;
            let frames = self.queue.len() / block;
            out.reserve(frames);
            let mut bytes = self.queue.drain(..frames * block);
            for _ in 0..frames {
                let mut sum = 0f32;
                for _ in 0..CHANNELS {
                    let mut b = [0u8; 4];
                    for v in &mut b {
                        *v = bytes.next().unwrap_or(0);
                    }
                    sum += f32::from_le_bytes(b);
                }
                out.push(sum / CHANNELS as f32);
            }
            Ok(())
        }
    }

    impl Drop for Loopback {
        fn drop(&mut self) {
            let _ = self.client.stop_stream();
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Target;
    use anyhow::{Result, bail};

    pub struct Loopback;

    impl Loopback {
        pub fn open(_target: Target) -> Result<Self> {
            bail!("la capture du son de l'ordinateur n'existe pour l'instant que sous Windows")
        }

        pub fn read(&mut self, _out: &mut Vec<f32>) -> Result<()> {
            Ok(())
        }
    }
}

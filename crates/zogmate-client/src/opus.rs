//! Petite enveloppe sûre autour de libopus (version transpilée en Rust pur :
//! aucune dépendance C à compiler, y compris sous Windows).

use anyhow::{Result, bail};
#[allow(clippy::unsafe_removed_from_name)] // l'enveloppe ci-dessous est sûre
use unsafe_libopus as ffi;
use zogmate_proto::{FRAME_SAMPLES, MAX_OPUS_PACKET, SAMPLE_RATE};

fn check(code: i32, what: &str) -> Result<i32> {
    if code < 0 {
        bail!("opus {what} : erreur {code}");
    }
    Ok(code)
}

pub struct Encoder {
    st: *mut ffi::OpusEncoder,
    channels: usize,
}

// L'état Opus n'est utilisé que depuis un seul thread à la fois.
unsafe impl Send for Encoder {}

impl Encoder {
    /// Encodeur mono 48 kHz réglé pour la voix.
    pub fn new(bitrate: i32) -> Result<Self> {
        let mut err = 0;
        let st = unsafe {
            ffi::opus_encoder_create(SAMPLE_RATE as i32, 1, ffi::OPUS_APPLICATION_VOIP, &mut err)
        };
        if st.is_null() || err != ffi::OPUS_OK {
            bail!("création de l'encodeur Opus : erreur {err}");
        }
        let enc = Self { st, channels: 1 };
        unsafe {
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_BITRATE_REQUEST, bitrate),
                "bitrate",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_COMPLEXITY_REQUEST, 10),
                "complexity",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_SIGNAL_REQUEST, ffi::OPUS_SIGNAL_VOICE),
                "signal",
            )?;
            // FEC intégré : chaque paquet transporte une copie basse qualité du
            // précédent, ce qui masque les pertes isolées sans latence en plus.
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_INBAND_FEC_REQUEST, 1),
                "fec",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_PACKET_LOSS_PERC_REQUEST, 10),
                "loss",
            )?;
        }
        Ok(enc)
    }

    /// Encodeur stéréo 48 kHz réglé pour la musique et les sons d'un
    /// ordinateur (son d'un partage d'écran). Un décodeur mono le lit aussi.
    pub fn music(bitrate: i32) -> Result<Self> {
        let mut err = 0;
        let st = unsafe {
            ffi::opus_encoder_create(SAMPLE_RATE as i32, 2, ffi::OPUS_APPLICATION_AUDIO, &mut err)
        };
        if st.is_null() || err != ffi::OPUS_OK {
            bail!("création de l'encodeur Opus : erreur {err}");
        }
        let enc = Self { st, channels: 2 };
        unsafe {
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_BITRATE_REQUEST, bitrate),
                "bitrate",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_COMPLEXITY_REQUEST, 9),
                "complexity",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_INBAND_FEC_REQUEST, 1),
                "fec",
            )?;
            check(
                ffi::opus_encoder_ctl!(st, ffi::OPUS_SET_PACKET_LOSS_PERC_REQUEST, 5),
                "loss",
            )?;
        }
        Ok(enc)
    }

    /// Change le débit et l'effort (de 0 à 10) en cours de route.
    pub fn tune(&mut self, bitrate: i32, complexity: i32) -> Result<()> {
        unsafe {
            check(
                ffi::opus_encoder_ctl!(self.st, ffi::OPUS_SET_BITRATE_REQUEST, bitrate),
                "bitrate",
            )?;
            check(
                ffi::opus_encoder_ctl!(self.st, ffi::OPUS_SET_COMPLEXITY_REQUEST, complexity),
                "complexity",
            )?;
        }
        Ok(())
    }

    /// Encode exactement une trame de 20 ms (canaux entrelacés).
    pub fn encode(&mut self, pcm: &[i16], out: &mut [u8; MAX_OPUS_PACKET]) -> Result<usize> {
        assert_eq!(pcm.len(), FRAME_SAMPLES * self.channels);
        let n = unsafe {
            ffi::opus_encode(
                self.st,
                pcm.as_ptr(),
                FRAME_SAMPLES as i32,
                out.as_mut_ptr(),
                out.len() as i32,
            )
        };
        Ok(check(n, "encode")? as usize)
    }

    pub fn reset(&mut self) {
        unsafe {
            ffi::opus_encoder_ctl!(self.st, ffi::OPUS_RESET_STATE,);
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { ffi::opus_encoder_destroy(self.st) }
    }
}

pub struct Decoder {
    st: *mut ffi::OpusDecoder,
    channels: usize,
}

unsafe impl Send for Decoder {}

impl Decoder {
    /// Décodeur mono, pour la voix.
    pub fn new() -> Result<Self> {
        Self::with_channels(1)
    }

    /// Décodeur stéréo, pour le son d'un partage (mono ou stéréo à l'arrivée).
    pub fn stereo() -> Result<Self> {
        Self::with_channels(2)
    }

    fn with_channels(channels: usize) -> Result<Self> {
        let mut err = 0;
        let st = unsafe { ffi::opus_decoder_create(SAMPLE_RATE as i32, channels as i32, &mut err) };
        if st.is_null() || err != ffi::OPUS_OK {
            bail!("création du décodeur Opus : erreur {err}");
        }
        Ok(Self { st, channels })
    }

    /// Repart de zéro (nouvelle prise de parole : l'encodeur a fait de même).
    pub fn reset(&mut self) {
        unsafe {
            ffi::opus_decoder_ctl!(self.st, ffi::OPUS_RESET_STATE,);
        }
    }

    /// Décode un paquet. `None` = paquet perdu (dissimulation de perte).
    /// `fec` = reconstruire la trame *précédente* à partir des données FEC du paquet.
    /// `out` : une trame, canaux entrelacés.
    pub fn decode(&mut self, packet: Option<&[u8]>, fec: bool, out: &mut [i16]) -> Result<usize> {
        assert_eq!(out.len(), FRAME_SAMPLES * self.channels);
        let (ptr, len) = match packet {
            Some(p) => (p.as_ptr(), p.len() as i32),
            None => (std::ptr::null(), 0),
        };
        let n = unsafe {
            ffi::opus_decode(
                self.st,
                ptr,
                len,
                out.as_mut_ptr(),
                FRAME_SAMPLES as i32,
                fec as i32,
            )
        };
        Ok(check(n, "decode")? as usize)
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe { ffi::opus_decoder_destroy(self.st) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_sine() {
        let mut enc = Encoder::new(48_000).unwrap();
        let mut dec = Decoder::new().unwrap();
        let mut pcm = [0i16; FRAME_SAMPLES];
        let mut pkt = [0u8; MAX_OPUS_PACKET];
        let mut out = [0i16; FRAME_SAMPLES];
        let mut energy = 0f64;
        for f in 0..20 {
            for (i, s) in pcm.iter_mut().enumerate() {
                let t = (f * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                *s = ((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            }
            let n = enc.encode(&pcm, &mut pkt).unwrap();
            assert!(n > 0 && n < 400, "taille de paquet inattendue {n}");
            assert_eq!(
                dec.decode(Some(&pkt[..n]), false, &mut out).unwrap(),
                FRAME_SAMPLES
            );
            if f > 5 {
                energy += out.iter().map(|&s| (s as f64).powi(2)).sum::<f64>();
            }
        }
        assert!(energy > 1e9, "le signal décodé est trop faible");
        // Perte de paquet : la dissimulation doit produire une trame complète.
        assert_eq!(dec.decode(None, false, &mut out).unwrap(), FRAME_SAMPLES);
    }

    /// Un son à gauche, un autre à droite : chacun reste de son côté, y compris
    /// quand des paquets manquent, et un décodeur mono entend les deux.
    #[test]
    fn stereo_keeps_its_sides() {
        let mut enc = Encoder::music(128_000).unwrap();
        let mut stereo = Decoder::stereo().unwrap();
        let mut mono = Decoder::new().unwrap();
        let mut packets = Vec::new();
        for f in 0..100 {
            let mut pcm = [0i16; FRAME_SAMPLES * 2];
            for (i, s) in pcm.chunks_mut(2).enumerate() {
                let t = (f * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                s[0] = ((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
            }
            let mut packet = [0u8; MAX_OPUS_PACKET];
            let n = enc.encode(&pcm, &mut packet).unwrap();
            packets.push(packet[..n].to_vec());
        }
        let (mut left, mut right, mut both) = (0f64, 0f64, 0f64);
        for (f, packet) in packets.iter().enumerate() {
            let mut out = [0i16; FRAME_SAMPLES * 2];
            let given = (f % 10 != 5).then_some(packet.as_slice());
            stereo.decode(given, false, &mut out).unwrap();
            assert!(out.iter().all(|s| s.unsigned_abs() < 12_000), "trame {f}");
            let mut one = [0i16; FRAME_SAMPLES];
            mono.decode(Some(packet), false, &mut one).unwrap();
            if f > 5 {
                left += out
                    .iter()
                    .step_by(2)
                    .map(|&s| (s as f64).powi(2))
                    .sum::<f64>();
                right += out
                    .iter()
                    .skip(1)
                    .step_by(2)
                    .map(|&s| (s as f64).powi(2))
                    .sum::<f64>();
                both += one.iter().map(|&s| (s as f64).powi(2)).sum::<f64>();
            }
        }
        assert!(left > 1e9 && both > left / 8.0, "{left} {both}");
        assert!(right < left / 100.0, "gauche {left}, droite {right}");
    }

    /// Une voix dont un paquet sur dix manque : rien ne doit sortir plus fort
    /// que la même voix reçue en entier.
    #[test]
    fn a_lost_packet_never_bangs() {
        for (bitrate, fec) in [
            (24_000, false),
            (24_000, true),
            (48_000, false),
            (48_000, true),
            (128_000, false),
        ] {
            let mut encoder = Encoder::new(bitrate).unwrap();
            let mut decoder = Decoder::new().unwrap();
            let mut packets = Vec::new();
            for f in 0..200 {
                let mut pcm = [0i16; FRAME_SAMPLES];
                for (i, s) in pcm.iter_mut().enumerate() {
                    let t = (f * FRAME_SAMPLES + i) as f32 / SAMPLE_RATE as f32;
                    // Fondamentale et harmoniques, avec un rythme de syllabes.
                    let voice: f32 = (1..18)
                        .map(|h| (t * 130.0 * h as f32 * std::f32::consts::TAU).sin() / h as f32)
                        .sum();
                    let syllable = 0.6 + 0.4 * (t * 4.0 * std::f32::consts::TAU).sin();
                    *s = (voice * syllable * 4_000.0) as i16;
                }
                let mut packet = [0u8; MAX_OPUS_PACKET];
                let n = encoder.encode(&pcm, &mut packet).unwrap();
                packets.push(packet[..n].to_vec());
            }
            let mut pcm = [0i16; FRAME_SAMPLES];
            let mut whole = Decoder::new().unwrap();
            let mut loudest = 0;
            for packet in &packets {
                whole.decode(Some(packet), false, &mut pcm).unwrap();
                loudest = loudest.max(pcm.iter().map(|s| (*s as i32).abs()).max().unwrap());
            }
            for f in 0..199 {
                if f % 10 == 5 {
                    let next = fec.then(|| packets[f + 1].as_slice());
                    decoder.decode(next, fec, &mut pcm).unwrap();
                } else {
                    decoder.decode(Some(&packets[f]), false, &mut pcm).unwrap();
                }
                let peak = pcm.iter().map(|s| (*s as i32).abs()).max().unwrap();
                assert!(
                    peak < loudest * 3 / 2,
                    "{bitrate} bit/s, FEC {fec}, trame {f} : {peak} pour une voix à {loudest}"
                );
            }
        }
    }
}

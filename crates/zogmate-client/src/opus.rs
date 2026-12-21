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
        let enc = Self { st };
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

    /// Encodeur mono 48 kHz réglé pour la musique et les sons d'un
    /// ordinateur (son d'un partage d'écran).
    pub fn music(bitrate: i32) -> Result<Self> {
        let mut err = 0;
        let st = unsafe {
            ffi::opus_encoder_create(SAMPLE_RATE as i32, 1, ffi::OPUS_APPLICATION_AUDIO, &mut err)
        };
        if st.is_null() || err != ffi::OPUS_OK {
            bail!("création de l'encodeur Opus : erreur {err}");
        }
        let enc = Self { st };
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

    /// Encode exactement une trame de 20 ms.
    pub fn encode(
        &mut self,
        pcm: &[i16; FRAME_SAMPLES],
        out: &mut [u8; MAX_OPUS_PACKET],
    ) -> Result<usize> {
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
}

unsafe impl Send for Decoder {}

impl Decoder {
    pub fn new() -> Result<Self> {
        let mut err = 0;
        let st = unsafe { ffi::opus_decoder_create(SAMPLE_RATE as i32, 1, &mut err) };
        if st.is_null() || err != ffi::OPUS_OK {
            bail!("création du décodeur Opus : erreur {err}");
        }
        Ok(Self { st })
    }

    /// Décode un paquet. `None` = paquet perdu (dissimulation de perte).
    /// `fec` = reconstruire la trame *précédente* à partir des données FEC du paquet.
    pub fn decode(
        &mut self,
        packet: Option<&[u8]>,
        fec: bool,
        out: &mut [i16; FRAME_SAMPLES],
    ) -> Result<usize> {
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
}

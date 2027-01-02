//! Son d'un partage d'écran.
//!
//! Écran entier : tout ce que joue l'ordinateur, sauf Zogmate lui-même (pour
//! ne pas renvoyer aux autres leur propre voix). Fenêtre : uniquement le son
//! du programme partagé, là encore sans Zogmate. Le son part dans des datagrammes voix marqués
//! [`VOICE_FLAG_SHARE`], que le serveur ne relaie qu'aux spectateurs.

use crate::opus::Encoder;
use crate::saver;
use crate::traffic::{self, Use};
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

/// Son d'une fenêtre qui appartient au programme `pid`. Windows y ajoute celui
/// de tous les programmes qu'il a lancés : si Zogmate en fait partie (lancé
/// depuis l'Explorateur, par exemple), les voix partiraient avec. On prend
/// alors tout le reste de l'ordinateur. La fenêtre de Zogmate n'a pas de son.
pub fn of_program(pid: u32) -> Option<Target> {
    let me = std::process::id();
    if pid == me {
        None
    } else if platform::ancestors(me).contains(&pid) {
        Some(Target::Desktop)
    } else {
        Some(Target::Process(pid))
    }
}

/// Débit du son partagé : musique et vidéos, pas seulement de la voix.
const BITRATE: i32 = 128_000;
/// Échantillons d'une trame, gauche et droite entrelacées.
const FRAME: usize = FRAME_SAMPLES * 2;
/// Trames de silence avant d'arrêter d'émettre (0,5 s).
const SILENCE_FRAMES: u32 = 25;

/// Temps sans aucun son avant de le signaler.
const QUIET_AFTER: Duration = Duration::from_secs(4);
/// En dessous, personne n'entendrait rien.
const AUDIBLE: f32 = 0.002;
/// Essais pour reprendre une capture interrompue (carte son changée, casque
/// débranché), une fois par seconde.
const RETRIES: u32 = 5;

/// Ce que la capture entend, pour le dire à celui qui partage : il est seul à
/// ne pas entendre ce que reçoivent les autres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hearing {
    /// Le son part.
    Sound,
    /// Rien depuis plusieurs secondes.
    Nothing,
    /// Rien non plus, alors que d'autres programmes en jouent.
    Elsewhere,
}

enum Capture {
    System(platform::Loopback),
    Tone { phase: f32, next: Instant },
}

impl Capture {
    fn open(target: Target) -> Result<Self> {
        Ok(match target {
            Target::Tone => Capture::Tone {
                phase: 0.0,
                next: Instant::now(),
            },
            other => Capture::System(platform::Loopback::open(other)?),
        })
    }

    /// Reprend une capture qui vient de s'arrêter.
    fn reopen(target: Target, stop: &AtomicBool, mut error: anyhow::Error) -> Result<Self> {
        for _ in 0..RETRIES {
            for _ in 0..20 {
                if stop.load(Ordering::Relaxed) {
                    return Err(error);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            match Self::open(target) {
                Ok(capture) => return Ok(capture),
                Err(e) => error = e,
            }
        }
        Err(error)
    }

    /// Ajoute à `out` les échantillons disponibles (stéréo, 48 kHz), en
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
                    let s = (*phase * std::f32::consts::TAU).sin() * 0.2;
                    // Plus fort à gauche, pour reconnaître les côtés.
                    out.extend([s, s * 0.5]);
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
/// retour en arrière. `tell` apprend si du son est capté.
pub fn run(
    target: Target,
    conn: quinn::Connection,
    stop: Arc<AtomicBool>,
    seq: Arc<AtomicU16>,
    tell: impl Fn(Hearing),
) -> Result<()> {
    let mut capture = match Capture::open(target) {
        Ok(capture) => capture,
        Err(e) => Capture::reopen(target, &stop, e)?,
    };
    let mut encoder = Encoder::music(BITRATE)?;
    let mut tuned = None;
    let mut pending: Vec<f32> = Vec::with_capacity(FRAME * 8);
    let mut pcm = [0i16; FRAME];
    let mut packet = [0u8; MAX_OPUS_PACKET];
    let mut silent = SILENCE_FRAMES;
    let mut sending = false;
    let mut hearing = None;
    let mut quiet_since = Instant::now();
    // Écoute du reste de l'ordinateur, quand le programme choisi se tait.
    let mut others: Option<(Capture, Vec<f32>)> = None;

    while !stop.load(Ordering::Relaxed) {
        if let Err(e) = capture.read(&mut pending) {
            tracing::warn!("son du partage : {e:#}");
            capture = Capture::reopen(target, &stop, e)?;
        }
        let quiet = quiet_since.elapsed() > QUIET_AFTER;
        if quiet && hearing != Some(Hearing::Elsewhere) {
            if hearing != Some(Hearing::Nothing) {
                hearing = Some(Hearing::Nothing);
                tell(Hearing::Nothing);
                others = matches!(target, Target::Process(_))
                    .then(|| Capture::open(Target::Desktop).ok())
                    .flatten()
                    .map(|c| (c, Vec::new()));
            }
            if let Some((all, heard)) = &mut others {
                heard.clear();
                if all.read(heard).is_err() {
                    others = None;
                } else if heard.iter().any(|s| s.abs() > AUDIBLE) {
                    others = None;
                    hearing = Some(Hearing::Elsewhere);
                    tell(Hearing::Elsewhere);
                }
            }
        }
        // Retard accumulé (machine surchargée) : on repart du présent.
        if pending.len() > FRAME * 25 {
            // Un nombre pair : la gauche reste à gauche.
            let excess = (pending.len() - FRAME * 2) & !1;
            pending.drain(..excess);
        }
        while pending.len() >= FRAME {
            let mut peak = 0f32;
            for (p, s) in pcm.iter_mut().zip(&pending[..FRAME]) {
                peak = peak.max(s.abs());
                *p = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            }
            pending.drain(..FRAME);
            silent = if peak < 1e-4 { silent + 1 } else { 0 };
            if peak > AUDIBLE {
                quiet_since = Instant::now();
                others = None;
                if hearing != Some(Hearing::Sound) {
                    hearing = Some(Hearing::Sound);
                    tell(Hearing::Sound);
                }
            }
            let send = silent < SILENCE_FRAMES;
            if send || sending {
                let tune = saver::share_sound(BITRATE);
                if tuned != Some(tune) {
                    tuned = Some(tune);
                    encoder.tune(tune.0, tune.1)?;
                }
                let n = encoder.encode(&pcm, &mut packet)?;
                let flags = VOICE_FLAG_SHARE | if send { 0 } else { VOICE_FLAG_END };
                let dgram = VoiceUp {
                    seq: seq.fetch_add(1, Ordering::Relaxed),
                    flags,
                    opus: &packet[..n],
                }
                .encode();
                traffic::sent(Use::Sound, dgram.len());
                let _ = conn.send_datagram(dgram);
                if !send {
                    encoder.reset();
                }
            }
            sending = send;
        }
    }
    // Fin nette pour ceux qui écoutent encore (partage qui continue sans son).
    if sending {
        let n = encoder.encode(&[0i16; FRAME], &mut packet)?;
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

/// Remonte de parent en parent. Un numéro de programme resservi après sa
/// fermeture n'est pas un parent : il est né après son enfant supposé.
#[cfg(any(windows, test))]
fn climb(pid: u32, parent: impl Fn(u32) -> Option<u32>, born: impl Fn(u32) -> u64) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let mut at = pid;
    while let Some(up) = parent(at) {
        if up == 0 || up == pid || out.contains(&up) || born(up) > born(at) {
            break;
        }
        out.push(up);
        at = up;
    }
    out
}

#[cfg(windows)]
mod platform {
    use super::Target;
    use anyhow::{Result, anyhow};
    use std::collections::VecDeque;
    use wasapi::{AudioCaptureClient, AudioClient, Direction, Handle, SampleType, StreamMode};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{
        GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, PM_REMOVE, PeekMessageW,
    };

    /// COM en mode « appartement » sur le thread de la capture. En mode
    /// « multithread », Windows termine l'ouverture sur un thread qu'il prête à
    /// tout le programme : si un pilote ou une extension l'a laissé dans l'autre
    /// mode, elle échoue à chaque essai (RPC_E_CHANGED_MODE, 0x80010106).
    struct Com(bool);

    impl Com {
        fn start() -> Self {
            // SAFETY : sur le thread de la capture, fermé dans `drop` s'il a pris.
            Self(unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) } >= 0)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY : fait pendant à `start`, sur le même thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// Un thread en mode « appartement » doit traiter ses messages : sans cela,
    /// ceux que Windows envoie à tout le monde attendraient la fin du partage.
    fn pump() {
        // SAFETY : `msg` est rempli par PeekMessageW avant d'être lu.
        unsafe {
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
        }
    }

    /// Écoute de ce que jouent des programmes (« process loopback » de
    /// WASAPI, Windows 10 version 2004 et suivantes).
    pub struct Loopback {
        client: AudioClient,
        capture: AudioCaptureClient,
        event: Handle,
        queue: VecDeque<u8>,
        // En dernier : COM se ferme après tout ce qui s'en sert.
        _com: Com,
    }

    const CHANNELS: usize = 2;

    /// Programmes qui ont lancé `pid`, du plus proche au plus lointain.
    pub fn ancestors(pid: u32) -> Vec<u32> {
        let mut parents = std::collections::HashMap::new();
        unsafe {
            let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if list == INVALID_HANDLE_VALUE {
                return Vec::new();
            }
            let mut entry: PROCESSENTRY32W = std::mem::zeroed();
            entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut more = Process32FirstW(list, &mut entry);
            while more != 0 {
                parents.insert(entry.th32ProcessID, entry.th32ParentProcessID);
                more = Process32NextW(list, &mut entry);
            }
            CloseHandle(list);
        }
        super::climb(pid, |p| parents.get(&p).copied(), born)
    }

    /// Heure de lancement d'un programme (0 si on ne peut pas la lire).
    fn born(pid: u32) -> u64 {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return 0;
            }
            let mut times: [FILETIME; 4] = std::mem::zeroed();
            let [start, end, kernel, user] = &mut times;
            let ok = GetProcessTimes(process, start, end, kernel, user);
            CloseHandle(process);
            if ok == 0 {
                return 0;
            }
            (times[0].dwHighDateTime as u64) << 32 | times[0].dwLowDateTime as u64
        }
    }

    impl Loopback {
        pub fn open(target: Target) -> Result<Self> {
            let fail = |e: wasapi::WasapiError| {
                anyhow!("capture du son impossible sur cette version de Windows ({e})")
            };
            let com = Com::start();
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
                _com: com,
            })
        }

        pub fn read(&mut self, out: &mut Vec<f32>) -> Result<()> {
            // Pas d'événement = aucun programme ne joue de son : c'est normal.
            let _ = self.event.wait_for_event(20);
            pump();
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
            // Stéréo en flottants 32 bits.
            let block = 4 * CHANNELS;
            let frames = self.queue.len() / block;
            out.reserve(frames * CHANNELS);
            let mut bytes = self.queue.drain(..frames * block);
            for _ in 0..frames * CHANNELS {
                let mut b = [0u8; 4];
                for v in &mut b {
                    *v = bytes.next().unwrap_or(0);
                }
                out.push(f32::from_le_bytes(b));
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

    pub fn ancestors(_pid: u32) -> Vec<u32> {
        Vec::new()
    }

    impl Loopback {
        pub fn open(_target: Target) -> Result<Self> {
            bail!("la capture du son de l'ordinateur n'existe pour l'instant que sous Windows")
        }

        pub fn read(&mut self, _out: &mut Vec<f32>) -> Result<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn climbs_to_the_programs_that_launched_us() {
        // 10 a lancé 20, qui a lancé 30 ; 40 est un numéro resservi.
        let parent = |p| match p {
            30 => Some(20),
            20 => Some(10),
            10 => Some(40),
            _ => None,
        };
        let born = |p| if p == 40 { 99 } else { p as u64 };
        assert_eq!(climb(30, parent, born), [20, 10]);
        assert!(climb(7, parent, born).is_empty());
        // Une boucle s'arrête.
        assert_eq!(climb(1, |p| Some(3 - p), |_| 0), [2]);
    }

    /// Un pilote ou une extension peut laisser les threads prêtés par Windows
    /// dans l'autre mode de COM : le son du partage doit s'ouvrir quand même.
    #[cfg(windows)]
    #[test]
    fn opens_whatever_others_did_to_the_shared_threads() {
        use windows_sys::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        use windows_sys::Win32::System::Threading::{QueueUserWorkItem, WT_EXECUTELONGFUNCTION};

        unsafe extern "system" fn spoil(_: *mut core::ffi::c_void) -> u32 {
            // SAFETY : laissé ouvert exprès.
            unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32) };
            std::thread::sleep(Duration::from_millis(100));
            0
        }
        for _ in 0..64 {
            // SAFETY : `spoil` ne lit pas son argument.
            unsafe { QueueUserWorkItem(Some(spoil), std::ptr::null(), WT_EXECUTELONGFUNCTION) };
        }
        std::thread::sleep(Duration::from_millis(1500));
        let heard = std::thread::spawn(|| {
            let mut sound = platform::Loopback::open(Target::Desktop)?;
            sound.read(&mut Vec::new())
        });
        // Une machine sans service audio échoue autrement : ce n'est pas le sujet.
        if let Err(e) = heard.join().expect("thread de capture") {
            let e = format!("{e:#}");
            assert!(!e.contains("80010106"), "{e}");
            eprintln!("pas de son sur cette machine : {e}");
        }
    }

    #[test]
    fn our_own_window_has_no_sound() {
        assert_eq!(of_program(std::process::id()), None);
    }
}

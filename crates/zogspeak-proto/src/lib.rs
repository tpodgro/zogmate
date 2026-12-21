//! Protocole ZOGSPEAK.
//!
//! Tout passe par **une seule connexion QUIC** (un seul port UDP) :
//!
//! * **Contrôle** : un flux bidirectionnel fiable ouvert par le client.
//!   Chaque message est une trame `[longueur u32 LE][postcard]`.
//! * **Voix** : des *datagrammes* QUIC non fiables (pas de retransmission,
//!   donc pas de latence ajoutée), chiffrés par TLS 1.3 comme le reste.
//!
//! Format d'un datagramme voix :
//!
//! ```text
//! client -> serveur : [seq u16 LE][flags u8][opus...]
//! serveur -> client : [émetteur u32 LE][seq u16 LE][flags u8][opus...]
//! ```

use anyhow::{Context, Result, bail};
use bytes::{BufMut, Bytes, BytesMut};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Version du protocole. Incrémentée à chaque changement incompatible.
pub const PROTOCOL_VERSION: u32 = 1;
/// Identifiant ALPN négocié pendant la poignée de main TLS.
pub const ALPN: &[u8] = b"zogspeak/1";
/// Port par défaut (UDP).
pub const DEFAULT_PORT: u16 = 9987;

/// Fréquence d'échantillonnage de la voix (Opus natif).
pub const SAMPLE_RATE: u32 = 48_000;
/// Durée d'une trame audio en ms.
pub const FRAME_MS: u32 = 20;
/// Nombre d'échantillons par trame (mono).
pub const FRAME_SAMPLES: usize = (SAMPLE_RATE * FRAME_MS / 1000) as usize;
/// Taille max d'un paquet Opus qu'on accepte.
pub const MAX_OPUS_PACKET: usize = 1275;
/// Taille max d'une trame de contrôle (protection mémoire).
pub const MAX_CONTROL_FRAME: usize = 64 * 1024;

pub type ClientId = u32;
pub type ChannelId = u32;

/// Indicateur : dernier paquet d'une prise de parole.
pub const VOICE_FLAG_END: u8 = 0b0000_0001;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelInfo {
    pub id: ChannelId,
    pub parent: Option<ChannelId>,
    pub name: String,
    pub topic: String,
    /// Canal permanent (défini dans la config) ou temporaire (créé par un
    /// utilisateur, supprimé quand il est vide).
    pub permanent: bool,
    pub has_password: bool,
    pub max_clients: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClientInfo {
    pub id: ClientId,
    pub nickname: String,
    pub channel: ChannelId,
    pub muted: bool,
    pub deafened: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ChatTarget {
    /// Tout le serveur.
    Server,
    /// Le canal courant de l'émetteur.
    Channel,
    /// Message privé.
    Client(ClientId),
}

/// Messages envoyés par le client.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ClientMsg {
    Hello {
        protocol: u32,
        nickname: String,
        server_password: Option<String>,
        client_name: String,
    },
    JoinChannel {
        channel: ChannelId,
        password: Option<String>,
    },
    CreateChannel {
        name: String,
        parent: Option<ChannelId>,
        password: Option<String>,
    },
    SetState {
        muted: bool,
        deafened: bool,
    },
    Chat {
        target: ChatTarget,
        text: String,
    },
    Ping {
        nonce: u64,
    },
}

/// Messages envoyés par le serveur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ServerMsg {
    Welcome {
        protocol: u32,
        your_id: ClientId,
        server_name: String,
        motd: String,
        channels: Vec<ChannelInfo>,
        clients: Vec<ClientInfo>,
    },
    Rejected {
        reason: String,
    },
    ChannelCreated(ChannelInfo),
    ChannelDeleted {
        id: ChannelId,
    },
    ClientJoined(ClientInfo),
    ClientLeft {
        id: ClientId,
        reason: String,
    },
    ClientMoved {
        id: ClientId,
        channel: ChannelId,
    },
    ClientState {
        id: ClientId,
        muted: bool,
        deafened: bool,
    },
    Chat {
        from: ClientId,
        target: ChatTarget,
        text: String,
    },
    Error {
        message: String,
    },
    Pong {
        nonce: u64,
    },
}

// ---------------------------------------------------------------------------
// Trames de contrôle
// ---------------------------------------------------------------------------

/// Sérialise un message en trame `[len][postcard]`.
pub fn encode_frame<T: Serialize>(msg: &T) -> Result<Vec<u8>> {
    let body = postcard::to_stdvec(msg).context("sérialisation")?;
    if body.len() > MAX_CONTROL_FRAME {
        bail!("trame trop grande ({} octets)", body.len());
    }
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&body);
    Ok(out)
}

/// Écrit un message sur un flux QUIC.
pub async fn write_msg<T: Serialize>(send: &mut quinn::SendStream, msg: &T) -> Result<()> {
    let frame = encode_frame(msg)?;
    send.write_all(&frame).await.context("écriture du flux")?;
    Ok(())
}

/// Lit un message sur un flux QUIC. `Ok(None)` = flux fermé proprement.
pub async fn read_msg<T: for<'de> Deserialize<'de>>(
    recv: &mut quinn::RecvStream,
) -> Result<Option<T>> {
    let mut len = [0u8; 4];
    match recv.read_exact(&mut len).await {
        Ok(()) => {}
        Err(quinn::ReadExactError::FinishedEarly(0)) => return Ok(None),
        Err(e) => return Err(e).context("lecture de l'en-tête"),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_CONTROL_FRAME {
        bail!("trame trop grande ({len} octets)");
    }
    let mut buf = vec![0u8; len];
    recv.read_exact(&mut buf)
        .await
        .context("lecture du corps")?;
    Ok(Some(postcard::from_bytes(&buf).context("désérialisation")?))
}

// ---------------------------------------------------------------------------
// Datagrammes voix
// ---------------------------------------------------------------------------

/// Paquet voix tel qu'envoyé par un client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceUp<'a> {
    pub seq: u16,
    pub flags: u8,
    pub opus: &'a [u8],
}

impl<'a> VoiceUp<'a> {
    pub const HEADER: usize = 3;

    pub fn encode(&self) -> Bytes {
        let mut b = BytesMut::with_capacity(Self::HEADER + self.opus.len());
        b.put_u16_le(self.seq);
        b.put_u8(self.flags);
        b.put_slice(self.opus);
        b.freeze()
    }

    pub fn decode(data: &'a [u8]) -> Option<Self> {
        if data.len() < Self::HEADER || data.len() > Self::HEADER + MAX_OPUS_PACKET {
            return None;
        }
        Some(Self {
            seq: u16::from_le_bytes([data[0], data[1]]),
            flags: data[2],
            opus: &data[Self::HEADER..],
        })
    }

    /// Construit le paquet relayé aux autres clients, sans recopier l'Opus
    /// plus d'une fois.
    pub fn relay(sender: ClientId, upstream: &[u8]) -> Bytes {
        let mut b = BytesMut::with_capacity(4 + upstream.len());
        b.put_u32_le(sender);
        b.put_slice(upstream);
        b.freeze()
    }
}

/// Paquet voix tel que reçu par un client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDown<'a> {
    pub sender: ClientId,
    pub seq: u16,
    pub flags: u8,
    pub opus: &'a [u8],
}

impl<'a> VoiceDown<'a> {
    pub fn decode(data: &'a [u8]) -> Option<Self> {
        if data.len() < 4 {
            return None;
        }
        let sender = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let up = VoiceUp::decode(&data[4..])?;
        Some(Self {
            sender,
            seq: up.seq,
            flags: up.flags,
            opus: up.opus,
        })
    }
}

// ---------------------------------------------------------------------------
// Divers
// ---------------------------------------------------------------------------

/// Empreinte SHA-256 d'un certificat, au format `AB:CD:...`.
pub fn fingerprint(cert_der: &[u8]) -> String {
    let digest = Sha256::digest(cert_der);
    digest
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

/// Nettoie un pseudo / nom de canal : pas de caractères de contrôle, longueur bornée.
pub fn sanitize_name(s: &str, max_chars: usize) -> Option<String> {
    let cleaned: String = s
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

/// Distance signée entre deux numéros de séquence 16 bits (gère le rebouclage).
pub fn seq_diff(a: u16, b: u16) -> i32 {
    a.wrapping_sub(b) as i16 as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_roundtrip() {
        let msg = ClientMsg::Hello {
            protocol: PROTOCOL_VERSION,
            nickname: "Zog".into(),
            server_password: None,
            client_name: "test".into(),
        };
        let f = encode_frame(&msg).unwrap();
        let len = u32::from_le_bytes(f[..4].try_into().unwrap()) as usize;
        assert_eq!(len, f.len() - 4);
        let back: ClientMsg = postcard::from_bytes(&f[4..]).unwrap();
        assert_eq!(back, msg);
    }

    #[test]
    fn voice_roundtrip() {
        let opus = [1u8, 2, 3, 4, 5];
        let up = VoiceUp {
            seq: 65535,
            flags: VOICE_FLAG_END,
            opus: &opus,
        }
        .encode();
        let relayed = VoiceUp::relay(42, &up);
        let down = VoiceDown::decode(&relayed).unwrap();
        assert_eq!(down.sender, 42);
        assert_eq!(down.seq, 65535);
        assert_eq!(down.flags, VOICE_FLAG_END);
        assert_eq!(down.opus, &opus);
    }

    #[test]
    fn seq_wraps() {
        assert_eq!(seq_diff(1, 65535), 2);
        assert_eq!(seq_diff(65535, 1), -2);
        assert_eq!(seq_diff(10, 10), 0);
    }

    #[test]
    fn names() {
        assert_eq!(sanitize_name("  Zog\u{7}gy ", 32).as_deref(), Some("Zoggy"));
        assert_eq!(sanitize_name("   ", 32), None);
        assert_eq!(sanitize_name("abcdef", 3).as_deref(), Some("abc"));
    }
}

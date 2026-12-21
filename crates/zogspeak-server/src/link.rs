//! Lien vers un client : connexion QUIC (client natif) ou WebSocket (navigateur).

use bytes::{BufMut, Bytes, BytesMut};
use std::net::IpAddr;
use tokio::sync::{mpsc, watch};

/// Préfixes des messages binaires envoyés aux navigateurs.
pub const WEB_VOICE: u8 = 1;
pub const WEB_SCREEN: u8 = 2;
/// Messages binaires en attente par navigateur.
pub const WEB_QUEUE: usize = 64;

#[derive(Clone)]
pub struct WebLink {
    pub ip: IpAddr,
    /// Voix et images d'écran, déjà préfixées.
    pub bin: mpsc::Sender<Bytes>,
    /// Motif de fermeture demandé par le serveur (expulsion, lenteur...).
    pub close: watch::Sender<Option<String>>,
}

#[derive(Clone)]
pub enum Link {
    Quic(quinn::Connection),
    Web(WebLink),
}

impl Link {
    pub fn ip(&self) -> IpAddr {
        match self {
            Link::Quic(c) => c.remote_address().ip().to_canonical(),
            Link::Web(w) => w.ip,
        }
    }

    /// Envoie un paquet voix ; perdu si le client est saturé (c'est de la voix).
    pub fn send_voice(&self, packet: &Bytes) {
        match self {
            Link::Quic(c) => {
                let _ = c.send_datagram(packet.clone());
            }
            Link::Web(w) => {
                let _ = w.bin.try_send(web_frame(WEB_VOICE, &[], packet));
            }
        }
    }

    pub fn close(&self, code: u32, reason: &str) {
        match self {
            Link::Quic(c) => c.close(code.into(), reason.as_bytes()),
            Link::Web(w) => {
                let _ = w.close.send(Some(reason.to_string()));
            }
        }
    }
}

pub fn web_frame(kind: u8, head: &[u8], body: &[u8]) -> Bytes {
    let mut b = BytesMut::with_capacity(1 + head.len() + body.len());
    b.put_u8(kind);
    b.put_slice(head);
    b.put_slice(body);
    b.freeze()
}

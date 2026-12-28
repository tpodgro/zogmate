//! Lien vers un client : connexion QUIC (client natif) ou WebSocket (navigateur).

use crate::visitor::Origin;
use bytes::{BufMut, Bytes, BytesMut};
use tokio::sync::{mpsc, watch};

/// Préfixes des messages binaires envoyés aux navigateurs.
pub const WEB_VOICE: u8 = 1;
pub const WEB_SCREEN: u8 = 2;
/// Partage depuis un navigateur, suivi d'un des ordres ci-dessous.
pub const WEB_SHARE: u8 = 3;
pub const SHARE_STOP: u8 = 0;
pub const SHARE_START: u8 = 1;
/// Le même, suivi de `1` pour tout le serveur ou `0` pour le seul canal, puis du
/// numéro du canal où ce choix a été fait (protocole 40).
pub const SHARE_START_TO: u8 = 6;
/// La page sait partager et jouer le son des partages ; le serveur répond de même.
pub const SHARE_HELLO: u8 = 2;
/// Le serveur demande une image complète.
pub const SHARE_KEY: u8 = 3;
/// Le serveur dit dans quel format envoyer les images.
pub const SHARE_JPEG: u8 = 4;
pub const SHARE_H264: u8 = 5;
/// Messages binaires en attente par navigateur.
pub const WEB_QUEUE: usize = 64;

#[derive(Clone)]
pub struct WebLink {
    /// Adresse du visiteur, y compris derrière une passerelle web.
    pub origin: Origin,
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
    pub fn origin(&self) -> Origin {
        match self {
            Link::Quic(c) => Origin::direct(c.remote_address().ip()),
            Link::Web(w) => w.origin.clone(),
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

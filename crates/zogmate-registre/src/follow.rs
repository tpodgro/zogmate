//! `GET /sparks/flux` : une connexion WebSocket par application ouverte.
//!
//! L'application s'annonce avec une demande signée (`Action::Follow`), puis le
//! registre la prévient dès que son compte change : un don, une correction, un
//! objet offert, un feedback retenu... Le message ne porte aucun solde :
//! l'application redemande son état par le chemin habituel, si bien qu'une
//! réponse en retard ne peut pas remplacer un solde plus récent.

use crate::http::{Incoming, Reply, Service, TIMEOUT, refuse, write_response};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, watch};
use tokio::time::{Instant, interval, timeout};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

pub const PATH: &str = "/sparks/flux";

/// Connexions ouvertes en même temps, en tout et pour un même compte.
const MAX: usize = 4_000;
const PER_ACCOUNT: usize = 8;
/// Un signe de vie, plus souvent que les soixante secondes au bout desquelles
/// nginx coupe une connexion silencieuse.
const PING: Duration = Duration::from_secs(25);
/// Sans réponse depuis ce temps, l'application est partie.
const GONE: Duration = Duration::from_secs(80);

type Socket = WebSocketStream<TcpStream>;

/// Qui écoute, par identité.
pub(crate) struct Followers {
    lines: Mutex<HashMap<String, watch::Sender<()>>>,
    slots: Arc<Semaphore>,
}

impl Default for Followers {
    fn default() -> Self {
        Self {
            lines: Mutex::default(),
            slots: Arc::new(Semaphore::new(MAX)),
        }
    }
}

impl Followers {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, watch::Sender<()>>> {
        self.lines.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Rien si ce compte a déjà trop de connexions.
    fn join(&self, id: &str) -> Option<watch::Receiver<()>> {
        let mut lines = self.lock();
        let line = lines
            .entry(id.into())
            .or_insert_with(|| watch::Sender::new(()));
        (line.receiver_count() < PER_ACCOUNT).then(|| line.subscribe())
    }

    fn leave(&self, id: &str, line: watch::Receiver<()>) {
        let mut lines = self.lock();
        drop(line);
        if lines.get(id).is_some_and(|l| l.receiver_count() == 0) {
            lines.remove(id);
        }
    }

    /// Ces comptes viennent de changer. Plusieurs changements à la suite ne
    /// font qu'un message.
    pub(crate) fn tell(&self, ids: impl IntoIterator<Item = String>) {
        let lines = self.lock();
        for id in ids {
            if let Some(line) = lines.get(&id) {
                line.send_replace(());
            }
        }
    }

    /// Ce compte n'existe plus : ses connexions se ferment.
    pub(crate) fn close(&self, id: &str) {
        self.lock().remove(id);
    }
}

/// Tient une connexion jusqu'à ce qu'elle se ferme. `waiting` : sa place parmi les
/// demandes, rendue une fois l'application reconnue.
pub(crate) async fn run(
    service: Arc<Service>,
    mut stream: TcpStream,
    request: Incoming,
    peer: IpAddr,
    waiting: OwnedSemaphorePermit,
) {
    let from = request.visitor(peer);
    let hello = timeout(TIMEOUT, async {
        let mut ws = match accept(&request) {
            Ok(head) => {
                stream.write_all(head.as_bytes()).await.ok()?;
                let config = WebSocketConfig::default()
                    .read_buffer_size(4 * 1024)
                    .max_message_size(Some(16 * 1024))
                    .max_frame_size(Some(16 * 1024));
                WebSocketStream::from_raw_socket(stream, Role::Server, Some(config)).await
            }
            Err(reply) => {
                let _ = write_response(&mut stream, reply.into()).await;
                return None;
            }
        };
        let Some(Ok(Message::Text(text))) = ws.next().await else {
            return None;
        };
        let joined = service.follow(text.as_bytes(), from, crate::now());
        let joined = joined.and_then(|id| {
            let slots = service.followers.slots.clone();
            let full = || refuse(503, "too_many");
            let slot = slots.try_acquire_owned().map_err(|_| full())?;
            let line = service.followers.join(&id).ok_or_else(full)?;
            Ok((id, slot, line))
        });
        match joined {
            Ok(joined) => Some((ws, joined)),
            Err((_, why)) => {
                let _ = say(&mut ws, why).await;
                let _ = ws.close(None).await;
                None
            }
        }
    });
    let Ok(Some((mut ws, (id, _slot, mut line)))) = hello.await else {
        return;
    };
    drop(waiting);
    let _ = keep(&mut ws, &mut line).await;
    service.followers.leave(&id, line);
    let _ = timeout(TIMEOUT, ws.close(None)).await;
}

/// L'en-tête qui accepte la connexion, ou le refus.
fn accept(request: &Incoming) -> Result<String, Reply> {
    let upgrade = request.header("upgrade");
    let key = request
        .header("sec-websocket-key")
        .filter(|_| upgrade.is_some_and(|u| u.eq_ignore_ascii_case("websocket")))
        .ok_or_else(|| refuse(426, "websocket_only"))?;
    Ok(format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n\r\n",
        derive_accept_key(key.as_bytes())
    ))
}

async fn say(ws: &mut Socket, what: serde_json::Value) -> Option<()> {
    send(ws, Message::text(what.to_string())).await
}

async fn send(ws: &mut Socket, message: Message) -> Option<()> {
    timeout(TIMEOUT, ws.send(message)).await.ok()?.ok()
}

/// Rend la main quand l'application est partie, ou son compte effacé.
async fn keep(ws: &mut Socket, line: &mut watch::Receiver<()>) -> Option<()> {
    say(ws, json!({ "following": true })).await?;
    let mut ping = interval(PING);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            changed = line.changed() => {
                changed.ok()?;
                say(ws, json!({ "changed": true })).await?;
            }
            _ = ping.tick() => {
                if heard.elapsed() > GONE {
                    return None;
                }
                send(ws, Message::Ping(Default::default())).await?;
            }
            message = ws.next() => match message?.ok()? {
                Message::Ping(_) | Message::Pong(_) => heard = Instant::now(),
                // Rien d'autre n'est attendu.
                _ => return None,
            }
        }
    }
}

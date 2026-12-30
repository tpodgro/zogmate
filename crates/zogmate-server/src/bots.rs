//! Dialogue avec un bot : un WebSocket et du JSON, sur le port du client web.
//!
//! Le format est décrit dans `bots/README.md`. Il est à part du protocole des
//! applications, qui change souvent : un bot écrit aujourd'hui doit marcher demain.

use crate::conn::dispatch;
use crate::link::{Link, WebLink};
use crate::state::{CLIENT_QUEUE, ELSEWHERE, Server};
use crate::visitor::Origin;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use zogmate_proto::bots::COMMAND_PREFIX;
use zogmate_proto::{
    ChannelId, ChatMessage, ChatTarget, ClientId, ClientMsg, Marks, ServerMsg, find_mentions,
};

/// Version du format, donnée dans `ready`.
const API_VERSION: u32 = 1;
/// Messages dont un bot suit encore les modifications et les réactions.
const KNOWN_MESSAGES: usize = 5000;

/// Là où l'on écrit : `"global"`, `{"channel": 3}` ou `{"member": 7}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Place {
    Global,
    Channel(ChannelId),
    Member(ClientId),
}

impl From<Place> for ChatTarget {
    fn from(p: Place) -> Self {
        match p {
            Place::Global => ChatTarget::Server,
            Place::Channel(c) => ChatTarget::Channel(c),
            Place::Member(m) => ChatTarget::Client(m),
        }
    }
}

#[derive(Debug, Deserialize)]
struct Hello {
    token: String,
}

/// Ce qu'un bot peut demander.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Ask {
    Send {
        place: Place,
        text: String,
    },
    Edit {
        message: u64,
        text: String,
    },
    Delete {
        message: u64,
    },
    React {
        message: u64,
        emoji: String,
    },
    Join {
        channel: ChannelId,
        password: Option<String>,
    },
    Move {
        member: ClientId,
        channel: ChannelId,
    },
    Kick {
        member: ClientId,
        #[serde(default)]
        reason: String,
    },
    Poke {
        member: ClientId,
        #[serde(default)]
        text: String,
    },
    CreateChannel {
        name: String,
        parent: Option<ChannelId>,
        #[serde(default)]
        permanent: bool,
    },
    DeleteChannel {
        channel: ChannelId,
    },
    /// Répond à un message reçu : seul son auteur voit la réponse.
    Answer {
        message: u64,
        text: String,
    },
    /// Ses commandes : le serveur ne les montre qu'à la personne et au bot.
    Commands {
        names: Vec<String>,
    },
    /// Le texte de sa fiche, celle qui s'ouvre quand on clique sur lui.
    Profile {
        about: String,
    },
}

fn chat(place: Place, text: String) -> ClientMsg {
    ClientMsg::ChatMarked {
        target: place.into(),
        text,
        file: None,
        marks: Marks::default(),
    }
}

impl Ask {
    /// Fait ce que le bot demande.
    fn run(self, server: &Arc<Server>, ears: &Ears) -> Result<(), String> {
        let msg = match self {
            Ask::Commands { names } => return server.set_bot_commands(ears.me, &names),
            Ask::Answer { message, text } => {
                let known = ears.known.get(&message);
                let &(place, author) = known.ok_or("message inconnu de ce bot")?;
                if !matches!(place, Place::Member(_)) {
                    return server.answer(ears.me, place.into(), author, &text);
                }
                chat(place, text)
            }
            Ask::Send { place, text } => chat(place, text),
            Ask::Edit { message, text } => ClientMsg::EditMessage { id: message, text },
            Ask::Delete { message } => ClientMsg::DeleteMessage { id: message },
            Ask::React { message, emoji } => ClientMsg::React { id: message, emoji },
            Ask::Join { channel, password } => ClientMsg::JoinChannel { channel, password },
            Ask::Move { member, channel } => ClientMsg::Move {
                client: member,
                channel,
            },
            Ask::Kick { member, reason } => ClientMsg::Kick {
                client: member,
                reason,
            },
            Ask::Poke { member, text } => ClientMsg::Poke {
                client: member,
                message: text,
                voice: 0,
            },
            Ask::CreateChannel {
                name,
                parent,
                permanent,
            } => ClientMsg::CreateChannel {
                name,
                parent,
                password: None,
                permanent,
            },
            Ask::DeleteChannel { channel } => ClientMsg::DeleteChannel { channel },
            Ask::Profile { about } => ClientMsg::SetProfile {
                avatar: None,
                about,
            },
        };
        dispatch(server, ears.me, msg)
    }
}

/// Lit une demande. `ref`, au choix du bot, revient avec la réponse.
fn read_ask(text: &str) -> (Option<Value>, Result<Ask, String>) {
    let mut value: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => return (None, Err(format!("JSON invalide : {e}"))),
    };
    let reference = value.as_object_mut().and_then(|o| o.remove("ref"));
    let ask = serde_json::from_value(value).map_err(|e| format!("demande invalide : {e}"));
    (reference, ask)
}

/// Ce que le bot sait déjà, pour traduire les annonces du serveur.
struct Ears<'a> {
    server: &'a Server,
    me: ClientId,
    name: String,
    reads_all: bool,
    names: HashMap<ClientId, String>,
    /// Messages qu'il a reçus, où et de qui : lui seul en apprend la suite.
    known: HashMap<u64, (Place, ClientId)>,
    order: VecDeque<u64>,
}

impl Ears<'_> {
    fn ready(&mut self) -> Value {
        self.server.open_ears(self.me);
        let (channels, members) = self.server.roster(self.me);
        self.names = members.iter().map(|m| (m.id, m.name.clone())).collect();
        json!({
            "type": "ready",
            "api": API_VERSION,
            "server": { "name": self.server.settings().name },
            "bot": { "id": self.me, "name": self.name, "reads_all": self.reads_all },
            "channels": channels,
            "members": members,
        })
    }

    /// Ce message est-il pour lui ?
    fn concerns(&self, m: &ChatMessage) -> bool {
        self.reads_all
            || m.from == self.me
            || matches!(m.target, ChatTarget::Client(_))
            || m.text.starts_with(COMMAND_PREFIX)
            || !find_mentions(&m.text, &[self.name.as_str()]).is_empty()
    }

    fn remember(&mut self, id: u64, place: Place, author: ClientId) {
        if self.known.insert(id, (place, author)).is_none() {
            self.order.push_back(id);
        }
        if self.order.len() > KNOWN_MESSAGES
            && let Some(old) = self.order.pop_front()
        {
            self.known.remove(&old);
        }
    }

    fn chat(&mut self, m: ChatMessage) -> Option<Value> {
        if !self.concerns(&m) {
            return None;
        }
        let mine = m.from == self.me;
        let place = match m.target {
            ChatTarget::Server => Place::Global,
            ChatTarget::Channel(c) => Place::Channel(c),
            ChatTarget::Client(to) if mine => Place::Member(to),
            // Répondre là, c'est répondre à son auteur.
            ChatTarget::Client(_) => Place::Member(m.from),
        };
        self.remember(m.id, place, m.from);
        let file = m
            .file
            .map(|f| json!({ "name": f.name, "size": f.size, "mime": f.mime }));
        Some(json!({
            // À part, pour qu'un bot ne se réponde pas à lui-même.
            "type": if mine { "sent" } else { "message" },
            "id": m.id,
            "time": m.time,
            "place": place,
            "author": {
                "id": m.from,
                "identity": m.from_identity,
                "name": m.from_name,
                "bot": self.server.names_bot(&m.from_identity),
            },
            "text": m.text,
            "file": file,
        }))
    }

    fn channel(&self, kind: &str, id: ChannelId) -> Option<Value> {
        let channel = self.server.bot_channel(self.me, id)?;
        Some(json!({ "type": kind, "channel": channel }))
    }

    fn member(&mut self, kind: &str, id: ClientId) -> Option<Value> {
        let member = self.server.bot_member(self.me, id)?;
        self.names.insert(id, member.name.clone());
        if id == self.me {
            self.name = member.name.clone();
        }
        Some(json!({ "type": kind, "member": member }))
    }

    /// Une annonce du serveur, dans le format des bots. `None` : elle ne les
    /// regarde pas.
    fn hear(&mut self, msg: ServerMsg) -> Option<Value> {
        // Un canal a pu s'ouvrir à lui.
        if matches!(
            msg,
            ServerMsg::ChannelCreated(_)
                | ServerMsg::ChannelUpdated(_)
                | ServerMsg::ChannelRules(_)
                | ServerMsg::ChannelAccesses(_)
                | ServerMsg::ChannelGuards(_)
                | ServerMsg::HiddenChannels(_)
                | ServerMsg::RoleRights(_)
                | ServerMsg::EntryPowers(_)
                | ServerMsg::Permissions(_)
                | ServerMsg::ReadEnded { .. }
        ) {
            self.server.open_ears(self.me);
        }
        match msg {
            ServerMsg::Chat(m) => self.chat(m),
            ServerMsg::MessageEdited { id, text } => self
                .known
                .contains_key(&id)
                .then(|| json!({ "type": "message_edited", "id": id, "text": text })),
            ServerMsg::MessageDeleted { id } => self
                .known
                .contains_key(&id)
                .then(|| json!({ "type": "message_deleted", "id": id })),
            ServerMsg::Reactions { id, reactions } => self.known.contains_key(&id).then(|| {
                let list = reactions.iter();
                let list: Vec<Value> = list
                    .map(|r| json!({ "emoji": r.emoji, "names": r.names }))
                    .collect();
                json!({ "type": "reactions", "id": id, "reactions": list })
            }),
            ServerMsg::ClientJoined(c) => self.member("member_joined", c.id),
            ServerMsg::ClientMoved { id, .. } => self.member("member_moved", id),
            ServerMsg::ClientState { id, .. } => self.member("member_updated", id),
            ServerMsg::ClientUpdated(c) => self.member("member_updated", c.id),
            ServerMsg::ClientLeft { id, reason } => {
                let name = self.names.remove(&id)?;
                Some(json!({ "type": "member_left", "id": id, "name": name, "reason": reason }))
            }
            ServerMsg::ChannelCreated(c) => self.channel("channel_created", c.id),
            ServerMsg::ChannelUpdated(c) => self.channel("channel_updated", c.id),
            ServerMsg::ChannelDeleted { id } => {
                Some(json!({ "type": "channel_deleted", "id": id }))
            }
            ServerMsg::Poke { from, message, .. } => Some(json!({
                "type": "poke",
                "id": from,
                "name": self.names.get(&from),
                "text": message,
            })),
            ServerMsg::Error { message } => Some(json!({ "type": "error", "message": message })),
            _ => None,
        }
    }
}

type Socket<S> = WebSocketStream<S>;

async fn send<S: AsyncRead + AsyncWrite + Unpin>(
    ws: &mut Socket<S>,
    value: &Value,
) -> Result<(), String> {
    let msg = Message::text(value.to_string());
    transmit(ws, msg).await
}

/// Envoi borné dans le temps : un bot qui ne lit plus est déconnecté.
async fn transmit<S: AsyncRead + AsyncWrite + Unpin>(
    ws: &mut Socket<S>,
    msg: Message,
) -> Result<(), String> {
    match tokio::time::timeout(Duration::from_secs(20), ws.send(msg)).await {
        Ok(r) => r.map_err(|e| e.to_string()),
        Err(_) => Err("bot trop lent".into()),
    }
}

/// Dit pourquoi la connexion se ferme, et si revenir a un sens. Expulsé, un bot
/// ne revient pas plus de lui-même qu'une personne ; remplacé par une autre
/// connexion, il la chasserait à son tour, sans fin.
async fn say_goodbye<S: AsyncRead + AsyncWrite + Unpin>(
    ws: &mut Socket<S>,
    closed: &watch::Receiver<Option<String>>,
) -> &'static str {
    let reason = closed.borrow().clone().unwrap_or_default();
    let retry = reason != ELSEWHERE && !reason.starts_with("expulsé par ");
    let event = json!({ "type": "closed", "reason": reason, "retry": retry });
    let _ = send(ws, &event).await;
    "déconnexion"
}

/// Ferme en laissant au bot le temps de lire le motif. Coupée aussitôt, avec un
/// message du bot encore en route, la connexion serait annulée sous Windows, et
/// le motif perdu avec elle.
async fn hang_up<S: AsyncRead + AsyncWrite + Unpin>(ws: &mut Socket<S>) {
    let _ = tokio::time::timeout(Duration::from_secs(2), async {
        let _ = ws.close(None).await;
        while let Some(Ok(_)) = ws.next().await {}
    })
    .await;
}

/// Une connexion de bot, du jeton à la déconnexion.
pub async fn session<S: AsyncRead + AsyncWrite + Unpin>(
    server: Arc<Server>,
    mut ws: Socket<S>,
    origin: Origin,
) -> Result<(), String> {
    let first = tokio::time::timeout(Duration::from_secs(15), ws.next())
        .await
        .map_err(|_| "délai de connexion dépassé")?;
    let Some(Ok(Message::Text(text))) = first else {
        return Err("premier message inattendu".into());
    };
    let ip = origin.ip;
    let (tx, mut rx) = mpsc::channel::<ServerMsg>(CLIENT_QUEUE);
    // Ni voix ni écran : ce qui part de ce côté est jeté.
    let (bin, _) = mpsc::channel(1);
    let (close, mut closed) = watch::channel::<Option<String>>(None);
    let link = Link::Web(WebLink { origin, bin, close });
    let entered = match serde_json::from_str::<Hello>(&text) {
        Ok(hello) => server.enter_bot(hello.token.trim(), link, tx),
        Err(_) => Err("le premier message doit donner le jeton : {\"token\": \"…\"}".into()),
    };
    let bot = match entered {
        Ok(b) => b,
        Err(reason) => {
            tokio::time::sleep(Duration::from_millis(800)).await;
            // Réessayer n'y changerait rien.
            let refused = json!({ "type": "closed", "reason": reason, "retry": false });
            let _ = send(&mut ws, &refused).await;
            hang_up(&mut ws).await;
            return Ok(());
        }
    };
    let id = bot.id;
    tracing::info!(%ip, id, nick = %bot.name, client = "bot", "connexion");
    let mut ears = Ears {
        server: &server,
        me: id,
        name: bot.name,
        reads_all: bot.reads_all,
        names: HashMap::new(),
        known: HashMap::new(),
        order: VecDeque::new(),
    };
    let result: Result<&str, String> = async {
        let ready = ears.ready();
        send(&mut ws, &ready).await?;
        let mut idle = tokio::time::interval(Duration::from_secs(20));
        let mut last_seen = tokio::time::Instant::now();
        loop {
            tokio::select! {
                msg = rx.recv() => {
                    // Retiré du serveur : le motif a pu être donné juste avant.
                    let Some(msg) = msg else {
                        return Ok(say_goodbye(&mut ws, &closed).await);
                    };
                    if let Some(event) = ears.hear(msg) {
                        send(&mut ws, &event).await?;
                    }
                }
                _ = closed.changed() => return Ok(say_goodbye(&mut ws, &closed).await),
                _ = idle.tick() => {
                    if last_seen.elapsed() > Duration::from_secs(90) {
                        return Ok("connexion perdue");
                    }
                    transmit(&mut ws, Message::Ping(Default::default())).await?;
                }
                incoming = ws.next() => {
                    last_seen = tokio::time::Instant::now();
                    match incoming {
                        Some(Ok(Message::Text(text))) => {
                            let (reference, ask) = read_ask(&text);
                            let done = ask.and_then(|a| a.run(&server, &ears));
                            let answer = match done {
                                Ok(()) if reference.is_none() => continue,
                                Ok(()) => json!({ "type": "ok", "ref": reference }),
                                Err(message) => {
                                    json!({ "type": "error", "ref": reference, "message": message })
                                }
                            };
                            send(&mut ws, &answer).await?;
                        }
                        Some(Ok(Message::Close(_))) | None => return Ok("déconnexion"),
                        Some(Ok(_)) => {}
                        Some(Err(_)) => return Ok("connexion perdue"),
                    }
                }
            }
        }
    }
    .await;
    let reason = result.unwrap_or_else(|e| {
        tracing::debug!(id, "bot : {e}");
        "connexion perdue"
    });
    tracing::info!(%ip, id, "{reason}");
    server.unregister(id, reason);
    hang_up(&mut ws).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_are_read_with_their_reference() {
        let (r, ask) = read_ask(r#"{"type":"send","place":{"channel":3},"text":"a","ref":7}"#);
        assert_eq!(r, Some(json!(7)));
        assert!(matches!(
            ask.unwrap(),
            Ask::Send { place: Place::Channel(3), text } if text == "a"
        ));
        let (_, ask) = read_ask(r#"{"type":"send","place":"global","text":"a"}"#);
        assert!(matches!(
            ask,
            Ok(Ask::Send {
                place: Place::Global,
                ..
            })
        ));
        // La référence revient aussi quand la demande est mauvaise.
        let (r, ask) = read_ask(r#"{"type":"ban","ref":"x"}"#);
        assert_eq!(r, Some(json!("x")));
        assert!(ask.is_err());
        assert!(read_ask("pas du JSON").1.is_err());
    }
}

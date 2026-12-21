//! État partagé du serveur : canaux, clients, relais voix.

use crate::config::Config;
use anyhow::{Result, bail};
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;
use tokio::sync::mpsc;
use zogspeak_proto::{
    ChannelId, ChannelInfo, ChatTarget, ClientId, ClientInfo, ServerMsg, VoiceUp, sanitize_name,
};

/// File d'envoi bornée par client : un client trop lent est déconnecté au
/// lieu de faire grossir la mémoire du serveur.
pub const CLIENT_QUEUE: usize = 256;
pub const MAX_NICK: usize = 32;
pub const MAX_CHANNEL_NAME: usize = 40;
pub const MAX_CHAT: usize = 1024;

pub struct Client {
    pub info: ClientInfo,
    pub conn: quinn::Connection,
    pub tx: mpsc::Sender<ServerMsg>,
}

pub struct Channel {
    pub info: ChannelInfo,
    pub password: Option<String>,
}

#[derive(Default)]
struct Inner {
    clients: HashMap<ClientId, Client>,
    channels: BTreeMap<ChannelId, Channel>,
    next_client: ClientId,
    next_channel: ChannelId,
    default_channel: ChannelId,
}

pub struct Server {
    pub name: String,
    pub motd: String,
    pub password: Option<String>,
    pub max_clients: u32,
    inner: Mutex<Inner>,
}

impl Server {
    pub fn new(cfg: &Config) -> Result<Self> {
        let mut inner = Inner {
            next_client: 1,
            next_channel: 1,
            ..Default::default()
        };
        let mut by_name: HashMap<String, ChannelId> = HashMap::new();
        for ch in &cfg.channels {
            let parent = match &ch.parent {
                Some(p) => match by_name.get(p) {
                    Some(id) => Some(*id),
                    None => bail!(
                        "canal « {} » : parent « {p} » inconnu (déclarez-le avant)",
                        ch.name
                    ),
                },
                None => None,
            };
            let Some(name) = sanitize_name(&ch.name, MAX_CHANNEL_NAME) else {
                bail!("nom de canal vide");
            };
            let id = inner.next_channel;
            inner.next_channel += 1;
            by_name.insert(ch.name.clone(), id);
            inner.channels.insert(
                id,
                Channel {
                    info: ChannelInfo {
                        id,
                        parent,
                        name,
                        topic: ch.topic.clone(),
                        permanent: true,
                        has_password: ch.password.is_some(),
                        max_clients: ch.max_clients,
                    },
                    password: ch.password.clone(),
                },
            );
        }
        inner.default_channel = *inner.channels.keys().next().expect("au moins un canal");
        Ok(Self {
            name: cfg.name.clone(),
            motd: cfg.motd.clone(),
            password: cfg.password.clone(),
            max_clients: cfg.max_clients,
            inner: Mutex::new(inner),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        // Un panic dans une section critique ne doit pas bloquer tout le serveur.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Enregistre un nouveau client et renvoie le message de bienvenue.
    pub fn register(
        &self,
        nickname: &str,
        conn: quinn::Connection,
        tx: mpsc::Sender<ServerMsg>,
    ) -> Result<(ClientId, ServerMsg), String> {
        let mut st = self.lock();
        if st.clients.len() as u32 >= self.max_clients {
            return Err("serveur plein".into());
        }
        let Some(base) = sanitize_name(nickname, MAX_NICK) else {
            return Err("pseudo invalide".into());
        };
        // Pseudo unique : on ajoute un suffixe si besoin.
        let mut nick = base.clone();
        let mut n = 1;
        while st
            .clients
            .values()
            .any(|c| c.info.nickname.eq_ignore_ascii_case(&nick))
        {
            nick = format!("{base}{n}");
            n += 1;
        }
        let id = st.next_client;
        st.next_client = st.next_client.wrapping_add(1).max(1);
        let info = ClientInfo {
            id,
            nickname: nick,
            channel: st.default_channel,
            muted: false,
            deafened: false,
        };
        let joined = ServerMsg::ClientJoined(info.clone());
        Self::broadcast_locked(&st, &joined, None);
        st.clients.insert(id, Client { info, conn, tx });

        let welcome = ServerMsg::Welcome {
            protocol: zogspeak_proto::PROTOCOL_VERSION,
            your_id: id,
            server_name: self.name.clone(),
            motd: self.motd.clone(),
            channels: st.channels.values().map(|c| c.info.clone()).collect(),
            clients: st.clients.values().map(|c| c.info.clone()).collect(),
        };
        Ok((id, welcome))
    }

    pub fn unregister(&self, id: ClientId, reason: &str) {
        let mut st = self.lock();
        let Some(client) = st.clients.remove(&id) else {
            return;
        };
        Self::broadcast_locked(
            &st,
            &ServerMsg::ClientLeft {
                id,
                reason: reason.to_string(),
            },
            None,
        );
        Self::cleanup_channel_locked(&mut st, client.info.channel);
    }

    pub fn nickname(&self, id: ClientId) -> String {
        self.lock()
            .clients
            .get(&id)
            .map(|c| c.info.nickname.clone())
            .unwrap_or_default()
    }

    pub fn join_channel(
        &self,
        id: ClientId,
        channel: ChannelId,
        password: Option<&str>,
    ) -> Result<(), String> {
        let mut st = self.lock();
        let Some(ch) = st.channels.get(&channel) else {
            return Err("canal inconnu".into());
        };
        if let Some(pw) = &ch.password
            && password != Some(pw.as_str())
        {
            return Err("mot de passe du canal incorrect".into());
        }
        if let Some(max) = ch.info.max_clients {
            let n = st
                .clients
                .values()
                .filter(|c| c.info.channel == channel)
                .count() as u32;
            if n >= max {
                return Err("canal plein".into());
            }
        }
        let Some(client) = st.clients.get_mut(&id) else {
            return Err("client inconnu".into());
        };
        let old = client.info.channel;
        if old == channel {
            return Ok(());
        }
        client.info.channel = channel;
        Self::broadcast_locked(&st, &ServerMsg::ClientMoved { id, channel }, None);
        Self::cleanup_channel_locked(&mut st, old);
        Ok(())
    }

    pub fn create_channel(
        &self,
        id: ClientId,
        name: &str,
        parent: Option<ChannelId>,
        password: Option<String>,
    ) -> Result<(), String> {
        let Some(name) = sanitize_name(name, MAX_CHANNEL_NAME) else {
            return Err("nom de canal invalide".into());
        };
        let new_id = {
            let mut st = self.lock();
            if st.channels.len() >= 512 {
                return Err("trop de canaux".into());
            }
            if let Some(p) = parent
                && !st.channels.contains_key(&p)
            {
                return Err("canal parent inconnu".into());
            }
            if st
                .channels
                .values()
                .any(|c| c.info.parent == parent && c.info.name.eq_ignore_ascii_case(&name))
            {
                return Err("un canal porte déjà ce nom".into());
            }
            let new_id = st.next_channel;
            st.next_channel += 1;
            let info = ChannelInfo {
                id: new_id,
                parent,
                name,
                topic: String::new(),
                permanent: false,
                has_password: password.is_some(),
                max_clients: None,
            };
            Self::broadcast_locked(&st, &ServerMsg::ChannelCreated(info.clone()), None);
            st.channels.insert(
                new_id,
                Channel {
                    info,
                    password: password.clone(),
                },
            );
            new_id
        };
        // Le créateur rejoint directement son canal.
        self.join_channel(id, new_id, password.as_deref())
    }

    pub fn set_state(&self, id: ClientId, muted: bool, deafened: bool) {
        let mut st = self.lock();
        let Some(c) = st.clients.get_mut(&id) else {
            return;
        };
        // Sourdine implique micro coupé, comme sur TeamSpeak.
        let muted = muted || deafened;
        if c.info.muted == muted && c.info.deafened == deafened {
            return;
        }
        c.info.muted = muted;
        c.info.deafened = deafened;
        Self::broadcast_locked(
            &st,
            &ServerMsg::ClientState {
                id,
                muted,
                deafened,
            },
            None,
        );
    }

    pub fn chat(&self, from: ClientId, target: ChatTarget, text: &str) -> Result<(), String> {
        let text: String = text.chars().take(MAX_CHAT).collect();
        if text.trim().is_empty() {
            return Ok(());
        }
        let st = self.lock();
        let Some(sender) = st.clients.get(&from) else {
            return Ok(());
        };
        let msg = ServerMsg::Chat {
            from,
            target: target.clone(),
            text,
        };
        match target {
            ChatTarget::Server => Self::broadcast_locked(&st, &msg, None),
            ChatTarget::Channel => {
                let ch = sender.info.channel;
                for c in st.clients.values().filter(|c| c.info.channel == ch) {
                    Self::send_to(c, &msg);
                }
            }
            ChatTarget::Client(to) => {
                let Some(dest) = st.clients.get(&to) else {
                    return Err("destinataire inconnu".into());
                };
                Self::send_to(dest, &msg);
                if to != from {
                    Self::send_to(sender, &msg);
                }
            }
        }
        Ok(())
    }

    /// Relaie un paquet voix vers les autres membres du canal.
    /// Appelé pour chaque datagramme : doit rester très rapide.
    pub fn relay_voice(&self, from: ClientId, datagram: &[u8]) {
        if VoiceUp::decode(datagram).is_none() {
            return;
        }
        let st = self.lock();
        let Some(sender) = st.clients.get(&from) else {
            return;
        };
        if sender.info.muted {
            return;
        }
        let ch = sender.info.channel;
        let packet = VoiceUp::relay(from, datagram);
        for c in st.clients.values() {
            if c.info.id != from && c.info.channel == ch && !c.info.deafened {
                // Échec = client saturé ou parti : on jette le paquet, c'est de la voix.
                let _ = c.conn.send_datagram(packet.clone());
            }
        }
    }

    fn send_to(c: &Client, msg: &ServerMsg) {
        if c.tx.try_send(msg.clone()).is_err() {
            tracing::warn!(client = c.info.id, "file d'envoi pleine, déconnexion");
            c.conn.close(1u32.into(), b"trop lent");
        }
    }

    fn broadcast_locked(st: &Inner, msg: &ServerMsg, except: Option<ClientId>) {
        for c in st.clients.values() {
            if Some(c.info.id) != except {
                Self::send_to(c, msg);
            }
        }
    }

    /// Supprime un canal temporaire devenu vide (et sans sous-canaux).
    fn cleanup_channel_locked(st: &mut Inner, channel: ChannelId) {
        let mut current = Some(channel);
        while let Some(id) = current {
            let Some(ch) = st.channels.get(&id) else {
                return;
            };
            if ch.info.permanent
                || st.clients.values().any(|c| c.info.channel == id)
                || st.channels.values().any(|c| c.info.parent == Some(id))
            {
                return;
            }
            let parent = ch.info.parent;
            st.channels.remove(&id);
            Self::broadcast_locked(st, &ServerMsg::ChannelDeleted { id }, None);
            current = parent;
        }
    }

    /// Envoie un message à un seul client.
    pub fn reply(&self, id: ClientId, msg: ServerMsg) {
        let st = self.lock();
        if let Some(c) = st.clients.get(&id) {
            Self::send_to(c, &msg);
        }
    }

    pub fn client_count(&self) -> usize {
        self.lock().clients.len()
    }
}

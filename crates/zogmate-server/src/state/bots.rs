//! Bots : des clients comme les autres, qui entrent avec un jeton au lieu d'un
//! certificat. Leur rôle, les canaux privés et l'anti-flood s'appliquent donc à
//! eux sans rien de particulier. Le dialogue avec le programme est dans
//! `crate::bots`.
use super::*;
use sha2::{Digest, Sha256};
use store::SavedBot;
use zogmate_proto::bots::{BotInfo, COMMAND_PREFIX, MAX_BOTS};

const ADMIN_ONLY: &str = "seul un administrateur peut gérer les bots";
/// Une autre connexion a pris la place de celle-ci.
pub const ELSEWHERE: &str = "ce bot s'est connecté ailleurs";
/// Personne ne l'expulse, pas même un administrateur : lui seul peut le supprimer.
pub(super) const KEPT: &str =
    "un bot ne s'expulse pas : un administrateur peut le supprimer dans les réglages du serveur";
const NO_BOT: &str = "ce bot n'existe plus";

/// Commandes au plus qu'un bot peut déclarer.
const MAX_COMMANDS: usize = 100;

/// Le nom d'une commande : « ! De 20 » donne « de ».
fn command_of(text: &str) -> Option<String> {
    let text = text.strip_prefix(COMMAND_PREFIX).unwrap_or(text);
    let name = text.split_whitespace().next()?;
    Some(name.to_lowercase())
}

fn hash(token: &str) -> String {
    let digest = Sha256::digest(format!("zogmate-bot:{token}"));
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Un nouveau jeton, et l'empreinte à garder.
fn new_token() -> (String, String) {
    let token = format!("zogbot_{}", store::random_hex(24));
    let hash = hash(&token);
    (token, hash)
}

/// Un bot qui vient d'entrer.
pub struct Entered {
    pub id: ClientId,
    pub name: String,
    pub reads_all: bool,
}

/// Un canal, tel qu'un bot le voit.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BotChannel {
    pub id: ChannelId,
    pub parent: Option<ChannelId>,
    pub name: String,
    pub topic: String,
    pub position: u32,
    pub text_only: bool,
    /// Le bot ne peut pas y entrer.
    pub locked: bool,
    pub max_members: Option<u32>,
}

/// Une personne connectée, telle qu'un bot la voit.
#[derive(Debug, Clone, serde::Serialize)]
pub struct BotMember {
    pub id: ClientId,
    /// La même d'une connexion à l'autre, contrairement à `id`.
    pub identity: String,
    pub name: String,
    pub channel: ChannelId,
    pub muted: bool,
    pub deafened: bool,
    pub sharing: bool,
    pub bot: bool,
}

impl Server {
    pub(super) fn bot_identities_msg(st: &Inner) -> ServerMsg {
        ServerMsg::BotIdentities(st.store.bots().iter().map(|b| b.identity.clone()).collect())
    }

    pub(super) fn send_bots(st: &Inner, to: ClientId) {
        let Some(c) = st.clients.get(&to).filter(|c| c.info.role == Role::Admin) else {
            return;
        };
        let info = |b: &SavedBot| BotInfo {
            identity: b.identity.clone(),
            name: b.name.clone(),
            role: st.store.key_of(&b.identity),
            reads_all: b.reads_all,
            online: st.clients.values().any(|c| c.info.identity == b.identity),
        };
        Self::send_to(
            c,
            &ServerMsg::Bots(st.store.bots().iter().map(info).collect()),
        );
    }

    fn check_admin(st: &Inner, actor: ClientId) -> Res {
        match st.clients.get(&actor) {
            // Un bot administrateur n'en crée pas d'autres : retirer son jeton
            // doit suffire à l'arrêter.
            Some(a) if a.info.role == Role::Admin && !a.bot => Ok(()),
            _ => Err(ADMIN_ONLY.into()),
        }
    }

    /// Ferme les connexions de ce bot. Il peut revenir si son jeton vaut encore.
    fn drop_bot_locked(st: &mut Inner, identity: &str, reason: &str) {
        for c in st.clients.values_mut() {
            if c.info.identity == identity {
                c.leave_reason = Some("déconnexion".into());
                c.link.close(4, reason);
            }
        }
    }

    pub fn list_bots(&self, actor: ClientId) -> Res {
        let st = self.lock();
        Self::check_admin(&st, actor)?;
        Self::send_bots(&st, actor);
        Ok(())
    }

    /// Crée un bot, ou modifie celui qui a cette identité.
    pub fn save_bot(
        &self,
        actor: ClientId,
        identity: Option<&str>,
        name: &str,
        reads_all: bool,
    ) -> Res {
        let name = sanitize_name(name, MAX_NICK).ok_or("nom de bot invalide")?;
        let mut st = self.lock();
        Self::check_admin(&st, actor)?;
        let twin = |b: &SavedBot| {
            Some(b.identity.as_str()) != identity && b.name.to_lowercase() == name.to_lowercase()
        };
        if st.store.bots().iter().any(twin) {
            return Err("un bot porte déjà ce nom".into());
        }
        if let Some(identity) = identity {
            let old = st.store.bot(identity).cloned().ok_or(NO_BOT)?;
            let new = SavedBot {
                name,
                reads_all,
                ..old
            };
            st.store.save_bot(new);
            // Il revient aussitôt, avec ses nouveaux réglages.
            Self::drop_bot_locked(&mut st, identity, "réglages du bot modifiés");
        } else {
            if st.store.bots().len() >= MAX_BOTS {
                return Err(format!("pas plus de {MAX_BOTS} bots par serveur"));
            }
            let (token, token_hash) = new_token();
            let identity = store::random_hex(32);
            st.store.save_bot(SavedBot {
                identity: identity.clone(),
                name,
                token_hash,
                reads_all,
            });
            Self::broadcast_since(&st, V36, &Self::bot_identities_msg(&st));
            if let Some(a) = st.clients.get(&actor) {
                Self::send_to(a, &ServerMsg::BotToken { identity, token });
            }
        }
        Self::send_bots(&st, actor);
        Ok(())
    }

    pub fn renew_bot(&self, actor: ClientId, identity: &str) -> Res {
        let mut st = self.lock();
        Self::check_admin(&st, actor)?;
        let old = st.store.bot(identity).cloned().ok_or(NO_BOT)?;
        let (token, token_hash) = new_token();
        st.store.save_bot(SavedBot { token_hash, ..old });
        Self::drop_bot_locked(&mut st, identity, "le jeton de ce bot a changé");
        if let Some(a) = st.clients.get(&actor) {
            let identity = identity.to_string();
            Self::send_to(a, &ServerMsg::BotToken { identity, token });
        }
        Self::send_bots(&st, actor);
        Ok(())
    }

    pub fn remove_bot(&self, actor: ClientId, identity: &str) -> Res {
        let mut st = self.lock();
        Self::check_admin(&st, actor)?;
        st.store.bot(identity).ok_or(NO_BOT)?;
        st.store.remove_bot(identity);
        Self::drop_bot_locked(&mut st, identity, "ce bot a été supprimé");
        Self::broadcast_since(&st, V36, &Self::bot_identities_msg(&st));
        Self::send_bots(&st, actor);
        Ok(())
    }

    /// Fait entrer le bot qui a ce jeton. S'il était déjà là, par exemple après
    /// une coupure qu'on n'a pas encore vue, cette connexion remplace l'autre.
    pub fn enter_bot(
        &self,
        token: &str,
        link: Link,
        tx: mpsc::Sender<ServerMsg>,
    ) -> Result<Entered, String> {
        let hash = hash(token);
        let (bot, before) = {
            let st = self.lock();
            let mut bots = st.store.bots().iter();
            let bot = bots.find(|b| ct_eq(&b.token_hash, &hash)).cloned();
            let bot = bot.ok_or("jeton de bot inconnu")?;
            let same = st.clients.values();
            let same = same.filter(|c| c.info.identity == bot.identity);
            let before: Vec<ClientId> = same.map(|c| c.info.id).collect();
            for c in before.iter().filter_map(|id| st.clients.get(id)) {
                c.link.close(5, ELSEWHERE);
            }
            (bot, before)
        };
        for id in before {
            self.unregister(id, "déconnexion");
        }
        let protocol = zogmate_proto::PROTOCOL_VERSION;
        let (id, _) = self.register(&bot.name, bot.identity.clone(), link, tx, protocol)?;
        // Supprimé pendant qu'il entrait : il ne serait qu'un visiteur.
        if !self.is_bot(id) {
            self.unregister(id, "déconnexion");
            return Err("ce bot a été supprimé".into());
        }
        Ok(Entered {
            id,
            name: self.nickname(id),
            reads_all: bot.reads_all,
        })
    }

    pub fn is_bot(&self, id: ClientId) -> bool {
        self.lock().clients.get(&id).is_some_and(|c| c.bot)
    }

    /// Les commandes d'un bot. Remplace celles qu'il avait données.
    pub fn set_bot_commands(&self, id: ClientId, names: &[String]) -> Res {
        if names.len() > MAX_COMMANDS {
            return Err(format!("{MAX_COMMANDS} commandes au plus"));
        }
        if let Some(c) = self.lock().clients.get_mut(&id).filter(|c| c.bot) {
            c.commands = names.iter().filter_map(|n| command_of(n)).collect();
        }
        Ok(())
    }

    /// La réponse d'un bot à un message, que seul l'auteur de ce message voit.
    pub fn answer(&self, bot: ClientId, target: ChatTarget, to: ClientId, text: &str) -> Res {
        self.post(bot, target, text, None, Marks::default(), None, Some(to))
    }

    /// Les bots dont ce texte est une commande.
    pub(super) fn asked_bots(st: &Inner, sender: &Client, text: &str) -> Vec<ClientId> {
        if sender.bot || !text.starts_with(COMMAND_PREFIX) {
            return Vec::new();
        }
        let Some(name) = command_of(text) else {
            return Vec::new();
        };
        let bots = st.clients.values();
        bots.filter(|c| c.bot && c.commands.contains(&name))
            .map(|c| c.info.id)
            .collect()
    }

    /// Montre un message à son auteur et à `to`, et à personne d'autre. Il n'est
    /// pas gardé dans l'historique du canal.
    pub(super) fn send_aside_locked(st: &mut Inner, to: &[ClientId], msg: &ChatMessage) {
        for id in to {
            if let ChatTarget::Channel(ch) = msg.target
                && let Some(c) = st.clients.get_mut(id).filter(|c| c.bot)
            {
                c.called_in.insert(ch);
            }
        }
        for c in to.iter().chain([&msg.from]) {
            if let Some(c) = st.clients.get(c) {
                Self::send_chat(st, c, msg);
            }
        }
    }

    /// Un message de ce canal s'adresse peut-être à des bots, qui n'y sont pas
    /// toujours. Ils ne reçoivent que lui, et peuvent dès lors y répondre.
    pub(super) fn call_bots_locked(st: &mut Inner, channel: ChannelId, msg: &ChatMessage) {
        let command = msg.text.starts_with(COMMAND_PREFIX);
        let called = |c: &Client| {
            let name = c.info.nickname.as_str();
            c.bot
                && c.info.id != msg.from
                && (command || !zogmate_proto::find_mentions(&msg.text, &[name]).is_empty())
        };
        let called: Vec<ClientId> = st
            .clients
            .values()
            .filter(|c| called(c))
            .map(|c| c.info.id)
            .collect();
        for id in called {
            if let Some(c) = st.clients.get_mut(&id) {
                c.called_in.insert(channel);
            }
            if let Some(c) = st.clients.get(&id).filter(|c| !c.sees(channel)) {
                Self::send_chat(st, c, msg);
            }
        }
    }

    /// Ouvre à un bot le tchat de tous les canaux où il peut entrer sans mot de
    /// passe. Ceux qu'il perd se ferment d'eux-mêmes, comme pour tout le monde.
    pub fn open_ears(&self, id: ClientId) {
        let mut st = self.lock();
        let Some(me) = st.clients.get(&id) else {
            return;
        };
        let open: Vec<ChannelId> = st
            .channels
            .values()
            .filter(|ch| st.opens(me, ch.info.id) && ch.trusts(me))
            .map(|ch| ch.info.id)
            .collect();
        if let Some(me) = st.clients.get_mut(&id) {
            me.reading.extend(open);
        }
    }

    fn channel_seen(st: &Inner, me: &Client, ch: &Channel) -> BotChannel {
        BotChannel {
            id: ch.info.id,
            // Un parent qu'il ne voit pas cache aussi ses sous-canaux.
            parent: ch.info.parent,
            name: ch.info.name.clone(),
            topic: ch.info.topic.clone(),
            position: ch.info.position,
            text_only: ch.text_only,
            locked: !(st.opens(me, ch.info.id) && ch.trusts(me)),
            max_members: ch.info.max_clients,
        }
    }

    fn member_seen(c: &Client) -> BotMember {
        BotMember {
            id: c.info.id,
            identity: c.info.identity.clone(),
            name: c.info.nickname.clone(),
            channel: c.info.channel,
            muted: c.info.muted,
            deafened: c.info.deafened,
            sharing: c.info.sharing,
            bot: c.bot,
        }
    }

    /// Les canaux et les personnes que voit ce bot, lui compris.
    pub fn roster(&self, id: ClientId) -> (Vec<BotChannel>, Vec<BotMember>) {
        let st = self.lock();
        let Some(me) = st.clients.get(&id) else {
            return Default::default();
        };
        let channels = st.channels.values().filter(|c| st.shows(me, c.info.id));
        let members = st.clients.values().filter(|c| st.meets(me, c));
        (
            channels.map(|c| Self::channel_seen(&st, me, c)).collect(),
            members.map(Self::member_seen).collect(),
        )
    }

    pub fn bot_channel(&self, id: ClientId, channel: ChannelId) -> Option<BotChannel> {
        let st = self.lock();
        let me = st.clients.get(&id)?;
        let ch = st.channels.get(&channel)?;
        (st.shows(me, channel)).then(|| Self::channel_seen(&st, me, ch))
    }

    pub fn bot_member(&self, id: ClientId, member: ClientId) -> Option<BotMember> {
        let st = self.lock();
        let (me, other) = (st.clients.get(&id)?, st.clients.get(&member)?);
        st.meets(me, other).then(|| Self::member_seen(other))
    }

    /// Cette identité est-elle celle d'un bot ?
    pub fn names_bot(&self, identity: &str) -> bool {
        self.lock().store.bot(identity).is_some()
    }
}

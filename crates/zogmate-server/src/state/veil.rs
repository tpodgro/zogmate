//! Canaux privés (protocole 31).
//!
//! Un canal privé n'existe que pour ceux qui peuvent y entrer. Pour les autres,
//! ni lui, ni ses sous-canaux, ni les personnes qui s'y trouvent n'apparaissent :
//! elles semblent s'être déconnectées. Tout se décide ici, sur le serveur. Une
//! version plus ancienne de l'application, ou modifiée, n'en reçoit rien non plus.
//!
//! Chaque client porte un [`Veil`] : ce qui lui est caché en ce moment. Avant
//! chaque annonce, on le compare à ce qui devrait l'être, et on lui envoie les
//! arrivées ou les départs qui manquent ; puis l'annonce passe, sans ce qu'il ne
//! doit pas voir.
use super::*;
use std::borrow::Cow;

/// Ce qui est caché à quelqu'un.
#[derive(Debug, Default)]
pub(super) struct Veil {
    channels: HashSet<ChannelId>,
    clients: HashSet<ClientId>,
}

const APART: &str = "cette personne ne te voit pas tant que tu es dans un canal privé où elle ne peut pas entrer : elle ne pourrait pas te répondre";

impl Veil {
    fn is_empty(&self) -> bool {
        self.channels.is_empty() && self.clients.is_empty()
    }

    /// Ce qu'on peut dire de `msg` à cette personne : tout, une partie ou rien.
    fn sift<'a>(&self, st: &Inner, msg: &'a ServerMsg) -> Option<Cow<'a, ServerMsg>> {
        if self.is_empty() {
            return Some(Cow::Borrowed(msg));
        }
        let ch = |id: &ChannelId| !self.channels.contains(id);
        let who = |id: &ClientId| !self.clients.contains(id);
        let shown = match msg {
            ServerMsg::ChannelCreated(c) | ServerMsg::ChannelUpdated(c) => ch(&c.id),
            ServerMsg::ChannelDeleted { id } => ch(id),
            ServerMsg::ChannelAbout { channel, .. } => ch(channel),
            ServerMsg::ClientJoined(c) | ServerMsg::ClientUpdated(c) => who(&c.id),
            ServerMsg::ClientLeft { id, .. }
            | ServerMsg::ClientMoved { id, .. }
            | ServerMsg::ClientState { id, .. } => who(id),
            // Qui est caché, ou écoute un canal caché.
            ServerMsg::Listening { client, channel } => {
                who(client) && channel.as_ref().is_none_or(ch)
            }
            ServerMsg::Viewers { sharer, .. } => who(sharer),
            _ => true,
        };
        if !shown {
            return None;
        }
        let mut msg = Cow::Borrowed(msg);
        if !matches!(
            *msg,
            ServerMsg::Welcome { .. }
                | ServerMsg::Extras { .. }
                | ServerMsg::OpenChannels { .. }
                | ServerMsg::ChannelRules(_)
                | ServerMsg::ChannelSilences(_)
                | ServerMsg::ChannelAccesses(_)
                | ServerMsg::Places(_)
                | ServerMsg::LockedPlaces(_)
                | ServerMsg::ScreenSizes(_)
                | ServerMsg::HiddenChannels(_)
                | ServerMsg::NoWhispers(_)
                | ServerMsg::ChannelGuards(_)
                | ServerMsg::Games(_)
                | ServerMsg::Afk { .. }
                | ServerMsg::RoleKeys(_)
                | ServerMsg::Muzzled(_)
                | ServerMsg::VoicedShares(_)
                | ServerMsg::Asleep(_)
                | ServerMsg::ShareNoWhispers(_)
                | ServerMsg::Viewers { .. }
                | ServerMsg::ShareReaches { .. }
                | ServerMsg::TwitchLive(_)
        ) {
            return Some(msg);
        }
        match msg.to_mut() {
            ServerMsg::Welcome {
                channels, clients, ..
            } => {
                channels.retain(|c| ch(&c.id));
                clients.retain(|c| who(&c.id));
            }
            ServerMsg::Extras { channels, .. } => channels.retain(|c| ch(&c.id)),
            ServerMsg::OpenChannels { ids } => ids.retain(ch),
            ServerMsg::ChannelRules(l) => l.retain(|r| ch(&r.channel)),
            ServerMsg::ChannelSilences(l) => l.retain(|s| ch(&s.channel)),
            ServerMsg::ChannelAccesses(l) => l.retain(|a| ch(&a.channel)),
            ServerMsg::Places(l) | ServerMsg::ScreenSizes(l) | ServerMsg::ChannelGuards(l) => {
                l.retain(|(id, _)| ch(id));
            }
            ServerMsg::LockedPlaces(l)
            | ServerMsg::HiddenChannels(l)
            | ServerMsg::NoWhispers(l) => {
                l.retain(ch);
            }
            ServerMsg::Games(l) => l.retain(|g| ch(&g.channel)),
            ServerMsg::Afk { channel, .. } => *channel = channel.filter(ch),
            ServerMsg::RoleKeys(l) => l.retain(|(id, _)| who(id)),
            ServerMsg::Muzzled(l)
            | ServerMsg::VoicedShares(l)
            | ServerMsg::Asleep(l)
            | ServerMsg::ShareNoWhispers(l) => {
                l.retain(who);
            }
            ServerMsg::Viewers { viewers, .. } => viewers.retain(who),
            // Montrés à tout le serveur, les autres partages se disent à tous.
            ServerMsg::ShareReaches { narrow, .. } => narrow.retain(who),
            ServerMsg::TwitchLive(l) => {
                let away: Vec<&str> = st
                    .store
                    .twitch()
                    .filter(|(identity, _)| {
                        let mut all = st.clients.values();
                        all.any(|c| c.info.identity == *identity && !who(&c.info.id))
                    })
                    .map(|(_, channel)| channel)
                    .collect();
                l.retain(|c| !away.contains(&c.as_str()));
            }
            _ => {}
        }
        Some(msg)
    }
}

impl Inner {
    /// Ce canal, puis ceux qui le contiennent.
    fn lineage(&self, id: ChannelId) -> impl Iterator<Item = &Channel> {
        std::iter::successors(self.channels.get(&id), |c| {
            c.info.parent.and_then(|p| self.channels.get(&p))
        })
    }

    fn any_hidden(&self) -> bool {
        self.channels.values().any(|c| c.hidden)
    }

    /// `id` est-il `root`, ou un de ses sous-canaux ?
    pub(super) fn is_within(&self, id: ChannelId, root: ChannelId) -> bool {
        self.lineage(id).any(|c| c.info.id == root)
    }

    /// Ce canal est-il privé, ou dans un canal privé ?
    pub(super) fn is_private(&self, id: ChannelId) -> bool {
        self.lineage(id).any(|c| c.hidden)
    }

    /// Cette personne voit-elle ce canal ? Quelqu'un qu'on y a amené le voit
    /// tant qu'il y est.
    pub(super) fn shows(&self, c: &Client, id: ChannelId) -> bool {
        self.lineage(id)
            .all(|ch| !ch.hidden || ch.lets_in(c) || self.is_within(c.info.channel, ch.info.id))
    }

    /// Ce canal est-il privé, verrouillé ou protégé par un mot de passe ?
    pub(super) fn is_closed(&self, id: ChannelId) -> bool {
        let shut = |ch: &Channel| ch.lock.is_some() || ch.password.is_some();
        self.channels.get(&id).is_some_and(shut) || self.is_private(id)
    }

    /// Peut-elle y entrer, mot de passe mis à part ?
    pub(super) fn opens(&self, c: &Client, id: ChannelId) -> bool {
        self.channels.get(&id).is_some_and(|ch| ch.lets_in(c)) && self.shows(c, id)
    }

    /// `a` voit-il `b` ?
    pub(super) fn meets(&self, a: &Client, b: &Client) -> bool {
        a.info.id == b.info.id || self.shows(a, b.info.channel)
    }

    /// `who` a-t-il visé `me`, ou un autre de ses appareils, avec son dernier chuchotement ?
    pub(super) fn called(&self, who: ClientId, me: ClientId) -> bool {
        self.clients
            .get(&who)
            .and_then(|c| self.clients.get(&c.whisper?))
            .zip(self.clients.get(&me))
            .is_some_and(|(to, me)| to.info.id == me.info.id || to.is_twin(me))
    }

    /// Les autres appareils connectés avec le compte de `id`.
    pub(super) fn twins(&self, id: ClientId) -> Vec<ClientId> {
        let Some(me) = self.clients.get(&id) else {
            return Vec::new();
        };
        let all = self.clients.values().filter(|c| c.is_twin(me));
        all.map(|c| c.info.id).collect()
    }

    /// `to` entend-il ce que `from` lui chuchote ? `from` peut ne pas le voir :
    /// il parle alors sans savoir si on l'entend. L'inverse non, car `to` ne
    /// saurait pas qui lui parle, sauf si c'est la réponse à son appel.
    pub(super) fn hears_whisper(&self, to: &Client, from: &Client) -> bool {
        let open = |c: &Client| {
            let ch = self.channels.get(&c.info.channel);
            ch.is_some_and(|ch| !ch.quiet && !ch.no_whispers)
        };
        if to.refuses_whispers() {
            return false;
        }
        if to.info.channel == from.info.channel {
            return true;
        }
        open(to) && (self.meets(to, from) || self.called(to.info.id, from.info.id) && open(from))
    }

    pub(super) fn veil_of(&self, c: &Client) -> Veil {
        let channels: HashSet<ChannelId> = self
            .channels
            .keys()
            .copied()
            .filter(|&id| !self.shows(c, id))
            .collect();
        let clients = self
            .clients
            .values()
            .filter(|o| channels.contains(&o.info.channel))
            .map(|o| o.info.id)
            .collect();
        Veil { channels, clients }
    }

    /// Occupants de ce canal et de ses sous-canaux qui ont le droit d'y être.
    fn admitted(&self, channel: ChannelId) -> Vec<ClientId> {
        let Some(ch) = self.channels.get(&channel) else {
            return Vec::new();
        };
        let inside = self.clients.values().filter(|c| ch.lets_in(c));
        inside
            .filter(|c| self.is_within(c.info.channel, channel))
            .map(|c| c.info.id)
            .collect()
    }
}

impl Server {
    /// Envoie `msg` à tous ceux qui parlent au moins `protocol`, sans ce que
    /// chacun ne doit pas voir.
    pub(super) fn announce(st: &Inner, protocol: u32, msg: &ServerMsg) {
        let hidden = st.any_hidden();
        for c in st.clients.values() {
            if hidden || !c.veil.borrow().is_empty() {
                Self::announce_to(st, c, protocol, msg);
            } else if c.protocol >= protocol {
                Self::send_to(c, msg);
            }
        }
    }

    fn announce_to(st: &Inner, c: &Client, protocol: u32, msg: &ServerMsg) {
        let old = c.veil.take();
        let mut new = st.veil_of(c);
        // Parti pendant qu'il était caché : son départ ne se dit pas non plus.
        let gone = old.clients.iter().filter(|id| !st.clients.contains_key(id));
        new.clients.extend(gone);
        let gone = old.channels.iter();
        new.channels
            .extend(gone.filter(|id| !st.channels.contains_key(id)));

        let depth = |id: &ChannelId| (st.lineage(*id).count(), *id);
        let mut found: Vec<ChannelId> = old.channels.difference(&new.channels).copied().collect();
        found.sort_by_key(depth);
        let mut lost: Vec<ChannelId> = new.channels.difference(&old.channels).copied().collect();
        lost.sort_by_key(|id| std::cmp::Reverse(depth(id)));
        let met: Vec<ClientId> = old.clients.difference(&new.clients).copied().collect();
        let left: Vec<ClientId> = new.clients.difference(&old.clients).copied().collect();

        let send = |since: u32, m: &ServerMsg| {
            if c.protocol >= since
                && let Some(m) = new.sift(st, m)
            {
                Self::send_to(c, &m);
            }
        };
        for ch in found.iter().filter_map(|id| st.channels.get(id)) {
            send(0, &ServerMsg::ChannelCreated(ch.info.clone()));
        }
        for o in met.iter().filter_map(|id| st.clients.get(id)) {
            send(0, &ServerMsg::ClientJoined(o.info.clone()));
        }
        if !found.is_empty() || !met.is_empty() {
            send(0, &Self::extras_msg(st));
            for (since, m) in Self::scenery(st) {
                send(since, &m);
            }
        }
        // Son arrivée vient d'être dite, avec son canal.
        let told = matches!(msg, ServerMsg::ClientMoved { id, .. } if met.contains(id));
        if !told {
            send(protocol, msg);
        }
        // Après l'annonce : si c'est moi qui sors, je suis déjà ailleurs quand
        // le canal disparaît.
        for id in left {
            let reason = "déconnexion".into();
            Self::send_to(c, &ServerMsg::ClientLeft { id, reason });
        }
        for id in lost {
            Self::send_to(c, &ServerMsg::ChannelDeleted { id });
        }
        match msg {
            ServerMsg::ClientLeft { id, .. } => _ = new.clients.remove(id),
            ServerMsg::ChannelDeleted { id } => _ = new.channels.remove(id),
            _ => {}
        }
        c.veil.replace(new);
    }

    /// Un canal vient de naître : ceux qui ne doivent pas le voir n'en
    /// apprennent ni l'arrivée, ni le départ.
    pub(super) fn cover_new_locked(st: &Inner, channel: ChannelId) {
        for c in st.clients.values().filter(|c| !st.shows(c, channel)) {
            c.veil.borrow_mut().channels.insert(channel);
        }
    }

    /// L'accueil préparé pour `id`, sans ce qui lui est caché.
    pub(super) fn veil_welcome(st: &Inner, id: ClientId, out: Vec<ServerMsg>) -> Vec<ServerMsg> {
        let Some(c) = st.clients.get(&id) else {
            return out;
        };
        let veil = st.veil_of(c);
        let kept = out
            .iter()
            .filter_map(|m| veil.sift(st, m).map(Cow::into_owned))
            .map(|m| Self::older_games(&m, c.protocol).unwrap_or(m))
            .collect();
        c.veil.replace(veil);
        kept
    }

    /// Ce que les canaux et les personnes ont de particulier, et le protocole
    /// qui le comprend.
    pub(super) fn scenery(st: &Inner) -> Vec<(u32, ServerMsg)> {
        let mut out = vec![
            (0, Self::open_channels_msg(st)),
            (0, Self::rules_msg(st)),
            (0, Self::afk_msg(st)),
            (0, Self::silences_msg(st)),
        ];
        for c in st.channels.values().filter(|c| !c.about.is_empty()) {
            let (channel, about) = (c.info.id, c.about.clone());
            out.push((0, ServerMsg::ChannelAbout { channel, about }));
        }
        let keys = st.clients.values().filter(|c| c.key >= FIRST_CUSTOM_ROLE);
        let keys = keys.map(|c| (c.info.id, c.key)).collect();
        out.push((0, ServerMsg::RoleKeys(keys)));
        for c in st.clients.values().filter(|c| c.listening.is_some()) {
            let (client, channel) = (c.info.id, c.listening);
            out.push((0, ServerMsg::Listening { client, channel }));
        }
        out.extend(
            st.clients
                .values()
                .filter_map(|c| Some((0, Self::viewers_msg(c)?))),
        );
        let sized = st.channels.values().filter(|c| c.screen_size != 0);
        let sizes = sized.map(|c| (c.info.id, c.screen_size)).collect();
        out.extend([
            (V16, Self::accesses_msg(st)),
            (V16, Self::muzzled_msg(st)),
            (V18, Self::voiced_shares_msg(st)),
            (V19, ServerMsg::TwitchLive(st.twitch_live.clone())),
            (V21, Self::places_msg(st)),
            (V28, Self::locked_places_msg(st)),
            (V28, ServerMsg::ScreenSizes(sizes)),
            (V29, Self::asleep_msg(st)),
            // Même vide, elle dit que ce serveur connaît les jeux.
            (V30, Self::games_msg(st)),
            (V31, Self::hidden_msg(st)),
            (V32, Self::guards_msg(st)),
            // Même vide, elle dit que ce serveur sait régler les chuchotements.
            (V36, Self::no_whispers_msg(st)),
            // Même vide, elle dit que ce serveur sait à qui montrer un partage.
            (V40, Self::share_reaches_msg(st)),
            // Même vide, elle dit que ce serveur sait refuser ces chuchotements.
            (V51, Self::share_no_whispers_msg(st)),
        ]);
        out
    }

    pub(super) fn hidden_msg(st: &Inner) -> ServerMsg {
        let hidden = st.channels.values().filter(|c| c.hidden);
        ServerMsg::HiddenChannels(hidden.map(|c| c.info.id).collect())
    }

    /// Rend un canal privé, ou le montre de nouveau à tous. Il reste alors
    /// réservé à ceux qui pouvaient y entrer.
    pub fn hide_channel(&self, actor: ClientId, channel: ChannelId, hidden: bool) -> Res {
        let mut st = self.lock();
        st.check_manager(actor, channel)?;
        let home = st.is_within(st.default_channel, channel);
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        if ch.hidden == hidden {
            return Ok(());
        }
        if hidden {
            if home {
                return Err(
                    "le canal d'accueil ne peut pas être privé : on y arrive en se connectant"
                        .into(),
                );
            }
            if ch.afk {
                return Err("le canal AFK ne peut pas être privé".into());
            }
            ch.lock.get_or_insert_default();
            self.keep_manager_locked(&mut st, actor, channel);
            // Ceux qui n'y ont pas droit sortent d'abord : on les voit partir
            // ailleurs, pas disparaître.
            let inside = st.clients.values();
            let inside = inside.filter(|c| st.is_within(c.info.channel, channel));
            let inside: Vec<ClientId> = inside.map(|c| c.info.id).collect();
            self.dismiss_locked(&mut st, channel, inside);
        }
        // Temporaire et vidé, il a pu disparaître.
        let Some(ch) = st.channels.get_mut(&channel) else {
            return Ok(());
        };
        ch.hidden = hidden;
        let permanent = ch.info.permanent;
        Self::announce(&st, 0, &Self::rules_msg(&st));
        Self::announce(&st, V16, &Self::accesses_msg(&st));
        Self::announce(&st, V31, &Self::hidden_msg(&st));
        self.enforce_locked(&mut st);
        if permanent {
            Self::save_layout_locked(&mut st);
        }
        Ok(())
    }

    /// Ceux qui sont dans un canal privé et peuvent y rester. À relever avant
    /// d'en changer l'accès, pour [`Self::dismiss_locked`].
    pub(super) fn private_guests_locked(st: &Inner, channel: ChannelId) -> Vec<ClientId> {
        if st.channels.get(&channel).is_some_and(|c| c.hidden) {
            st.admitted(channel)
        } else {
            Vec::new()
        }
    }

    /// Fait sortir ceux de `before` qui n'ont plus le droit d'être ici.
    pub(super) fn dismiss_locked(&self, st: &mut Inner, channel: ChannelId, before: Vec<ClientId>) {
        let still = st.admitted(channel);
        let default = st.default_channel;
        for id in before.into_iter().filter(|id| !still.contains(id)) {
            let _ = self.join_locked(st, id, default, None, true, None);
        }
    }

    /// Personnes que n'importe qui voit en arrivant.
    pub fn visible_count(&self) -> usize {
        let st = self.lock();
        let all = st.clients.values().filter(|c| !c.bot);
        all.filter(|c| !st.is_private(c.info.channel)).count()
    }

    /// Remplace dans une commande ce que son auteur ne voit pas par un numéro
    /// qui n'existe pas : la réponse est la même que pour un canal supprimé ou
    /// une personne partie, et n'apprend rien.
    pub fn veil_request(&self, id: ClientId, msg: &mut ClientMsg) -> Res {
        let st = self.lock();
        if !st.any_hidden() {
            return Ok(());
        }
        let Some(me) = st.clients.get(&id) else {
            return Ok(());
        };
        let ch = |c: &mut ChannelId| {
            if !st.shows(me, *c) {
                *c = 0;
            }
        };
        let who = |w: &mut ClientId| {
            if st.clients.get(w).is_some_and(|o| !st.meets(me, o)) {
                *w = 0;
            }
        };
        // Me voit-on aussi ? Sinon la réponse ne pourrait pas arriver.
        let apart = |w: ClientId| st.clients.get(&w).is_some_and(|o| !st.meets(o, me));
        match msg {
            ClientMsg::JoinChannel { channel, .. }
            | ClientMsg::DeleteChannel { channel }
            | ClientMsg::EditChannel { channel, .. }
            | ClientMsg::ReadChannel { channel, .. }
            | ClientMsg::SetOpenListen { channel, .. }
            | ClientMsg::SetChannelExtra { channel, .. }
            | ClientMsg::SetChannelAbout { channel, .. }
            | ClientMsg::SetPlace { channel, .. }
            | ClientMsg::LockPlace { channel, .. }
            | ClientMsg::SetScreenSize { channel, .. }
            | ClientMsg::HideChannel { channel, .. }
            | ClientMsg::SetChannelGuard { channel, .. }
            | ClientMsg::SetChannelWhispers { channel, .. }
            | ClientMsg::BanFromChannel { channel, .. }
            | ClientMsg::UnbanFromChannel { channel, .. }
            | ClientMsg::ListChannelBans { channel } => ch(channel),
            ClientMsg::SetChannelRule(r) => ch(&mut r.channel),
            ClientMsg::SetChannelSilence(s) => ch(&mut s.channel),
            ClientMsg::SetChannelAccess(a) => ch(&mut a.channel),
            ClientMsg::MoveChannel {
                channel,
                parent,
                before,
            } => {
                ch(channel);
                parent.iter_mut().chain(before).for_each(ch);
            }
            ClientMsg::CreateChannel { parent, .. }
            | ClientMsg::CreateTextChannel { parent, .. }
            | ClientMsg::CreatePrivateChannel { parent, .. } => parent.iter_mut().for_each(ch),
            ClientMsg::Listen { channel }
            | ClientMsg::SetAfk { channel, .. }
            | ClientMsg::Search { channel, .. }
            | ClientMsg::LoadOlder { channel, .. } => channel.iter_mut().for_each(ch),
            ClientMsg::Move { client, channel } => {
                who(client);
                ch(channel);
            }
            ClientMsg::Kick { client, .. }
            | ClientMsg::Ban { client, .. }
            | ClientMsg::BanFor { client, .. }
            | ClientMsg::SetRole { client, .. }
            | ClientMsg::AssignRole { client, .. }
            | ClientMsg::Muzzle { client, .. }
            | ClientMsg::GetPresence { client } => who(client),
            // Un partage montré à tout le serveur se regarde sans voir son auteur.
            ClientMsg::ScreenWatch { client, .. } => {
                if !st.clients.get(client).is_some_and(Client::shows_all) {
                    who(client);
                }
            }
            ClientMsg::Chat { target, .. }
            | ClientMsg::ChatMarked { target, .. }
            | ClientMsg::ChatCard { target, .. } => match target {
                // On lui y a parlé : il peut y répondre.
                ChatTarget::Channel(c) if me.called_in.contains(c) => {}
                ChatTarget::Channel(c) => ch(c),
                // Lui écrire, c'est accepter qu'il réponde.
                ChatTarget::Client(c) if me.talks.contains(c) => {}
                ChatTarget::Client(c) => who(c),
                ChatTarget::Server => {}
            },
            ClientMsg::Poke { client, .. }
            | ClientMsg::PokeWith { client, .. }
            | ClientMsg::FriendRequest { client, .. }
            | ClientMsg::FriendAnswer { client, .. } => {
                if apart(*client) {
                    return Err(APART.into());
                }
                who(client);
            }
            // Envoyé par l'application d'elle-même : rien à dire.
            ClientMsg::KeepPrivate { client, .. } => {
                if apart(*client) {
                    *client = 0;
                }
                who(client);
            }
            ClientMsg::SetWhisper { target } => {
                // Qui vient de m'appeler peut m'entendre lui répondre.
                *target = target.filter(|&t| !apart(t) || st.called(t, id));
                target.iter_mut().for_each(who);
            }
            _ => {}
        }
        Ok(())
    }
}

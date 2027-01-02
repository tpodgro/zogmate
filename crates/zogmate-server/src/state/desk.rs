//! Régler un serveur sans y entrer (protocole 56).
//!
//! Qui est au bureau n'est pas parmi les clients : ni liste, ni voix, ni message
//! ne le connaît, et aucune place n'est prise. Il reçoit les mêmes annonces
//! qu'en étant dans le canal d'accueil, et seules les commandes de réglage
//! passent, avec les droits de son rôle au moment où il les envoie.
use super::*;

/// Ce que dit le serveur à qui n'a rien à y régler.
const NOT_YOURS: &str = "tu n'es plus administrateur de ce serveur";

impl Inner {
    /// Qui agit : quelqu'un sur le serveur, ou au bureau.
    pub(super) fn actor(&self, id: ClientId) -> Option<&Client> {
        self.clients.get(&id).or_else(|| self.desks.get(&id))
    }

    pub(super) fn actor_mut(&mut self, id: ClientId) -> Option<&mut Client> {
        let here = self.clients.get_mut(&id);
        here.or_else(|| self.desks.get_mut(&id))
    }

    /// Tous ceux à qui parvient ce qui change sur le serveur.
    pub(super) fn everyone(&self) -> impl Iterator<Item = &Client> {
        self.clients.values().chain(self.desks.values())
    }
}

/// Une commande du bureau. Toutes les autres demandent d'être entré.
pub fn allowed(msg: &ClientMsg) -> bool {
    matches!(
        msg,
        ClientMsg::GetSettings
            | ClientMsg::UpdateSettings(_)
            | ClientMsg::SetAlias(_)
            | ClientMsg::SetServerBanner { .. }
            | ClientMsg::SetCustomRoles { .. }
            | ClientMsg::SetRoleIcons(_)
            | ClientMsg::SetRoleRights(_)
            | ClientMsg::SetEntryPowers(_)
            | ClientMsg::SetAfk { .. }
            | ClientMsg::SetIdleKick(_)
            | ClientMsg::SetPokeLimit(_)
            | ClientMsg::GetStaff
            | ClientMsg::AssignIdentity { .. }
            | ClientMsg::ListBans
            | ClientMsg::LiftBan(_)
            | ClientMsg::Unban { .. }
            | ClientMsg::ListBots
            | ClientMsg::SaveBot { .. }
            | ClientMsg::RenewBot { .. }
            | ClientMsg::RemoveBot { .. }
            | ClientMsg::EditChannel { .. }
            | ClientMsg::DeleteChannel { .. }
            | ClientMsg::SetChannelAbout { .. }
            | ClientMsg::SetChannelAccess(_)
            | ClientMsg::SetChannelRule(_)
            | ClientMsg::HideChannel { .. }
            | ClientMsg::SetChannelGuard { .. }
            | ClientMsg::SetChannelWhispers { .. }
            | ClientMsg::SetChannelSilence(_)
            | ClientMsg::SetOpenListen { .. }
            | ClientMsg::SetChannelExtra { .. }
            | ClientMsg::BanFromChannel { .. }
            | ClientMsg::UnbanFromChannel { .. }
            | ClientMsg::ListChannelBans { .. }
    )
}

impl Server {
    /// Installe `identity` au bureau, si son rôle le lui permet. Le mot de
    /// passe du serveur est déjà vérifié.
    pub fn open_desk(
        &self,
        nickname: &str,
        identity: String,
        link: Link,
        tx: mpsc::Sender<ServerMsg>,
        protocol: u32,
    ) -> Result<(ClientId, Vec<ServerMsg>), String> {
        let lounge = self.lounge.read().unwrap_or_else(|e| e.into_inner());
        if lounge.is_some() {
            return Err("cette personne n'accepte que les appels de ses amis".into());
        }
        drop(lounge);
        let nickname = sanitize_name(nickname, MAX_NICK).ok_or("pseudo invalide")?;
        let mut st = self.lock();
        let key = self.desk_key(&mut st, &identity, &link)?;
        let id = st.next_client;
        st.next_client = st.next_client.wrapping_add(1).max(1);
        let info = ClientInfo {
            id,
            nickname,
            channel: st.default_channel,
            muted: true,
            deafened: true,
            role: st.store.role_of(&identity),
            sharing: false,
            identity,
        };
        let rights = self.rights_of(&st, key);
        let entry = st.store.entry_power(key);
        let mut people: Vec<ClientInfo> = st.clients.values().map(|c| c.info.clone()).collect();
        people.push(info.clone());
        let c = Client::new(info, false, key, link, tx, protocol, rights, entry);
        st.desks.insert(id, c);

        let mut out = vec![
            self.welcome_msg(&st, id, key, people),
            Self::extras_msg(&st),
            ServerMsg::CustomRoles(st.store.custom_roles().to_vec()),
            Self::bot_identities_msg(&st),
            self.role_rights_msg(&st),
            Self::entry_powers_msg(&st),
            ServerMsg::RoleIcons(st.store.role_icons()),
        ];
        out.extend(Self::scenery(&st).into_iter().map(|(_, m)| m));
        out.extend([
            // Il n'est pas dans la liste des autres : son rôle se dit à part.
            ServerMsg::RoleKeys(vec![(id, key)]),
            ServerMsg::IdleKick(st.store.idle_kick()),
            ServerMsg::OpenAlias(self.alias().open()),
            ServerMsg::PokeLimit(st.store.poke_limit()),
            ServerMsg::Described { reserved: [0; 2] },
        ]);
        Ok((id, Self::veil_welcome(&st, id, out)))
    }

    pub fn close_desk(&self, id: ClientId) {
        self.lock().desks.remove(&id);
    }

    /// Le rôle de `identity`, s'il a de quoi régler le serveur.
    fn desk_key(&self, st: &mut Inner, identity: &str, link: &Link) -> Result<RoleKey, String> {
        if let Some(ban) = st.store.find_ban(identity, &link.origin()) {
            return Err(banned_text("ce serveur", &ban));
        }
        let key = st.store.key_of(identity);
        if self.rights_of(st, key) & (rights::SERVER | rights::ROLES) == 0 {
            return Err(NOT_YOURS.into());
        }
        Ok(key)
    }

    /// A-t-il toujours sa place au bureau ? Ses droits suivent son rôle, qui a
    /// pu changer depuis.
    pub fn check_desk(&self, id: ClientId) -> Res {
        let mut st = self.lock();
        let Some(c) = st.desks.get(&id) else {
            return Err(NOT_YOURS.into());
        };
        let (identity, link, before) = (c.info.identity.clone(), c.link.clone(), c.key);
        let key = self.desk_key(&mut st, &identity, &link)?;
        if before == key {
            return Ok(());
        }
        let role = st.store.role_of(&identity);
        let (rights, entry) = (self.rights_of(&st, key), st.store.entry_power(key));
        if let Some(c) = st.desks.get_mut(&id) {
            (c.key, c.rights, c.entry, c.info.role) = (key, rights, entry, role);
            Self::send_to(c, &ServerMsg::Permissions(self.permissions_for(key)));
            Self::send_to(c, &ServerMsg::ClientUpdated(c.info.clone()));
            Self::send_to(c, &ServerMsg::RoleKeys(vec![(id, key)]));
        }
        Ok(())
    }
}

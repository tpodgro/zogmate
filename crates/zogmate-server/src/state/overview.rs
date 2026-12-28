//! Ce que l'API publique montre du serveur (voir `api.rs`).
use super::*;
use crate::api;

impl Server {
    /// Le serveur tel que le voit quelqu'un qui n'a aucun droit : sans les
    /// canaux privés, ni ceux qui s'y trouvent.
    pub fn overview(&self) -> api::Overview {
        let settings = self.settings();
        let st = self.lock();
        let mut members: HashMap<ChannelId, Vec<api::Member>> = HashMap::new();
        let mut online = 0;
        let colors: HashMap<&str, u32> = st
            .store
            .looks()
            .filter_map(|l| Some((l.identity.as_str(), l.name?)))
            .collect();
        for c in st.clients.values() {
            if st.is_private(c.info.channel) {
                continue;
            }
            online += usize::from(!c.bot);
            let custom = st.store.custom_role(c.key).map(|r| &r.style);
            let style = custom.or_else(|| settings.roles.get(c.info.role as usize));
            members
                .entry(c.info.channel)
                .or_default()
                .push(api::Member {
                    id: c.info.id,
                    name: c.info.nickname.clone(),
                    channel: c.info.channel,
                    role: api::Role {
                        name: style.map(|s| s.name.clone()).unwrap_or_default(),
                        color: api::color(style.map_or(0x8d_8f99, |s| s.color)),
                    },
                    color: colors
                        .get(c.info.identity.as_str())
                        .map(|&rgb| api::color(rgb)),
                    muted: c.info.muted,
                    deafened: c.info.deafened,
                    sharing: c.info.sharing,
                    bot: c.bot,
                    away: c.asleep,
                    connected_seconds: c.since.elapsed().as_secs(),
                });
        }
        for list in members.values_mut() {
            list.sort_by_cached_key(|m| (m.name.to_lowercase(), m.id));
        }
        api::Overview {
            name: settings.name.clone(),
            online,
            max_members: (settings.max_clients > 0).then_some(settings.max_clients),
            password: settings.password.as_ref().is_some_and(|p| !p.is_empty()),
            version: env!("CARGO_PKG_VERSION"),
            channels: Self::overview_of(&st, None, &mut members),
        }
    }

    fn overview_of(
        st: &Inner,
        parent: Option<ChannelId>,
        members: &mut HashMap<ChannelId, Vec<api::Member>>,
    ) -> Vec<api::Channel> {
        Self::siblings_locked(st, parent)
            .into_iter()
            .filter_map(|id| st.channels.get(&id))
            // Un canal privé cache aussi ce qu'il contient.
            .filter(|ch| !ch.hidden)
            .map(|ch| api::Channel {
                id: ch.info.id,
                parent,
                name: ch.info.name.clone(),
                topic: ch.info.topic.clone(),
                text_only: ch.text_only,
                password: ch.password.is_some(),
                locked: ch.lock.is_some(),
                max_members: ch.info.max_clients.filter(|&n| n > 0),
                members: members.remove(&ch.info.id).unwrap_or_default(),
                channels: Self::overview_of(st, Some(ch.info.id), members),
            })
            .collect()
    }
}

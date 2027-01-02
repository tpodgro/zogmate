//! Coup d'œil à un serveur sans y entrer (protocole 55).
//!
//! Celui qui regarde n'apparaît nulle part et ne reçoit ni voix ni message. Il
//! passe les mêmes contrôles que pour entrer, et n'en voit pas plus : un canal
//! privé lui reste caché s'il n'y est pas invité.
use super::*;
use zogmate_proto::Glance;

/// Regards en même temps, d'un même foyer et en tout.
const PER_HOME: u32 = 6;
const MOST: u32 = 64;

/// Une place parmi ceux qui regardent, rendue à la fin.
pub struct Seat<'a> {
    server: &'a Server,
    home: IpAddr,
}

impl Drop for Seat<'_> {
    fn drop(&mut self) {
        let mut all = (self.server.glances.lock()).unwrap_or_else(|e| e.into_inner());
        if let Some(n) = all.get_mut(&self.home) {
            *n -= 1;
            if *n == 0 {
                all.remove(&self.home);
            }
        }
    }
}

impl Server {
    /// Prend une place pour regarder, s'il en reste.
    pub fn glance_seat(&self, ip: IpAddr) -> Option<Seat<'_>> {
        let home = crate::visitor::home(ip);
        let mut all = self.glances.lock().unwrap_or_else(|e| e.into_inner());
        if all.values().sum::<u32>() >= MOST || all.get(&home).is_some_and(|n| *n >= PER_HOME) {
            return None;
        }
        *all.entry(home).or_default() += 1;
        Some(Seat { server: self, home })
    }

    /// Ce que `identity` verrait en entrant. Le mot de passe est déjà vérifié.
    pub fn glance(&self, identity: &str, link: &Link) -> Result<Glance, String> {
        // Un appel direct n'est pas un serveur à visiter.
        let lounge = self.lounge.read().unwrap_or_else(|e| e.into_inner());
        if lounge.is_some() {
            return Err("cette personne n'accepte que les appels de ses amis".into());
        }
        drop(lounge);
        let name = self.settings().name.clone();
        let mut st = self.lock();
        if let Some(ban) = st.store.find_ban(identity, &link.origin()) {
            return Err(banned_text("ce serveur", &ban));
        }
        // La même personne que si elle entrait, sans la compter parmi les autres.
        let key = st.store.key_of(identity);
        let info = ClientInfo {
            id: 0,
            nickname: String::new(),
            channel: st.default_channel,
            muted: true,
            deafened: true,
            role: st.store.role_of(identity),
            sharing: false,
            identity: identity.to_string(),
        };
        let rights = self.rights_of(&st, key);
        let entry = st.store.entry_power(key);
        let (tx, _) = mpsc::channel(1);
        let protocol = zogmate_proto::PROTOCOL_VERSION;
        let me = Client::new(info, false, key, link.clone(), tx, protocol, rights, entry);

        let shown: Vec<&Channel> = (st.channels.values())
            .filter(|c| st.shows(&me, c.info.id))
            .collect();
        let seen = |id| shown.iter().any(|c| c.info.id == id);
        let clients: Vec<ClientInfo> = (st.clients.values())
            .filter(|c| !c.bot && seen(c.info.channel))
            .map(|c| c.info.clone())
            .collect();
        let there: HashSet<&str> = clients.iter().map(|c| c.identity.as_str()).collect();
        let pick = |keep: &dyn Fn(&Channel) -> bool| {
            let kept = shown.iter().filter(|c| keep(c));
            kept.map(|c| c.info.id).collect()
        };
        Ok(Glance {
            name,
            channels: shown.iter().map(|c| c.info.clone()).collect(),
            text_only: pick(&|c| c.text_only),
            shut: pick(&|c| !c.lets_in(&me)),
            shapes: (st.store.shapes())
                .filter(|(who, _)| there.contains(who))
                .map(|(who, shape)| (who.to_string(), shape))
                .collect(),
            looks: (st.store.looks())
                .filter(|l| there.contains(l.identity.as_str()))
                .cloned()
                .collect(),
            clients,
        })
    }
}

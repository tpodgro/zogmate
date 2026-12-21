//! Mise en ligne d'un serveur : ouverture automatique du port sur la box,
//! recherche de l'adresse publique. Utilisé par l'exécutable `zogmate-server`
//! et par l'application quand elle héberge un serveur elle-même.

use crate::{Running, config::Config, upnp};
use std::net::IpAddr;

/// Ce qu'on sait de l'accessibilité du serveur depuis l'extérieur.
#[derive(Debug, Clone, Default)]
pub struct Reach {
    /// Adresse de cette machine sur son réseau.
    pub local: Option<IpAddr>,
    /// La machine est derrière une box (adresse privée).
    pub behind_box: bool,
    /// Adresse publique vue de l'extérieur (STUN).
    pub public: Option<IpAddr>,
    /// Redirection de port obtenue auprès de la box.
    pub mapping: Option<upnp::Mapping>,
    /// On a essayé d'ouvrir le port.
    pub tried_map: bool,
    /// L'opérateur partage l'adresse entre plusieurs abonnés : injoignable.
    pub shared_address: bool,
    /// Adresse à communiquer, si on en connaît une.
    pub share_ip: Option<IpAddr>,
}

impl Reach {
    /// Le serveur est a priori joignable depuis Internet.
    pub fn reachable(&self) -> bool {
        !self.shared_address && (!self.behind_box || self.mapping.is_some())
    }
}

/// Ouvre le port (UPnP puis NAT-PMP) et cherche l'adresse publique. La
/// redirection est renouvelée en tâche de fond tant que le runtime vit.
pub async fn open(cfg: &Config, running: &Running, allow_upnp: bool) -> Reach {
    let port = running.addr.port();
    let web_port = running.web_port;
    let local = upnp::local_ip_towards("1.1.1.1:53".parse().unwrap());
    let behind_box = local.is_some_and(is_private);
    let mut mapping = None;
    let tried_map = cfg.upnp && allow_upnp && behind_box;
    if tried_map {
        match tokio::task::spawn_blocking(move || upnp::map_port(port, web_port)).await {
            Ok(Ok(m)) => mapping = Some(m),
            Ok(Err(e)) => tracing::debug!("ouverture du port : {e}"),
            Err(_) => {}
        }
        tokio::spawn(upnp::keep_alive(port, web_port, mapping.is_some()));
    }
    let stun = cfg.stun_server.clone();
    let public = if cfg.public_ip_lookup && behind_box {
        tokio::task::spawn_blocking(move || upnp::public_ip(&stun))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let box_ip = mapping.as_ref().and_then(|m| m.external_ip);
    // La box n'a pas elle-même d'adresse publique : l'opérateur partage une
    // adresse entre plusieurs abonnés (4G/5G, certaines offres fibre).
    let shared_address = match (box_ip, public) {
        (Some(b), Some(p)) => b != p,
        (Some(b), None) => is_private(b) || is_cgnat(b),
        _ => false,
    };
    let share_ip = public.or(box_ip).or(local.filter(|_| !behind_box));
    Reach {
        local,
        behind_box,
        public,
        mapping,
        tried_map,
        shared_address,
        share_ip,
    }
}

/// Publie l'adresse du serveur dans l'annuaire décentralisé, sous son nom
/// (voir [`crate::names`]). Renvoie le nom à partager et l'état de la
/// publication ; `None` si l'option est désactivée.
pub fn announce(
    cfg: &Config,
    running: &Running,
) -> Option<(
    String,
    std::sync::Arc<std::sync::Mutex<crate::names::Published>>,
)> {
    if !cfg.announce {
        return None;
    }
    let name = crate::names::share_name(&running.server.settings().name, &running.fingerprint);
    let secret = crate::names::server_secret(&crate::names::code_of(&running.fingerprint));
    let status = std::sync::Arc::new(std::sync::Mutex::new(crate::names::Published::Pending));
    let (port, stun, lookup) = (
        running.addr.port(),
        cfg.stun_server.clone(),
        cfg.public_ip_lookup,
    );
    tokio::spawn(crate::names::announce_loop(
        secret,
        move || crate::names::machine_addresses(port, &stun, lookup),
        status.clone(),
    ));
    Some((name, status))
}

/// Arrête proprement : ferme les connexions et retire la redirection de port.
pub async fn close(running: &Running, reach: &Reach) {
    running
        .endpoint
        .close(0u32.into(), "arrêt du serveur".as_bytes());
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        running.endpoint.wait_idle(),
    )
    .await;
    if let Some(m) = &reach.mapping {
        let (port, web_port, method) = (running.addr.port(), running.web_port, m.method);
        let _ = tokio::task::spawn_blocking(move || upnp::unmap_port(port, web_port, method)).await;
    }
}

/// Plage 100.64.0.0/10 réservée aux opérateurs (adresses partagées).
pub fn is_cgnat(ip: IpAddr) -> bool {
    matches!(ip, IpAddr::V4(v4) if v4.octets()[0] == 100 && (v4.octets()[1] & 0xc0) == 64)
}

pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || v4.is_loopback(),
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    }
}

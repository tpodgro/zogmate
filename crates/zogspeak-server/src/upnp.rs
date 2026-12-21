//! Ouverture automatique du port sur la box internet (UPnP), pour héberger
//! depuis un PC personnel sans toucher à la configuration du routeur.

use igd_next::{PortMappingProtocol, SearchOptions};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;

/// Durée du bail demandé à la box ; renouvelé avant expiration.
const LEASE_SECS: u32 = 3600;

pub struct Mapping {
    pub external_ip: Option<IpAddr>,
    pub local_ip: IpAddr,
}

/// Adresse IP locale utilisée pour joindre `target`.
pub fn local_ip_towards(target: SocketAddr) -> Option<IpAddr> {
    let sock = UdpSocket::bind(if target.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    })
    .ok()?;
    sock.connect(target).ok()?;
    Some(sock.local_addr().ok()?.ip())
}

/// Tente d'ouvrir le port UDP. Bloquant (quelques secondes au plus).
pub fn map_port(port: u16) -> Result<Mapping, String> {
    let mut opts = SearchOptions::default();
    opts.timeout = Some(Duration::from_secs(3));
    opts.single_search_timeout = Some(Duration::from_secs(2));
    let gw =
        igd_next::search_gateway(opts).map_err(|e| format!("aucune box UPnP trouvée ({e})"))?;
    let local_ip = local_ip_towards(gw.addr).ok_or("adresse locale introuvable")?;
    gw.add_port(
        PortMappingProtocol::UDP,
        port,
        SocketAddr::new(local_ip, port),
        LEASE_SECS,
        "ZOGSPEAK",
    )
    .map_err(|e| format!("la box a refusé l'ouverture du port ({e})"))?;
    Ok(Mapping {
        external_ip: gw.get_external_ip().ok(),
        local_ip,
    })
}

/// Renouvelle le bail périodiquement tant que le serveur tourne.
pub async fn keep_alive(port: u16) {
    loop {
        tokio::time::sleep(Duration::from_secs(LEASE_SECS as u64 / 2)).await;
        let _ = tokio::task::spawn_blocking(move || map_port(port)).await;
    }
}

pub fn unmap_port(port: u16) {
    let mut opts = SearchOptions::default();
    opts.timeout = Some(Duration::from_secs(2));
    if let Ok(gw) = igd_next::search_gateway(opts) {
        let _ = gw.remove_port(PortMappingProtocol::UDP, port);
    }
}

//! Ouverture automatique des ports sur la box internet, pour héberger depuis
//! un PC personnel sans toucher à la configuration du routeur.
//!
//! Plusieurs méthodes sont essayées, de la plus courante à la plus rare :
//!
//! 1. UPnP par découverte multicast (méthode standard) ;
//! 2. UPnP en s'adressant directement à la box (passe les pare-feu et les
//!    PC à plusieurs cartes réseau, où la découverte multicast échoue souvent) ;
//! 3. NAT-PMP (boîtiers Apple, certaines box et routeurs).
//!
//! En cas d'échec, les essais continuent en arrière-plan tant que le serveur
//! tourne : il suffit d'activer UPnP sur la box pour que le port s'ouvre.

use igd_next::{AddPortError, PortMappingProtocol, SearchOptions};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::time::Duration;

/// Durée du bail demandé à la box ; renouvelé avant expiration.
const LEASE_SECS: u32 = 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Upnp,
    NatPmp,
}

impl Method {
    pub fn label(self) -> &'static str {
        match self {
            Method::Upnp => "UPnP",
            Method::NatPmp => "NAT-PMP",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Mapping {
    pub method: Method,
    /// Adresse publique annoncée par la box.
    pub external_ip: Option<IpAddr>,
    pub local_ip: IpAddr,
    /// Port UDP ouvert côté Internet.
    pub port: u16,
    /// Le port TCP (accès navigateur) a aussi été ouvert.
    pub tcp: bool,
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

/// Adresses probables de la box : la passerelle par défaut du système, puis
/// les adresses usuelles (.1 et .254) du réseau local.
pub fn gateway_candidates(local: Ipv4Addr) -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = Vec::new();
    if let Some(gw) = system_gateway() {
        out.push(gw);
    }
    let o = local.octets();
    for last in [1u8, 254] {
        let ip = Ipv4Addr::new(o[0], o[1], o[2], last);
        if ip != local && !out.contains(&ip) {
            out.push(ip);
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn system_gateway() -> Option<Ipv4Addr> {
    let table = std::fs::read_to_string("/proc/net/route").ok()?;
    for line in table.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() > 2 && f[1] == "00000000" {
            let raw = u32::from_str_radix(f[2], 16).ok()?;
            return Some(Ipv4Addr::from(raw.swap_bytes()));
        }
    }
    None
}

#[cfg(windows)]
fn system_gateway() -> Option<Ipv4Addr> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("route")
        .args(["print", "-4", "0.0.0.0"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    parse_route_print(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_gateway() -> Option<Ipv4Addr> {
    None
}

/// Extrait la passerelle par défaut de la sortie de `route print` (les lignes
/// de routes ne dépendent pas de la langue de Windows).
pub fn parse_route_print(text: &str) -> Option<Ipv4Addr> {
    let mut best: Option<(u32, Ipv4Addr)> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 5 && f[0] == "0.0.0.0" && f[1] == "0.0.0.0" {
            let (Ok(gw), Ok(metric)) = (f[2].parse::<Ipv4Addr>(), f[4].parse::<u32>()) else {
                continue;
            };
            if best.is_none_or(|(m, _)| metric < m) {
                best = Some((metric, gw));
            }
        }
    }
    best.map(|(_, gw)| gw)
}

fn upnp_search(local: IpAddr, target: Option<Ipv4Addr>) -> Result<igd_next::Gateway, String> {
    let mut opts = SearchOptions::default();
    // Lier à la bonne carte réseau : sinon la découverte part parfois sur une
    // carte virtuelle (VirtualBox, VPN...) et n'atteint jamais la box.
    opts.bind_addr = SocketAddr::new(local, 0);
    opts.timeout = Some(Duration::from_secs(3));
    opts.single_search_timeout = Some(Duration::from_secs(2));
    if let Some(t) = target {
        opts.broadcast_address = SocketAddr::new(IpAddr::V4(t), 1900);
        opts.timeout = Some(Duration::from_millis(1500));
        opts.single_search_timeout = Some(Duration::from_millis(1200));
    }
    igd_next::search_gateway(opts).map_err(|e| e.to_string())
}

/// Port UDP à demander côté Internet.
#[derive(Debug, Clone, Copy)]
struct Wanted {
    port: u16,
    /// Un autre numéro convient si celui-ci est pris : on ne l'enlève pas à
    /// l'appareil qui s'en sert.
    or_any: bool,
}

/// Ouvre `wanted` vers `port` et renvoie le numéro obtenu.
fn upnp_open(
    gw: &igd_next::Gateway,
    port: u16,
    local: IpAddr,
    wanted: Wanted,
) -> Result<u16, String> {
    const UDP: PortMappingProtocol = PortMappingProtocol::UDP;
    if !wanted.or_any {
        return upnp_add(gw, UDP, port, local).map(|()| port);
    }
    let target = SocketAddr::new(local, port);
    let add = |lease| gw.add_port(UDP, wanted.port, target, lease, "Zogmate");
    let done = match add(LEASE_SECS) {
        Err(AddPortError::OnlyPermanentLeasesSupported) => add(0),
        other => other,
    };
    match done {
        Ok(()) => Ok(wanted.port),
        Err(AddPortError::PortInUse) => gw
            .add_any_port(UDP, target, LEASE_SECS, "Zogmate")
            .or_else(|_| gw.add_any_port(UDP, target, 0, "Zogmate"))
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

fn upnp_add(
    gw: &igd_next::Gateway,
    proto: PortMappingProtocol,
    port: u16,
    local: IpAddr,
) -> Result<(), String> {
    let target = SocketAddr::new(local, port);
    match gw.add_port(proto, port, target, LEASE_SECS, "Zogmate") {
        Ok(()) => Ok(()),
        // Certaines box n'acceptent que des redirections permanentes.
        Err(AddPortError::OnlyPermanentLeasesSupported) => gw
            .add_port(proto, port, target, 0, "Zogmate")
            .map_err(|e| e.to_string()),
        Err(AddPortError::PortInUse) => {
            // Reste d'une session précédente (autre adresse locale) : on remplace.
            let _ = gw.remove_port(proto, port);
            gw.add_port(proto, port, target, LEASE_SECS, "Zogmate")
                .map_err(|e| format!("port déjà redirigé vers un autre appareil ({e})"))
        }
        Err(e) => Err(e.to_string()),
    }
}

fn upnp_map(
    local: IpAddr,
    target: Option<Ipv4Addr>,
    port: u16,
    tcp_port: Option<u16>,
    wanted: Wanted,
) -> Result<Mapping, String> {
    let gw = upnp_search(local, target)?;
    let outside = upnp_open(&gw, port, local, wanted)
        .map_err(|e| format!("la box a refusé l'ouverture du port ({e})"))?;
    let tcp = tcp_port.is_some_and(|p| upnp_add(&gw, PortMappingProtocol::TCP, p, local).is_ok());
    Ok(Mapping {
        method: Method::Upnp,
        external_ip: gw.get_external_ip().ok(),
        local_ip: local,
        port: outside,
        tcp,
    })
}

// --- NAT-PMP (RFC 6886) ----------------------------------------------------

fn natpmp_request(gw: Ipv4Addr, req: &[u8], want: usize) -> Option<Vec<u8>> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect((gw, 5351)).ok()?;
    let mut buf = [0u8; 32];
    for wait in [250u64, 500, 1000] {
        sock.set_read_timeout(Some(Duration::from_millis(wait)))
            .ok()?;
        sock.send(req).ok()?;
        if let Ok(n) = sock.recv(&mut buf)
            && n >= want
            && buf[0] == 0
            && buf[1] == req[1] | 0x80
        {
            // Code de résultat : 0 = succès.
            if u16::from_be_bytes([buf[2], buf[3]]) != 0 {
                return None;
            }
            return Some(buf[..n].to_vec());
        }
    }
    None
}

/// Demande `outside` vers `port` et renvoie le numéro que la box a donné.
fn natpmp_add(gw: Ipv4Addr, tcp: bool, port: u16, outside: u16, lifetime: u32) -> Option<u16> {
    let mut req = vec![0u8, if tcp { 2 } else { 1 }, 0, 0];
    req.extend_from_slice(&port.to_be_bytes());
    req.extend_from_slice(&outside.to_be_bytes());
    req.extend_from_slice(&lifetime.to_be_bytes());
    natpmp_request(gw, &req, 16).map(|r| u16::from_be_bytes([r[10], r[11]]))
}

fn natpmp_map(
    local: IpAddr,
    gw: Ipv4Addr,
    port: u16,
    tcp_port: Option<u16>,
    wanted: Wanted,
) -> Result<Mapping, String> {
    // La box peut attribuer un autre numéro que celui demandé.
    let outside = natpmp_add(gw, false, port, wanted.port, LEASE_SECS)
        .filter(|got| wanted.or_any || *got == wanted.port)
        .ok_or("pas de réponse NAT-PMP")?;
    let tcp = tcp_port.is_some_and(|p| natpmp_add(gw, true, p, p, LEASE_SECS) == Some(p));
    let external_ip = natpmp_request(gw, &[0, 0], 12)
        .map(|r| IpAddr::V4(Ipv4Addr::new(r[8], r[9], r[10], r[11])));
    Ok(Mapping {
        method: Method::NatPmp,
        external_ip,
        local_ip: local,
        port: outside,
        tcp,
    })
}

/// Tente d'ouvrir le port UDP (et le port TCP du client web s'il est donné).
/// Bloquant : quelques secondes au plus.
pub fn map_port(port: u16, tcp_port: Option<u16>) -> Result<Mapping, String> {
    let wanted = Wanted {
        port,
        or_any: false,
    };
    map(port, tcp_port, wanted)
}

/// Ouvre le port UDP d'un salon d'appels, de préférence sous le numéro
/// `outside`. S'il est pris (un autre PC de la maison), la box en donne un
/// autre : l'annuaire dira lequel aux amis. Bloquant.
pub fn map_lounge(port: u16, outside: u16) -> Result<Mapping, String> {
    let wanted = Wanted {
        port: outside,
        or_any: true,
    };
    map(port, None, wanted)
}

fn map(port: u16, tcp_port: Option<u16>, wanted: Wanted) -> Result<Mapping, String> {
    let local = local_ip_towards("1.1.1.1:53".parse().unwrap()).ok_or("pas de réseau")?;
    let IpAddr::V4(local4) = local else {
        return Err("réseau IPv6 seul".into());
    };
    let mut errors = Vec::new();
    match upnp_map(local, None, port, tcp_port, wanted) {
        Ok(m) => return Ok(m),
        Err(e) => errors.push(format!("UPnP : {e}")),
    }
    let gateways = gateway_candidates(local4);
    for gw in &gateways {
        match upnp_map(local, Some(*gw), port, tcp_port, wanted) {
            Ok(m) => return Ok(m),
            Err(e) => errors.push(format!("UPnP direct {gw} : {e}")),
        }
    }
    for gw in &gateways {
        match natpmp_map(local, *gw, port, tcp_port, wanted) {
            Ok(m) => return Ok(m),
            Err(e) => errors.push(format!("NAT-PMP {gw} : {e}")),
        }
    }
    Err(errors.join(" ; "))
}

/// Tâche de fond : renouvelle le bail, ou réessaie tant que l'ouverture a
/// échoué (l'utilisateur peut activer UPnP sur sa box sans relancer le serveur).
pub async fn keep_alive(port: u16, tcp_port: Option<u16>, mut mapped: bool) {
    loop {
        let wait = if mapped { LEASE_SECS as u64 / 3 } else { 90 };
        tokio::time::sleep(Duration::from_secs(wait)).await;
        let res = tokio::task::spawn_blocking(move || map_port(port, tcp_port)).await;
        match res {
            Ok(Ok(m)) => {
                if !mapped {
                    let ip = m
                        .external_ip
                        .map(|ip| format!(" Adresse à donner à tes amis : {ip}"))
                        .unwrap_or_default();
                    println!(
                        "\n  Port ouvert automatiquement sur la box ({}).{ip}\n",
                        m.method.label()
                    );
                }
                mapped = true;
            }
            Ok(Err(e)) => {
                tracing::debug!("ouverture du port : {e}");
                mapped = false;
            }
            Err(_) => {}
        }
    }
}

/// Retire les redirections à l'arrêt du serveur qui écoute sur `port`.
pub fn unmap_port(port: u16, tcp_port: Option<u16>, mapping: &Mapping) {
    let Some(local) = local_ip_towards("1.1.1.1:53".parse().unwrap()) else {
        return;
    };
    let IpAddr::V4(local4) = local else { return };
    match mapping.method {
        Method::Upnp => {
            let gw = upnp_search(local, None).ok().or_else(|| {
                gateway_candidates(local4)
                    .into_iter()
                    .find_map(|g| upnp_search(local, Some(g)).ok())
            });
            if let Some(gw) = gw {
                let _ = gw.remove_port(PortMappingProtocol::UDP, mapping.port);
                if let Some(p) = tcp_port {
                    let _ = gw.remove_port(PortMappingProtocol::TCP, p);
                }
            }
        }
        Method::NatPmp => {
            for gw in gateway_candidates(local4) {
                natpmp_add(gw, false, port, 0, 0);
                if let Some(p) = tcp_port {
                    natpmp_add(gw, true, p, 0, 0);
                }
            }
        }
    }
}

// --- Adresse publique (STUN) -----------------------------------------------

/// Demande à un serveur STUN l'adresse publique vue depuis Internet.
/// Sert à afficher l'adresse à partager et à détecter les connexions sans
/// adresse publique propre (4G/5G, certains opérateurs fibre).
pub fn public_ip(stun_server: &str) -> Option<IpAddr> {
    use std::net::ToSocketAddrs;
    let addr = stun_server.to_socket_addrs().ok()?.find(|a| a.is_ipv4())?;
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.set_read_timeout(Some(Duration::from_millis(1200)))
        .ok()?;
    let mut txid = [0u8; 12];
    getrandom::fill(&mut txid).ok()?;
    let req = stun_packet(STUN_REQUEST, &txid);
    for _ in 0..2 {
        sock.send_to(&req, addr).ok()?;
        let mut buf = [0u8; 512];
        if let Ok((n, _)) = sock.recv_from(&mut buf)
            && let Some(seen) = parse_stun(&buf[..n], &txid)
        {
            return Some(seen.ip());
        }
    }
    None
}

const STUN_COOKIE: [u8; 4] = [0x21, 0x12, 0xA4, 0x42];
pub(crate) const STUN_REQUEST: u16 = 0x0001;
pub(crate) const STUN_ANSWER: u16 = 0x0101;
/// Message STUN sans réponse attendue : sert à percer une box.
pub(crate) const STUN_INDICATION: u16 = 0x0011;

/// Message STUN sans attribut.
pub(crate) fn stun_packet(kind: u16, txid: &[u8; 12]) -> [u8; 20] {
    let mut out = [0u8; 20];
    out[..2].copy_from_slice(&kind.to_be_bytes());
    out[4..8].copy_from_slice(&STUN_COOKIE);
    out[8..].copy_from_slice(txid);
    out
}

/// Type et numéro d'un message STUN ; `None` si c'est autre chose. Un paquet
/// QUIC ne peut pas être pris pour un message STUN : ses deux premiers bits ne
/// sont jamais nuls.
pub(crate) fn stun_head(msg: &[u8]) -> Option<(u16, [u8; 12])> {
    if msg.len() < 20 || msg[0] & 0xC0 != 0 || msg[4..8] != STUN_COOKIE {
        return None;
    }
    let txid = msg[8..20].try_into().ok()?;
    Some((u16::from_be_bytes([msg[0], msg[1]]), txid))
}

/// Adresse et port annoncés par un serveur STUN.
pub(crate) fn parse_stun(msg: &[u8], txid: &[u8; 12]) -> Option<SocketAddr> {
    if stun_head(msg)? != (STUN_ANSWER, *txid) {
        return None;
    }
    let mut i = 20;
    while i + 4 <= msg.len() {
        let ty = u16::from_be_bytes([msg[i], msg[i + 1]]);
        let len = u16::from_be_bytes([msg[i + 2], msg[i + 3]]) as usize;
        let val = msg.get(i + 4..i + 4 + len)?;
        // XOR-MAPPED-ADDRESS, IPv4.
        if ty == 0x0020 && len >= 8 && val[1] == 0x01 {
            let ip = Ipv4Addr::new(val[4] ^ 0x21, val[5] ^ 0x12, val[6] ^ 0xA4, val[7] ^ 0x42);
            let port = u16::from_be_bytes([val[2] ^ 0x21, val[3] ^ 0x12]);
            return Some(SocketAddr::new(ip.into(), port));
        }
        i += 4 + len.div_ceil(4) * 4;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_print_gateway() {
        let text = "\
IPv4 Table de routage
===========================================================================
Itinéraires actifs :
Destination réseau    Masque réseau  Adr. passerelle   Adr. interface Métrique
          0.0.0.0          0.0.0.0     192.168.56.1    192.168.56.10     80
          0.0.0.0          0.0.0.0    192.168.1.254     192.168.1.42     25
===========================================================================";
        assert_eq!(
            parse_route_print(text),
            Some(Ipv4Addr::new(192, 168, 1, 254))
        );
    }

    #[test]
    fn stun_xor_mapped() {
        let txid = [7u8; 12];
        let mut msg = vec![0x01, 0x01, 0x00, 0x0c, 0x21, 0x12, 0xA4, 0x42];
        msg.extend_from_slice(&txid);
        msg.extend_from_slice(&[0x00, 0x20, 0x00, 0x08, 0x00, 0x01, 0x00, 0x00]);
        msg.extend_from_slice(&[203 ^ 0x21, 0x12, 113 ^ 0xA4, 9 ^ 0x42]);
        assert_eq!(
            parse_stun(&msg, &txid),
            Some(SocketAddr::from(([203, 0, 113, 9], 0x2112)))
        );
    }

    #[test]
    fn stun_and_quic_are_told_apart() {
        let txid = [7u8; 12];
        let mut packet = stun_packet(STUN_INDICATION, &txid);
        assert_eq!(stun_head(&packet), Some((STUN_INDICATION, txid)));
        // En-têtes QUIC, court puis long.
        for first in [0x40, 0xC0] {
            packet[0] = first;
            assert_eq!(stun_head(&packet), None);
        }
    }

    #[test]
    fn candidates_include_usual_addresses() {
        let c = gateway_candidates(Ipv4Addr::new(192, 168, 1, 42));
        assert!(c.contains(&Ipv4Addr::new(192, 168, 1, 1)));
        assert!(c.contains(&Ipv4Addr::new(192, 168, 1, 254)));
    }
}

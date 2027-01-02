//! Détour par la passerelle web, pour les serveurs qui tournent sur sa machine.
//!
//! Sans nom de domaine à lui, un serveur n'a qu'un certificat fait maison : le
//! navigateur qui ouvre `https://adresse:9987` affiche un avertissement. Le même
//! serveur s'ouvre sans rien de tel depuis la passerelle, à
//! `https://app.zogmate.com/?s=adresse:9987`.
//!
//! La passerelle relaie tout ce que fait le visiteur, et le voit en clair. On n'y
//! envoie donc que ceux d'un serveur installé sur la même machine qu'elle : le VPS
//! du projet, avec les serveurs offerts. Rien à régler, et les autres serveurs
//! gardent leurs visiteurs.

use crate::gateway::is_public;
use crate::visitor::{Gateways, OFFICIAL_GATEWAYS};
use std::net::IpAddr;
use std::sync::LazyLock;

/// Fins de noms qui ne mènent nulle part depuis Internet.
const LOCAL_ENDS: [&str; 7] = [
    "local",
    "localhost",
    "lan",
    "home",
    "internal",
    "intranet",
    "arpa",
];

/// Cette adresse est-elle celle de la machine qui porte la passerelle ?
pub async fn beside_gateway(ip: IpAddr) -> bool {
    static GATEWAY: LazyLock<Gateways> =
        LazyLock::new(|| Gateways::new(&[OFFICIAL_GATEWAYS[0].to_string()]));
    beside(&GATEWAY, ip).await
}

async fn beside(gateway: &Gateways, ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    // Chez soi, l'adresse est privée : inutile de chercher celle de la passerelle.
    is_public(ip) && gateway.holds(ip).await
}

/// Lien vers ce serveur par la passerelle. `host` : ce que le navigateur a demandé,
/// avec ou sans port (`default_port` sinon). `None` si elle ne peut pas l'atteindre.
pub fn link(host: &str, default_port: u16) -> Option<String> {
    let (name, port) = split(host.trim(), default_port)?;
    let reachable = match name.trim_matches(['[', ']']).parse::<IpAddr>() {
        Ok(ip) => is_public(ip),
        Err(_) => is_public_name(name),
    };
    // Seuls des caractères sûrs arrivent ici : il ne reste qu'à coder ceux-ci.
    let target = format!("{name}:{port}")
        .replace('[', "%5B")
        .replace(']', "%5D")
        .replace(':', "%3A");
    reachable.then(|| format!("https://{}/?s={target}", OFFICIAL_GATEWAYS[0]))
}

/// Nom et port, l'IPv6 restant entre crochets.
fn split(host: &str, default_port: u16) -> Option<(&str, u16)> {
    let after = host.rfind(']').map_or(0, |end| end + 1);
    match host[after..].rfind(':') {
        Some(at) => Some((&host[..after + at], host[after + at + 1..].parse().ok()?)),
        None => Some((host, default_port)),
    }
}

fn is_public_name(name: &str) -> bool {
    let label = |l: &str| {
        !l.is_empty()
            && l.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    name.len() <= 190
        && name.split('.').all(label)
        && name.rsplit_once('.').is_some_and(|(_, end)| {
            end.bytes().any(|b| b.is_ascii_alphabetic())
                && !LOCAL_ENDS.iter().any(|l| end.eq_ignore_ascii_case(l))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_machine_of_the_gateway_counts() {
        let gateway = Gateways::new(&["82.64.1.2".into(), "192.168.1.4".into()]);
        for (ip, expected) in [
            ("82.64.1.2", true),
            ("::ffff:82.64.1.2", true),
            ("82.64.1.3", false),
            ("192.168.1.4", false),
            ("127.0.0.1", false),
        ] {
            assert_eq!(
                beside(&gateway, ip.parse().unwrap()).await,
                expected,
                "{ip}"
            );
        }
    }

    #[test]
    fn a_public_server_goes_through_the_gateway() {
        for (host, port, target) in [
            ("zm.zogma.club:9988", 443, "zm.zogma.club%3A9988"),
            ("vocal.exemple.fr", 443, "vocal.exemple.fr%3A443"),
            ("82.64.1.2:9987", 443, "82.64.1.2%3A9987"),
            ("[2a01:e0a::1]:9987", 443, "%5B2a01%3Ae0a%3A%3A1%5D%3A9987"),
            ("[2a01:e0a::1]", 80, "%5B2a01%3Ae0a%3A%3A1%5D%3A80"),
        ] {
            let expected = format!("https://app.zogmate.com/?s={target}");
            assert_eq!(link(host, port), Some(expected), "{host}");
        }
    }

    #[test]
    fn what_the_gateway_cannot_reach_stays_here() {
        for host in [
            "",
            "localhost:9987",
            "monpc:9987",
            "monpc.local:9987",
            "nas.home.arpa",
            "192.168.1.4:9988",
            "127.0.0.1:9987",
            "100.64.3.2:9987",
            "[::1]:9987",
            "[fe80::1]:9987",
            "a.fr:port",
            "a.fr/?x=1",
            "a.fr\"><script>",
        ] {
            assert_eq!(link(host, 443), None, "{host}");
        }
    }
}

//! Alias d'un serveur : rejoindre `exemple.fr` quand le serveur écoute sur
//! `vocal.exemple.fr:9988`.
//!
//! Le propriétaire du domaine ajoute chez lui un enregistrement DNS « SRV » qui
//! donne la vraie adresse et le port :
//!
//! ```text
//! _zogmate._udp.exemple.fr.  SRV  0 0 9988 vocal.exemple.fr.
//! ```
//!
//! Sans lui, rien ne change : le nom est celui de la machine, sur le port habituel.

use hickory_resolver::TokioResolver;
use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::proto::rr::{RData, RecordType, rdata::SRV};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

/// Un DNS qui ne répond pas ne doit pas empêcher d'essayer le port habituel.
const PATIENCE: Duration = Duration::from_secs(3);
/// Domaines essayés au-dessus d'une adresse.
const MOST_PARENTS: usize = 4;

/// Adresse et port que désigne `host`, un nom de domaine tapé sans port.
/// `None` : ce n'est pas un alias.
pub async fn find(host: &str) -> Option<(String, u16)> {
    let host = host.trim_end_matches('.');
    if !host.contains('.') || host.parse::<IpAddr>().is_ok() {
        return None;
    }
    // Refait à chaque fois : l'ordinateur a pu changer de réseau, donc de DNS.
    let resolver = resolver()
        .inspect_err(|e| tracing::debug!("alias : réglages DNS illisibles : {e:#}"))
        .ok()?;
    // Le point final évite que le système ajoute son propre domaine.
    let question = resolver.lookup(format!("_zogmate._udp.{host}."), RecordType::SRV);
    let answer = match tokio::time::timeout(PATIENCE, question).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(e)) => {
            tracing::debug!("alias : rien pour {host} ({e})");
            return None;
        }
        Err(_) => {
            tracing::debug!("alias : le DNS ne répond pas pour {host}");
            return None;
        }
    };
    best(answer.answers().iter().filter_map(|r| match &r.data {
        RData::SRV(srv) => Some(srv),
        _ => None,
    }))
}

/// La machine que désigne `host` quand on a tapé aussi le port : un nom qui n'est
/// qu'un alias n'a pas d'adresse à lui. Le port doit être celui de l'alias.
pub async fn at_port(host: &str, port: u16) -> Option<String> {
    let (target, real) = find(host).await?;
    (real == port).then_some(target)
}

/// Le nom de domaine qui suffit pour rejoindre `address` : « zogma.club » pour
/// « zm.zogma.club:9988 ». On essaie les domaines au-dessus, du plus court au plus
/// long ; il doit mener à la même machine, au même port.
pub async fn shorter(address: &str) -> Option<String> {
    let (host, port) = match address.trim().rsplit_once(':') {
        Some((host, port)) => (host, Some(port.parse::<u16>().ok()?)),
        None => (address.trim(), None),
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let domain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.' || b == b'_';
    if !host.contains('.') || !host.bytes().all(domain) || host.parse::<IpAddr>().is_ok() {
        return None;
    }
    let (at, to) = match port {
        Some(port) => (host.clone(), port),
        None => find(&host)
            .await
            .unwrap_or((host.clone(), zogmate_proto::DEFAULT_PORT)),
    };
    let starts = std::iter::once(0).chain(host.match_indices('.').map(|(i, _)| i + 1));
    let mut names: Vec<&str> = starts.map(|i| &host[i..]).collect();
    // Le dernier morceau (« club ») n'est le domaine de personne.
    names.pop();
    // Sans port, l'adresse est déjà son propre nom court.
    names.retain(|n| port.is_some() || *n != host);
    for name in names.into_iter().rev().take(MOST_PARENTS) {
        if let Some((target, port)) = find(name).await
            && port == to
            && (target == at || same_machine(&target, &at).await)
        {
            return Some(name.to_string());
        }
    }
    None
}

async fn same_machine(a: &str, b: &str) -> bool {
    let (a, b) = tokio::join!(
        tokio::net::lookup_host((a, 0)),
        tokio::net::lookup_host((b, 0))
    );
    let (Ok(a), Ok(b)) = (a, b) else {
        return false;
    };
    let b: Vec<SocketAddr> = b.collect();
    a.into_iter().any(|a| b.contains(&a))
}

/// Le plus prioritaire (le plus petit numéro), puis le plus lourd.
fn best<'a>(records: impl Iterator<Item = &'a SRV>) -> Option<(String, u16)> {
    let srv = records.min_by_key(|s| (s.priority, std::cmp::Reverse(s.weight)))?;
    let host = srv.target.to_ascii();
    let host = host.trim_end_matches('.');
    // Une cible vide (« . ») veut dire « pas de serveur ici ».
    (!host.is_empty() && srv.port != 0).then(|| (host.to_ascii_lowercase(), srv.port))
}

/// `ZOGMATE_DNS` (adresse et port) remplace le DNS du système, pour les essais.
fn resolver() -> anyhow::Result<TokioResolver> {
    let custom = std::env::var("ZOGMATE_DNS")
        .ok()
        .and_then(|v| v.parse::<SocketAddr>().ok());
    let builder = match custom {
        Some(at) => {
            let mut server = NameServerConfig::udp(at.ip());
            for c in &mut server.connections {
                c.port = at.port();
            }
            let config = ResolverConfig::from_name_servers(vec![server]);
            TokioResolver::builder_with_config(config, TokioRuntimeProvider::default())
        }
        None => TokioResolver::builder_tokio()?,
    };
    Ok(builder.build()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hickory_resolver::proto::rr::Name;

    fn srv(priority: u16, weight: u16, port: u16, target: &str) -> SRV {
        SRV::new(priority, weight, port, Name::from_ascii(target).unwrap())
    }

    #[test]
    fn the_preferred_record_wins() {
        let list = [
            srv(10, 0, 1, "secours.exemple.fr."),
            srv(0, 1, 2, "leger.exemple.fr."),
            srv(0, 5, 9988, "Vocal.exemple.fr."),
        ];
        assert_eq!(best(list.iter()), Some(("vocal.exemple.fr".into(), 9988)));
        assert_eq!(best([].iter()), None);
        assert_eq!(best([srv(0, 0, 9988, ".")].iter()), None);
        assert_eq!(best([srv(0, 0, 0, "a.fr.")].iter()), None);
    }

    #[tokio::test]
    async fn only_domains_are_looked_up() {
        for host in ["localhost", "monpc", "192.168.1.4", "::1", ""] {
            assert_eq!(find(host).await, None, "{host}");
        }
    }
}

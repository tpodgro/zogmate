//! Adresse réelle d'un visiteur du client web.
//!
//! Un navigateur qui passe par la passerelle web arrive au serveur avec
//! l'adresse de la passerelle. Sans précaution, une limite par adresse ou un
//! bannissement toucherait donc tous ses visiteurs à la fois.
//!
//! La passerelle annonce l'adresse du visiteur dans [`HEADER`]. N'importe qui
//! peut envoyer cet en-tête : le serveur ne s'y fie que s'il vient de la même
//! machine ou d'une passerelle déclarée dans `trusted_gateways`.

use std::collections::HashSet;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// En-tête par lequel la passerelle annonce l'adresse du visiteur.
pub const HEADER: &str = "X-Zogmate-Visitor";
/// Valeur envoyée quand la passerelle ne connaît pas cette adresse.
pub const UNKNOWN: &str = "unknown";
/// Passerelle publique du projet, sous ses deux noms, reconnue d'office par tous les serveurs.
/// Pour s'en passer : `trusted_gateways = []` dans la configuration.
pub const OFFICIAL_GATEWAYS: [&str; 2] = ["app.zogmate.com", "zogmate.zogma.club"];
/// Durée pendant laquelle l'adresse d'un nom de domaine déclaré est gardée.
const NAMES_CACHE: Duration = Duration::from_secs(300);
/// Passerelles non déclarées signalées au journal, au maximum.
const MAX_REPORTED: usize = 16;

/// D'où vient un visiteur, du point de vue du serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// Adresse comptée par la limite de connexions.
    pub ip: IpAddr,
    /// Adresse retenue si on bannit ce visiteur. `None` : l'adresse est
    /// partagée ou locale, seule son identité est bannie.
    pub ban: Option<String>,
}

/// Clé de regroupement d'une adresse pour les limites et bannissements : une
/// IPv4 entière, ou le préfixe /64 d'une IPv6. Un fournisseur attribue en
/// général un /64 complet à un abonné : le viser en entier empêche de
/// contourner une limite ou un bannissement en changeant d'adresse dans ce
/// bloc.
pub fn net_key(ip: IpAddr) -> String {
    match home(ip) {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(net) => format!("{net}/64"),
    }
}

/// Le foyer d'où vient cette adresse : l'IPv4 elle-même, ou le début du /64.
pub fn home(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => std::net::Ipv6Addr::from_bits(v6.to_bits() >> 64 << 64).into(),
        v4 => v4,
    }
}

impl Origin {
    /// Visiteur connecté directement au serveur.
    pub fn direct(ip: IpAddr) -> Self {
        let ip = ip.to_canonical();
        Self {
            ip,
            // On ne bannit jamais l'adresse locale (ce serait bannir l'hôte).
            // Pour une IPv6, on retient le /64 plutôt que l'adresse exacte.
            ban: (!ip.is_loopback()).then(|| net_key(ip)),
        }
    }

    /// Visiteur annoncé par une passerelle à l'adresse `gateway`.
    fn relayed(gateway: IpAddr, claimed: &str, trusted: bool) -> Self {
        let gateway = gateway.to_canonical();
        match (parse_address(claimed), trusted) {
            (Some(visitor), true) => Self::direct(visitor),
            // Adresse non vérifiée : elle distingue les visiteurs de cette
            // passerelle, sans pouvoir faire bannir quelqu'un d'autre.
            (Some(visitor), false) => Self {
                ip: gateway,
                ban: Some(format!("{visitor} via {gateway}")),
            },
            (None, _) => Self {
                ip: gateway,
                ban: None,
            },
        }
    }
}

/// Lit une adresse IP, avec ou sans port (`1.2.3.4`, `1.2.3.4:80`, `[::1]:80`).
pub fn parse_address(text: &str) -> Option<IpAddr> {
    let text = text.trim();
    text.parse::<IpAddr>()
        .ok()
        .or_else(|| text.parse::<SocketAddr>().ok().map(|a| a.ip()))
        .or_else(|| {
            text.strip_prefix('[')?
                .strip_suffix(']')?
                .parse::<IpAddr>()
                .ok()
        })
        .map(|ip| ip.to_canonical())
}

/// Passerelles dont le serveur croit les annonces.
pub struct Gateways {
    ips: Vec<IpAddr>,
    names: Vec<String>,
    resolved: Mutex<Option<(Instant, Vec<IpAddr>)>>,
    reported: Mutex<HashSet<IpAddr>>,
}

impl Gateways {
    /// `declared` : adresses IP ou noms de domaine.
    pub fn new(declared: &[String]) -> Self {
        let mut ips = Vec::new();
        let mut names = Vec::new();
        for entry in declared.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
            match parse_address(entry) {
                Some(ip) => ips.push(ip),
                None => names.push(entry.to_string()),
            }
        }
        Self {
            ips,
            names,
            resolved: Mutex::new(None),
            reported: Mutex::new(HashSet::new()),
        }
    }

    /// Origine d'une connexion venue de `remote`, reçue sur l'adresse `local`,
    /// et annonçant `claimed` si elle passe par une passerelle.
    pub async fn origin(
        &self,
        remote: IpAddr,
        local: Option<IpAddr>,
        claimed: Option<&str>,
    ) -> Origin {
        let Some(claimed) = claimed else {
            return Origin::direct(remote);
        };
        let remote = remote.to_canonical();
        let trusted = self.trusts(remote, local).await;
        if !trusted {
            self.report(remote);
        }
        Origin::relayed(remote, claimed, trusted)
    }

    pub(crate) async fn trusts(&self, remote: IpAddr, local: Option<IpAddr>) -> bool {
        // Même machine : la passerelle joint le serveur par son adresse
        // publique, qui est alors aussi l'adresse de départ.
        remote.is_loopback()
            || local.is_some_and(|l| l.to_canonical() == remote)
            || self.holds(remote).await
    }

    /// Est-ce l'adresse d'une de ces passerelles ?
    pub(crate) async fn holds(&self, ip: IpAddr) -> bool {
        self.ips.contains(&ip) || self.named().await.contains(&ip)
    }

    /// Adresses actuelles des noms de domaine déclarés.
    async fn named(&self) -> Vec<IpAddr> {
        if self.names.is_empty() {
            return Vec::new();
        }
        let cached = self
            .resolved
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some((at, ips)) = &cached
            && at.elapsed() < NAMES_CACHE
        {
            return ips.clone();
        }
        let mut ips = Vec::new();
        for name in &self.names {
            let lookup = tokio::net::lookup_host((name.as_str(), 0));
            match tokio::time::timeout(Duration::from_secs(3), lookup).await {
                Ok(Ok(found)) => ips.extend(found.map(|a| a.ip().to_canonical())),
                _ => tracing::warn!("trusted_gateways : « {name} » est introuvable"),
            }
        }
        // Une panne passagère du DNS ne fait pas oublier les adresses connues.
        if ips.is_empty()
            && let Some((_, known)) = cached
        {
            ips = known;
        }
        *self.resolved.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((Instant::now(), ips.clone()));
        ips
    }

    fn report(&self, gateway: IpAddr) {
        let mut reported = self.reported.lock().unwrap_or_else(|e| e.into_inner());
        if reported.len() < MAX_REPORTED && reported.insert(gateway) {
            tracing::warn!(
                "des visiteurs arrivent par une passerelle web non déclarée ({gateway}) : la \
                 limite par adresse les compte ensemble. Si tu lui fais confiance, ajoute \
                 trusted_gateways = [\"{gateway}\"] à la configuration."
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GATEWAY: &str = "203.0.113.9";
    const SERVER: &str = "198.51.100.1";

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    async fn origin(declared: &[&str], remote: &str, local: &str, claimed: Option<&str>) -> Origin {
        let declared: Vec<String> = declared.iter().map(|s| s.to_string()).collect();
        Gateways::new(&declared)
            .origin(ip(remote), Some(ip(local)), claimed)
            .await
    }

    #[tokio::test]
    async fn declared_gateway_is_believed() {
        for declared in [GATEWAY, " 203.0.113.9 ", "::ffff:203.0.113.9"] {
            let o = origin(&[declared], GATEWAY, SERVER, Some("192.0.2.7")).await;
            assert_eq!(o, Origin::direct(ip("192.0.2.7")), "{declared}");
        }
        let o = origin(&["localhost"], "127.0.0.1", SERVER, Some("192.0.2.7")).await;
        assert_eq!(o.ip, ip("192.0.2.7"));
    }

    #[tokio::test]
    async fn gateway_on_the_same_machine_is_believed() {
        let o = origin(&[], SERVER, SERVER, Some("192.0.2.7")).await;
        assert_eq!(o, Origin::direct(ip("192.0.2.7")));
        let o = origin(&[], "::ffff:127.0.0.1", SERVER, Some("2001:db8::5")).await;
        assert_eq!(o, Origin::direct(ip("2001:db8::5")));
    }

    #[tokio::test]
    async fn a_forged_address_changes_nothing_for_others() {
        // Sans confiance : l'adresse réelle reste celle qu'on compte...
        let o = origin(&[], GATEWAY, SERVER, Some("192.0.2.7")).await;
        assert_eq!(o.ip, ip(GATEWAY));
        // ... et bannir ce visiteur ne bannit ni la passerelle, ni la
        // personne dont il a pris l'adresse.
        let ban = o.ban.unwrap();
        assert_ne!(Some(&ban), Origin::direct(ip("192.0.2.7")).ban.as_ref());
        assert_ne!(Some(&ban), Origin::direct(ip(GATEWAY)).ban.as_ref());
        // Un autre visiteur de la même passerelle n'est pas concerné.
        let other = origin(&[], GATEWAY, SERVER, Some("192.0.2.8")).await;
        assert_ne!(Some(ban), other.ban);
    }

    #[tokio::test]
    async fn unknown_visitor_never_bans_the_gateway() {
        for declared in [&[GATEWAY][..], &[]] {
            let o = origin(declared, GATEWAY, SERVER, Some(UNKNOWN)).await;
            assert_eq!(o.ip, ip(GATEWAY));
            assert_eq!(o.ban, None);
        }
    }

    #[tokio::test]
    async fn direct_visitor() {
        let o = origin(&[GATEWAY], "192.0.2.7", SERVER, None).await;
        assert_eq!(o, Origin::direct(ip("192.0.2.7")));
        assert_eq!(o.ban.as_deref(), Some("192.0.2.7"));
        assert_eq!(Origin::direct(ip("127.0.0.1")).ban, None);
    }

    #[test]
    fn addresses() {
        assert_eq!(parse_address(" 192.0.2.7 "), Some(ip("192.0.2.7")));
        assert_eq!(parse_address("192.0.2.7:443"), Some(ip("192.0.2.7")));
        assert_eq!(parse_address("[2001:db8::5]:443"), Some(ip("2001:db8::5")));
        assert_eq!(parse_address("[2001:db8::5]"), Some(ip("2001:db8::5")));
        assert_eq!(parse_address("::ffff:192.0.2.7"), Some(ip("192.0.2.7")));
        assert_eq!(parse_address(UNKNOWN), None);
        assert_eq!(parse_address(""), None);
    }
}

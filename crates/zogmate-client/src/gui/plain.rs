//! Les erreurs dites simplement : ce qui s'est passé et quoi faire. Le détail
//! technique reste à portée de main, sans être la première chose qu'on lit.

use super::i18n::{self, tr};
use super::theme::pal;
use eframe::egui::{self, RichText};
use zogmate_client::net;
use zogmate_server::names;

/// Une erreur à montrer.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Problem {
    pub text: String,
    /// Message d'origine, pour qui veut comprendre ou demander de l'aide.
    pub detail: Option<String>,
}

impl From<String> for Problem {
    fn from(text: String) -> Self {
        Self { text, detail: None }
    }
}

impl From<&str> for Problem {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

/// Ce qu'on a pu coller avec l'adresse : une invitation entière, un lien
/// « zogmate:// », des espaces. Il n'en reste que l'adresse.
pub fn find_address(pasted: &str) -> String {
    if let Some(address) = zogmate_proto::address_in_link(pasted) {
        return address;
    }
    let edges = |c: char| c.is_whitespace() || "«»\"'“”()<>,;.!".contains(c);
    if let Some(name) = pasted
        .split_whitespace()
        .map(|w| w.trim_matches(edges).trim_start_matches("zogmate://"))
        .find(|w| names::parse_code(w).is_some())
    {
        return name.trim_end_matches('/').to_string();
    }
    // Un alias court est donné en lien.
    if let Some(alias) = pasted
        .split_whitespace()
        .filter_map(|w| w.trim_matches(edges).strip_prefix("zogmate://"))
        .find_map(|w| zogmate_proto::alias::clean(w.trim_end_matches('/')))
    {
        return alias;
    }
    // Sans nom publié, l'invitation donne une adresse IP au milieu du texte.
    let numeric = |w: &&str| {
        w.parse::<std::net::IpAddr>().is_ok() || w.parse::<std::net::SocketAddr>().is_ok()
    };
    if let Some(ip) = pasted
        .split_whitespace()
        .map(|w| w.trim_matches(edges))
        .find(numeric)
    {
        return ip.to_string();
    }
    // Ou un nom de domaine. Le dernier : celui du serveur, cité avant, peut
    // aussi en avoir l'air.
    if let Some(host) = pasted
        .split_whitespace()
        .map(|w| {
            w.trim_matches(edges)
                .trim_start_matches("zogmate://")
                .trim_end_matches('/')
        })
        .rfind(|w| is_domain(w))
    {
        return host.to_string();
    }
    pasted
        .trim()
        .trim_start_matches("zogmate://")
        .trim_end_matches('/')
        .to_string()
}

/// Un nom de domaine, avec ou sans port : « vocal.exemple.fr:9988 ». Un lien
/// vers un site n'en est pas un.
fn is_domain(word: &str) -> bool {
    let (host, port) = match word.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (word, None),
    };
    let label = |l: &str| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-');
    port.is_none_or(|p| p.parse::<u16>().is_ok())
        && host.split('.').all(label)
        && host
            .rsplit_once('.')
            .is_some_and(|(_, end)| end.chars().any(char::is_alphabetic))
}

/// L'adresse est-elle entière, à coup sûr ? Un nom avec son code, ou une
/// adresse IP : on peut la vérifier sans attendre la fin de la frappe.
pub fn complete(server: &str) -> bool {
    names::parse_code(server).is_some()
        || server.parse::<std::net::IpAddr>().is_ok()
        || server.parse::<std::net::SocketAddr>().is_ok()
}

/// L'adresse a-t-elle l'air d'un nom de serveur auquel il manque son code ?
fn bare_name(server: &str) -> bool {
    let host = server.split(':').next().unwrap_or(server);
    !server.contains('#') && !host.contains('.') && !server.starts_with('[') && host != "localhost"
}

/// Un nom dont le code, après le « # », n'est pas complet.
pub fn broken_code(server: &str) -> bool {
    server.contains('#') && names::parse_code(server).is_none()
}

pub fn incomplete_code() -> Problem {
    tr("Le code après le # n'est pas complet : il compte 10 lettres et chiffres. Recopie l'adresse en entier.").into()
}

/// Explique pourquoi la connexion à `server` a échoué. `raw` : message du
/// réseau ou du serveur, en français.
pub fn connection(raw: &str, server: &str) -> Problem {
    let text = if raw.contains(net::IDENTITY_CHANGED) {
        // Déjà rédigé pour être lu, et le bouton de confiance s'y accroche.
        return i18n::td(raw).into();
    } else if raw.starts_with("résolution de") || raw.starts_with("aucune adresse") {
        if raw.contains("invalid port value") {
            tr(
                "Cette adresse est mal écrite. Tape seulement le nom du serveur, comme exemple.fr, ou exemple.fr:9988 s'il a un port.",
            )
        } else if bare_name(server) {
            tr(
                "Aucun serveur n'a cet alias. Vérifie-le, ou demande le nom entier, comme MonServeur#K7QF2M9XTB.",
            )
        } else {
            tr(
                "Cette adresse est introuvable. Vérifie qu'elle est bien écrite et que tu es connecté à Internet.",
            )
        }
    } else if raw.starts_with("aucun serveur en ligne sous ce nom") {
        tr(
            "Ce serveur n'est pas en ligne. Demande à la personne qui l'héberge de le démarrer, ou vérifie le code après le #.",
        )
    } else if raw.starts_with("recherche du serveur par son nom")
        || raw.starts_with("recherche de l'alias")
    {
        tr("La recherche du serveur n'a pas abouti. Vérifie ta connexion Internet, puis réessaie.")
    } else if raw.starts_with("pas de réponse")
        || raw.starts_with("injoignable")
        || raw.starts_with("connexion à ")
        || raw.starts_with("le serveur ne répond pas")
    {
        tr(
            "Le serveur ne répond pas. Il est peut-être éteint : demande à la personne qui l'héberge.",
        )
    } else if raw.starts_with("version incompatible") {
        tr("Ta version de Zogmate et celle du serveur ne vont pas ensemble. Mets les deux à jour.")
    } else if raw == zogmate_client::glance::TOO_OLD {
        // Rien à en dire de plus.
        return tr(
            "Ce serveur n'est pas encore à jour : on ne peut pas voir ses canaux sans y entrer.",
        )
        .into();
    } else if raw == zogmate_client::session::NO_DESK {
        return tr(
            "Ce serveur n'est pas encore à jour : on ne peut pas ouvrir ses réglages sans y entrer.",
        )
        .into();
    } else if raw.contains("mot de passe incorrect") {
        tr("Ce serveur demande un mot de passe, et celui-ci n'est pas le bon.")
    } else {
        return super::capitalize(&i18n::td(raw)).into();
    };
    Problem {
        text: text.into(),
        detail: Some(i18n::td(raw)),
    }
}

/// Le port choisi pour héberger est-il déjà pris ?
pub fn port_taken(raw: &str) -> bool {
    raw.contains("impossible d'écouter sur")
}

/// Explique pourquoi un serveur hébergé n'a pas démarré.
pub fn hosting(raw: &str, port: u16) -> Problem {
    let text = if port_taken(raw) {
        tf!(
            "Le port {} est déjà utilisé sur ce PC, sans doute par un autre serveur Zogmate.",
            port
        )
    } else {
        tr("Le serveur n'a pas pu démarrer.").to_string()
    };
    Problem {
        text,
        detail: Some(i18n::td(raw)),
    }
}

/// L'erreur en rouge, et « Détails » pour déplier le message d'origine.
pub fn show(ui: &mut egui::Ui, problem: &Problem) {
    let p = pal();
    ui.add(egui::Label::new(RichText::new(&problem.text).color(p.red)).wrap());
    if let Some(detail) = &problem.detail {
        egui::CollapsingHeader::new(RichText::new(tr("Détails")).color(p.dim).small())
            .id_salt("details-erreur")
            .show(ui, |ui| {
                let text = RichText::new(detail).color(p.dim).small();
                ui.add(egui::Label::new(text).wrap().selectable(true));
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_in_an_invitation() {
        let code = "MonServeur#K7QF2M9XTB";
        for pasted in [
            code.to_string(),
            format!("  {code}\n"),
            format!("zogmate://{code}/"),
            format!("Rejoins-moi ! Colle ce nom : « {code} ». À tout de suite"),
        ] {
            assert_eq!(find_address(&pasted), code, "{pasted:?}");
        }
        assert_eq!(find_address(" 192.168.1.4:9988 "), "192.168.1.4:9988");
        assert_eq!(find_address("zogmate://a.fr/"), "a.fr");
        // Le lien du site n'est pas l'adresse, et un port seul ne suffit pas.
        let old = "Colle ceci : vocal.exemple.fr\nPour l'installer : https://zogmate.com/";
        assert_eq!(find_address(old), "vocal.exemple.fr");
        assert_eq!(find_address("monpc:9988"), "monpc:9988");
        // Un lien de site à la place de l'adresse.
        assert_eq!(find_address("http://vocal.exemple.fr/"), "vocal.exemple.fr");
    }

    #[test]
    fn plain_words() {
        let raw = "résolution de MonServeur:9987: failed to lookup address information";
        let p = connection(raw, "MonServeur");
        assert!(p.text.contains("MonServeur#K7QF2M9XTB"));
        assert_eq!(p.detail.as_deref(), Some(raw));
        assert!(!connection(raw, "vocal.exemple.fr").text.contains('#'));
        let port = "résolution de a.fr:port: invalid port value";
        assert!(connection(port, "a.fr:port").text.contains("mal écrite"));
        assert!(broken_code("MonServeur#K7Q"));
        assert!(!broken_code("MonServeur#K7QF2M9XTB"));
        assert!(!broken_code("192.168.1.4"));
        // Un motif donné par le serveur se lit déjà tel quel.
        let full = connection("connexion refusée : serveur plein", "a.fr");
        assert_eq!(full.detail, None);
        assert!(
            hosting("impossible d'écouter sur [::]:9987", 9987)
                .text
                .contains("9987")
        );
    }
}

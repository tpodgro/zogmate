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
    let edges = |c: char| c.is_whitespace() || "«»\"'“”()<>,;.!".contains(c);
    if let Some(name) = pasted
        .split_whitespace()
        .map(|w| w.trim_matches(edges).trim_start_matches("zogmate://"))
        .find(|w| names::parse_code(w).is_some())
    {
        return name.trim_end_matches('/').to_string();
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
    pasted
        .trim()
        .trim_start_matches("zogmate://")
        .trim_end_matches('/')
        .to_string()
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
    tr("Le code après le # n'est pas complet : il compte 10 lettres et chiffres. Recopiez l'invitation en entier.").into()
}

/// Explique pourquoi la connexion à `server` a échoué. `raw` : message du
/// réseau ou du serveur, en français.
pub fn connection(raw: &str, server: &str) -> Problem {
    let text = if raw.contains(net::IDENTITY_CHANGED) {
        // Déjà rédigé pour être lu, et le bouton de confiance s'y accroche.
        return i18n::td(raw).into();
    } else if raw.starts_with("résolution de") || raw.starts_with("aucune adresse") {
        if bare_name(server) {
            tr("Ce nom est incomplet. Il se termine par un code, comme MonServeur#K7QF2M9XTB.")
        } else {
            tr(
                "Cette adresse est introuvable. Vérifiez qu'elle est bien écrite et que vous êtes connecté à Internet.",
            )
        }
    } else if raw.starts_with("aucun serveur en ligne sous ce nom") {
        tr(
            "Ce serveur n'est pas en ligne. Demandez à la personne qui l'héberge de le démarrer, ou vérifiez le code après le #.",
        )
    } else if raw.starts_with("recherche du serveur par son nom") {
        tr(
            "La recherche du serveur n'a pas abouti. Vérifiez votre connexion Internet, puis réessayez.",
        )
    } else if raw.starts_with("pas de réponse")
        || raw.starts_with("injoignable")
        || raw.starts_with("connexion à ")
        || raw.starts_with("le serveur ne répond pas")
    {
        tr(
            "Le serveur ne répond pas. Il est peut-être éteint : demandez à la personne qui l'héberge.",
        )
    } else if raw.starts_with("version incompatible") {
        tr(
            "Votre version de Zogmate et celle du serveur ne vont pas ensemble. Mettez les deux à jour.",
        )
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
    }

    #[test]
    fn plain_words() {
        let raw = "résolution de MonServeur:9987: failed to lookup address information";
        let p = connection(raw, "MonServeur");
        assert!(p.text.contains("MonServeur#K7QF2M9XTB"));
        assert_eq!(p.detail.as_deref(), Some(raw));
        assert!(!connection(raw, "vocal.exemple.fr").text.contains('#'));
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

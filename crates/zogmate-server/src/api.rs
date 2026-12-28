//! API publique du serveur, en lecture seule : de quoi afficher son activité
//! sur un site (voir `web/widget.js`), ou la lire depuis un autre programme.
//!
//! * `GET /api/v1/server`   nom, canaux et personnes connectées, en JSON
//!
//! Éteinte tant que `[api] public = true` n'est pas dans la configuration : ce
//! qu'elle dit est lisible par n'importe qui. Elle ne montre ni les canaux
//! privés et ceux qui s'y trouvent, ni les identités, ni les adresses, ni les
//! messages.
//!
//! `/api/v1` ne perd ni ne renomme jamais un champ ; il peut en gagner.

use serde::Serialize;

/// Tout ce qui est sous ce chemin répond en JSON.
pub const PREFIX: &str = "/api/v1/";
pub const SERVER: &str = "server";

/// N'importe quel site peut lire l'API. Elle ne dépend d'aucune session, donc
/// rien de propre au visiteur ne peut fuir. La réponse sert quelques secondes.
pub const HEADERS: &str = "Access-Control-Allow-Origin: *\r\nCache-Control: max-age=5\r\n";
pub const JSON: &str = "application/json; charset=utf-8";

#[derive(Debug, Clone, Serialize)]
pub struct Overview {
    pub name: String,
    /// Personnes visibles, sans les bots.
    pub online: usize,
    /// `null` : sans limite.
    pub max_members: Option<u32>,
    /// Faut-il un mot de passe pour entrer ?
    pub password: bool,
    /// Version de Zogmate.
    pub version: &'static str,
    /// Canaux du premier niveau, dans l'ordre d'affichage.
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Channel {
    pub id: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub topic: String,
    /// Canal textuel : on y écrit, on n'y entre pas.
    pub text_only: bool,
    pub password: bool,
    /// Réservé à certains rôles.
    pub locked: bool,
    pub max_members: Option<u32>,
    pub members: Vec<Member>,
    /// Sous-canaux.
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    /// Change à chaque connexion.
    pub id: u32,
    pub name: String,
    pub channel: u32,
    pub role: Role,
    /// Couleur choisie pour le pseudo (`#rrggbb`).
    pub color: Option<String>,
    pub muted: bool,
    pub deafened: bool,
    /// Partage son écran.
    pub sharing: bool,
    /// Un programme, pas une personne.
    pub bot: bool,
    /// Inactive depuis un moment.
    pub away: bool,
    pub connected_seconds: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Role {
    pub name: String,
    pub color: String,
}

pub fn color(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xff_ffff)
}

/// Corps d'une erreur. `code` est fait pour les programmes et ne change pas.
pub fn error(code: &str, message: &str) -> Vec<u8> {
    serde_json::json!({ "error": code, "message": message })
        .to_string()
        .into_bytes()
}

pub fn disabled() -> Vec<u8> {
    error(
        "api_disabled",
        "l'API publique de ce serveur n'est pas activée ([api] public = true dans sa configuration)",
    )
}

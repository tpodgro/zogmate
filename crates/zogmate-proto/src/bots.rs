//! Bots : des programmes qui se connectent au serveur avec un jeton, et y
//! agissent comme une personne, avec les droits de leur rôle.

use crate::RoleKey;
use serde::{Deserialize, Serialize};

/// Bots au plus sur un serveur.
pub const MAX_BOTS: usize = 50;
/// Début d'un message que reçoit aussi un bot qui ne lit pas tout.
pub const COMMAND_PREFIX: char = '!';
/// Où les bots se connectent, sur le port du client web.
pub const BOT_PATH: &str = "/api/v1/bot";

/// Un bot, tel qu'un administrateur le voit.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BotInfo {
    pub identity: String,
    pub name: String,
    pub role: RoleKey,
    /// Reçoit tous les messages des canaux où il peut entrer. Sinon, seulement
    /// ceux qui lui sont adressés.
    pub reads_all: bool,
    pub online: bool,
}

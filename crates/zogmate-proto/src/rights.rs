//! Droits précis des rôles, et accès réglé canal par canal (protocole 16).
//!
//! Un droit est un bit. Dix d'entre eux existaient avant, dans [`RolePerms`],
//! et y restent : une version plus ancienne continue de les lire et de les
//! régler. Les autres sont gardés à part, rôle par rôle.
use crate::{ChannelId, Role, RoleKey, RolePerms, sanitize_name};
use serde::{Deserialize, Serialize};

/// Ensemble de droits. Moins de 32 bits : une page web les calcule telle quelle.
pub type Rights = u32;

pub const ENTER: Rights = 1;
pub const SPEAK: Rights = 1 << 1;
pub const WRITE: Rights = 1 << 2;
pub const GLOBAL: Rights = 1 << 3;
pub const PRIVATE: Rights = 1 << 4;
pub const UPLOAD: Rights = 1 << 5;
pub const LINKS: Rights = 1 << 6;
pub const REACT: Rights = 1 << 7;
pub const CARDS: Rights = 1 << 8;
pub const SHARE: Rights = 1 << 9;
pub const WATCH: Rights = 1 << 10;
pub const WHISPER: Rights = 1 << 11;
pub const LISTEN: Rights = 1 << 12;
pub const POKE: Rights = 1 << 13;
pub const NICKNAME: Rights = 1 << 14;
/// Créer un canal temporaire.
pub const CREATE: Rights = 1 << 15;
/// Créer, modifier et supprimer tous les canaux.
pub const CHANNELS: Rights = 1 << 16;
/// Modifier et supprimer les canaux temporaires des autres.
pub const TEMPORARY: Rights = 1 << 17;
pub const NO_PASSWORD: Rights = 1 << 18;
pub const NO_LIMIT: Rights = 1 << 19;
/// Écrire là où les messages sont interdits.
pub const NO_SILENCE: Rights = 1 << 20;
pub const MOVE: Rights = 1 << 21;
pub const KICK: Rights = 1 << 22;
pub const BAN: Rights = 1 << 23;
pub const DELETE: Rights = 1 << 24;
pub const PIN: Rights = 1 << 25;
/// Rendre quelqu'un muet sur tout le serveur.
pub const MUZZLE: Rights = 1 << 26;
/// Changer les réglages du serveur (mais pas les rôles).
pub const SERVER: Rights = 1 << 27;
/// Donner des rôles, sans dépasser ses propres droits.
pub const ROLES: Rights = 1 << 28;
/// Entrer malgré le verrou d'un canal. Comme [`NO_PASSWORD`] et [`NO_LIMIT`],
/// il faut aussi une force d'entrée supérieure à la protection du canal.
pub const NO_LOCK: Rights = 1 << 29;
pub const ALL: Rights = (1 << 30) - 1;

/// Droits qui passent outre ce qui ferme un canal.
pub const BYPASS: Rights = NO_PASSWORD | NO_LIMIT | NO_LOCK;
/// Force d'entrée d'un rôle, tant qu'elle n'est pas réglée.
pub const ENTRY_POWER: u8 = 50;

/// Droits qui vivent dans [`RolePerms`].
pub const LEGACY: Rights =
    GLOBAL | UPLOAD | SHARE | POKE | CREATE | CHANNELS | MOVE | KICK | BAN | DELETE;

/// Droits qu'un canal peut accorder ou refuser à un rôle. L'entrée se règle à
/// part, par le verrou.
pub const IN_CHANNEL: Rights =
    SPEAK | WRITE | UPLOAD | LINKS | REACT | CARDS | SHARE | WATCH | LISTEN | DELETE | PIN;

/// Ce qu'un administrateur de canal gagne chez lui. Il n'y a pas les fichiers,
/// les liens ni le partage : créer un canal ne rend pas un droit retiré.
const BOSS: Rights = SPEAK | WRITE | NO_SILENCE | DELETE | PIN;

/// Droits d'un membre qui ne sont pas dans [`RolePerms`].
const MEMBER: Rights =
    ENTER | SPEAK | WRITE | PRIVATE | LINKS | REACT | CARDS | WATCH | WHISPER | LISTEN | NICKNAME;
/// Un canal fermé l'est aussi pour les modérateurs : ni [`NO_PASSWORD`] ni
/// [`NO_LOCK`] ne sont donnés d'office.
const MODERATOR: Rights = MEMBER | TEMPORARY | NO_LIMIT | NO_SILENCE | PIN | MUZZLE;

fn legacy_fields(p: &mut RolePerms) -> [(Rights, &mut bool); 10] {
    [
        (GLOBAL, &mut p.global_chat),
        (UPLOAD, &mut p.upload),
        (SHARE, &mut p.screen_share),
        (POKE, &mut p.poke),
        (CREATE, &mut p.create_channels),
        (CHANNELS, &mut p.manage_channels),
        (MOVE, &mut p.move_users),
        (KICK, &mut p.kick),
        (BAN, &mut p.ban),
        (DELETE, &mut p.delete_messages),
    ]
}

/// Tous les droits d'un rôle. `extra` : ceux réglés à part, s'ils l'ont été.
pub fn of_role(base: Role, mut perms: RolePerms, extra: Option<Rights>) -> Rights {
    if base == Role::Admin {
        return ALL;
    }
    let mut rights = 0;
    for (bit, on) in legacy_fields(&mut perms) {
        if *on {
            rights |= bit;
        }
    }
    let rest = extra.unwrap_or_else(|| {
        let usual = if base == Role::Moderator {
            MODERATOR
        } else {
            MEMBER
        };
        // Avant, épingler allait avec ces deux droits, et gérer les canaux
        // permettait d'écrire partout.
        let pin = if rights & (DELETE | CHANNELS) != 0 {
            PIN
        } else {
            0
        };
        let silence = if rights & CHANNELS != 0 {
            NO_SILENCE
        } else {
            0
        };
        usual & !PIN | pin | silence
    });
    rights | rest & ALL & !LEGACY
}

/// Recopie dans `perms` les droits qui y vivent.
pub fn store_legacy(perms: &mut RolePerms, rights: Rights) {
    for (bit, on) in legacy_fields(perms) {
        *on = rights & bit != 0;
    }
}

/// Personne désignée par son identité, avec le pseudo qu'elle avait alors.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Person {
    pub identity: String,
    pub name: String,
}

/// Ce qu'un canal change aux droits d'un rôle.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoleRule {
    pub role: RoleKey,
    pub allow: Rights,
    pub deny: Rights,
}

/// Accès à un canal, en plus de son mot de passe et de son verrou.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Access {
    /// Administrateurs du canal : ils le règlent, y parlent et y modèrent,
    /// quel que soit leur rôle sur le serveur.
    pub admins: Vec<Person>,
    /// Entrent toujours, malgré le verrou, le mot de passe et le nombre de places.
    pub guests: Vec<Person>,
    /// Bannis du canal en ce moment, même invités. Le serveur la remplit : on
    /// bannit par `ClientMsg::BanFromChannel`. Une application d'avant le
    /// protocole 41 y ajoute qui elle exclut, et qui sort alors une fois.
    pub banned: Vec<Person>,
    pub rules: Vec<RoleRule>,
}

/// L'accès d'un canal, tel qu'il circule.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ChannelAccess {
    pub channel: ChannelId,
    pub access: Access,
}

/// Quelqu'un qui a un rôle sur le serveur, connecté ou non.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Staff {
    pub person: Person,
    pub role: RoleKey,
}

/// Nombre maximal de personnes par liste.
pub const MAX_PEOPLE: usize = 100;

fn has(list: &[Person], identity: &str) -> bool {
    list.iter().any(|p| p.identity == identity)
}

impl Access {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_admin(&self, identity: &str) -> bool {
        has(&self.admins, identity)
    }

    pub fn is_banned(&self, identity: &str) -> bool {
        has(&self.banned, identity)
    }

    /// Entre sans condition : administrateur du canal ou invité.
    pub fn is_welcome(&self, identity: &str) -> bool {
        self.is_admin(identity) || has(&self.guests, identity)
    }

    /// Droits de quelqu'un dans ce canal, à partir de ceux de son rôle.
    pub fn rights(&self, role: RoleKey, identity: &str, rights: Rights) -> Rights {
        if role == Role::Admin as RoleKey {
            return ALL;
        }
        if self.is_admin(identity) {
            return rights | BOSS;
        }
        match self.rules.iter().find(|r| r.role == role) {
            Some(r) => rights & !r.deny | r.allow,
            None => rights,
        }
    }

    /// Remet des valeurs venues du réseau dans leurs bornes. `known` : ce rôle
    /// existe-t-il ?
    pub fn sanitize(&mut self, known: impl Fn(RoleKey) -> bool) {
        let mut seen = std::collections::HashSet::new();
        for list in [&mut self.admins, &mut self.guests, &mut self.banned] {
            list.retain_mut(|p| {
                p.name = sanitize_name(&p.name, 32).unwrap_or_else(|| "?".into());
                valid_identity(&p.identity) && seen.insert(p.identity.clone())
            });
            list.truncate(MAX_PEOPLE);
        }
        let mut roles = std::collections::HashSet::new();
        self.rules.retain_mut(|r| {
            r.allow &= IN_CHANNEL;
            r.deny &= IN_CHANNEL & !r.allow;
            r.role != Role::Admin as RoleKey
                && known(r.role)
                && r.allow | r.deny != 0
                && roles.insert(r.role)
        });
    }
}

pub fn valid_identity(identity: &str) -> bool {
    identity.len() == 64 && identity.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Ce texte contient-il un lien ?
pub fn has_link(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["http://", "https://", "www."]
        .iter()
        .any(|p| lower.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(c: &str) -> Person {
        Person {
            identity: c.repeat(64),
            name: c.into(),
        }
    }

    #[test]
    fn old_settings_keep_their_meaning() {
        let member = of_role(Role::Member, RolePerms::default(), None);
        assert_eq!(member & (ENTER | SPEAK | WRITE), ENTER | SPEAK | WRITE);
        assert_eq!(member & (KICK | PIN | NO_PASSWORD | SERVER), 0);
        let staff = of_role(Role::Moderator, RolePerms::MODERATOR, None);
        assert_eq!(staff & (PIN | BYPASS), PIN | NO_LIMIT);
        assert_eq!(staff & (CHANNELS | SERVER | ROLES), 0);
        // Gérer les canaux donnait le droit d'épingler.
        let perms = RolePerms {
            manage_channels: true,
            ..RolePerms::default()
        };
        assert_ne!(of_role(Role::Member, perms, None) & PIN, 0);
        // Un réglage à part ne touche pas aux droits d'avant.
        let extra = of_role(Role::Member, RolePerms::default(), Some(KICK | PIN));
        assert_eq!(extra & (KICK | PIN | SPEAK | UPLOAD), PIN | UPLOAD);
        assert_eq!(of_role(Role::Admin, RolePerms::default(), Some(0)), ALL);
    }

    #[test]
    fn a_channel_changes_the_rights_of_a_role() {
        let mut access = Access {
            admins: vec![person("a")],
            guests: vec![person("b"), person("a")],
            banned: vec![person("c"), person("xyz")],
            rules: vec![
                RoleRule {
                    role: 1,
                    allow: PIN,
                    deny: SPEAK | KICK | PIN,
                },
                RoleRule {
                    role: 2,
                    allow: 0,
                    deny: SPEAK,
                },
                RoleRule {
                    role: 42,
                    allow: PIN,
                    deny: 0,
                },
            ],
        };
        access.sanitize(|k| k < 2);
        assert_eq!(access.guests, [person("b")]);
        assert_eq!(access.banned, [person("c")]);
        assert_eq!(access.rules.len(), 1);
        let id = "d".repeat(64);
        // Seuls les droits d'un canal s'y changent.
        assert_eq!(access.rights(1, &id, SPEAK | KICK), KICK | PIN);
        assert_eq!(access.rights(0, &id, SPEAK), SPEAK);
        assert_eq!(access.rights(2, &id, ALL), ALL);
        let boss = access.rights(1, &"a".repeat(64), 0);
        assert_eq!(boss, BOSS);
        assert_eq!(boss & (UPLOAD | LINKS | SHARE | KICK), 0);
        assert!(access.is_welcome(&"a".repeat(64)) && access.is_welcome(&"b".repeat(64)));
    }

    #[test]
    fn links_are_found() {
        assert!(has_link("voir HTTPS://a.fr") && has_link("www.a.fr"));
        assert!(!has_link("rien ici : a.fr"));
    }
}

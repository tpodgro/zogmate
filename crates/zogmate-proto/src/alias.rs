//! Alias courts : rejoindre un serveur en tapant « zogma ». Le registre de
//! Zogmate les attribue (voir `zogmate-registre`), le serveur demande le sien,
//! l'application et la passerelle web les suivent.

use serde::{Deserialize, Serialize};

pub const MIN: usize = 3;
pub const MAX: usize = 24;

/// Jours sans activité avant de prévenir, de suspendre, puis de libérer.
pub const WARN_DAYS: u64 = 7;
pub const SUSPEND_DAYS: u64 = 14;
pub const FREE_DAYS: u64 = 30;
/// Un serveur est actif quand au moins autant de personnes y sont passées en une
/// semaine.
pub const PEOPLE: usize = 3;
/// Heures de présence demandées avant d'attribuer un alias, sur la dernière
/// semaine : neuf sur dix.
pub const WEEK_HOURS: u64 = 7 * 24;
pub const HOURS: u64 = WEEK_HOURS * 9 / 10;

/// L'alias écrit comme le registre le range, si c'en est un : des lettres sans
/// accent, des chiffres et des tirets, avec au moins une lettre. Jamais de point
/// ni de port : ce serait une adresse.
pub fn clean(text: &str) -> Option<String> {
    let name = text.trim().to_ascii_lowercase();
    let fits = (MIN..=MAX).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && name.bytes().any(|b| b.is_ascii_lowercase())
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name != "localhost";
    fits.then_some(name)
}

/// Ce qu'un serveur dit au registre, signé avec sa clé.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    pub time: u64,
    pub nonce: String,
    /// L'alias voulu. Rien : le serveur rend le sien.
    pub name: Option<String>,
    /// Secondes depuis que le serveur n'est plus actif : depuis le passage de la
    /// troisième personne la plus récente. Rien : il n'en a pas vu autant.
    pub quiet: Option<u64>,
}

/// Où en est l'alias d'un serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// Réservé, pas encore ouvert. `lively` : assez de monde cette semaine.
    Waiting {
        hours: u64,
        lively: bool,
    },
    Active,
    /// Trop calme : suspendu dans ce nombre de jours.
    Quiet {
        days: u64,
    },
    /// Ne mène plus au serveur, et libéré dans ce nombre de jours.
    Suspended {
        days: u64,
    },
    /// Un autre serveur l'a.
    Taken,
    /// Mal écrit, réservé ou bloqué.
    Refused,
    /// Trop d'alias demandés depuis cette adresse.
    TooMany,
    /// Rendu.
    Free,
}

/// L'alias d'un serveur, pour ceux qui le règlent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub name: Option<String>,
    /// Rien tant que le registre n'a pas répondu.
    pub standing: Option<Standing>,
    /// Le serveur peut en avoir un : il se publie dans l'annuaire.
    pub able: bool,
}

impl Chosen {
    /// L'alias, s'il mène au serveur en ce moment.
    pub fn open(self) -> Option<String> {
        let leads = matches!(
            self.standing,
            Some(Standing::Active | Standing::Quiet { .. })
        );
        self.name.filter(|_| leads)
    }
}

/// Le serveur que désigne un alias : l'empreinte de son certificat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    pub server: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_alias_looks_like() {
        assert_eq!(clean(" Zogma ").as_deref(), Some("zogma"));
        assert_eq!(clean("les-potes2").as_deref(), Some("les-potes2"));
        for no in [
            "",
            "ab",
            "zogma.club",
            "zogma:9988",
            "Nom#CODE",
            "-abc",
            "abc-",
            "12345",
            "été",
            "localhost",
            "::1",
            "deux mots",
            "abcdefghijklmnopqrstuvwxy",
        ] {
            assert_eq!(clean(no), None, "{no}");
        }
    }
}

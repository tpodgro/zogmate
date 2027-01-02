//! Les serveurs prêtés à d'autres groupes sur ce VPS.
//!
//! Le panel n'a aucun droit sur la machine. Il écrit son ordre dans un socket que
//! lui seul ouvre ; derrière, systemd lance `zogmate-offrir` sous un compte à part,
//! sans root, qui ne connaît que ces ordres-là et vérifie tout (deploy/offrir.sh).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Créer et relancer attendent quelques secondes que le serveur démarre.
#[cfg(unix)]
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
/// Une réponse tient largement là-dedans.
#[cfg(unix)]
const ANSWER: u64 = 64 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    List,
    Create {
        id: String,
        name: String,
        places: u32,
        file_mb: u32,
        disk_mb: u32,
        rate_mbps: u32,
    },
    Stop(String),
    Restart(String),
    Places {
        id: String,
        places: u32,
    },
    Delete(String),
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub port: u16,
    /// Ce que dit systemd : `active`, `inactive`, `activating`, `failed`.
    pub state: String,
    pub places: u32,
    pub memory_mb: u64,
    pub disk_max_mb: u64,
    pub sent_mb: u64,
}

pub enum Trouble {
    /// `zogmate-offrir` n'est pas installé, ou pas pour ce panel.
    Missing,
    Down(anyhow::Error),
    /// Ce que l'outil répond, à montrer tel quel.
    Refused(String),
}

impl Order {
    /// Un argument par ligne. Rien si l'un d'eux en contient plusieurs.
    fn lines(&self) -> Option<Vec<String>> {
        let words: Vec<String> = match self {
            Self::List => vec!["etat".into()],
            Self::Create {
                id,
                name,
                places,
                file_mb,
                disk_mb,
                rate_mbps,
            } => [
                "creer",
                id,
                name.trim(),
                "--places",
                &places.to_string(),
                "--fichier",
                &file_mb.to_string(),
                "--disque",
                &disk_mb.to_string(),
                "--debit",
                &rate_mbps.to_string(),
            ]
            .map(String::from)
            .to_vec(),
            Self::Stop(id) => vec!["couper".into(), id.clone()],
            Self::Restart(id) => vec!["relancer".into(), id.clone()],
            Self::Places { id, places } => vec!["places".into(), id.clone(), places.to_string()],
            Self::Delete(id) => vec!["supprimer".into(), id.clone(), "--oui".into()],
        };
        let whole =
            |w: &String| !w.is_empty() && w.chars().count() <= 60 && !w.contains(char::is_control);
        words.iter().all(whole).then_some(words)
    }

    /// Ce que l'ordre change, pour le journal. Rien s'il ne fait que lire.
    pub fn change(&self) -> Option<String> {
        Some(match self {
            Self::List => return None,
            Self::Create {
                id, name, places, ..
            } => format!(
                "Serveur offert {id} créé : « {} », {places} places",
                name.trim()
            ),
            Self::Stop(id) => format!("Serveur offert {id} coupé"),
            Self::Restart(id) => format!("Serveur offert {id} relancé"),
            Self::Places { id, places } => format!("Serveur offert {id} : {places} places"),
            Self::Delete(id) => format!("Serveur offert {id} supprimé"),
        })
    }
}

/// Le nom du serveur et sa clé, dans la réponse à une création. La clé manque si
/// quelqu'un s'en est déjà servi.
pub fn welcome(text: &str) -> (Option<String>, Option<String>) {
    let after = |label: &str| {
        let mut lines = text.lines().filter_map(|l| l.trim().split_once(':'));
        let found = lines.find(|(name, _)| name.trim() == label);
        found.map(|(_, value)| value.trim().to_string())
    };
    (after("Serveur"), after("Clé administrateur"))
}

/// Une ligne de `zogmate-offrir etat`.
fn offer(line: &str) -> Option<Offer> {
    let mut f = line.split('\t');
    Some(Offer {
        id: f.next()?.into(),
        name: f.next()?.into(),
        port: f.next()?.parse().ok()?,
        state: f.next()?.into(),
        places: f.next()?.parse().ok()?,
        memory_mb: f.next()?.parse().ok()?,
        disk_max_mb: f.next()?.parse().ok()?,
        sent_mb: f.next()?.parse().ok()?,
    })
}

/// Les serveurs offerts, lus dans la réponse à `Order::List`.
pub fn offers(text: &str) -> Vec<Offer> {
    text.lines().filter_map(offer).collect()
}

/// Ce que l'outil a dit, et s'il a réussi : sa dernière ligne est « FIN 0 ».
fn outcome(answer: &str) -> Result<String, Trouble> {
    let answer = answer.trim_end();
    let (text, end) = answer.rsplit_once('\n').unwrap_or(("", answer));
    match end.strip_prefix("FIN ") {
        Some("0") => Ok(text.into()),
        Some(_) => Err(Trouble::Refused(text.into())),
        None => Err(Trouble::Down(anyhow::anyhow!("réponse coupée"))),
    }
}

#[cfg(unix)]
async fn exchange(path: &Path, sent: &str) -> std::io::Result<String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut stream = tokio::net::UnixStream::connect(path).await?;
    stream.write_all(sent.as_bytes()).await?;
    let mut answer = vec![];
    stream.take(ANSWER).read_to_end(&mut answer).await?;
    Ok(String::from_utf8_lossy(&answer).into_owned())
}

/// Passe un ordre à `zogmate-offrir`, et rend ce qu'il répond.
#[cfg(unix)]
pub async fn ask(path: PathBuf, order: &Order) -> Result<String, Trouble> {
    use std::io::ErrorKind;
    let Some(lines) = order.lines() else {
        return Err(Trouble::Refused(
            "Il y a un champ vide ou trop long.".into(),
        ));
    };
    let sent = lines.join("\n") + "\n\n";
    match tokio::time::timeout(PATIENCE, exchange(&path, &sent)).await {
        Ok(Ok(answer)) => outcome(&answer),
        Ok(Err(e)) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::PermissionDenied) => {
            Err(Trouble::Missing)
        }
        Ok(Err(e)) => Err(Trouble::Down(e.into())),
        Err(e) => Err(Trouble::Down(e.into())),
    }
}

/// L'outil demande systemd.
#[cfg(not(unix))]
pub async fn ask(_: PathBuf, order: &Order) -> Result<String, Trouble> {
    let _ = (order.lines(), outcome(""));
    Err(Trouble::Missing)
}

/// Où `zogmate-offrir` ouvre son socket.
pub fn socket() -> PathBuf {
    Path::new("/run/zogmate-offrir.sock").into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_order_is_one_word_per_line() {
        let create = |name: &str| Order::Create {
            id: "les-potes".into(),
            name: name.into(),
            places: 20,
            file_mb: 25,
            disk_mb: 1024,
            rate_mbps: 50,
        };
        let lines = create(" Les potes ").lines().unwrap();
        assert_eq!(lines[..4], ["creer", "les-potes", "Les potes", "--places"]);
        for bad in ["", "  ", "a\nsupprimer", "a\0b", &"a".repeat(61)] {
            assert!(create(bad).lines().is_none(), "{bad:?}");
        }
        assert!(Order::Stop("a\n".into()).lines().is_none());
    }

    #[test]
    fn an_answer_is_read_to_its_end() {
        assert!(matches!(outcome("un\ndeux\nFIN 0\n"), Ok(t) if t == "un\ndeux"));
        assert!(matches!(outcome("FIN 0"), Ok(t) if t.is_empty()));
        assert!(matches!(outcome("non\nFIN 1\n"), Err(Trouble::Refused(t)) if t == "non"));
        assert!(matches!(outcome("« Nom » tourne"), Err(Trouble::Down(_))));
        let text = "« A » tourne sur le port 1.\n  À envoyer au groupe :\n    Serveur            : A#K7\n    Clé administrateur : ab12";
        assert_eq!(welcome(text), (Some("A#K7".into()), Some("ab12".into())));
        assert_eq!(welcome("rien"), (None, None));
        let seen = offers("deux\tDeux « 2 »\t10111\tactive\t8\t12\t1024\t40\nautre chose");
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].port, seen[0].sent_mb), (10111, 40));
    }
}

//! Sauvegarde du serveur : une par jour, à côté des données, avec les rôles, les
//! réglages, les canaux, les messages et l'identité du serveur.
//!
//! Les fichiers envoyés n'y sont pas, ils prendraient trop de place. Les messages
//! éphémères non plus, et un message supprimé l'est aussi des sauvegardes.
//!
//! La clé privée du serveur n'est pas dans le dossier d'un jour : elle est gardée
//! une seule fois, dans `backups/cles`, sous l'empreinte de son certificat. On peut
//! donc montrer une sauvegarde à quelqu'un sans lui donner l'identité du serveur.

use crate::store::{now, write_atomic};
use anyhow::{Context, Result, bail, ensure};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const STATE: &str = "server-state.json";
const HISTORY: &str = "history.jsonl";
/// L'identité du serveur, que ses habitués reconnaissent. Le certificat est public.
const CERT: &str = "server-cert.der";
const KEY: &str = "server-key.der";
/// Dossier des clés privées, une par certificat.
const KEYS: &str = "cles";
/// Dossier où va l'état remplacé par une restauration.
const REPLACED: &str = "avant-restauration";

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// Où est gardée la clé qui va avec ce certificat.
fn key_path(data_dir: &Path, cert: &[u8]) -> PathBuf {
    let name = format!("{}.der", zogmate_proto::identity_of(cert));
    root(data_dir).join(KEYS).join(name)
}

/// Garde la clé de l'identité rangée dans `dir`.
fn keep_key(data_dir: &Path, dir: &Path) -> Result<()> {
    let (Ok(cert), Ok(key)) = (std::fs::read(dir.join(CERT)), std::fs::read(dir.join(KEY))) else {
        return Ok(());
    };
    let path = key_path(data_dir, &cert);
    if std::fs::read(&path).is_ok_and(|k| k == key) {
        return Ok(());
    }
    std::fs::create_dir_all(root(data_dir).join(KEYS))?;
    write_atomic(&path, &key)?;
    ensure!(std::fs::read(&path)? == key, "clé du serveur mal recopiée");
    Ok(())
}

/// Range à part les clés des sauvegardes faites avant, et oublie celles dont plus
/// aucune sauvegarde n'a besoin. Une clé n'est retirée d'une sauvegarde qu'une
/// fois sa copie relue.
fn tidy_keys(data_dir: &Path) -> Result<()> {
    let mut used = HashSet::new();
    let mut dirs: Vec<PathBuf> = list(data_dir)
        .into_iter()
        .map(|n| root(data_dir).join(n))
        .collect();
    dirs.push(root(data_dir).join(REPLACED));
    for dir in &dirs {
        if let Ok(cert) = std::fs::read(dir.join(CERT)) {
            keep_key(data_dir, dir)?;
            let path = key_path(data_dir, &cert);
            if path.exists() && dir.join(KEY).exists() {
                std::fs::remove_file(dir.join(KEY))?;
            }
            used.insert(path);
        }
    }
    let kept = std::fs::read_dir(root(data_dir).join(KEYS));
    for entry in kept.into_iter().flatten().flatten() {
        if !used.contains(&entry.path()) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

/// Jour (UTC) d'une heure Unix, sous la forme « 2026-12-24 ».
pub fn day(unix: u64) -> String {
    // Années qui commencent en mars : le jour ajouté des années bissextiles
    // tombe à la fin.
    let days = (unix / 86_400) as i64 + 719_468;
    let era = days / 146_097;
    let of_era = days % 146_097;
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let date = of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    format!("{:04}-{month:02}-{date:02}", year + era * 400 + next)
}

/// Une sauvegarde du jour existe-t-elle déjà ?
pub fn done_today(data_dir: &Path) -> bool {
    root(data_dir).join(day(now())).join(STATE).exists()
}

/// Sauvegardes disponibles, de la plus ancienne à la plus récente.
pub fn list(data_dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(root(data_dir));
    let mut out: Vec<String> = entries
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join(STATE).exists())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(|c: char| c.is_ascii_digit()))
        .collect();
    out.sort();
    out
}

/// Écrit la sauvegarde du jour et ne garde que les `keep` plus récentes.
pub fn write(data_dir: &Path, state: &[u8], history: &str, keep: usize) -> Result<()> {
    let name = day(now());
    let dir = root(data_dir).join(&name);
    std::fs::create_dir_all(&dir).with_context(|| format!("création de {}", dir.display()))?;
    write_atomic(&dir.join(HISTORY), history.as_bytes())?;
    keep_key(data_dir, data_dir)?;
    if data_dir.join(CERT).exists() {
        std::fs::copy(data_dir.join(CERT), dir.join(CERT))?;
    }
    // En dernier : sans lui, la sauvegarde n'est pas complète.
    write_atomic(&dir.join(STATE), state)?;
    let all = list(data_dir);
    for old in all.iter().rev().skip(keep).filter(|o| **o != name) {
        let _ = std::fs::remove_dir_all(root(data_dir).join(old));
    }
    // La sauvegarde, elle, est faite.
    if let Err(e) = tidy_keys(data_dir) {
        tracing::warn!("clés des anciennes sauvegardes non rangées : {e:#}");
    }
    Ok(())
}

/// Retire un message supprimé de toutes les sauvegardes.
pub fn forget_message(data_dir: &Path, id: u64) {
    let mut dirs = list(data_dir);
    dirs.push(REPLACED.into());
    for name in dirs {
        let dir = root(data_dir).join(name);
        let path = dir.join(HISTORY);
        if let Ok(text) = std::fs::read_to_string(&path) {
            // Un tri rapide : « 12 » laisse aussi passer « 123 », la relecture tranche.
            let mark = format!("\"id\":{id}");
            let other = |line: &&str| {
                let is_it = line.contains(&mark)
                    && serde_json::from_str::<serde_json::Value>(line)
                        .is_ok_and(|v| v["msg"]["id"] == id);
                !is_it
            };
            let kept: Vec<&str> = text.lines().filter(other).collect();
            if kept.len() != text.lines().count() {
                let mut out = kept.join("\n");
                out.push('\n');
                let _ = write_atomic(&path, out.as_bytes());
            }
        }
        let path = dir.join(STATE);
        if let Ok(text) = std::fs::read_to_string(&path)
            && text.contains(&id.to_string())
            && let Ok(mut state) = serde_json::from_str::<serde_json::Value>(&text)
        {
            let before = state.clone();
            let pins = state.get_mut("pins").and_then(|p| p.as_object_mut());
            for list in pins.into_iter().flat_map(|p| p.values_mut()) {
                if let Some(list) = list.as_array_mut() {
                    list.retain(|m| m["id"] != id);
                }
            }
            for key in ["cards", "marks"] {
                if let Some(map) = state.get_mut(key).and_then(|m| m.as_object_mut()) {
                    map.remove(&id.to_string());
                }
            }
            if state != before
                && let Ok(data) = serde_json::to_vec_pretty(&state)
            {
                let _ = write_atomic(&path, &data);
            }
        }
    }
}

/// Remet une sauvegarde en place (`name` : sa date). Ce qu'elle remplace est
/// gardé dans `backups/avant-restauration`. Le serveur doit être arrêté.
///
/// Renvoie faux si la clé de cette sauvegarde a disparu : le serveur garde alors
/// son identité actuelle.
pub fn restore(data_dir: &Path, name: &str) -> Result<bool> {
    let all = list(data_dir);
    if !all.iter().any(|n| n == name) {
        if all.is_empty() {
            bail!("aucune sauvegarde dans {}", root(data_dir).display());
        }
        bail!(
            "sauvegarde « {name} » introuvable. Disponibles : {}",
            all.join(", ")
        );
    }
    let from = root(data_dir).join(name);
    let aside = root(data_dir).join(REPLACED);
    let next_id = |path: &Path| {
        let text = std::fs::read_to_string(path).ok()?;
        let state: serde_json::Value = serde_json::from_str(&text).ok()?;
        state["next_message_id"].as_u64()
    };
    // Le dernier numéro donné n'est pas toujours enregistré : l'historique, si.
    let history = std::fs::read_to_string(data_dir.join(HISTORY)).unwrap_or_default();
    let written = history.lines().filter_map(|l| {
        let line: serde_json::Value = serde_json::from_str(l).ok()?;
        Some(line["msg"]["id"].as_u64()? + 1)
    });
    let last = next_id(&data_dir.join(STATE)).max(written.max());
    let last = last.unwrap_or(0);
    // Les sauvegardes d'avant ont leur clé avec elles.
    let cert = std::fs::read(from.join(CERT)).ok();
    let key = cert.as_ref().and_then(|c| {
        [from.join(KEY), key_path(data_dir, c)]
            .into_iter()
            .find(|p| p.exists())
    });
    let current_cert = std::fs::read(data_dir.join(CERT)).ok();
    let same = cert.is_some() && cert == current_cert && data_dir.join(KEY).exists();
    std::fs::create_dir_all(&aside)?;
    let identity = key.as_ref().map(|_| from.join(CERT));
    for (file, new) in [
        (STATE, Some(from.join(STATE))),
        (HISTORY, Some(from.join(HISTORY))),
        (CERT, identity),
        (KEY, key.clone()),
    ] {
        let current = data_dir.join(file);
        if current.exists() {
            std::fs::copy(&current, aside.join(file))
                .with_context(|| format!("mise de côté de {}", current.display()))?;
        }
        if let Some(new) = new.filter(|n| n.exists()) {
            let copy = data_dir.join(format!("{file}.new"));
            std::fs::copy(&new, &copy).with_context(|| format!("copie de {}", new.display()))?;
            std::fs::rename(&copy, &current)?;
        }
    }
    // Un numéro de message ne resservira pas, même s'il a été donné depuis.
    let path = data_dir.join(STATE);
    let mut state: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path)?)?;
    if state["next_message_id"].as_u64().unwrap_or(0) < last {
        state["next_message_id"] = last.into();
        write_atomic(&path, &serde_json::to_vec_pretty(&state)?)?;
    }
    Ok(key.is_some() || same || cert.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un dossier de données à l'identité donnée.
    fn data(name: &str, cert: &[u8], key: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zogmate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CERT), cert).unwrap();
        std::fs::write(dir.join(KEY), key).unwrap();
        std::fs::write(dir.join(STATE), "{}").unwrap();
        dir
    }

    #[test]
    fn a_day_never_holds_the_private_key() {
        let dir = data("cle", b"cert", b"secret");
        // Une sauvegarde d'avant, avec une autre identité et sa clé.
        let old = root(&dir).join("2020-01-01");
        std::fs::create_dir_all(&old).unwrap();
        for (file, text) in [(STATE, "{}"), (CERT, "ancien"), (KEY, "ancienne clé")] {
            std::fs::write(old.join(file), text).unwrap();
        }
        write(&dir, b"{}", "", 7).unwrap();
        let today = root(&dir).join(day(now()));
        assert!(today.join(CERT).exists() && !today.join(KEY).exists());
        assert!(!old.join(KEY).exists());
        // Les deux identités reviennent quand même, celle d'aujourd'hui même si
        // le dossier de données a perdu la sienne.
        assert!(restore(&dir, "2020-01-01").unwrap());
        assert_eq!(
            std::fs::read(dir.join(KEY)).unwrap(),
            "ancienne clé".as_bytes()
        );
        std::fs::remove_file(dir.join(CERT)).unwrap();
        std::fs::remove_file(dir.join(KEY)).unwrap();
        assert!(restore(&dir, &day(now())).unwrap());
        assert_eq!(std::fs::read(dir.join(KEY)).unwrap(), b"secret");
        // Plus aucune sauvegarde n'a l'ancienne identité : sa clé part aussi.
        let aside = root(&dir).join(REPLACED);
        std::fs::remove_dir_all(&aside).unwrap();
        write(&dir, b"{}", "", 1).unwrap();
        assert_eq!(std::fs::read_dir(root(&dir).join(KEYS)).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_its_key_a_backup_leaves_the_identity_alone() {
        let dir = data("sans-cle", b"cert", b"secret");
        write(&dir, b"{}", "", 7).unwrap();
        std::fs::remove_dir_all(root(&dir).join(KEYS)).unwrap();
        assert!(restore(&dir, &day(now())).unwrap());
        std::fs::write(dir.join(CERT), "autre").unwrap();
        std::fs::write(dir.join(KEY), "autre clé").unwrap();
        assert!(!restore(&dir, &day(now())).unwrap());
        assert_eq!(std::fs::read(dir.join(CERT)).unwrap(), b"autre");
        assert_eq!(
            std::fs::read(dir.join(KEY)).unwrap(),
            "autre clé".as_bytes()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_message_is_forgotten_wherever_its_number_is() {
        let dir = data("oubli", b"cert", b"secret");
        let history =
            "{\"msg\":{\"text\":\"a\",\"id\":12}}\n{\"msg\":{\"id\":123,\"text\":\"b\"}}\n";
        write(&dir, b"{}", history, 7).unwrap();
        forget_message(&dir, 12);
        let left = std::fs::read_to_string(root(&dir).join(day(now())).join(HISTORY)).unwrap();
        assert_eq!(left, "{\"msg\":{\"id\":123,\"text\":\"b\"}}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn days() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(951_868_800), "2000-03-01");
        assert_eq!(day(1_798_070_399), "2026-12-23");
        assert_eq!(day(1_798_070_400), "2026-12-24");
        assert_eq!(day(1_798_761_600), "2027-01-01");
    }
}

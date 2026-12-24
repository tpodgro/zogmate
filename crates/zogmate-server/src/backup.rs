//! Sauvegarde du serveur : une par jour, à côté des données, avec les rôles, les
//! réglages, les canaux, les messages et l'identité du serveur.
//!
//! Les fichiers envoyés n'y sont pas, ils prendraient trop de place. Les messages
//! éphémères non plus, et un message supprimé l'est aussi des sauvegardes.

use crate::store::{now, write_atomic};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

const STATE: &str = "server-state.json";
const HISTORY: &str = "history.jsonl";
/// Recopiés tels quels : l'identité du serveur, que ses habitués reconnaissent.
const IDENTITY: [&str; 2] = ["server-cert.der", "server-key.der"];
/// Dossier où va l'état remplacé par une restauration.
const REPLACED: &str = "avant-restauration";

fn root(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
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
    for file in IDENTITY {
        let from = data_dir.join(file);
        if from.exists() {
            std::fs::copy(from, dir.join(file))?;
        }
    }
    // En dernier : sans lui, la sauvegarde n'est pas complète.
    write_atomic(&dir.join(STATE), state)?;
    let all = list(data_dir);
    for old in all.iter().rev().skip(keep).filter(|o| **o != name) {
        let _ = std::fs::remove_dir_all(root(data_dir).join(old));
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
            let mark = format!("\"id\":{id},");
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
pub fn restore(data_dir: &Path, name: &str) -> Result<()> {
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
    std::fs::create_dir_all(&aside)?;
    for file in [STATE, HISTORY, IDENTITY[0], IDENTITY[1]] {
        let (new, current) = (from.join(file), data_dir.join(file));
        if current.exists() {
            std::fs::copy(&current, aside.join(file))
                .with_context(|| format!("mise de côté de {}", current.display()))?;
        }
        if new.exists() {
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
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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

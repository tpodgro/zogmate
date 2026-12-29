//! Ce que tous les appareils d'un même compte partagent : pseudo, serveurs, amis.
//!
//! C'est le document de l'application Windows (`Settings::shared_toml`), gardé en
//! entier : ce que le téléphone ne connaît pas repart tel quel vers le PC.

use anyhow::{Context, Result};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use toml::Table;
use zogmate_client::net;

/// Date de la dernière modification, rangée avec le reste mais jamais partagée.
const STAMP: &str = "account_updated";
/// Ce qui n'appartient qu'à cet appareil.
const MINE: [&str; 2] = [STAMP, "sync_devices"];
/// « Vu pour la dernière fois » change sans cesse : chacun garde le sien.
const SEEN: [&str; 3] = ["last_seen", "last_server", "last_server_name"];

pub struct Account {
    path: PathBuf,
    table: Table,
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Le TOML ne connaît pas `null` : une clé absente en tient lieu.
fn clean(v: Value) -> Option<Value> {
    match v {
        Value::Null => None,
        Value::Array(a) => Some(Value::Array(a.into_iter().filter_map(clean).collect())),
        Value::Object(o) => {
            let kept = o.into_iter().filter_map(|(k, v)| Some((k, clean(v)?)));
            Some(Value::Object(kept.collect()))
        }
        v => Some(v),
    }
}

fn friends(table: &mut Table) -> impl Iterator<Item = &mut Table> {
    let list = table.get_mut("friends").and_then(|f| f.as_array_mut());
    list.into_iter().flatten().filter_map(|f| f.as_table_mut())
}

impl Account {
    pub fn load(home: &Path) -> Self {
        let path = home.join("compte.toml");
        let mut table: Table = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| t.parse().ok())
            .unwrap_or_default();
        let known = table.get("rendezvous").and_then(|r| r.as_str());
        if known.is_none_or(|r| r.len() != 40) {
            table.insert("rendezvous".into(), net::random_hex(20).into());
        }
        Self { path, table }
    }

    fn save(&self) -> Result<()> {
        // Écrit à côté puis remplacé : une batterie vide ne laisse pas un fichier
        // à moitié écrit.
        let part = self.path.with_extension("part");
        std::fs::write(&part, self.table.to_string())?;
        std::fs::rename(&part, &self.path).context("réglages")
    }

    pub fn json(&self) -> Value {
        serde_json::to_value(&self.table).unwrap_or_default()
    }

    pub fn stamp(&self) -> u64 {
        let at = self.table.get(STAMP).and_then(|v| v.as_integer());
        at.unwrap_or(0).max(0) as u64
    }

    /// Change ces réglages, et eux seuls. `null` retire la clé.
    pub fn patch(&mut self, changes: Map<String, Value>) -> Result<()> {
        let before = self.shared();
        for (key, value) in changes {
            match clean(value) {
                None => drop(self.table.remove(&key)),
                Some(v) => {
                    let v = toml::Value::try_from(v).context("réglage illisible")?;
                    self.table.insert(key, v);
                }
            }
        }
        if self.shared() != before {
            self.table.insert(STAMP.into(), (now() as i64).into());
        }
        self.save()
    }

    /// Ce que reçoivent mes autres appareils.
    pub fn shared(&self) -> String {
        let mut table = self.table.clone();
        MINE.iter().for_each(|k| drop(table.remove(*k)));
        for f in friends(&mut table) {
            SEEN.iter().for_each(|k| drop(f.remove(*k)));
        }
        table.to_string()
    }

    /// Prend les réglages d'un autre de mes appareils.
    pub fn adopt(&mut self, text: &str, stamp: u64) -> Result<()> {
        let mut new: Table = text.parse().context("réglages illisibles")?;
        for key in MINE {
            new.remove(key);
            if let Some(v) = self.table.get(key) {
                new.insert(key.into(), v.clone());
            }
        }
        let seen: Vec<Table> = friends(&mut self.table).map(|f| f.clone()).collect();
        for f in friends(&mut new) {
            let Some(mine) = seen.iter().find(|s| s.get("identity") == f.get("identity")) else {
                continue;
            };
            for key in SEEN {
                if let Some(v) = mine.get(key) {
                    f.insert(key.into(), v.clone());
                }
            }
        }
        let known = new.get("rendezvous").and_then(|r| r.as_str());
        if known.is_none_or(|r| r.len() != 40)
            && let Some(mine) = self.table.get("rendezvous")
        {
            new.insert("rendezvous".into(), mine.clone());
        }
        new.insert(STAMP.into(), (stamp as i64).into());
        self.table = new;
        self.save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn patch(a: &mut Account, v: Value) {
        a.patch(v.as_object().unwrap().clone()).unwrap();
    }

    #[test]
    fn what_the_phone_does_not_know_goes_back_untouched() {
        let dir = std::env::temp_dir().join(format!("zog-compte-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Account::load(&dir);
        let pc = "nickname = \"Léa\"\nsound_volume = 1.0\nstage_glow = false\n\
                  [[friends]]\nidentity = \"ab\"\nname = \"Max\"\n";
        a.adopt(pc, 100).unwrap();
        assert_eq!(a.stamp(), 100);
        // Voir quelqu'un passer ne réveille pas mes autres appareils.
        patch(
            &mut a,
            json!({ "friends": [{ "identity": "ab", "name": "Max", "last_seen": 7 }] }),
        );
        assert_eq!(a.stamp(), 100);
        patch(&mut a, json!({ "nickname": "Léo", "giphy_key": null }));
        assert!(a.stamp() > 100);

        let again = Account::load(&dir);
        let shared: Table = again.shared().parse().unwrap();
        assert_eq!(shared["nickname"].as_str(), Some("Léo"));
        assert_eq!(shared["sound_volume"].as_float(), Some(1.0));
        assert_eq!(shared["stage_glow"].as_bool(), Some(false));
        assert!(shared["friends"][0].get("last_seen").is_none());
        assert!(shared.get(STAMP).is_none());
        assert_eq!(shared["rendezvous"].as_str().map(str::len), Some(40));

        a.adopt(pc, 200).unwrap();
        assert_eq!(a.json()["friends"][0]["last_seen"], 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

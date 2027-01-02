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
/// Ce que j'ai réussi, et que le registre n'a peut-être pas encore payé.
const DEEDS: &str = "deeds";
/// Ce qui n'appartient qu'à cet appareil, comme `Settings::shared_toml` : son micro,
/// son haut-parleur et ses volumes ne sont pas ceux d'un autre.
const MINE: [&str; 35] = [
    STAMP,
    "admin_of",
    DEEDS,
    "sync_devices",
    "input_device",
    "output_device",
    "volume",
    "vad_db",
    "gate",
    "denoise",
    "denoise_level",
    "denoise_auto",
    "low_cut",
    "clarity",
    "bass",
    "treble",
    "typing",
    "echo",
    "duck",
    "duck_db",
    "mic_gain",
    "mic_checked",
    "mic_method",
    "voice_volume",
    "even_voices",
    "user_volumes",
    "muted_volumes",
    "share_volumes",
    "muted_shares",
    "media_volume",
    "backup_told",
    "language",
    "folded",
    "camera_id",
    "tray_told",
];
/// Ce qui s'efface en disparaissant. De tout autre réglage absent, on sait seulement
/// que l'autre appareil ne le connaît pas.
const FADES: [&str; 2] = ["poke_limit", "twitch"];
/// Ce qui ne se défait pas : le plus avancé des deux appareils l'emporte.
const DONE: [&str; 2] = ["backed_up", "toured"];
const COUNTS: [&str; 5] = [
    "sparks_gift_seen",
    "sparks_present_seen",
    "sparks_feedback_seen",
    "sparks_shop_seen",
    "sparks_medal_seen",
];
const SEASON: &str = "sparks_season_seen";
const BADGES: &str = "sparks_badges_seen";
const RECEIPT: &str = "sparks_receipt";
/// Combien de temps je garde mes messages privés, et avec qui.
const KEPT: &str = "kept";
/// Au-delà, les plus anciens choix ne voyagent plus.
const MAX_KEPT: usize = 200;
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

fn int(t: &Table, key: &str) -> i64 {
    t.get(key).and_then(|v| v.as_integer()).unwrap_or(0)
}

/// Deux nombres : une saison et un palier, ou une date et des jours.
fn pair(v: Option<&toml::Value>) -> (i64, i64) {
    let list = v.and_then(|v| v.as_array());
    let at = |i: usize| list.and_then(|l| l.get(i)?.as_integer()).unwrap_or(0);
    (at(0), at(1))
}

/// Les choix de deux appareils : le plus récent l'emporte, puis le plus long, qui
/// n'efface rien. Comme `keep::merge` sur Windows.
fn merge_kept(into: &mut Table, other: &Table) {
    for (key, choice) in other {
        if pair(Some(choice)) > pair(into.get(key)) {
            into.insert(key.clone(), choice.clone());
        }
    }
    while into.len() > MAX_KEPT {
        let oldest = into.iter().min_by_key(|(_, c)| pair(Some(c)));
        let Some(key) = oldest.map(|(k, _)| k.clone()) else {
            return;
        };
        into.remove(&key);
    }
}

/// Rend à `new` ce qui est acquis dans `mine`. Vrai si quelque chose lui manquait.
fn keep_marks(new: &mut Table, mine: &Table) -> bool {
    let before = new.clone();
    let on = |t: &Table, key: &str| t.get(key).and_then(|v| v.as_bool()) == Some(true);
    for key in DONE {
        if on(mine, key) {
            new.insert(key.into(), true.into());
        }
    }
    if let Some(known) = mine.get(KEPT).and_then(|k| k.as_table()) {
        let mut all = new.get(KEPT).and_then(|k| k.as_table()).cloned();
        merge_kept(all.get_or_insert_default(), known);
        new.extend(all.map(|k| (KEPT.to_string(), k.into())));
    }
    // Compte Sparks effacé là-bas : ses numéros repartent de zéro.
    if !on(new, "sparks_erased") {
        for key in COUNTS {
            if int(mine, key) > int(new, key) {
                new.insert(key.into(), int(mine, key).into());
            }
        }
        if let Some(season) = mine.get(SEASON)
            && pair(Some(season)) > pair(new.get(SEASON))
        {
            new.insert(SEASON.into(), season.clone());
        }
        let badges = |t: &Table| t.get(BADGES).and_then(|b| b.as_array()).cloned();
        let mut all = badges(new).unwrap_or_default();
        let more = badges(mine).unwrap_or_default().into_iter();
        let more: Vec<_> = more.filter(|b| !all.contains(b)).collect();
        if !more.is_empty() {
            all.extend(more);
            new.insert(BADGES.into(), all.into());
        }
        if !new.contains_key(RECEIPT)
            && let Some(receipt) = mine.get(RECEIPT)
        {
            new.insert(RECEIPT.into(), receipt.clone());
        }
    }
    *new != before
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

    /// Ce que range un code de secours : repris de là, le compte connaît son code et
    /// se sait sauvegardé.
    pub fn rescued_by(&self, code: &str) -> String {
        let mut table: Table = self.shared().parse().unwrap_or_default();
        table.insert("rescue".into(), code.into());
        table.insert("backed_up".into(), true.into());
        table.to_string()
    }

    /// Prend les réglages d'un autre de mes appareils. Ce qu'il ne connaît pas et ce
    /// qui est acquis ici restent. Vrai s'il a quelque chose à apprendre de moi.
    pub fn follow(&mut self, text: &str, stamp: u64) -> Result<bool> {
        let mine = self.table.clone();
        self.adopt(text, stamp)?;
        for (key, value) in &mine {
            if !FADES.contains(&key.as_str()) && key != RECEIPT && !self.table.contains_key(key) {
                self.table.insert(key.clone(), value.clone());
            }
        }
        let teach = keep_marks(&mut self.table, &mine);
        if teach {
            let later = now().max(stamp + 1);
            self.table.insert(STAMP.into(), (later as i64).into());
        }
        self.save()?;
        Ok(teach)
    }

    /// Le compte de quelqu'un d'autre prend la place du mien.
    pub fn replace(&mut self, text: &str, stamp: u64) -> Result<()> {
        self.table.remove(DEEDS);
        self.adopt(text, stamp)
    }

    fn adopt(&mut self, text: &str, stamp: u64) -> Result<()> {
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
        a.replace(pc, 100).unwrap();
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

        a.follow(pc, 200).unwrap();
        assert_eq!(a.json()["friends"][0]["last_seen"], 7);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_older_device_takes_nothing_away() {
        let dir = std::env::temp_dir().join(format!("zog-marques-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut a = Account::load(&dir);
        patch(
            &mut a,
            json!({
                "backed_up": true, "sparks_gift_seen": 4, "sparks_season_seen": [3, 2],
                "sparks_badges_seen": [1, 7], "poke_limit": 3, "new_thing": "ici",
                "mic_gain": 6.0, "deeds": { "clip": 12 }, "kept": { "x": [50, 30], "y": [9, 1] },
            }),
        );
        // Ni mon micro ni mes volumes ne partent.
        let shared: Table = a.shared().parse().unwrap();
        assert!(shared.get("mic_gain").is_none() && shared.get("deeds").is_none());

        let pc = "backed_up = false\nsparks_gift_seen = 2\nsparks_medal_seen = 5\n\
                  sparks_season_seen = [3, 1]\nsparks_badges_seen = [7, 9]\nmic_gain = 0.0\n\
                  [kept]\nx = [40, 7]\ny = [10, 0]\n";
        assert!(a.follow(pc, 300).unwrap());
        let v = a.json();
        assert!(a.stamp() > 300, "mes marques repartent vers lui");
        assert_eq!(v["backed_up"], true);
        assert_eq!(
            (&v["sparks_gift_seen"], &v["sparks_medal_seen"]),
            (&json!(4), &json!(5))
        );
        assert_eq!(v["sparks_season_seen"], json!([3, 2]));
        assert_eq!(v["sparks_badges_seen"], json!([7, 9, 1]));
        assert_eq!(
            (&v["new_thing"], &v["mic_gain"]),
            (&json!("ici"), &json!(6.0))
        );
        assert!(v.get("poke_limit").is_none(), "enlevé là-bas");
        assert_eq!(v["kept"], json!({ "x": [50, 30], "y": [10, 0] }));

        // Il sait tout maintenant : plus rien à lui apprendre, sinon ce serait sans fin.
        let again = a.shared();
        let at = a.stamp() + 5;
        assert!(!a.follow(&again, at).unwrap());
        assert_eq!(a.stamp(), at);

        // Un compte effacé là-bas repart de zéro, un autre compte oublie mes exploits.
        a.follow("sparks_erased = true\nsparks_gift_seen = 0\n", at + 1)
            .unwrap();
        assert_eq!(a.json()["sparks_gift_seen"], 0);
        a.replace("nickname = \"Zoé\"\n", 1).unwrap();
        assert!(a.json().get("deeds").is_none() && a.json().get("new_thing").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

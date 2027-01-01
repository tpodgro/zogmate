//! L'alias court d'un serveur : le demander au registre de Zogmate, le garder, et
//! retrouver le serveur qu'il désigne (règles : `zogmate_proto::alias`).
//!
//! Un serveur qui a choisi un alias se signale toutes les cinq minutes, avec la clé
//! de son certificat. Il dit l'alias voulu et depuis quand il n'est plus actif,
//! jamais qui s'y trouve. Le registre ne connaît pas son adresse : l'alias mène au
//! code du serveur, et l'annuaire décentralisé fait le reste.

use crate::Running;
use crate::config::Config;
use crate::state::Server;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use zogmate_proto::Role;
use zogmate_proto::alias::{Chosen, Found, PEOPLE, Standing};
use zogmate_registre::signed::Request;

const URL: &str = "https://api.zogmate.com/sparks/alias";
/// On regarde qui est là toutes les minutes, et on se signale une fois sur cinq.
const LOOK: Duration = Duration::from_secs(60);
const NEWS: u32 = 5;
const PATIENCE: Duration = Duration::from_secs(6);
/// Au-delà, un passage ne compte plus pour rien.
const KEEP: u64 = 30 * 24 * 3600;
const FILE: &str = "alias.json";

/// Adresse du registre. En développement, rien ne part sans `ZOGMATE_ALIAS_URL`.
fn url() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("ZOGMATE_ALIAS_URL").ok()
    } else {
        Some(URL.into())
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(PATIENCE))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("Zogmate")
        .build()
        .into()
}

/// Empreinte du serveur que désigne un alias. `None` : personne ne l'a, ou il est
/// suspendu.
pub async fn find(name: &str) -> Result<Option<String>> {
    let Some(url) = url() else { return Ok(None) };
    let url = format!("{url}/{name}");
    let asked = tokio::task::spawn_blocking(move || -> Result<Option<String>> {
        let mut answer = agent().get(url).call()?;
        match answer.status().as_u16() {
            200 => {
                let found: Found = serde_json::from_str(&answer.body_mut().read_to_string()?)?;
                Ok(Some(found.server))
            }
            404 => Ok(None),
            status => bail!("réponse {status}"),
        }
    });
    asked.await?.context("recherche de l'alias")
}

/// Ce que le serveur retient, à côté de ses autres données.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
struct Memory {
    /// Dernier alias demandé : il est rendu si on n'en veut plus.
    name: Option<String>,
    /// Dernier passage de chacun.
    seen: BTreeMap<String, u64>,
    /// Alias choisi dans les réglages du serveur.
    choice: Option<Choice>,
}

/// Un choix fait dans l'application. Il prime sur la configuration, tant qu'elle
/// n'a pas changé depuis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Choice {
    name: Option<String>,
    /// L'alias qui était alors dans la configuration.
    file: Option<String>,
}

impl Memory {
    fn load(path: &Path) -> Self {
        let data = std::fs::read(path).ok();
        data.and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }

    fn save(&self, path: &Path) {
        let new = path.with_extension("nouveau");
        let written = serde_json::to_vec(self)
            .map_err(std::io::Error::from)
            .and_then(|data| std::fs::write(&new, data))
            .and_then(|()| std::fs::rename(&new, path));
        if let Err(e) = written {
            tracing::warn!("alias : mémoire non écrite : {e}");
        }
    }

    /// L'alias voulu, quand la configuration demande `file`.
    fn wanted(&self, file: &Option<String>) -> Option<String> {
        match &self.choice {
            Some(c) if c.file == *file => c.name.clone(),
            _ => file.clone(),
        }
    }

    fn look(&mut self, people: impl Iterator<Item = String>, now: u64) {
        self.seen.extend(people.map(|who| (who, now)));
        self.seen.retain(|_, at| now.saturating_sub(*at) < KEEP);
    }

    /// Secondes depuis le passage de la troisième personne la plus récente.
    fn quiet(&self, now: u64) -> Option<u64> {
        let mut last: Vec<u64> = self.seen.values().copied().collect();
        last.sort_unstable_by(|a, b| b.cmp(a));
        last.get(PEOPLE - 1).map(|at| now.saturating_sub(*at))
    }
}

/// L'alias tel que la configuration le demande.
pub fn asked(cfg: &Config) -> Option<String> {
    let name = cfg.alias.as_deref().map(str::trim);
    name.filter(|a| !a.is_empty()).map(str::to_lowercase)
}

/// Demande l'alias au registre, le garde tant que le runtime vit, et suit ce que
/// les administrateurs choisissent. Renvoie celui qui est demandé au départ.
/// `remember` : retenir leur choix ici. L'application, elle, l'écrit dans la
/// configuration du serveur qu'elle héberge.
pub fn start(cfg: &Config, running: &Running, data_dir: &Path, remember: bool) -> Option<String> {
    url()?;
    let path = data_dir.join(FILE);
    let mut memory = Memory::load(&path);
    if !remember {
        memory.choice = None;
    }
    let file = asked(cfg);
    let wanted = memory.wanted(&file);
    if !cfg.announce {
        if wanted.is_some() {
            tracing::warn!("alias ignoré : il a besoin de « announce = true »");
            return None;
        }
        memory.name.as_ref()?;
    }
    running.server.show_alias(Chosen {
        name: wanted.clone(),
        standing: None,
        able: cfg.announce,
    });
    tokio::spawn(keep(
        running.server.clone(),
        data_dir.to_path_buf(),
        path,
        memory,
        remember.then_some(file),
    ));
    wanted
}

/// `file` : ce que demande la configuration, s'il faut retenir les choix.
async fn keep(
    server: Arc<Server>,
    data_dir: PathBuf,
    path: PathBuf,
    mut memory: Memory,
    file: Option<Option<String>>,
) {
    let mut wanted = server.alias().name;
    let mut last = None;
    // Administrateurs qui savent déjà où en est l'alias.
    let mut told = HashSet::new();
    let mut tick = tokio::time::interval(LOOK);
    let mut turn = 0u32;
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            () = server.alias_soon() => {
                wanted = server.alias().name;
                last = None;
                told.clear();
                turn = 0;
                if let Some(file) = &file {
                    memory.choice = Some(Choice {
                        name: wanted.clone(),
                        file: file.clone(),
                    });
                    memory.save(&path);
                }
            }
        }
        let now = zogmate_registre::now();
        // L'alias vient de s'ouvrir : on le dit une fois, à ceux qui sont là.
        let mut opened = false;
        if wanted.is_some() {
            memory.look(server.people().into_iter(), now);
        } else if memory.name.is_none() {
            continue;
        }
        let news = turn.is_multiple_of(NEWS);
        turn = turn.wrapping_add(1);
        if news {
            memory.name = wanted.clone().or(memory.name);
            memory.save(&path);
            let answer = tell(&data_dir, wanted.clone(), memory.quiet(now)).await;
            // Un autre alias a été choisi entre-temps : la réponse ne vaut plus.
            if server.alias().name != wanted {
                continue;
            }
            match answer {
                Ok(Standing::Free) if wanted.is_none() => {
                    memory.name = None;
                    memory.seen.clear();
                    if memory.choice.is_some() {
                        memory.save(&path);
                    } else {
                        let _ = std::fs::remove_file(&path);
                    }
                    continue;
                }
                Ok(new) => {
                    if last != Some(new) {
                        told.clear();
                        opened = new == Standing::Active
                            && matches!(last, Some(Standing::Waiting { .. }));
                        last = Some(new);
                        if let Some(text) = wanted.as_deref().and_then(|n| notice(n, new)) {
                            tracing::info!("{text}");
                        }
                        server.show_alias(Chosen {
                            name: wanted.clone(),
                            standing: last,
                            able: server.alias().able,
                        });
                    }
                }
                Err(e) => tracing::debug!("alias : {e:#}"),
            }
        }
        if last == Some(Standing::Active) && !opened {
            continue;
        }
        let Some(message) = wanted
            .as_deref()
            .zip(last)
            .and_then(|(name, standing)| notice(name, standing))
        else {
            continue;
        };
        let here = server.snapshot();
        for (c, _) in here.iter().filter(|(c, _)| c.role == Role::Admin) {
            if told.insert(c.id) {
                let message = message.clone();
                server.reply(c.id, zogmate_proto::ServerMsg::Notice { message });
            }
        }
    }
}

/// Ce que les administrateurs doivent savoir.
fn notice(name: &str, standing: Standing) -> Option<String> {
    Some(match standing {
        Standing::Active => format!("L'alias « {name} » mène maintenant à ce serveur."),
        Standing::Quiet { days } => {
            format!("Ce serveur est trop calme : son alias « {name} » sera suspendu dans {days} j.")
        }
        Standing::Suspended { days } => format!(
            "L'alias « {name} » est suspendu, et libéré dans {days} j. Il revient dès que \
             trois personnes passent dans la même semaine."
        ),
        Standing::Taken => format!("L'alias « {name} » est déjà pris par un autre serveur."),
        Standing::Refused => format!("L'alias « {name} » n'est pas accepté."),
        Standing::TooMany => "Trop d'alias ont été demandés depuis cette adresse.".into(),
        Standing::Waiting { .. } | Standing::Free => return None,
    })
}

/// Envoie une nouvelle. Une horloge mal réglée est corrigée une fois.
async fn tell(data_dir: &Path, name: Option<String>, quiet: Option<u64>) -> Result<Standing> {
    let url = url().context("pas de registre")?;
    let (cert, key) = crate::tls::load_or_generate(data_dir)?;
    let sent = tokio::task::spawn_blocking(move || -> Result<Standing> {
        let mut time = zogmate_registre::now();
        for _ in 0..2 {
            let request = Request::sign_alias(&cert, key.secret_der(), time, name.clone(), quiet)?;
            let mut answer = agent()
                .post(&url)
                .header("Content-Type", "application/json")
                .send(serde_json::to_string(&request)?)?;
            let text = answer.body_mut().read_to_string()?;
            if answer.status().as_u16() == 200 {
                return Ok(serde_json::from_str(&text)?);
            }
            let why: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            match why["time"].as_u64() {
                Some(theirs) => time = theirs,
                None => bail!("refusé : {why}"),
            }
        }
        bail!("horloge refusée")
    });
    sent.await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_people_make_a_server_active() {
        let mut m = Memory::default();
        let who = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        m.look(who(&["a", "b"]).into_iter(), 1000);
        // Les deux mêmes qui reviennent ne font pas trois.
        m.look(who(&["a", "b"]).into_iter(), 2000);
        assert_eq!(m.quiet(2000), None);
        m.look(who(&["c"]).into_iter(), 2500);
        assert_eq!(m.quiet(3000), Some(1000));
        m.look(who(&["a"]).into_iter(), 2000 + KEEP);
        assert_eq!(m.quiet(2000 + KEEP), None);
    }

    #[test]
    fn the_last_choice_wins() {
        let some = |n: &str| Some(n.to_string());
        let mut m = Memory::default();
        assert_eq!(m.wanted(&some("fichier")), some("fichier"));
        m.choice = Some(Choice {
            name: None,
            file: some("fichier"),
        });
        // Rendu dans l'application, il ne revient pas au redémarrage.
        assert_eq!(m.wanted(&some("fichier")), None);
        // La configuration a changé depuis : c'est elle qui compte.
        assert_eq!(m.wanted(&some("autre")), some("autre"));
    }
}

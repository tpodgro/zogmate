//! Compte des serveurs allumés, pour le panel d'administration de Zogmate.
//!
//! Tant qu'il tourne, le serveur envoie deux choses au registre : un numéro tiré
//! au hasard à chaque démarrage, et s'il est sur un PC ou sur un VPS. Ni son nom,
//! ni son code, ni qui s'y trouve. `count = false` coupe cet envoi.

use crate::config::Config;
use std::time::Duration;

const URL: &str = "https://api.zogmate.com/sparks/serveurs";
/// Le registre oublie un serveur au bout de deux nouvelles manquées.
const EVERY: Duration = Duration::from_secs(300);
/// Un serveur qui redémarre en boucle ne se fait pas compter à chaque fois.
const FIRST: Duration = Duration::from_secs(60);

/// Où tourne le serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Pc,
    Vps,
}

impl Place {
    /// Pour le programme sans interface : sous Linux, c'est presque toujours une
    /// machine louée ou laissée allumée. Ailleurs, un ordinateur personnel.
    pub fn of_program() -> Self {
        if cfg!(target_os = "linux") {
            Self::Vps
        } else {
            Self::Pc
        }
    }
}

/// Adresse du registre. En développement, rien ne part sans `ZOGMATE_COUNT_URL`.
fn url() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("ZOGMATE_COUNT_URL").ok()
    } else {
        Some(URL.into())
    }
}

fn news(id: &str, place: Place) -> String {
    let place = match place {
        Place::Pc => "pc",
        Place::Vps => "vps",
    };
    serde_json::json!({ "id": id, "place": place }).to_string()
}

/// Se signale en tâche de fond, tant que le runtime vit. Un échec est sans
/// conséquence : la nouvelle suivante le rattrape.
pub fn start(cfg: &Config, place: Place) {
    let Some(url) = url().filter(|_| cfg.count) else {
        return;
    };
    let mut id = [0u8; 16];
    if getrandom::fill(&mut id).is_err() {
        return;
    }
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    let body = news(&id, place);
    tokio::spawn(async move {
        tokio::time::sleep(FIRST).await;
        loop {
            let (url, body) = (url.clone(), body.clone());
            let sent = tokio::task::spawn_blocking(move || {
                agent()
                    .post(url)
                    .header("Content-Type", "application/json")
                    .send(body)
                    .map(|_| ())
            });
            if let Ok(Err(e)) = sent.await {
                tracing::debug!("compte des serveurs : {e}");
            }
            tokio::time::sleep(EVERY).await;
        }
    });
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .user_agent("Zogmate")
        .build()
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_news_says_nothing_else() {
        let sent: serde_json::Value = serde_json::from_str(&news("ab", Place::Vps)).unwrap();
        assert_eq!(sent, serde_json::json!({ "id": "ab", "place": "vps" }));
    }
}

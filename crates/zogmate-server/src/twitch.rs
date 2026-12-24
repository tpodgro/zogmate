//! Chaînes Twitch en direct : le serveur regarde pour tout le monde, et Twitch
//! ne voit donc pas l'adresse de chacun.

use crate::state::Server;
use std::sync::Weak;
use std::time::Duration;

/// Entre deux vérifications.
const EVERY: Duration = Duration::from_secs(60);
/// Chaînes regardées au plus à chaque fois.
const MAX_CHANNELS: usize = 50;

pub async fn watch(server: Weak<Server>) {
    let mut live: Vec<String> = Vec::new();
    loop {
        let Some(s) = server.upgrade() else { return };
        let mut channels = s.twitch_channels();
        channels.truncate(MAX_CHANNELS);
        let before = std::mem::take(&mut live);
        // Pour essayer sans Twitch : ces chaînes sont en direct.
        if let Ok(list) = std::env::var("ZOGMATE_TEST_TWITCH") {
            channels.retain(|c| list.split(',').any(|l| l == c));
            s.set_twitch_live(channels);
            drop(s);
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        let look = tokio::task::spawn_blocking(move || {
            let agent = agent();
            let on = |c: &String| is_live(&agent, c).unwrap_or_else(|| before.contains(c));
            channels.into_iter().filter(on).collect()
        });
        live = look.await.unwrap_or_default();
        s.set_twitch_live(live.clone());
        let changed = s.twitch_soon();
        drop(s);
        tokio::select! {
            _ = tokio::time::sleep(EVERY) => {}
            _ = changed => {}
        }
    }
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(concat!("Zogmate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// L'aperçu d'une chaîne n'existe que pendant un direct : sinon, Twitch renvoie
/// vers une image d'attente. `None` si la réponse ne dit rien.
fn is_live(agent: &ureq::Agent, channel: &str) -> Option<bool> {
    let url = format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{channel}-320x180.jpg");
    match agent.head(&url).call() {
        Ok(r) => read_status(r.status().as_u16()),
        Err(ureq::Error::StatusCode(code)) => read_status(code),
        Err(e) => {
            tracing::debug!("Twitch : {e}");
            None
        }
    }
}

fn read_status(code: u16) -> Option<bool> {
    match code {
        200 => Some(true),
        300..=399 | 404 => Some(false),
        _ => None,
    }
}

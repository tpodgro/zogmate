//! Recherche de GIF sur GIPHY.
//!
//! Rien n'est demandé à GIPHY tant que l'utilisateur n'ouvre pas la
//! recherche. Le GIF choisi est téléchargé puis envoyé comme un fichier
//! ordinaire : ceux qui le reçoivent ne contactent jamais GIPHY.

use crate::traffic::{self, Use};
use anyhow::{Context, Result, bail};
use std::io::Read;
use std::time::Duration;

const API: &str = "https://api.giphy.com/v1/gifs";
/// Clé fournie avec l'application, fixée à la compilation
/// (`ZOGMATE_GIPHY_KEY`). Chacun peut aussi saisir la sienne dans les réglages.
const BUILT_IN_KEY: Option<&str> = option_env!("ZOGMATE_GIPHY_KEY");
/// Nombre de GIF par page.
pub const PAGE: usize = 24;
/// Taille maximale d'un GIF téléchargé.
pub const MAX_GIF: u64 = 12 * 1024 * 1024;

/// Clé à utiliser : celle des réglages, sinon celle de l'application.
pub fn key(setting: &str) -> Option<String> {
    let chosen = setting.trim();
    let key = if chosen.is_empty() {
        BUILT_IN_KEY.unwrap_or("").trim()
    } else {
        chosen
    };
    (key.len() >= 16 && key.chars().all(|c| c.is_ascii_alphanumeric())).then(|| key.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gif {
    pub id: String,
    pub title: String,
    /// Image fixe pour la grille.
    pub still: String,
    /// Petite version animée, jouée au survol.
    pub preview: String,
    /// Version envoyée dans le tchat.
    pub full: String,
    pub width: u32,
    pub height: u32,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(12)))
        .timeout_recv_body(Some(Duration::from_secs(40)))
        .user_agent(concat!("Zogmate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Adresse de l'API. En développement, `ZOGMATE_GIPHY_URL` la remplace pour
/// les essais sans réseau.
fn api() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ZOGMATE_GIPHY_URL") {
        return url;
    }
    API.to_string()
}

/// Seules les images servies par GIPHY sont téléchargées.
fn trusted(url: &str) -> bool {
    #[cfg(debug_assertions)]
    if let Ok(test) = std::env::var("ZOGMATE_GIPHY_URL") {
        let origin = test.split('/').take(3).collect::<Vec<_>>().join("/");
        if url.starts_with(&origin) {
            return true;
        }
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.contains('@')
        && !host.contains(':')
        && (host == "giphy.com" || host.ends_with(".giphy.com"))
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Lit la réponse de GIPHY. Les GIF sans image exploitable sont écartés.
pub fn parse(body: &str) -> Result<Vec<Gif>> {
    let json: serde_json::Value =
        serde_json::from_str(body).context("réponse de GIPHY illisible")?;
    let Some(data) = json["data"].as_array() else {
        let message = json["meta"]["msg"]
            .as_str()
            .or_else(|| json["message"].as_str())
            .unwrap_or("réponse de GIPHY inattendue");
        bail!("{message}");
    };
    let mut out = Vec::new();
    for item in data {
        let images = &item["images"];
        let url = |name: &str| {
            images[name]["url"]
                .as_str()
                .filter(|u| trusted(u))
                .map(str::to_string)
        };
        let number = |name: &str, field: &str| -> u64 {
            let v = &images[name][field];
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .unwrap_or(0)
        };
        // Version envoyée : la plus légère qui reste de bonne qualité.
        let full = ["downsized", "fixed_height", "fixed_width", "original"]
            .into_iter()
            .find(|name| {
                let size = number(name, "size");
                url(name).is_some() && size <= MAX_GIF
            })
            .and_then(url);
        let preview = url("fixed_width_downsampled")
            .or_else(|| url("fixed_width"))
            .or_else(|| url("fixed_width_small"));
        let still = url("fixed_width_still")
            .or_else(|| url("fixed_width_small_still"))
            .or_else(|| preview.clone());
        let (Some(id), Some(full), Some(preview), Some(still)) =
            (item["id"].as_str(), full, preview, still)
        else {
            continue;
        };
        out.push(Gif {
            id: id
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(40)
                .collect(),
            title: item["title"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(80)
                .collect(),
            still,
            preview,
            full,
            width: number("fixed_width", "width").max(1) as u32,
            height: number("fixed_width", "height").max(1) as u32,
        });
    }
    Ok(out)
}

/// Cherche des GIF. Sans mots, renvoie ceux du moment.
pub fn search(key: &str, query: &str, english: bool, offset: usize) -> Result<Vec<Gif>> {
    let query: String = query.trim().chars().take(50).collect();
    let common = format!(
        "api_key={}&limit={PAGE}&offset={offset}&rating=pg-13&bundle=messaging_non_clips",
        encode(key)
    );
    let url = if query.is_empty() {
        format!("{}/trending?{common}", api())
    } else {
        format!(
            "{}/search?{common}&q={}&lang={}",
            api(),
            encode(&query),
            if english { "en" } else { "fr" }
        )
    };
    let mut response = match agent().get(&url).call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(401 | 403)) => bail!("clé GIPHY refusée"),
        Err(ureq::Error::StatusCode(429)) => {
            bail!("trop de recherches pour l'instant, réessaie dans quelques minutes")
        }
        Err(e) => return Err(e).context("GIPHY est injoignable"),
    };
    let body = response
        .body_mut()
        .read_to_string()
        .context("GIPHY est injoignable")?;
    parse(&body)
}

/// Télécharge une image de GIPHY (au plus `max` octets).
pub fn fetch(url: &str, max: u64) -> Result<Vec<u8>> {
    if !trusted(url) {
        bail!("adresse d'image inattendue");
    }
    let mut response = agent().get(url).call().context("image GIPHY injoignable")?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .context("téléchargement du GIF interrompu")?;
    traffic::received(Use::Gifs, bytes.len());
    if bytes.len() as u64 > max {
        bail!("GIF trop volumineux");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"data":[
      {"id":"abc123","title":"Chat qui danse","images":{
        "fixed_width":{"url":"https://media2.giphy.com/media/abc123/200w.gif","width":"200","height":"113","size":"812345"},
        "fixed_width_small":{"url":"https://media2.giphy.com/media/abc123/100w.gif","width":"100","height":"56"},
        "fixed_width_small_still":{"url":"https://media2.giphy.com/media/abc123/100w_s.gif"},
        "downsized":{"url":"https://media2.giphy.com/media/abc123/giphy-downsized.gif","size":"1500000"},
        "original":{"url":"https://media2.giphy.com/media/abc123/giphy.gif","size":"9000000"}}},
      {"id":"evil","title":"Ailleurs","images":{
        "fixed_width":{"url":"https://example.com/x.gif","width":"200","height":"100"},
        "downsized":{"url":"https://giphy.com.example.com/x.gif","size":"10"}}},
      {"id":"lourd","title":"Trop gros","images":{
        "fixed_width":{"url":"https://media.giphy.com/media/lourd/200w.gif","width":200,"height":200,"size":"900000"},
        "fixed_width_still":{"url":"https://media.giphy.com/media/lourd/200w_s.gif"},
        "downsized":{"url":"https://media.giphy.com/media/lourd/d.gif","size":"99000000"}}}
    ],"pagination":{"total_count":3,"count":3,"offset":0},"meta":{"status":200,"msg":"OK"}}"#;

    #[test]
    fn reads_a_search_answer() {
        let gifs = parse(SAMPLE).unwrap();
        assert_eq!(gifs.len(), 2, "{gifs:?}");
        assert_eq!(gifs[0].id, "abc123");
        assert_eq!(gifs[0].title, "Chat qui danse");
        assert_eq!(
            gifs[0].full,
            "https://media2.giphy.com/media/abc123/giphy-downsized.gif"
        );
        assert_eq!(
            gifs[0].still,
            "https://media2.giphy.com/media/abc123/100w_s.gif"
        );
        assert_eq!((gifs[0].width, gifs[0].height), (200, 113));
        // Version « downsized » trop lourde : on prend la suivante.
        assert_eq!(gifs[1].full, "https://media.giphy.com/media/lourd/200w.gif");
        assert_eq!(
            gifs[1].preview,
            "https://media.giphy.com/media/lourd/200w.gif"
        );
    }

    #[test]
    fn errors_are_reported() {
        let e = parse(r#"{"meta":{"status":401,"msg":"Unauthorized"}}"#).unwrap_err();
        assert!(e.to_string().contains("Unauthorized"));
        assert!(parse("pas du json").is_err());
    }

    #[test]
    fn only_giphy_hosts_are_trusted() {
        assert!(trusted("https://media0.giphy.com/media/x/giphy.gif"));
        assert!(trusted("https://giphy.com/x.gif"));
        assert!(!trusted("http://media0.giphy.com/x.gif"));
        assert!(!trusted("https://giphy.com.example.org/x.gif"));
        assert!(!trusted("https://example.org/giphy.com/x.gif"));
        assert!(!trusted("https://user@evil.org#.giphy.com/x.gif"));
        assert!(!trusted("https://evilgiphy.com/x.gif"));
    }

    #[test]
    fn keys_are_checked() {
        assert_eq!(
            key(" abcdEFGH12345678 ").as_deref(),
            Some("abcdEFGH12345678")
        );
        assert!(key("trop-court").is_none());
        assert!(key("abcd efgh 1234 5678 9").is_none());
        assert_eq!(encode("chat drôle & co"), "chat%20dr%C3%B4le%20%26%20co");
    }
}

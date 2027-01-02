//! Deux téléphones sur un vrai serveur : ils se voient, s'écrivent et s'entendent,
//! le son passant par le relais comme sur Android.

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::device::relay::{self, Phone};
use zogmate_client::fed;
use zogmate_mobile::{Host, Hub};

const RATE: u32 = 48_000;

/// Un micro qui chante toujours, et des haut-parleurs qui mesurent ce qu'ils jouent.
struct Room {
    open: Arc<Mutex<Vec<(bool, u64)>>>,
}

static LOUDEST: AtomicU64 = AtomicU64::new(0);
static SING: AtomicBool = AtomicBool::new(false);

impl Phone for Room {
    fn open(&self, input: bool, ticket: u64) -> anyhow::Result<u32> {
        self.open.lock().unwrap().push((input, ticket));
        let open = self.open.clone();
        std::thread::spawn(move || {
            let mut t = 0f32;
            let mut next = Instant::now();
            while open.lock().unwrap().contains(&(input, ticket)) {
                if input {
                    let on = SING.load(Ordering::Relaxed);
                    let mut sound = [0i16; 480];
                    for s in &mut sound {
                        t += 1.0 / RATE as f32;
                        let swell = 0.6 + 0.4 * (t * 25.0).sin();
                        let wave: f32 = (1..6)
                            .map(|h| (t * 180.0 * h as f32 * std::f32::consts::TAU).sin())
                            .sum();
                        *s = if on {
                            (wave * swell * 3000.0) as i16
                        } else {
                            3
                        };
                    }
                    relay::capture(ticket, &sound);
                } else {
                    let mut out = [0i16; 960];
                    relay::play(ticket, &mut out);
                    let top = out.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
                    LOUDEST.fetch_max(u64::from(top), Ordering::Relaxed);
                }
                next += Duration::from_millis(10);
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        });
        Ok(RATE)
    }

    fn close(&self, input: bool, ticket: u64) {
        self.open.lock().unwrap().retain(|o| *o != (input, ticket));
    }
}

#[derive(Default)]
struct Diary(Mutex<Vec<Value>>);

impl Host for Diary {
    fn event(&self, json: String) {
        self.0
            .lock()
            .unwrap()
            .push(serde_json::from_str(&json).unwrap());
    }
}

impl Diary {
    fn wait<T>(&self, what: &str, find: impl Fn(&Value) -> Option<T>) -> T {
        let started = Instant::now();
        loop {
            if let Some(t) = self.0.lock().unwrap().iter().find_map(&find) {
                return t;
            }
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "rien reçu : {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn any(&self, find: impl Fn(&Value) -> bool) -> bool {
        self.0.lock().unwrap().iter().any(find)
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("zog-mobile-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn two_phones_meet_write_and_hear_each_other() {
    let server_dir = Scratch::new("serveur");
    let rt = tokio::runtime::Runtime::new().unwrap();
    let _inside = rt.enter();
    let cfg = zogmate_server::config::Config {
        bind: "127.0.0.1:0".parse().unwrap(),
        upnp: false,
        public_ip_lookup: false,
        twitch_lookup: false,
        announce: false,
        web: false,
        ..Default::default()
    };
    let server = zogmate_server::start(&cfg, &server_dir.0).unwrap();

    let open = Arc::new(Mutex::new(Vec::new()));
    relay::set_phone(Box::new(Room { open: open.clone() }));

    let phone = |name: &str| {
        let dir = Scratch::new(name);
        let diary = Arc::new(Diary::default());
        let hub = Hub::new(dir.0.clone(), diary.clone());
        let identity = hub.call("identity", json!({})).unwrap();
        assert_eq!(identity["tag"].as_str().unwrap().len(), 5);
        hub.call(
            "connect",
            json!({ "server": server.addr.to_string(), "nickname": name }),
        )
        .unwrap();
        let me = diary.wait("accueil", |e| e["msg"]["Welcome"]["your_id"].as_u64());
        (dir, diary, hub, me)
    };
    let (_a, lea_sees, lea, lea_id) = phone("Léa");
    let (_b, max_sees, max, max_id) = phone("Max");
    lea_sees.wait("Max arrive", |e| {
        (e["msg"]["ClientJoined"]["id"] == max_id).then_some(())
    });

    max.call(
        "send",
        json!({ "Chat": { "target": { "Client": lea_id }, "text": "Coucou **Léa**", "file": null } }),
    )
    .unwrap();
    lea_sees.wait("message", |e| {
        (e["msg"]["Chat"]["text"] == "Coucou **Léa**").then_some(())
    });

    // Max parle, Léa l'entend.
    lea.call("cut", json!({ "mic": true })).unwrap();
    max_sees.wait("micro de Léa coupé", |e| {
        let s = &e["msg"]["ClientState"];
        (s["id"] == lea_id && s["muted"] == true).then_some(())
    });
    max.call("tune", json!({ "mode": "Continuous", "denoise": 0 }))
        .unwrap();
    SING.store(true, Ordering::Relaxed);
    lea_sees.wait("Max parle", |e| {
        let who = e["speaking"].as_array()?;
        who.contains(&json!(max_id)).then_some(())
    });
    std::thread::sleep(Duration::from_millis(500));
    assert!(LOUDEST.load(Ordering::Relaxed) > 500, "on n'entend rien");

    // Max partage son écran, Léa le regarde.
    let screen: Vec<u8> = [200, 100, 50, 255].repeat(320 * 180);
    fed::rgba(&screen, 320, 180, 320 * 4).unwrap();
    max.call(
        "share",
        json!({ "reach": ["Channel", max_sees.wait("canal", |e| {
        let all = e["msg"]["Welcome"]["clients"].as_array()?;
        all.iter().find(|c| c["id"] == max_id)?["channel"].as_u64()
    })] }),
    )
    .unwrap();
    lea_sees.wait("Max partage", |e| {
        let s = &e["msg"]["ClientUpdated"];
        (s["id"] == max_id && s["sharing"] == true).then_some(())
    });
    lea.call("watch", json!({ "client": max_id })).unwrap();
    let who = max_id as zogmate_proto::ClientId;
    let mut image = Vec::new();
    let asked = Instant::now();
    let version = loop {
        match lea.picture(who, false, 0, &mut image) {
            Some((size, 0)) => image = vec![0; size[0] * size[1] * 4],
            Some((size, version)) => {
                assert_eq!(size, [320, 180]);
                break version;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
        assert!(asked.elapsed() < Duration::from_secs(15), "aucune image");
    };
    assert!(version > 0);
    let middle = &image[(90 * 320 + 160) * 4..][..3];
    let near = middle
        .iter()
        .zip([200u8, 100, 50])
        .all(|(a, b)| a.abs_diff(b) < 12);
    assert!(near, "couleurs : {middle:?}");
    // Il passe de l'écran à la caméra, d'une autre forme, puis change de qualité :
    // Léa continue de le voir, et rien ne s'arrête.
    for (wide, high, fps) in [(180, 320, 24), (240, 426, 30), (320, 180, 15)] {
        fed::clear();
        max.call(
            "share",
            json!({ "change": true, "max_height": 0, "fps": fps }),
        )
        .unwrap();
        fed::rgba(
            &[50, 100, 200, 255].repeat(wide * high),
            wide,
            high,
            wide * 4,
        )
        .unwrap();
        let asked = Instant::now();
        let mut seen = 0;
        loop {
            match lea.picture(who, false, seen, &mut image) {
                Some((size, 0)) => image = vec![0; size[0] * size[1] * 4],
                Some((size, _)) if size == [wide, high] => break,
                Some((_, version)) => seen = version,
                None => std::thread::sleep(Duration::from_millis(20)),
            }
            assert!(
                asked.elapsed() < Duration::from_secs(15),
                "l'image {wide} x {high} n'arrive pas"
            );
        }
    }
    assert!(!max_sees.any(|e| e["on"] == "share_stopped"), "coupé");
    // Max voit ce qu'il montre.
    let mine = max.picture(0, false, 0, &mut image);
    assert!(mine.is_some_and(|(size, _)| size[0] >= 160));
    // Un clip : tout ce qui est passé, puis le moment choisi.
    std::thread::sleep(Duration::from_millis(1500));
    let film = std::env::temp_dir().join(format!("zogmate-clip-{}.mp4", std::process::id()));
    let whole = lea
        .call("clip_open", json!({ "client": max_id, "path": film }))
        .unwrap();
    assert!(whole.as_f64().unwrap() > 1.0, "{whole}");
    assert_eq!(&std::fs::read(&film).unwrap()[4..8], b"ftyp");
    let part = json!({ "from": 0.2, "to": 1.0, "path": film });
    lea.call("clip_save", part.clone()).unwrap();
    assert_eq!(&std::fs::read(&film).unwrap()[4..8], b"ftyp");
    lea.call("clip_close", json!({})).unwrap();
    assert!(lea.call("clip_save", part).is_err());
    let _ = std::fs::remove_file(film);
    lea.call("unwatch", json!({ "client": max_id })).unwrap();
    max.call("stop_share", json!({})).unwrap();
    max_sees.wait("partage fini", |e| {
        (e["on"] == "share_stopped" && e["error"].is_null()).then_some(())
    });

    // Partir rend le micro et la sortie, et n'annonce pas une panne.
    max.call("disconnect", json!({})).unwrap();
    lea_sees.wait("Max part", |e| {
        (e["msg"]["ClientLeft"]["id"] == max_id).then_some(())
    });
    lea.call("disconnect", json!({})).unwrap();
    let left = Instant::now();
    while !open.lock().unwrap().is_empty() {
        assert!(left.elapsed() < Duration::from_secs(5), "son resté ouvert");
        std::thread::sleep(Duration::from_millis(20));
    }
    let lost = |d: &Diary| {
        d.0.lock()
            .unwrap()
            .iter()
            .any(|e| e["on"] == "disconnected")
    };
    assert!(!lost(&lea_sees) && !lost(&max_sees));
    assert!(lea.call("send", json!("ListBans")).is_err());
}

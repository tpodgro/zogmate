//! L'overlay dans OBS : une petite page que Zogmate sert sur cet ordinateur
//! seulement, à ajouter comme source « Navigateur ».
//!
//! Elle ne dépend pas de l'overlay à l'écran, et rien n'est dessiné tant
//! qu'OBS ne demande rien. La page attend sa réponse : l'image ne part que
//! lorsqu'elle a changé.

use super::{Image, Known, Options, REST, Scene, Shared, Studio, Style, sample};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const PAGE: &str = include_str!("obs.html");
/// Port proposé d'abord ; un autre s'il est pris.
const PORT: u16 = 47_624;
/// Attente la plus longue avant de répondre que rien n'a changé.
const HOLD: Duration = Duration::from_secs(10);
/// Sans demande depuis ce temps, OBS n'est plus là.
const GONE: Duration = Duration::from_secs(15);
/// Durée de l'exemple.
const EXAMPLE: Duration = Duration::from_secs(30);
/// Pages servies à la fois : au-delà, on ne répond plus.
const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Obs {
    pub on: bool,
    /// Port et clé du lien, choisis au premier allumage puis gardés : le lien
    /// collé dans OBS reste bon.
    pub port: u16,
    pub key: String,
    /// Apparence, à part de celle de l'overlay à l'écran.
    pub look: Options,
}

impl Default for Obs {
    fn default() -> Self {
        Self {
            on: false,
            port: 0,
            key: String::new(),
            look: Options {
                style: Style::Pills,
                // Vu dans une vidéo, souvent sur un petit écran.
                size: 1.5,
                ..Default::default()
            },
        }
    }
}

impl Obs {
    /// Nouveau lien, sur un port libre.
    pub fn renew(&mut self) {
        let free = |port| {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok()?;
            listener.local_addr().ok().map(|a| a.port())
        };
        self.port = free(PORT).or_else(|| free(0)).unwrap_or(PORT);
        self.key = zogmate_client::net::random_hex(8);
    }

    pub fn link(&self) -> String {
        format!("http://127.0.0.1:{}/{}/", self.port, self.key)
    }
}

/// Dernière image, et ce qu'elle montre.
struct Frame {
    version: u64,
    of: Option<(Scene, Options, Known)>,
    png: Arc<Vec<u8>>,
    studio: Option<Studio>,
}

struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Une visite réveille le fil qui attend les demandes : le port est
        // libre dès le retour.
        let there = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).is_ok();
        if let Some(thread) = self.thread.take().filter(|_| there) {
            let _ = thread.join();
        }
    }
}

pub(super) struct Feed {
    options: Mutex<Obs>,
    frame: Mutex<Frame>,
    bell: Condvar,
    server: Mutex<Option<Server>>,
    /// Dernière demande d'OBS.
    seen: Mutex<Option<Instant>>,
    /// Début de l'exemple.
    example: Mutex<Option<Instant>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Feed {
    pub fn new(options: &Obs) -> Self {
        // Jamais le même numéro d'un lancement à l'autre : une page restée
        // ouverte redemande l'image.
        let start = SystemTime::now().duration_since(UNIX_EPOCH);
        Self {
            options: Mutex::new(options.clone()),
            frame: Mutex::new(Frame {
                version: start.map_or(0, |d| d.as_millis() as u64),
                of: None,
                png: Arc::default(),
                studio: None,
            }),
            bell: Condvar::new(),
            server: Mutex::new(None),
            seen: Mutex::new(None),
            example: Mutex::new(None),
        }
    }

    pub fn on(&self) -> bool {
        lock(&self.options).on
    }

    pub fn wake(&self) {
        self.bell.notify_all();
    }

    pub fn set(&self, options: &Obs) {
        *lock(&self.options) = options.clone();
        self.wake();
    }

    pub fn watched(&self) -> bool {
        lock(&self.seen).is_some_and(|at| at.elapsed() < GONE)
    }

    pub fn serving(&self) -> bool {
        lock(&self.server).is_some()
    }

    pub fn show_example(&self) {
        *lock(&self.example) = Some(Instant::now());
        self.wake();
    }

    pub fn example_on(&self) -> bool {
        lock(&self.example).is_some_and(|at| at.elapsed() < EXAMPLE)
    }

    /// Rend la mémoire du dessin quand OBS est parti.
    pub fn rest(&self) {
        if !self.watched()
            && let Ok(mut frame) = self.frame.try_lock()
            && frame.studio.is_some()
        {
            frame.studio = None;
            frame.of = None;
        }
    }
}

/// Ouvre ou ferme la porte selon les réglages. Un port encore pris (l'ancien
/// Zogmate après une mise à jour) se retente : à rappeler de temps en temps.
pub(super) fn serve(shared: &Arc<Shared>) {
    let feed = &shared.obs;
    let (on, port) = {
        let o = lock(&feed.options);
        (o.on && !o.key.is_empty(), o.port)
    };
    let mut server = lock(&feed.server);
    if server.as_ref().is_some_and(|s| !on || s.port != port) {
        *server = None;
    }
    if !on || server.is_some() {
        return;
    }
    // Cet ordinateur seulement : ni le réseau, ni le pare-feu ne sont concernés.
    let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, port)) else {
        return;
    };
    let stop = Arc::new(AtomicBool::new(false));
    let (shared, stopped) = (shared.clone(), stop.clone());
    let thread = std::thread::Builder::new()
        .name("obs".into())
        .spawn(move || listen(&shared, &listener, &stopped));
    if let Ok(thread) = thread {
        *server = Some(Server {
            port,
            stop,
            thread: Some(thread),
        });
    }
}

fn listen(shared: &Arc<Shared>, listener: &TcpListener, stop: &Arc<AtomicBool>) {
    let busy = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok(stream) = stream else {
            // Plus de place dans le système : inutile d'insister sans pause.
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if busy.load(Ordering::Relaxed) >= MOST {
            continue;
        }
        busy.fetch_add(1, Ordering::Relaxed);
        let (shared, stop, left) = (shared.clone(), stop.clone(), busy.clone());
        let spawned = std::thread::Builder::new()
            .name("obs-page".into())
            .spawn(move || {
                let _ = answer(&shared, stream, &stop);
                left.fetch_sub(1, Ordering::Relaxed);
            });
        if spawned.is_err() {
            busy.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// Première ligne d'une demande : ce qui est demandé.
fn asked(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    let mut part = [0; 1024];
    let until = Instant::now() + Duration::from_secs(5);
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut part).ok()?;
        if n == 0 || head.len() > 16_384 || Instant::now() > until {
            return None;
        }
        head.extend_from_slice(&part[..n]);
    }
    let head = String::from_utf8_lossy(&head);
    let mut words = head.lines().next()?.split(' ');
    (words.next()? == "GET").then_some(())?;
    words.next().map(str::to_string)
}

fn send(stream: &mut TcpStream, status: &str, more: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nCross-Origin-Resource-Policy: same-origin\r\n\
         Connection: close\r\n{more}\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)
}

fn answer(shared: &Shared, mut stream: TcpStream, stop: &AtomicBool) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let Some(path) = asked(&mut stream) else {
        return Ok(());
    };
    // Sans la clé, un site ouvert dans un navigateur de ce PC n'apprend rien.
    let key = lock(&shared.obs.options).key.clone();
    let rest = path.strip_prefix('/').and_then(|p| p.strip_prefix(&key));
    let rest = rest.filter(|_| !key.is_empty());
    match rest {
        Some("" | "/") => {
            let more = "Content-Type: text/html; charset=utf-8\r\n\
                Content-Security-Policy: default-src 'none'; connect-src 'self'; img-src blob:; \
                script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\n";
            send(&mut stream, "200 OK", more, PAGE.as_bytes())
        }
        Some(rest) if rest.starts_with("/image?v=") => {
            let had = rest["/image?v=".len()..].parse().ok();
            match changed(shared, had, stop) {
                Some((version, place, png)) => {
                    let side = |v: f32| if v < 0.5 { "start" } else { "end" };
                    let more = format!(
                        "Content-Type: image/png\r\nX-Version: {version}\r\nX-Place: {} {}\r\n",
                        side(place[0]),
                        side(place[1])
                    );
                    send(&mut stream, "200 OK", &more, &png)
                }
                None => send(&mut stream, "204 No Content", "", &[]),
            }
        }
        _ => send(&mut stream, "404 Not Found", "", &[]),
    }
}

type Shot = (u64, [f32; 2], Arc<Vec<u8>>);

/// Attend une image différente de `had`. `None` : rien de neuf.
fn changed(shared: &Shared, had: Option<u64>, stop: &AtomicBool) -> Option<Shot> {
    let feed = &shared.obs;
    let until = Instant::now() + HOLD;
    let mut frame = lock(&feed.frame);
    loop {
        *lock(&feed.seen) = Some(Instant::now());
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        refresh(shared, &mut frame);
        if had != Some(frame.version) {
            let place = frame.of.as_ref().map_or([0.0; 2], |(_, o, _)| o.place);
            return Some((frame.version, place, frame.png.clone()));
        }
        if Instant::now() >= until {
            return None;
        }
        let waited = feed.bell.wait_timeout(frame, REST);
        frame = waited.map_or_else(|e| e.into_inner().0, |(f, _)| f);
    }
}

/// Redessine si ce qu'il y a à montrer a changé.
fn refresh(shared: &Shared, frame: &mut Frame) {
    let options = lock(&shared.obs.options).look.clone().sane();
    let example = *lock(&shared.obs.example);
    let example = example.map(|at| at.elapsed()).filter(|t| *t < EXAMPLE);
    let scene = match example {
        Some(time) => {
            let mut scene = sample((time.as_secs_f32() / 1.6) as usize, true);
            scene.people.retain(|p| p.talking || !options.talking_only);
            scene
        }
        // Un chuchotement ne regarde pas les viewers.
        None => lock(&shared.roster).public_scene(&shared.controls, &options),
    };
    let known = lock(&shared.faces).clone();
    let now = (scene, options, known);
    if frame.of.as_ref() == Some(&now) {
        return;
    }
    let png = if now.0.people.is_empty() {
        Vec::new()
    } else {
        let studio = frame.studio.get_or_insert_with(Studio::new);
        studio.load_faces(&now.2);
        png(&studio.draw(&now.0, &now.1, 1.0))
    };
    // Ce qui a changé ne se voit pas toujours : rien à renvoyer alors.
    let moved = frame.of.as_ref().map(|(_, o, _)| o.place) != Some(now.1.place);
    if moved || *frame.png != png {
        frame.png = Arc::new(png);
        frame.version += 1;
    }
    frame.of = Some(now);
}

fn png(image: &Image) -> Vec<u8> {
    use image::ImageEncoder;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    // Le PNG veut les couleurs sans l'opacité.
    let pixels: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|&[r, g, b, a]| {
            let plain = |c: u8| match a {
                0 => 0,
                a => ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8,
            };
            [plain(r), plain(g), plain(b), a]
        })
        .collect();
    let mut out = Vec::new();
    let (w, h) = (image.width as u32, image.height as u32);
    let encoder = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub);
    match encoder.write_image(&pixels, w, h, image::ExtendedColorType::Rgba8) {
        Ok(()) => out,
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Overlay, When, tests::roster};
    use super::*;
    use zogmate_client::audio::{Controls, TransmitMode};

    fn get(o: &Obs, path: &str) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, o.port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let cut = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let head = String::from_utf8(all[..cut].to_vec()).unwrap();
        (head, all[cut + 4..].to_vec())
    }

    fn version(head: &str) -> &str {
        let line = head.lines().find(|l| l.starts_with("X-Version: "));
        line.unwrap().trim_start_matches("X-Version: ")
    }

    #[test]
    fn obs_sees_who_talks_while_the_overlay_is_off() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut o = Obs {
            on: true,
            ..Default::default()
        };
        // Un port à part : une autre épreuve ou Zogmate peut tenir l'habituel.
        o.renew();
        let free = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        o.port = free.local_addr().unwrap().port();
        drop(free);
        let overlay = Overlay::new(controls.clone(), &Options::default(), &o);
        assert_eq!(overlay.0.when(), When::Never);
        assert!(overlay.0.obs.serving() && !overlay.0.obs.watched());

        let (head, page) = get(&o, &format!("/{}/", o.key));
        assert!(head.starts_with("HTTP/1.1 200") && page == PAGE.as_bytes());
        for wrong in ["/", "/image?v=", "/0123456789abcdef/image?v="] {
            assert!(get(&o, wrong).0.starts_with("HTTP/1.1 404"), "{wrong}");
        }

        // Personne : une image vide, pour effacer la précédente.
        let image = format!("/{}/image?v=", o.key);
        let (head, body) = get(&o, &image);
        assert!(body.is_empty());
        assert!(overlay.0.obs.watched());

        *lock(&overlay.0.roster) = roster();
        let (head, quiet) = get(&o, &format!("{image}{}", version(&head)));
        let first = image::load_from_memory(&quiet).unwrap().to_rgba8();
        assert!(first.pixels().any(|p| p[3] == 0) && first.pixels().any(|p| p[3] > 200));

        // Quelqu'un parle : la demande en attente reçoit la nouvelle image.
        let waiting = {
            let (o, path) = (o.clone(), format!("{image}{}", version(&head)));
            std::thread::spawn(move || get(&o, &path))
        };
        std::thread::sleep(Duration::from_millis(100));
        assert!(!waiting.is_finished());
        controls.speaking.lock().unwrap().insert(2);
        overlay.wake();
        let (_, talking) = waiting.join().unwrap();
        assert!(!talking.is_empty() && talking != quiet);

        // Ce qu'on me chuchote ne se voit pas : l'anneau de qui parle s'en va.
        // Les flammes sont orange aussi, et bougent un peu d'une image à l'autre.
        let orange = |png: &[u8]| {
            let image = image::load_from_memory(png).unwrap().to_rgba8();
            let talk = super::super::TALK.to_array();
            image.pixels().filter(|p| p.0 == talk).count()
        };
        let ring = orange(&talking) - orange(&quiet);
        assert!(ring > 200);
        let mut whispers = controls.whispers_in.lock().unwrap();
        whispers.insert(2, Instant::now() + Duration::from_secs(60));
        drop(whispers);
        let (_, whispered) = get(&o, &image);
        assert!(orange(&whispered) < orange(&quiet) + ring / 4);

        // Éteint : la porte se ferme, et le port se reprend aussitôt.
        o.on = false;
        overlay.set_obs(&o);
        assert!(!overlay.0.obs.serving());
        assert!(TcpListener::bind((Ipv4Addr::LOCALHOST, o.port)).is_ok());
    }
}

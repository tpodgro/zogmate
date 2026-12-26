//! Le service HTTP, volontairement minuscule : une demande par connexion.
//!
//! * `POST /sparks/v1` : une demande signée, rend l'état du compte et son reçu.
//! * `GET /sparks/cle` : clé publique du registre.
//! * `POST /admin` : gestion des codes, avec la clé d'administration et depuis
//!   cette machine seulement (voir `zogmate-registre code`).

use crate::ledger::{Ledger, Refusal, State};
use crate::rules::Tier;
use crate::signed::{Action, CLOCK_SKEW, Receipt, Request, Seal};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAX_HEAD: usize = 8 * 1024;
const MAX_BODY: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_CONNECTIONS: usize = 512;

/// Par adresse : demandes par minute, et comptes ouverts par jour. Une bande
/// peut partager une même adresse, d'où la marge.
const PER_MINUTE: u32 = 240;
const OPENED_PER_DAY: u32 = 20;

#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub state: State,
    pub receipt: Receipt,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Admin {
    Make {
        tier: Tier,
        uses: u32,
        until: Option<u64>,
        note: String,
    },
    List,
    Revoke(String),
}

/// Compteurs en mémoire : aucune adresse n'est écrite sur le disque.
#[derive(Default)]
struct Limits {
    minute: u64,
    asked: HashMap<IpAddr, u32>,
    day: u64,
    opened: HashMap<IpAddr, u32>,
    /// Demandes déjà vues, et le moment où leur date sera trop vieille.
    seen: HashMap<(String, String), u64>,
}

struct Inner {
    ledger: Ledger,
    limits: Limits,
}

pub struct Service {
    inner: Mutex<Inner>,
    seal: Seal,
    admin_key: String,
}

type Reply = (u16, serde_json::Value);

fn refuse(status: u16, error: &str) -> Reply {
    (status, json!({ "error": error }))
}

impl Service {
    pub fn new(ledger: Ledger, seal: Seal, admin_key: String) -> Self {
        Self {
            inner: Mutex::new(Inner {
                ledger,
                limits: Limits::default(),
            }),
            seal,
            admin_key,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Traite une demande signée, venue de `from`, à l'heure `now`.
    pub fn ask(&self, data: &[u8], from: IpAddr, now: u64) -> Reply {
        {
            let limits = &mut self.lock().limits;
            if limits.minute != now / 60 {
                limits.minute = now / 60;
                limits.asked.clear();
                limits.seen.retain(|_, until| *until >= now);
            }
            let asked = limits.asked.entry(from).or_default();
            *asked += 1;
            if *asked > PER_MINUTE {
                return refuse(429, "too_many");
            }
        }
        // La signature se vérifie sans retenir les autres demandes.
        let Ok(request) = serde_json::from_slice::<Request>(data) else {
            return refuse(400, "bad_request");
        };
        let checked = match request.check() {
            Ok(checked) => checked,
            Err(e) => {
                tracing::debug!("demande refusée : {e}");
                return refuse(403, "bad_signature");
            }
        };
        if checked.time.abs_diff(now) > CLOCK_SKEW {
            // L'application recale son horloge et recommence.
            return (409, json!({ "error": "clock", "time": now }));
        }
        let id = checked.identity;
        let mut inner = self.lock();
        let Inner { ledger, limits } = &mut *inner;
        let until = checked.time + CLOCK_SKEW;
        if limits
            .seen
            .insert((id.clone(), checked.nonce), until)
            .is_some()
        {
            return refuse(409, "replayed");
        }
        if checked.action == Action::Open && !ledger.is_open(&id) {
            if limits.day != now / crate::rules::DAY {
                limits.day = now / crate::rules::DAY;
                limits.opened.clear();
            }
            let opened = limits.opened.entry(from).or_default();
            if *opened >= OPENED_PER_DAY {
                return refuse(429, "too_many");
            }
            *opened += 1;
        }
        match ledger.act(&id, checked.action, now) {
            Ok(state) => {
                let receipt = self.seal.receipt(&ledger.unlocked(&id));
                (200, json!(Answer { state, receipt }))
            }
            Err(refusal) => refused(refusal),
        }
    }

    fn admin(&self, key: Option<&str>, data: &[u8], now: u64) -> Reply {
        // Comparer les empreintes : la durée ne dit rien de la clé.
        let digest = |k: &str| <sha2::Sha256 as sha2::Digest>::digest(k);
        if key.map(digest) != Some(digest(&self.admin_key)) {
            return refuse(403, "forbidden");
        }
        let Ok(order) = serde_json::from_slice::<Admin>(data) else {
            return refuse(400, "bad_request");
        };
        let ledger = &mut self.lock().ledger;
        let done = match order {
            Admin::Make {
                tier,
                uses,
                until,
                note,
            } => ledger
                .make_code(tier, uses, until, &note, now)
                .map(|code| json!({ "code": code })),
            Admin::List => Ok(json!(ledger.codes())),
            Admin::Revoke(id) => ledger.revoke_code(&id, now).map(|()| json!({})),
        };
        done.map_or_else(refused, |v| (200, v))
    }

    async fn handle(&self, stream: &mut TcpStream, peer: IpAddr) -> std::io::Result<()> {
        let reply = match read_request(stream).await? {
            Err(reply) => reply,
            Ok(r) => match (r.method.as_str(), r.path.as_str()) {
                ("POST", "/sparks/v1") => {
                    // Le serveur web placé devant ajoute la vraie adresse en
                    // dernier. On ne le croit que s'il tourne ici.
                    let from = r
                        .forwarded
                        .as_deref()
                        .filter(|_| peer.is_loopback())
                        .and_then(|f| f.rsplit(',').next()?.trim().parse().ok())
                        .unwrap_or(peer);
                    self.ask(&r.body, from, crate::now())
                }
                ("GET", "/sparks/cle") => (200, json!({ "key": crate::hex(&self.seal.public()) })),
                ("POST", "/admin") if peer.is_loopback() && r.forwarded.is_none() => {
                    self.admin(r.key.as_deref(), &r.body, crate::now())
                }
                _ => refuse(404, "not_found"),
            },
        };
        let body = reply.1.to_string();
        let head = format!(
            "HTTP/1.1 {} -\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
             Cache-Control: no-store\r\nConnection: close\r\n\r\n",
            reply.0,
            body.len()
        );
        stream.write_all(head.as_bytes()).await?;
        stream.write_all(body.as_bytes()).await?;
        stream.shutdown().await
    }
}

fn refused(refusal: Refusal) -> Reply {
    let status = match refusal {
        Refusal::Unavailable => 503,
        Refusal::BadRequest => 400,
        _ => 422,
    };
    (status, json!({ "error": refusal }))
}

struct Incoming {
    method: String,
    path: String,
    forwarded: Option<String>,
    key: Option<String>,
    body: Vec<u8>,
}

async fn read_request(stream: &mut TcpStream) -> std::io::Result<Result<Incoming, Reply>> {
    let mut data = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if data.len() > MAX_HEAD {
            return Ok(Err(refuse(431, "too_big")));
        }
        match stream.read(&mut chunk).await? {
            0 => return Ok(Err(refuse(400, "bad_request"))),
            n => data.extend_from_slice(&chunk[..n]),
        }
    };
    let head = String::from_utf8_lossy(&data[..end]).into_owned();
    let mut body = data.split_off(end + 4);
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let mut incoming = Incoming {
        method: first.next().unwrap_or("").to_string(),
        path: first.next().unwrap_or("").to_string(),
        forwarded: None,
        key: None,
        body: vec![],
    };
    let mut length = 0;
    for (name, value) in lines.filter_map(|l| l.split_once(':')) {
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => match value.parse::<usize>() {
                Ok(n) if n <= MAX_BODY => length = n,
                _ => return Ok(Err(refuse(413, "too_big"))),
            },
            "transfer-encoding" => return Ok(Err(refuse(411, "bad_request"))),
            "x-forwarded-for" => incoming.forwarded = Some(value.to_string()),
            "x-registre-key" => incoming.key = Some(value.to_string()),
            _ => {}
        }
    }
    while body.len() < length {
        match stream.read(&mut chunk).await? {
            0 => return Ok(Err(refuse(400, "bad_request"))),
            n => body.extend_from_slice(&chunk[..n]),
        }
    }
    body.truncate(length);
    incoming.body = body;
    Ok(Ok(incoming))
}

pub async fn serve(listener: TcpListener, service: Arc<Service>) {
    let slots = Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else {
            return;
        };
        let (mut stream, peer) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("connexion refusée : {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let service = service.clone();
        tokio::spawn(async move {
            let _slot = slot;
            let _ = tokio::time::timeout(TIMEOUT, service.handle(&mut stream, peer.ip())).await;
        });
    }
}

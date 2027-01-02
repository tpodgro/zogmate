//! Le service HTTP, volontairement minuscule : une demande par connexion.
//!
//! * `POST /sparks/v1` : une demande signée, rend l'état du compte et son reçu.
//! * `POST /sparks/feedback` : pareil, avec la place d'une capture d'écran.
//! * `GET /sparks/flux` : WebSocket, prévient quand le compte change (voir `follow`).
//! * `POST /sparks/serveurs` : un serveur allumé se signale (voir `census`).
//! * `POST /sparks/alias` : un serveur demande ou garde son alias (voir `aliases`).
//! * `GET /sparks/alias/NOM` : le serveur que désigne cet alias.
//! * `POST /sparks/secours` : une demande signée, avec la place d'une copie de secours.
//! * `POST /sparks/secours/ouvrir` : la copie que désigne un code (voir `rescue`).
//! * `GET /sparks/cle` : clé publique du registre.
//! * `POST /admin` : gestion des codes, avec la clé d'administration et depuis
//!   cette machine seulement (voir `zogmate-registre code`).

use crate::aliases::Aliases;
use crate::census::{Census, News};
use crate::clicks::{Click, Counter};
use crate::creators::Door;
use crate::follow::{self, Followers};
use crate::ledger::{Ledger, Refusal, State};
use crate::offers::{No, Offers, Standing};
use crate::rescue::{self, Rescues, Seek};
use crate::rules::{Item, SendLimits, Status, Tier};
use crate::signed::{Action, CLOCK_SKEW, Checked, Receipt, Request, Seal};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use zogmate_proto::sparks::Ticket;

const MAX_HEAD: usize = 8 * 1024;
const MAX_BODY: usize = 16 * 1024;
pub(crate) const TIMEOUT: Duration = Duration::from_secs(10);
/// Une demande avec une capture : son adresse, son poids, le temps qu'elle peut
/// prendre, et combien arrivent à la fois.
const PICTURE_PATH: &str = "/sparks/feedback";
const ALIAS_PATH: &str = "/sparks/alias";
/// Une copie de secours pèse un tiers de plus en base64, et sa demande est signée.
const RESCUE_PATH: &str = "/sparks/secours";
const SEEK_PATH: &str = "/sparks/secours/ouvrir";
const RESCUE_BODY: usize = rescue::WEIGHT * 4 / 3 + MAX_BODY;
const PICTURE_BODY: usize = 700 * 1024;
const PICTURE_TIMEOUT: Duration = Duration::from_secs(45);
const PICTURES_AT_ONCE: usize = 16;
/// Le temps laissé pour emporter une réponse du panel, pièce jointe comprise.
const DOWNLOAD: Duration = Duration::from_secs(60);
const MAX_CONNECTIONS: usize = 512;

/// Par adresse : demandes par minute, et comptes ouverts par jour. Une bande
/// peut partager une même adresse, d'où la marge.
const PER_MINUTE: u32 = 240;
const OPENED_PER_DAY: u32 = 20;

#[derive(Debug, Serialize, Deserialize)]
pub struct Answer {
    pub state: State,
    pub receipt: Receipt,
    /// Preuve de la mise que je viens de déposer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<Receipt>,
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
    Overview,
    /// Prix de chaque objet.
    Prices,
    /// Comptes qui se sont servis d'un code, désigné par son identifiant.
    Redeemers(String),
    /// Identité, code de parrainage ou tag.
    Find(String),
    Adjust {
        id: String,
        change: i64,
        note: String,
    },
    Give {
        id: String,
        item: Item,
    },
    Take {
        id: String,
        item: Item,
    },
    /// Pack de tenue, par son numéro : ses objets que ce compte n'a pas encore.
    GivePack {
        id: String,
        pack: u8,
    },
    ClearTier(String),
    /// Limites de dons de tout le monde : les lire, puis les changer.
    Limits,
    SetLimits(SendLimits),
    /// Ce qu'un seul compte peut donner en un jour. Rien : comme tout le monde.
    SetSendLimit {
        id: String,
        limit: Option<u32>,
    },
    /// Code qui donne un nombre de Sparks choisi, sans palier.
    MakeGift {
        amount: u32,
        uses: u32,
        until: Option<u64>,
        note: String,
    },
    /// Le suivi des codes créateur, puis en créer un pour ce compte ou le changer.
    Creators,
    MakeCreator {
        name: String,
        id: String,
        /// Objet Peu commun offert à chaque nouveau.
        item: Item,
        /// Nouveaux récompensés par mois, au plus.
        monthly: u32,
    },
    SetCreator {
        name: String,
        door: Door,
        monthly: u32,
    },
    /// Feedbacks qui en sont là.
    Feedbacks(Status),
    /// La capture jointe à un feedback.
    Picture(u32),
    /// Dit ce que devient un feedback, et verse ce qu'il rapporte.
    Judge {
        n: u32,
        status: Status,
    },
    /// Les demandes de serveur offert, et combien de places sont ouvertes.
    Offers,
    SetPlaces(u32),
    /// Le serveur demandé existe : son identifiant, son adresse et sa clé.
    AcceptOffer {
        n: u32,
        server: String,
        address: String,
        key: Option<String>,
    },
    RefuseOffer(u32),
    /// Un serveur offert est supprimé, par son identifiant : sa place se libère.
    EndOffer(String),
    /// Les alias des serveurs, puis en retirer un et le bloquer, ou le débloquer.
    Aliases,
    BlockAlias {
        name: String,
        on: bool,
    },
    /// Ouvre tout de suite un alias réservé, par son nom.
    OpenAlias(String),
}

/// Envoie un ordre au registre qui tourne sur cette machine. Rend le statut et
/// la réponse.
pub fn order(at: SocketAddr, key: &str, order: &Admin) -> anyhow::Result<Reply> {
    use anyhow::Context;
    use std::io::{Read, Write};
    let body = serde_json::to_string(order)?;
    let mut stream = std::net::TcpStream::connect_timeout(&at, TIMEOUT)
        .with_context(|| format!("aucun registre ne répond sur {at}"))?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    write!(
        stream,
        "POST /admin HTTP/1.1\r\nHost: registre\r\nX-Registre-Key: {}\r\nContent-Length: {}\r\n\r\n{body}",
        key.trim(),
        body.len()
    )?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer)?;
    let (head, body) = answer.split_once("\r\n\r\n").context("réponse illisible")?;
    let status = head.split(' ').nth(1).and_then(|s| s.parse().ok());
    Ok((
        status.context("réponse illisible")?,
        serde_json::from_str(body)?,
    ))
}

/// Compteurs en mémoire : aucune adresse n'est écrite sur le disque.
#[derive(Default)]
struct Limits {
    minute: u64,
    /// Par foyer (voir [`crate::census::home`]).
    asked: HashMap<IpAddr, u32>,
    day: u64,
    opened: HashMap<IpAddr, u32>,
    /// Demandes déjà vues, et le moment où leur date sera trop vieille.
    seen: HashMap<(String, String), u64>,
}

struct Inner {
    ledger: Ledger,
    limits: Limits,
    census: Census,
    clicks: Counter,
    aliases: Aliases,
    offers: Offers,
    rescues: Rescues,
}

pub struct Service {
    inner: Mutex<Inner>,
    seal: Seal,
    admin_key: String,
    pub(crate) followers: Followers,
}

pub type Reply = (u16, serde_json::Value);

pub(crate) fn refuse(status: u16, error: &str) -> Reply {
    (status, json!({ "error": error }))
}

impl Service {
    pub fn new(ledger: Ledger, seal: Seal, admin_key: String) -> Self {
        let clicks = Counter::open(ledger.beside("clics.json"));
        let aliases = Aliases::open(ledger.beside("alias.json"));
        let offers = Offers::open(ledger.beside("offres.json"));
        let rescues = Rescues::open(ledger.beside("secours"));
        Self {
            inner: Mutex::new(Inner {
                ledger,
                clicks,
                aliases,
                offers,
                rescues,
                limits: Limits::default(),
                census: Census::default(),
            }),
            seal,
            admin_key,
            followers: Followers::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Une demande de plus venue de ce foyer.
    fn throttle(&self, from: IpAddr, now: u64) -> Result<(), Reply> {
        let limits = &mut self.lock().limits;
        if limits.minute != now / 60 {
            limits.minute = now / 60;
            limits.asked.clear();
            limits.seen.retain(|_, until| *until >= now);
        }
        let asked = limits.asked.entry(crate::census::home(from)).or_default();
        *asked += 1;
        if *asked > PER_MINUTE {
            return Err(refuse(429, "too_many"));
        }
        Ok(())
    }

    /// Une demande signée n'est ni trop vieille, ni déjà vue.
    fn fresh(&self, identity: &str, time: u64, nonce: &str, now: u64) -> Result<(), Reply> {
        if time.abs_diff(now) > CLOCK_SKEW {
            // L'application recale son horloge et recommence.
            return Err((409, json!({ "error": "clock", "time": now })));
        }
        let once = (identity.to_string(), nonce.to_string());
        let until = time + CLOCK_SKEW;
        if self.lock().limits.seen.insert(once, until).is_some() {
            return Err(refuse(409, "replayed"));
        }
        Ok(())
    }

    /// Vérifie une demande signée, venue de `from`, à l'heure `now`.
    fn vet(&self, data: &[u8], from: IpAddr, now: u64) -> Result<Checked, Reply> {
        self.throttle(from, now)?;
        // La signature se vérifie sans retenir les autres demandes.
        let Ok(request) = serde_json::from_slice::<Request>(data) else {
            return Err(refuse(400, "bad_request"));
        };
        let checked = match request.check() {
            Ok(checked) => checked,
            Err(e) => {
                tracing::debug!("demande refusée : {e}");
                return Err(refuse(403, "bad_signature"));
            }
        };
        self.fresh(&checked.identity, checked.time, &checked.nonce, now)?;
        Ok(checked)
    }

    /// Le compte que cette demande veut suivre.
    pub(crate) fn follow(&self, data: &[u8], from: IpAddr, now: u64) -> Result<String, Reply> {
        let checked = self.vet(data, from, now)?;
        if checked.action != Action::Follow {
            return Err(refuse(400, "bad_request"));
        }
        if !self.lock().ledger.is_open(&checked.identity) {
            return Err(refused(Refusal::NotOpened));
        }
        Ok(checked.identity)
    }

    /// Traite une demande signée, venue de `from`, à l'heure `now`.
    pub fn ask(&self, data: &[u8], from: IpAddr, now: u64) -> Reply {
        let mut checked = match self.vet(data, from, now) {
            Ok(checked) => checked,
            Err(reply) => return reply,
        };
        let id = checked.identity;
        let mut inner = self.lock();
        let Inner {
            ledger,
            limits,
            offers,
            aliases,
            rescues,
            ..
        } = &mut *inner;
        let rescued = match &checked.action {
            Action::KeepRescue {
                place,
                sealed,
                fresh,
            } => Some(rescues.keep(&id, place, sealed, *fresh, from, now)),
            Action::DropRescue => Some(rescues.drop_copy(&id)),
            _ => None,
        };
        if let Some(done) = rescued {
            return done.map_or_else(unrescued, |()| (200, json!({})));
        }
        if let Action::TrustServer(server) = &checked.action {
            if !ledger.is_admin(&id) {
                return refuse(403, "not_admin");
            }
            if !aliases.trust(server, now) {
                return refused(Refusal::BadRequest);
            }
            // La réponse est l'état du compte, comme pour les autres demandes.
            checked.action = Action::Open;
        }
        let offered = match &checked.action {
            Action::Offer => Some(Ok(())),
            Action::AskServer(wish) => Some(offers.ask(&id, wish.clone(), from, now)),
            Action::CancelServer => Some(offers.cancel(&id)),
            Action::TookServer => Some(offers.taken(&id)),
            _ => None,
        };
        if let Some(done) = offered {
            return match done {
                Ok(()) => (200, json!(offers.seen(&id))),
                Err(no) => declined(no),
            };
        }
        if checked.action == Action::Open && !ledger.is_open(&id) {
            if limits.day != now / crate::rules::DAY {
                limits.day = now / crate::rules::DAY;
                limits.opened.clear();
            }
            let opened = limits.opened.entry(crate::census::home(from)).or_default();
            if *opened >= OPENED_PER_DAY {
                return refuse(429, "too_many");
            }
            *opened += 1;
        }
        let ticket = match &checked.action {
            Action::Stake { table, amount }
            | Action::StakeShared { table, amount, .. }
            | Action::Wager { table, amount } => Some(Ticket {
                table: table.clone(),
                identity: id.clone(),
                amount: *amount,
            }),
            _ => None,
        };
        let cave = match &checked.action {
            Action::Rebuy { table, .. } | Action::Bring { table, .. } => Some(table.clone()),
            _ => None,
        };
        let erased = checked.action == Action::Erase;
        if erased {
            offers.forget(&id);
        }
        let done = ledger.act(&id, checked.action, now);
        self.followers.tell(ledger.changed());
        match done {
            Ok(state) => {
                if erased {
                    self.followers.close(&id);
                }
                let receipt = self.seal.receipt(&ledger.unlocked(&id));
                // Une recave prouve tout ce qui a été déposé jusque-là.
                let cave = cave.map(|table| Ticket {
                    table,
                    identity: id.clone(),
                    amount: state.stake.as_ref().map_or(0, |s| s.mine),
                });
                let cave = cave.map(|t| self.seal.cave(&t));
                let ticket = ticket.map(|t| self.seal.ticket(&t)).or(cave);
                let answer = Answer {
                    state,
                    receipt,
                    ticket,
                };
                (200, json!(answer))
            }
            Err(refusal) => refused(refusal),
        }
    }

    /// Un serveur dit qu'il est allumé.
    fn count(&self, data: &[u8], from: IpAddr, now: u64) -> Reply {
        let news = serde_json::from_slice::<News>(data).ok();
        let Some(news) = news.filter(|n| crate::unhex(&n.id).is_some_and(|b| b.len() == 16)) else {
            return refuse(400, "bad_request");
        };
        if !self.lock().census.note(news, from, now) {
            return refuse(429, "too_many");
        }
        (200, json!({}))
    }

    /// Un serveur demande un alias, garde le sien ou le rend.
    pub fn alias(&self, data: &[u8], from: IpAddr, now: u64) -> Reply {
        let vetted = self.throttle(from, now).and_then(|()| {
            let request = serde_json::from_slice::<Request>(data);
            let request = request.map_err(|_| refuse(400, "bad_request"))?;
            let (server, news) = request
                .check_alias()
                .map_err(|_| refuse(403, "bad_signature"))?;
            self.fresh(&server, news.time, &news.nonce, now)?;
            Ok((server, news))
        });
        let (server, news) = match vetted {
            Ok(vetted) => vetted,
            Err(reply) => return reply,
        };
        let aliases = &mut self.lock().aliases;
        let standing = aliases.note(&server, news.name.as_deref(), news.quiet, from, now);
        (200, json!(standing))
    }

    /// La copie de secours d'un compte, pour qui a son code.
    pub fn seek(&self, data: &[u8], from: IpAddr, now: u64) -> Reply {
        if let Err(reply) = self.throttle(from, now) {
            return reply;
        }
        let Ok(Seek { place }) = serde_json::from_slice(data) else {
            return refuse(400, "bad_request");
        };
        let found = self.lock().rescues.find(&place, from, now);
        found.map_or_else(unrescued, |found| (200, json!(found)))
    }

    /// Le serveur que désigne un alias.
    pub fn find_alias(&self, name: &str, from: IpAddr, now: u64) -> Reply {
        if let Err(reply) = self.throttle(from, now) {
            return reply;
        }
        match self.lock().aliases.find(name, now) {
            Some(server) => (200, json!({ "server": server })),
            None => refuse(404, "unknown_alias"),
        }
    }

    /// Une visite ou un clic sur le lien d'un créateur, dit par le site.
    fn click(&self, data: &[u8], from: IpAddr, browser: &str, now: u64) -> Reply {
        let Ok(Click { code, to }) = serde_json::from_slice(data) else {
            return refuse(400, "bad_request");
        };
        let Inner { ledger, clicks, .. } = &mut *self.lock();
        if !ledger.shares(&code) {
            return refuse(404, "unknown_code");
        }
        if !clicks.note(&crate::normalize_code(&code), to, from, browser, now) {
            return refuse(429, "too_many");
        }
        (200, json!({}))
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
        let Inner {
            ledger,
            census,
            clicks,
            aliases,
            offers,
            ..
        } = &mut *self.lock();
        let offered = match &order {
            Admin::Offers => Some(Ok(())),
            Admin::SetPlaces(places) => Some(offers.set_places(*places)),
            Admin::AcceptOffer {
                n,
                server,
                address,
                key,
            } => {
                let (address, key) = (address.clone(), key.clone());
                Some(offers.answer(*n, server, Standing::Ready { address, key }, now))
            }
            Admin::RefuseOffer(n) => Some(offers.answer(*n, "", Standing::Refused, now)),
            Admin::EndOffer(server) => Some(offers.end(server)),
            _ => None,
        };
        if let Some(done) = offered {
            return match done {
                Ok(()) => (200, json!(offers.desk(now))),
                Err(no) => declined(no),
            };
        }
        let done = match order {
            Admin::Offers
            | Admin::SetPlaces(_)
            | Admin::AcceptOffer { .. }
            | Admin::RefuseOffer(_)
            | Admin::EndOffer(_) => Err(Refusal::BadRequest),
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
            Admin::Overview => {
                let mut all = json!(ledger.overview(now));
                all["servers"] = json!(census.count(now));
                Ok(all)
            }
            Admin::Prices => Ok(json!(ledger.prices())),
            Admin::Redeemers(id) => ledger.redeemers(&id).map(|who| json!(who)),
            Admin::Find(asked) => Ok(json!(ledger.find(&asked))),
            Admin::Adjust { id, change, note } => {
                ledger.adjust(&id, change, &note, now).map(|s| json!(s))
            }
            Admin::Give { id, item } => ledger.give(&id, item, now).map(|s| json!(s)),
            Admin::GivePack { id, pack } => ledger.give_pack(&id, pack, now).map(|s| json!(s)),
            Admin::Take { id, item } => ledger.take(&id, item, now).map(|s| json!(s)),
            Admin::MakeGift {
                amount,
                uses,
                until,
                note,
            } => ledger
                .make_gift(amount, uses, until, &note, now)
                .map(|code| json!({ "code": code })),
            Admin::Creators => Ok(json!(clicks.join(ledger.creators(now)))),
            Admin::MakeCreator {
                name,
                id,
                item,
                monthly,
            } => ledger
                .make_creator(&name, &id, item, monthly, now)
                .map(|()| json!(clicks.join(ledger.creators(now)))),
            Admin::SetCreator {
                name,
                door,
                monthly,
            } => ledger
                .set_creator(&name, door, monthly, now)
                .map(|()| json!(clicks.join(ledger.creators(now)))),
            Admin::Feedbacks(status) => Ok(json!(ledger.feedbacks(status))),
            Admin::Picture(n) => ledger.picture(n).map(|jpeg| json!({ "jpeg": jpeg })),
            Admin::Judge { n, status } => ledger.judge(n, status, now).map(|f| json!(f)),
            Admin::Aliases => Ok(json!(aliases.list(now))),
            Admin::BlockAlias { name, on } => match aliases.block(&name, on) {
                true => Ok(json!({})),
                false => Err(Refusal::BadRequest),
            },
            Admin::OpenAlias(name) => match aliases.open_now(&name, now) {
                true => Ok(json!({})),
                false => Err(Refusal::BadRequest),
            },
            Admin::Limits => Ok(json!(ledger.limits())),
            Admin::SetLimits(limits) => ledger.set_limits(limits, now).map(|l| json!(l)),
            Admin::SetSendLimit { id, limit } => {
                ledger.set_send_limit(&id, limit, now).map(|s| json!(s))
            }
            Admin::ClearTier(id) => ledger.clear_tier(&id, now).map(|s| json!(s)),
        };
        self.followers.tell(ledger.changed());
        done.map_or_else(refused, |v| (200, v))
    }

    fn handle(&self, r: Incoming, peer: IpAddr) -> Response {
        let reply = match (r.method.as_str(), r.path.as_str()) {
            ("POST", "/sparks/v1" | PICTURE_PATH | RESCUE_PATH) => {
                self.ask(&r.body, r.visitor(peer), crate::now())
            }
            ("POST", SEEK_PATH) => self.seek(&r.body, r.visitor(peer), crate::now()),
            ("POST", "/sparks/serveurs") => self.count(&r.body, r.visitor(peer), crate::now()),
            ("POST", "/sparks/clic") => {
                let browser = r.header("user-agent").unwrap_or("");
                let reply = self.click(&r.body, r.visitor(peer), browser, crate::now());
                let mut response = Response::from(reply);
                // Le site est sur un autre domaine, et lit si le code existe.
                let open = ("Access-Control-Allow-Origin", "*".to_string());
                response.headers.push(open);
                return response;
            }
            ("POST", ALIAS_PATH) => self.alias(&r.body, r.visitor(peer), crate::now()),
            ("GET", path)
                if let Some(name) = path
                    .strip_prefix(ALIAS_PATH)
                    .and_then(|p| p.strip_prefix('/')) =>
            {
                self.find_alias(name, r.visitor(peer), crate::now())
            }
            ("GET", "/sparks/cle") => (200, json!({ "key": crate::hex(&self.seal.public()) })),
            ("POST", "/admin") if peer.is_loopback() && r.header("x-forwarded-for").is_none() => {
                self.admin(r.header("x-registre-key"), &r.body, crate::now())
            }
            _ => refuse(404, "not_found"),
        };
        reply.into()
    }
}

fn declined(no: No) -> Reply {
    let status = match no {
        No::Unavailable => 503,
        No::BadRequest => 400,
        No::TooMany => 429,
        No::Full | No::Already => 422,
    };
    refuse(status, no.code())
}

fn unrescued(no: rescue::No) -> Reply {
    let status = match no {
        rescue::No::BadRequest => 400,
        rescue::No::Unknown => 404,
        rescue::No::Replaced => 409,
        rescue::No::TooMany => 429,
        rescue::No::Unavailable => 503,
    };
    refuse(status, no.code())
}

fn refused(refusal: Refusal) -> Reply {
    let status = match refusal {
        Refusal::Unavailable => 503,
        Refusal::BadRequest => 400,
        _ => 422,
    };
    (status, json!({ "error": refusal }))
}

/// Une demande HTTP reçue.
pub struct Incoming {
    pub method: String,
    pub path: String,
    /// Noms en minuscules.
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Incoming {
    /// Le dernier en-tête de ce nom, à donner en minuscules.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.headers.iter().rev();
        all.find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    /// Adresse du visiteur. Le serveur web placé devant ajoute la vraie en
    /// dernier. On ne le croit que s'il tourne ici.
    pub fn visitor(&self, peer: IpAddr) -> IpAddr {
        self.header("x-forwarded-for")
            .filter(|_| peer.is_loopback())
            .and_then(|f| f.rsplit(',').next()?.trim().parse().ok())
            .unwrap_or(peer)
    }
}

pub struct Response {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl From<Reply> for Response {
    fn from((status, value): Reply) -> Self {
        Self {
            status,
            headers: vec![
                ("Content-Type", "application/json".into()),
                ("Cache-Control", "no-store".into()),
            ],
            body: value.to_string().into_bytes(),
        }
    }
}

/// `pictures` : les places pour ce qui pèse lourd, capture ou copie de secours, là où
/// on en accepte.
async fn read_request(
    stream: &mut TcpStream,
    pictures: Option<&Semaphore>,
) -> std::io::Result<Result<Incoming, Reply>> {
    let (mut incoming, mut body) = match tokio::time::timeout(TIMEOUT, read_head(stream)).await?? {
        Ok(read) => read,
        Err(reply) => return Ok(Err(reply)),
    };
    let pictures =
        pictures.filter(|_| matches!(incoming.path.as_str(), PICTURE_PATH | RESCUE_PATH));
    let (most, time) = match pictures {
        Some(_) if incoming.path == RESCUE_PATH => (RESCUE_BODY, PICTURE_TIMEOUT),
        Some(_) => (PICTURE_BODY, PICTURE_TIMEOUT),
        None => (MAX_BODY, TIMEOUT),
    };
    let length = match incoming.header("content-length").map(str::parse::<usize>) {
        None => 0,
        Some(Ok(n)) if n <= most => n,
        _ => return Ok(Err(refuse(413, "too_big"))),
    };
    let rest = async {
        let _slot = match pictures {
            Some(slots) => slots.acquire().await.ok(),
            None => None,
        };
        let mut chunk = [0u8; 4096];
        while body.len() < length {
            match stream.read(&mut chunk).await? {
                0 => return Ok(false),
                n => body.extend_from_slice(&chunk[..n]),
            }
        }
        std::io::Result::Ok(true)
    };
    if !tokio::time::timeout(time, rest).await?? {
        return Ok(Err(refuse(400, "bad_request")));
    }
    body.truncate(length);
    incoming.body = body;
    Ok(Ok(incoming))
}

/// L'en-tête d'une demande, et le début de son contenu, arrivé avec.
async fn read_head(stream: &mut TcpStream) -> std::io::Result<Result<(Incoming, Vec<u8>), Reply>> {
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
    let body = data.split_off(end + 4);
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let incoming = Incoming {
        method: first.next().unwrap_or("").to_string(),
        path: first.next().unwrap_or("").to_string(),
        headers: lines
            .filter_map(|l| l.split_once(':'))
            .map(|(n, v)| (n.to_ascii_lowercase(), v.trim().to_string()))
            .collect(),
        body: vec![],
    };
    if incoming.header("transfer-encoding").is_some() {
        return Ok(Err(refuse(411, "bad_request")));
    }
    Ok(Ok((incoming, body)))
}

pub async fn serve(listener: TcpListener, service: Arc<Service>) {
    let pictures = Arc::new(Semaphore::new(PICTURES_AT_ONCE));
    each(listener, move |mut stream, peer, slot| {
        let (service, pictures) = (service.clone(), pictures.clone());
        async move {
            let Ok(request) = read_request(&mut stream, Some(&pictures)).await else {
                return;
            };
            let response = match request {
                Ok(r) if r.method == "GET" && r.path == follow::PATH => {
                    return follow::run(service, stream, r, peer, slot).await;
                }
                Ok(r) => service.handle(r, peer),
                Err(reply) => reply.into(),
            };
            let _ = tokio::time::timeout(TIMEOUT, write_response(&mut stream, response)).await;
        }
    })
    .await;
}

/// Répond à chaque connexion avec `handle`, une demande par connexion.
pub async fn listen<F, A>(listener: TcpListener, handle: F)
where
    F: Fn(Incoming, IpAddr) -> A + Send + Sync + 'static,
    A: Future<Output = Response> + Send + 'static,
{
    let handle = Arc::new(handle);
    each(listener, move |mut stream, peer, _slot| {
        let handle = handle.clone();
        async move {
            let Ok(request) = read_request(&mut stream, None).await else {
                return;
            };
            // `handle` limite lui-même son attente : une boîte mail est plus lente
            // que le registre.
            let response = match request {
                Ok(request) => handle(request, peer).await,
                Err(reply) => reply.into(),
            };
            let _ = tokio::time::timeout(DOWNLOAD, write_response(&mut stream, response)).await;
        }
    })
    .await;
}

/// Confie chaque connexion à `serve`, avec la place qu'elle occupe.
async fn each<F, A>(listener: TcpListener, serve: F)
where
    F: Fn(TcpStream, IpAddr, OwnedSemaphorePermit) -> A,
    A: Future<Output = ()> + Send + 'static,
{
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else {
            return;
        };
        let (stream, peer) = match listener.accept().await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!("connexion refusée : {e}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        tokio::spawn(serve(stream, peer.ip(), slot));
    }
}

pub(crate) async fn write_response(stream: &mut TcpStream, r: Response) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} -\r\n", r.status);
    for (name, value) in &r.headers {
        head += &format!("{name}: {value}\r\n");
    }
    head += &format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        r.body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&r.body).await?;
    stream.shutdown().await
}

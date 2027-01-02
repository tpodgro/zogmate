//! Les pages et les ordres.

use crate::access::Access;
use crate::guard::{Entry, Guard};
use crate::mail::{self, Account, Copy, Folder, Move, Trouble};
use crate::offers;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs::File;
use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use zogmate_proto::{pokes, skin, voices};
use zogmate_registre::creators::Door;
use zogmate_registre::feedback;
use zogmate_registre::http::{self, Admin, Incoming, Reply, Response};
use zogmate_registre::rules::{DAY, Status, Tier};

const COOKIE: &str = "__Host-zogmate-admin";
const MAX_NOTE: usize = 120;
const MAX_USES: u32 = 10_000;
/// Lignes du journal gardées, et connexions montrées dans Sécurité.
const KEPT: usize = 2_000;
const SHOWN: usize = 100;
/// Copie des feedbacks par email : à quel rythme, et après un échec.
const FORWARD_EVERY: Duration = Duration::from_secs(60);
const FORWARD_RETRY: Duration = Duration::from_secs(600);

/// Rien ne vient d'ailleurs, rien ne part ailleurs, aucun script dans la page.
/// `data:` : les captures des feedbacks, reçues avec la session.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
     font-src 'self'; connect-src 'self'; manifest-src 'self'; form-action 'self'; frame-ancestors 'none'; \
     base-uri 'none'";

const PAGES: [(&str, &str, &[u8]); 13] = [
    (
        "/",
        "text/html; charset=utf-8",
        include_bytes!("../web/index.html"),
    ),
    (
        "/admin.js",
        "text/javascript; charset=utf-8",
        include_bytes!("../web/admin.js"),
    ),
    (
        "/admin.css",
        "text/css; charset=utf-8",
        include_bytes!("../web/admin.css"),
    ),
    (
        "/logo.svg",
        "image/svg+xml",
        include_bytes!("../../../assets/zogmate-sombre.svg"),
    ),
    (
        "/icone.svg",
        "image/svg+xml",
        include_bytes!("../../../assets/zogmate-admin-icone.svg"),
    ),
    (
        "/manifest.webmanifest",
        "application/manifest+json",
        include_bytes!("../web/manifest.webmanifest"),
    ),
    (
        "/icone-180.png",
        "image/png",
        include_bytes!("../web/icone-180.png"),
    ),
    (
        "/icone-192.png",
        "image/png",
        include_bytes!("../web/icone-192.png"),
    ),
    (
        "/icone-512.png",
        "image/png",
        include_bytes!("../web/icone-512.png"),
    ),
    (
        "/icone-masque-512.png",
        "image/png",
        include_bytes!("../web/icone-masque-512.png"),
    ),
    (
        "/spark.png",
        "image/png",
        include_bytes!("../../../assets/sparks-96.png"),
    ),
    (
        "/rubik.woff2",
        "font/woff2",
        include_bytes!("../../../assets/polices/Rubik-Variable.woff2"),
    ),
    (
        "/rubik-ext.woff2",
        "font/woff2",
        include_bytes!("../../../assets/polices/Rubik-Variable-ext.woff2"),
    ),
];

/// Ce que la page appelle chaque famille de tenue, dans l'ordre de `skin::SLOTS`.
const FAMILIES: [&str; skin::SLOTS.len()] = [
    "Yeux",
    "Bouche",
    "Lunettes",
    "Chapeau",
    "Parure",
    "Outil",
    "Mèches",
    "Matière",
    "Barbe",
    "Coupe",
    "",
    "",
    "",
    "Tatouage",
    "Maquillage",
];

/// Tous les objets, avec les noms de l'application : `[[famille, numéro], nom,
/// nom de la famille]`. Puis les packs, dans l'ordre de leurs numéros : `[nom, objets]`.
static GOODS: LazyLock<String> = LazyLock::new(|| {
    let worn = (0..skin::SLOTS.len()).flat_map(|s| (1..=skin::count(s)).map(move |n| (s as u8, n)));
    let voices = (1..).zip(voices::SOLD).map(|(n, _)| (voices::FAMILY, n));
    let pokes = pokes::sold().map(|(n, _)| (pokes::FAMILY, n));
    let all = worn.chain(voices).chain(pokes);
    let named = all.filter_map(|i| known(i).map(|(family, name)| (i, name, family)));
    let packs = skin::packs()
        .iter()
        .map(|(name, worn)| (name, skin::pack_items(worn).collect::<Vec<_>>()));
    json!({
        "items": named.collect::<Vec<_>>(),
        "packs": packs.collect::<Vec<_>>(),
    })
    .to_string()
});

/// Une ligne du journal du panel. Jamais un code cadeau, ni une clé.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Line {
    at: u64,
    what: String,
}

/// Ce qu'une ligne du journal raconte, lu dans son début : le journal d'avant
/// l'historique se trie donc aussi. Une note, toujours à la fin, n'y change rien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    /// Connexions et sessions : elles restent dans Sécurité.
    Access,
    Sparks,
    Items,
    Codes,
    Feedback,
    Mail,
    Limits,
    Servers,
}

impl Line {
    fn kind(&self) -> Kind {
        let what = self.what.as_str();
        if let Some((_, done)) = what.strip_prefix('#').and_then(|w| w.split_once(" : ")) {
            return match done {
                _ if done.starts_with(['+', '-']) => Kind::Sparks,
                _ if done.starts_with("envoi ") || done.starts_with("choisit ") => Kind::Limits,
                _ if done.starts_with("palier ") || done.starts_with("Code créateur ") => {
                    Kind::Codes
                }
                _ => Kind::Items,
            };
        }
        match what.split(' ').next() {
            Some("Code") => Kind::Codes,
            Some("Feedback") => Kind::Feedback,
            Some("Email") => Kind::Mail,
            Some("Limites") => Kind::Limits,
            Some("Serveur" | "Serveurs" | "Alias") => Kind::Servers,
            _ => Kind::Access,
        }
    }
}

struct Journal {
    file: File,
    lines: VecDeque<Line>,
}

impl Journal {
    fn open(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut lines: VecDeque<Line> = text
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect();
        while lines.len() > KEPT {
            lines.pop_front();
        }
        let new = path.with_extension("nouveau");
        let _ = std::fs::remove_file(&new);
        let mut kept = String::new();
        for line in &lines {
            kept += &(serde_json::to_string(line)? + "\n");
        }
        zogmate_registre::signed::write_private(&new, kept.as_bytes())?;
        std::fs::rename(&new, path)?;
        let file = File::options()
            .append(true)
            .open(path)
            .context("ouverture du journal")?;
        Ok(Self { file, lines })
    }

    fn add(&mut self, at: u64, what: String) {
        tracing::info!("{what}");
        let line = Line { at, what };
        let text = serde_json::to_string(&line).unwrap_or_default() + "\n";
        if let Err(e) = self.file.write_all(text.as_bytes()) {
            tracing::error!("journal : {e}");
        }
        self.lines.push_back(line);
        if self.lines.len() > KEPT {
            self.lines.pop_front();
        }
    }
}

pub struct Settings {
    pub dir: PathBuf,
    /// Adresse du panel dans le navigateur, `https://admin.exemple.org`.
    pub origin: String,
    pub registre: SocketAddr,
    pub registre_key: String,
    /// Ce qui doit tourner sur cette machine : un nom et un port.
    pub services: Vec<(String, u16)>,
    /// Socket de l'outil qui prête des serveurs (`offers::socket`).
    pub offers: PathBuf,
}

struct Inner {
    guard: Guard,
    journal: Journal,
}

pub struct Panel {
    settings: Settings,
    /// La boîte mail, si le panel en a une.
    mail: Option<Arc<Account>>,
    inner: Mutex<Inner>,
}

#[derive(Deserialize)]
struct Login {
    key: String,
    code: String,
}

/// Un message de la boîte mail.
#[derive(Deserialize)]
struct Letter {
    folder: Folder,
    uid: u32,
}

#[derive(Deserialize)]
struct Code {
    code: String,
}

fn refuse(status: u16, error: &str) -> Reply {
    (status, json!({ "error": error }))
}

fn parse<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, Reply> {
    serde_json::from_slice(body).map_err(|_| refuse(400, "bad_request"))
}

fn cookie(value: &str, age: u32) -> (&'static str, String) {
    let cookie =
        format!("{COOKIE}={value}; Path=/; Max-Age={age}; Secure; HttpOnly; SameSite=Strict");
    ("Set-Cookie", cookie)
}

fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Alpha => "Alpha",
        Tier::Vip => "VIP",
        Tier::Ambassadeur => "Ambassadeur",
        Tier::Moderateur => "Modérateur",
        Tier::Admin => "Admin",
    }
}

fn status_name(status: Status) -> &'static str {
    match status {
        Status::New => "nouveau",
        Status::Ignored => "ignoré",
        Status::Accepted => "accepté",
        Status::Done => "traité",
    }
}

/// La famille et le nom d'un objet. Rien si le panel ne le connaît pas.
fn known((slot, n): (u8, u8)) -> Option<(&'static str, &'static str)> {
    match slot {
        voices::FAMILY => voices::sold(n).map(|v| ("Voix d'annonce", v.1)),
        pokes::FAMILY => {
            let style = pokes::STYLES.get(usize::from(n));
            style.map(|s| ("Animation de poke", s.0))
        }
        _ => {
            let slot = usize::from(slot);
            Some((*FAMILIES.get(slot)?, skin::name(slot, n)?))
        }
    }
}

/// Un objet, tel que le journal l'écrit.
fn item_name(item: (u8, u8)) -> String {
    match known(item) {
        Some((family, name)) => format!("{family} « {name} »"),
        None => format!("Objet inconnu {}-{}", item.0, item.1),
    }
}

/// Ce que l'ordre change, pour le journal. Rien s'il ne fait que lire.
fn change(order: &Admin) -> Option<String> {
    let who = |id: &str| zogmate_proto::tag_of(id);
    let because = |note: &str| match note {
        "" => String::new(),
        note => format!(" ({note})"),
    };
    Some(match order {
        Admin::Make {
            tier, uses, note, ..
        } => {
            let tier = tier_name(*tier);
            format!(
                "Code {tier} créé, {uses} utilisation(s){}",
                because(note.trim())
            )
        }
        Admin::MakeGift {
            amount, uses, note, ..
        } => format!(
            "Code de {amount} Sparks créé, {uses} utilisation(s){}",
            because(note.trim())
        ),
        Admin::MakeCreator {
            name, id, monthly, ..
        } => format!(
            "#{} : Code créateur {} créé, {monthly} nouveaux récompensés par mois au plus",
            who(id),
            name.trim().to_ascii_uppercase()
        ),
        Admin::SetCreator {
            name,
            door,
            monthly,
        } => {
            let door = match door {
                Door::Open => "ouvert",
                Door::Closed => "fermé aux nouveaux",
                Door::Stopped => "arrêté, plus aucun versement",
            };
            format!("Code créateur {name} {door}, {monthly} nouveaux récompensés par mois au plus")
        }
        Admin::Revoke(id) => format!("Code {id} annulé"),
        Admin::Adjust { id, change, note } => {
            format!("#{} : {change:+} Sparks{}", who(id), because(note.trim()))
        }
        Admin::Give { id, item } => format!("#{} : {} donné", who(id), item_name(*item)),
        Admin::GivePack { id, pack } => {
            let at = usize::from(*pack).checked_sub(1);
            let pack = at.and_then(|at| skin::packs().get(at));
            let name = pack.map_or("inconnu", |(name, _)| name);
            format!("#{} : Pack « {name} » donné", who(id))
        }
        Admin::Take { id, item } => format!("#{} : {} repris", who(id), item_name(*item)),
        Admin::ClearTier(id) => format!("#{} : palier retiré", who(id)),
        Admin::SetLimits(l) => format!(
            "Limites de dons par jour : {} envoyés au départ, {} reçus",
            l.send, l.receive
        ),
        Admin::SetSendLimit { id, limit } => match limit {
            Some(limit) => format!("#{} : envoi plafonné à {limit} Sparks par jour", who(id)),
            None => format!("#{} : choisit de nouveau sa limite d'envoi", who(id)),
        },
        Admin::Judge { n, status } => format!("Feedback n° {n} {}", status_name(*status)),
        Admin::SetPlaces(places) => format!("Serveurs offerts : {places} places ouvertes"),
        Admin::AcceptOffer { n, server, .. } => {
            format!("Serveur offert {server} donné à la demande n° {n}")
        }
        Admin::RefuseOffer(n) => format!("Serveur offert refusé, demande n° {n}"),
        Admin::EndOffer(server) => format!("Serveur offert {server} : place libérée"),
        Admin::OpenAlias(name) => format!("Alias {name} ouvert sans attendre"),
        Admin::BlockAlias { name, on } => match on {
            true => format!("Alias {name} retiré et bloqué"),
            false => format!("Alias {name} de nouveau autorisé"),
        },
        Admin::List
        | Admin::Aliases
        | Admin::Overview
        | Admin::Prices
        | Admin::Creators
        | Admin::Redeemers(_)
        | Admin::Find(_)
        | Admin::Limits
        | Admin::Offers
        | Admin::Feedbacks(_)
        | Admin::Picture(_) => return None,
    })
}

/// Garde-fous du panel, en plus de ceux du registre.
fn sensible(order: &Admin, now: u64) -> bool {
    let short = |note: &str| note.chars().count() <= MAX_NOTE && !note.contains(char::is_control);
    match order {
        Admin::Make {
            tier,
            uses,
            until,
            note,
        } => {
            // Un code Admin débloque tout : il est pour une seule personne.
            let most = if *tier == Tier::Admin { 1 } else { MAX_USES };
            (1..=most).contains(uses) && until.is_none_or(|t| t > now) && short(note)
        }
        Admin::MakeGift {
            uses, until, note, ..
        } => (1..=MAX_USES).contains(uses) && until.is_none_or(|t| t > now) && short(note),
        Admin::Adjust { note, .. } => short(note),
        _ => true,
    }
}

impl Panel {
    pub fn new(settings: Settings) -> Result<Self> {
        let host = settings.origin.split_once("://").map_or("", |(_, h)| h);
        let local = host == "localhost" || host.starts_with("localhost:");
        ensure!(
            !host.is_empty()
                && !host.contains('/')
                && (settings.origin.starts_with("https://") || local),
            "l'adresse du panel doit être en https://, sans rien après le domaine"
        );
        Access::load(&settings.dir).context("crée d'abord ton accès : zogmate-admin acces")?;
        let journal = Journal::open(&settings.dir.join("journal.jsonl"))?;
        let mail = Account::load(&settings.dir)?.map(Arc::new);
        Ok(Self {
            settings,
            mail,
            inner: Mutex::new(Inner {
                guard: Guard::default(),
                journal,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub async fn handle(self: Arc<Self>, r: Incoming, peer: IpAddr) -> Response {
        let from = r.visitor(peer);
        let mut response = self
            .route(&r, from)
            .await
            .unwrap_or_else(|reply| reply.into());
        for (name, value) in [
            ("Content-Security-Policy", POLICY),
            ("Strict-Transport-Security", "max-age=31536000"),
            ("X-Content-Type-Options", "nosniff"),
            ("X-Frame-Options", "DENY"),
            ("Referrer-Policy", "no-referrer"),
            ("Cross-Origin-Opener-Policy", "same-origin"),
            ("Cross-Origin-Resource-Policy", "same-origin"),
            ("X-Robots-Tag", "noindex, nofollow"),
        ] {
            response.headers.push((name, value.into()));
        }
        response
    }

    async fn route(&self, r: &Incoming, from: IpAddr) -> Result<Response, Reply> {
        let origin = self.settings.origin.as_str();
        // Un autre domaine qui pointerait ici n'obtient rien.
        if r.header("host") != origin.split_once("://").map(|(_, h)| h) {
            return Err(refuse(421, "wrong_host"));
        }
        if r.method == "GET" {
            let (kind, body) = if r.path == "/objets.json" {
                ("application/json", GOODS.as_bytes())
            } else {
                let page = PAGES.iter().find(|(path, ..)| *path == r.path);
                let (_, kind, body) = page.ok_or_else(|| refuse(404, "not_found"))?;
                (*kind, *body)
            };
            return Ok(Response {
                status: 200,
                headers: vec![
                    ("Content-Type", kind.to_string()),
                    ("Cache-Control", "no-cache".into()),
                ],
                body: body.to_vec(),
            });
        }
        // Une autre page ne peut pas agir à notre place.
        if r.method != "POST" || r.header("origin") != Some(origin) {
            return Err(refuse(403, "wrong_origin"));
        }
        let access = Access::load(&self.settings.dir).map_err(|e| {
            tracing::error!("{e:#}");
            refuse(500, "no_access")
        })?;
        let now = zogmate_registre::now();
        if r.path == "/api/entrer" {
            return self.enter(&access, parse(&r.body)?, from, now);
        }

        let cookies = r.header("cookie").unwrap_or("").split(';');
        let token = cookies
            .filter_map(|c| c.trim().split_once('='))
            .find(|(name, _)| *name == COOKIE)
            .map(|(_, value)| value)
            .ok_or_else(|| refuse(401, "signed_out"))?;
        if !self.lock().guard.is_in(&access, token, now) {
            return Err(refuse(401, "signed_out"));
        }
        let reply = match r.path.as_str() {
            "/api/confirmer" => {
                let Code { code } = parse(&r.body)?;
                let guard = &mut self.lock().guard;
                if guard.confirm(&access, token, &code, now) {
                    (200, json!({}))
                } else if guard.is_in(&access, token, now) {
                    refuse(422, "wrong_code")
                } else {
                    refuse(401, "signed_out")
                }
            }
            "/api/sortir" | "/api/sortir-partout" => {
                let mut inner = self.lock();
                if r.path == "/api/sortir" {
                    inner.guard.leave(token);
                } else {
                    inner.guard.leave_all();
                    inner.journal.add(now, "Toutes les sessions fermées".into());
                }
                let mut response = Response::from((200, json!({})));
                response.headers.push(cookie("", 0));
                return Ok(response);
            }
            "/api/securite" => {
                let inner = self.lock();
                let lines = inner.journal.lines.iter().rev();
                let lines = lines.filter(|l| l.kind() == Kind::Access);
                let lines: Vec<_> = lines.take(SHOWN).collect();
                let guard = &inner.guard;
                let answer = json!({
                    "sessions": guard.sessions(now),
                    "refused": guard.refused,
                    "last_refused": guard.last_refused,
                    "journal": lines,
                });
                (200, answer)
            }
            "/api/historique" => {
                let inner = self.lock();
                let lines = inner.journal.lines.iter().rev();
                let lines = lines.map(|l| (l, l.kind()));
                let lines = lines.filter(|(_, kind)| *kind != Kind::Access);
                let lines =
                    lines.map(|(l, kind)| json!({ "at": l.at, "what": l.what, "kind": kind }));
                (200, lines.collect())
            }
            "/api/courrier" => {
                #[derive(Deserialize)]
                struct Page {
                    folder: Folder,
                    #[serde(default)]
                    skip: usize,
                }
                let Page { folder, skip } = parse(&r.body)?;
                self.mail(move |m| m.list(folder, skip)).await?
            }
            "/api/courrier/lire" => {
                let Letter { folder, uid } = parse(&r.body)?;
                self.mail(move |m| m.read(folder, uid)).await?
            }
            "/api/courrier/piece" => {
                #[derive(Deserialize)]
                struct Part {
                    folder: Folder,
                    uid: u32,
                    n: usize,
                }
                let Part { folder, uid, n } = parse(&r.body)?;
                self.mail(move |m| m.file(folder, uid, n)).await?
            }
            // Ranger se défait : pas de code du téléphone.
            "/api/courrier/ranger" => {
                #[derive(Deserialize)]
                struct Sort {
                    folder: Folder,
                    uid: u32,
                    to: Move,
                }
                let Sort { folder, uid, to } = parse(&r.body)?;
                let sort = move |m: &Account| m.sort(folder, uid, to).map(|()| json!({}));
                self.mail(sort).await?
            }
            "/api/courrier/repondre" => {
                #[derive(Deserialize)]
                struct Answer {
                    folder: Folder,
                    uid: u32,
                    text: String,
                }
                let Answer { folder, uid, text } = parse(&r.body)?;
                if text.trim().is_empty() || text.chars().count() > mail::REPLY {
                    return Err(refuse(400, "bad_reply"));
                }
                if !self.lock().guard.is_fresh(&access, token, now) {
                    return Err(refuse(403, "confirm"));
                }
                let send = move |m: &Account| m.reply(folder, uid, &text).map(|to| json!(to));
                let (status, to) = self.mail(send).await?;
                let to = to.as_str().unwrap_or_default();
                let what = format!("Email : réponse envoyée à {to}");
                self.lock().journal.add(now, what);
                (status, json!({ "to": to }))
            }
            "/api/services" => (200, self.services().await),
            "/api/offerts" => {
                let order: offers::Order = parse(&r.body)?;
                let change = order.change();
                if change.is_some() && !self.lock().guard.is_fresh(&access, token, now) {
                    return Err(refuse(403, "confirm"));
                }
                let text = self.offer(&order).await?;
                // La place se libère pour une autre demande.
                if let offers::Order::Delete(id) = &order {
                    let (status, _) = self.order(Admin::EndOffer(id.clone())).await;
                    if status != 200 {
                        tracing::warn!("place de {id} non libérée au registre");
                    }
                }
                match change {
                    // `text` porte la clé du serveur : elle n'entre pas au journal.
                    Some(what) => {
                        self.lock().journal.add(now, what);
                        (200, json!({ "text": text }))
                    }
                    None => (200, json!(offers::offers(&text))),
                }
            }
            // Crée le serveur demandé, puis le dit à la personne par le registre.
            "/api/offerts/accepter" => {
                #[derive(Deserialize)]
                struct Accept {
                    n: u32,
                    create: offers::Order,
                }
                let Accept { n, create } = parse(&r.body)?;
                let offers::Order::Create { id, .. } = &create else {
                    return Err(refuse(400, "bad_request"));
                };
                if !self.lock().guard.is_fresh(&access, token, now) {
                    return Err(refuse(403, "confirm"));
                }
                // Une demande déjà réglée, ou retirée, ne crée rien.
                let (status, desk) = self.order(Admin::Offers).await;
                let waiting = |a: &Value| a["n"] == n && a["standing"] == "waiting";
                if status != 200 {
                    return Err((status, desk));
                }
                if !desk["asks"]
                    .as_array()
                    .is_some_and(|all| all.iter().any(waiting))
                {
                    return Err(refuse(422, "unknown_offer"));
                }
                let text = self.offer(&create).await?;
                if let Some(what) = create.change() {
                    self.lock().journal.add(now, what);
                }
                let (address, key) = offers::welcome(&text);
                let told = match address {
                    Some(address) => {
                        let server = id.clone();
                        let order = Admin::AcceptOffer {
                            n,
                            server,
                            address,
                            key,
                        };
                        let what = change(&order);
                        let told = self.order(order).await.0 == 200;
                        if let (Some(what), true) = (what, told) {
                            self.lock().journal.add(now, what);
                        }
                        told
                    }
                    None => false,
                };
                (200, json!({ "text": text, "told": told }))
            }
            "/api/registre" => {
                let order: Admin = parse(&r.body)?;
                if !sensible(&order, now) {
                    return Err(refuse(400, "bad_request"));
                }
                let change = change(&order);
                if change.is_some() && !self.lock().guard.is_fresh(&access, token, now) {
                    return Err(refuse(403, "confirm"));
                }
                let reply = self.order(order).await;
                if let (Some(what), 200) = (change, reply.0) {
                    self.lock().journal.add(now, what);
                }
                reply
            }
            _ => refuse(404, "not_found"),
        };
        Ok(reply.into())
    }

    fn enter(
        &self,
        access: &Access,
        login: Login,
        from: IpAddr,
        now: u64,
    ) -> Result<Response, Reply> {
        let mut inner = self.lock();
        let entry = inner
            .guard
            .enter(access, &login.key, &login.code, from, now);
        match entry {
            Entry::Open(token) => {
                inner.journal.add(now, format!("Connexion depuis {from}"));
                let mut response = Response::from((200, json!({})));
                response.headers.push(cookie(&token, DAY as u32 / 2));
                Ok(response)
            }
            Entry::Refused => Err(refuse(403, "refused")),
            Entry::TooMany => Err(refuse(429, "too_many")),
        }
    }

    async fn order(&self, order: Admin) -> Reply {
        let (at, key) = (self.settings.registre, self.settings.registre_key.clone());
        let reading = change(&order).is_none();
        let answer = tokio::task::spawn_blocking(move || http::order(at, &key, &order)).await;
        match answer {
            Ok(Ok((403, _))) => refuse(502, "registre_key"),
            // Lire ne peut échouer ainsi que si le registre ignore cet ordre.
            Ok(Ok((400, _))) if reading => refuse(502, "registre_old"),
            Ok(Ok(reply)) => reply,
            Ok(Err(e)) => {
                tracing::warn!("{e:#}");
                refuse(502, "registre_down")
            }
            Err(e) => {
                tracing::error!("{e}");
                refuse(502, "registre_down")
            }
        }
    }

    async fn offer(&self, order: &offers::Order) -> Result<String, Reply> {
        let answer = offers::ask(self.settings.offers.clone(), order).await;
        answer.map_err(|trouble| match trouble {
            offers::Trouble::Missing => refuse(502, "no_offers"),
            offers::Trouble::Down(e) => {
                tracing::warn!("serveurs offerts : {e:#}");
                refuse(502, "offers_down")
            }
            offers::Trouble::Refused(why) => {
                (422, json!({ "error": "offer_refused", "detail": why }))
            }
        })
    }

    /// Demande quelque chose à la boîte mail, sans retenir le reste du panel.
    async fn mail<F>(&self, ask: F) -> Result<Reply, Reply>
    where
        F: FnOnce(&Account) -> Result<Value, Trouble> + Send + 'static,
    {
        let done = match self.mail.clone() {
            None => Err(Trouble::None),
            Some(mail) => tokio::task::spawn_blocking(move || ask(&mail))
                .await
                .unwrap_or_else(|e| Err(e.into())),
        };
        done.map(|value| (200, value)).map_err(|trouble| {
            if let Trouble::Down(e) = &trouble {
                tracing::warn!("boîte mail : {e:#}");
            }
            refuse(502, trouble.code())
        })
    }

    /// Envoie dans la boîte mail une copie de chaque nouveau feedback, tant que le
    /// panel tourne. Ceux d'avant la première fois restent où ils sont.
    pub async fn forward(self: Arc<Self>) {
        if self.mail.is_none() {
            return;
        }
        loop {
            let wait = match self.forward_new().await {
                Ok(()) => FORWARD_EVERY,
                Err(e) => {
                    tracing::warn!("copie des feedbacks : {e:#}");
                    FORWARD_RETRY
                }
            };
            tokio::time::sleep(wait).await;
        }
    }

    async fn forward_new(&self) -> Result<()> {
        let (status, mut new) = self.order(Admin::Feedbacks(Status::New)).await;
        ensure!(status == 200, "le registre répond {new}");
        let mut new: Vec<Copy> = serde_json::from_value(new["list"].take())?;
        new.sort_by_key(|f| f.n);
        let path = self.settings.dir.join("feedbacks-envoyes.json");
        let done = |n: u32| mail::replace(&path, n.to_string().as_bytes());
        let last: u32 = match std::fs::read_to_string(&path) {
            Ok(text) => text.trim().parse().context("feedbacks-envoyes.json")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return done(new.last().map_or(0, |f| f.n));
            }
            Err(e) => return Err(e.into()),
        };
        for copy in new.into_iter().filter(|f| f.n > last) {
            let n = copy.n;
            let mut jpeg = None;
            if copy.picture {
                let (_, picture) = self.order(Admin::Picture(n)).await;
                jpeg = picture["jpeg"].as_str().and_then(feedback::unpack);
            }
            let panel = self.settings.origin.clone();
            let send = move |m: &Account| m.forward(&copy, jpeg, &panel).map(|()| json!({}));
            if let Err((_, why)) = self.mail(send).await {
                anyhow::bail!("n° {n} non envoyé : {why}");
            }
            done(n)?;
        }
        Ok(())
    }

    async fn services(&self) -> Value {
        let mut all = vec![];
        for (name, port) in &self.settings.services {
            let ask = tokio::net::TcpStream::connect(("127.0.0.1", *port));
            let up = tokio::time::timeout(Duration::from_secs(1), ask).await;
            all.push(json!({ "name": name, "port": port, "up": matches!(up, Ok(Ok(_))) }));
        }
        json!(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_change_has_its_kind() {
        let id = || "ab12".to_string();
        let note = || "Limites : Pack donné".to_string();
        let (uses, until, item) = (1, None, (0, 28));
        for (order, kind) in [
            (
                Admin::Make {
                    tier: Tier::Vip,
                    uses,
                    until,
                    note: note(),
                },
                Kind::Codes,
            ),
            (
                Admin::MakeGift {
                    amount: 5,
                    uses,
                    until,
                    note: note(),
                },
                Kind::Codes,
            ),
            (Admin::Revoke(id()), Kind::Codes),
            (Admin::ClearTier(id()), Kind::Codes),
            (
                Admin::MakeCreator {
                    name: "Pack".into(),
                    id: id(),
                    item,
                    monthly: 100,
                },
                Kind::Codes,
            ),
            (
                Admin::SetCreator {
                    name: "LIMITES".into(),
                    door: Door::Closed,
                    monthly: 100,
                },
                Kind::Codes,
            ),
            (
                Admin::Adjust {
                    id: id(),
                    change: 50,
                    note: note(),
                },
                Kind::Sparks,
            ),
            (
                Admin::Adjust {
                    id: id(),
                    change: -50,
                    note: note(),
                },
                Kind::Sparks,
            ),
            (Admin::Give { id: id(), item }, Kind::Items),
            (Admin::Take { id: id(), item }, Kind::Items),
            (Admin::GivePack { id: id(), pack: 3 }, Kind::Items),
            (
                Admin::SetLimits(zogmate_registre::rules::SendLimits {
                    send: 1,
                    receive: 2,
                }),
                Kind::Limits,
            ),
            (
                Admin::SetSendLimit {
                    id: id(),
                    limit: Some(5),
                },
                Kind::Limits,
            ),
            (
                Admin::SetSendLimit {
                    id: id(),
                    limit: None,
                },
                Kind::Limits,
            ),
            (
                Admin::Judge {
                    n: 1,
                    status: Status::Done,
                },
                Kind::Feedback,
            ),
        ] {
            let what = change(&order).unwrap();
            assert_eq!(Line { at: 0, what }.kind(), kind, "{order:?}");
        }
    }
}

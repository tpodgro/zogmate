//! La boîte mail de Zogmate : lire, ranger et répondre depuis le panel, et y
//! recevoir une copie de chaque feedback.
//!
//! Les messages restent chez l'hébergeur de la boîte : le panel n'en garde rien.
//! Tout ce qui en vient est écrit par des inconnus. Un message n'est donc rendu
//! qu'en texte, jamais en HTML, et ses pièces jointes ne s'ouvrent pas ici.

use anyhow::{Context, Result, anyhow, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chrono::{DateTime, Datelike, Duration as Span, NaiveDate, Weekday};
use imap::types::{Fetch, Flag};
use lettre::message::header::{ContentType, Header, HeaderName, HeaderValue};
use lettre::message::{Attachment, Mailbox as Person, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Address, Message, SmtpTransport, Transport};
use mail_parser::MessageParser;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const FILE: &str = "courrier.json";
const CONNECT: Duration = Duration::from_secs(5);
const TIMEOUT: Duration = Duration::from_secs(12);
/// Messages montrés d'un coup.
const PAGE: usize = 30;
/// Poids d'un message que le panel accepte d'ouvrir, et longueur de texte rendue.
const WEIGHT: u32 = 30_000_000;
const TEXT: usize = 100_000;
/// Longueur d'une réponse, et de ce qu'elle cite.
pub const REPLY: usize = 10_000;
const QUOTE: usize = 5_000;
/// L'en-tête qui distingue les copies de feedbacks du vrai courrier.
const MARK: &str = "X-Zogmate-Feedback";

/// La boîte, son mot de passe et ses serveurs, `machine:port`.
#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub address: String,
    pub password: String,
    /// Réception, en TLS dès la connexion.
    pub imap: String,
    /// Envoi, avec STARTTLS obligatoire.
    pub smtp: String,
}

/// Pourquoi la boîte n'a pas fait ce qu'on lui demandait.
#[derive(Debug)]
pub enum Trouble {
    /// Le panel n'a pas de boîte.
    None,
    /// Adresse ou mot de passe refusé.
    Refused,
    /// Ce message n'est plus là, ou cette pièce n'existe pas.
    Missing,
    TooBig,
    /// Aucune adresse à qui répondre.
    Nobody,
    Down(anyhow::Error),
}

impl Trouble {
    pub fn code(&self) -> &'static str {
        match self {
            Trouble::None => "no_mail",
            Trouble::Refused => "mail_refused",
            Trouble::Missing => "mail_missing",
            Trouble::TooBig => "mail_too_big",
            Trouble::Nobody => "mail_nobody",
            Trouble::Down(_) => "mail_down",
        }
    }
}

impl<E: Into<anyhow::Error>> From<E> for Trouble {
    fn from(e: E) -> Self {
        Trouble::Down(e.into())
    }
}

type Done<T> = Result<T, Trouble>;
type Session = imap::Session<rustls::StreamOwned<rustls::ClientConnection, TcpStream>>;

/// Ce que le panel montre : un dossier, ou la moitié de la boîte de réception.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    Inbox,
    /// Les copies de feedbacks, dans la boîte de réception elles aussi.
    Feedback,
    Sent,
    Archive,
    Junk,
    Trash,
}

impl Folder {
    /// Les noms que ce dossier porte d'ordinaire. Le premier sert à le créer.
    fn names(self) -> &'static [&'static str] {
        match self {
            Folder::Inbox | Folder::Feedback => &["INBOX"],
            Folder::Sent => &["Sent", "Sent Messages", "Sent Items"],
            Folder::Archive => &["Archive", "Archives"],
            Folder::Junk => &["Spam", "Junk"],
            Folder::Trash => &["Trash", "Deleted Messages", "Deleted Items"],
        }
    }

    /// L'usage que le serveur annonce pour ce dossier (RFC 6154).
    fn usage(self) -> &'static str {
        match self {
            Folder::Inbox | Folder::Feedback => "",
            Folder::Sent => "Sent",
            Folder::Archive => "Archive",
            Folder::Junk => "Junk",
            Folder::Trash => "Trash",
        }
    }

    /// Quels messages du dossier montrer. Un nom d'en-tête suivi de rien trouve
    /// tous ceux qui le portent.
    fn search(self) -> String {
        match self {
            Folder::Inbox => format!("NOT HEADER {MARK} \"\""),
            Folder::Feedback => format!("HEADER {MARK} \"\""),
            _ => "ALL".into(),
        }
    }
}

/// Où ranger un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Move {
    /// Le remettre à lire.
    Unread,
    Inbox,
    Archive,
    Trash,
}

/// Un feedback à envoyer dans la boîte.
#[derive(Debug, Deserialize)]
pub struct Copy {
    pub n: u32,
    pub tag: String,
    #[serde(default)]
    pub name: String,
    pub at: u64,
    pub topic: zogmate_registre::rules::Topic,
    pub text: String,
    pub version: String,
    pub picture: bool,
}

/// L'heure de Paris, été comme hiver, quel que soit le réglage de la machine.
pub fn paris(at: u64) -> String {
    let Some(utc) = DateTime::from_timestamp(at as i64, 0) else {
        return String::new();
    };
    let utc = utc.naive_utc();
    // Le changement d'heure a lieu le dernier dimanche du mois, à 1 h en temps universel.
    let turn = |month| {
        let last = NaiveDate::from_ymd_opt(utc.year(), month, 31)?;
        let back = last.weekday().days_since(Weekday::Sun);
        (last - Span::days(back.into())).and_hms_opt(1, 0, 0)
    };
    let summer = turn(3).is_some_and(|t| utc >= t) && turn(10).is_some_and(|t| utc < t);
    let here = utc + Span::hours(if summer { 2 } else { 1 });
    here.format("%d/%m/%Y à %Hh%M").to_string()
}

/// Une seule ligne, sans rien d'invisible : ce texte finit dans un en-tête.
fn line(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn roots() -> Result<rustls::RootCertStore> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
    ensure!(
        !roots.is_empty(),
        "aucune autorité de certification sur cette machine (paquet ca-certificates)"
    );
    Ok(roots)
}

/// Sépare `machine:port`.
fn host(at: &str) -> Result<(&str, u16)> {
    let (host, port) = at.rsplit_once(':').context("attendu : machine:port")?;
    Ok((host, port.parse().context("port illisible")?))
}

#[derive(Clone)]
struct Mark(String);

impl Header for Mark {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str(MARK)
    }
    fn parse(s: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(s.into()))
    }
    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), self.0.clone())
    }
}

/// Le premier expéditeur : son nom et son adresse.
fn sender(m: &mail_parser::Message) -> (String, String) {
    let first = m.from().and_then(|f| f.first());
    let of = |text: Option<&str>| cut(&line(text.unwrap_or("")), 200);
    first.map_or_else(Default::default, |a| (of(a.name()), of(a.address())))
}

/// À qui va une réponse. Rien si le message vient de cette boîte.
fn answer_to(m: &mail_parser::Message, own: &str) -> Option<Address> {
    let list = m.reply_to().or_else(|| m.from())?;
    let to: Address = list.first()?.address()?.trim().parse().ok()?;
    (!to.to_string().eq_ignore_ascii_case(own)).then_some(to)
}

/// Une ligne de la liste.
fn summary(f: &Fetch, folder: Folder) -> Option<Value> {
    let m = MessageParser::default().parse(f.header()?)?;
    let (mut name, mut address) = sender(&m);
    if folder == Folder::Sent {
        // Ici, c'est le destinataire qui distingue les messages.
        let to = m.to().and_then(|t| t.first());
        name = line(to.and_then(|a| a.name()).unwrap_or(""));
        address = line(to.and_then(|a| a.address()).unwrap_or(""));
    }
    Some(json!({
        "uid": f.uid?,
        "name": name,
        "address": address,
        "subject": cut(&line(m.subject().unwrap_or("")), 300),
        "at": f.internal_date().map(|d| d.timestamp()),
        "seen": f.flags().contains(&Flag::Seen),
        "answered": f.flags().contains(&Flag::Answered),
    }))
}

/// Un message ouvert.
fn letter(raw: &[u8], own: &str) -> Option<Value> {
    let m = MessageParser::default().parse(raw)?;
    let (name, address) = sender(&m);
    let people = |list: Option<mail_parser::AddressList>| -> Vec<String> {
        let list = list.into_iter().flat_map(|l| l.mailboxes());
        list.filter_map(|a| a.address())
            .take(20)
            .map(line)
            .collect()
    };
    let text = m.body_text(0).unwrap_or_default();
    let files: Vec<Value> = m
        .attachments()
        .map(|p| {
            let name = cut(&line(p.attachment_name().unwrap_or("")), 150);
            json!({ "name": name, "size": p.decoded_len() })
        })
        .collect();
    Some(json!({
        "name": name,
        "address": address,
        "to": people(m.to()),
        "cc": people(m.cc()),
        "subject": line(m.subject().unwrap_or("")),
        "at": m.date().map(|d| d.to_timestamp()),
        "text": cut(text.trim(), TEXT),
        "cut": text.chars().count() > TEXT,
        "files": files,
        "reply_to": answer_to(&m, own).map(|a| a.to_string()),
    }))
}

impl Account {
    pub fn path(dir: &Path) -> PathBuf {
        dir.join(FILE)
    }

    /// La boîte du panel, s'il en a une.
    pub fn load(dir: &Path) -> Result<Option<Self>> {
        let data = match std::fs::read(Self::path(dir)) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e).context("lecture de courrier.json"),
        };
        let account = serde_json::from_slice(&data);
        Ok(Some(account.context("courrier.json est abîmé")?))
    }

    pub fn save(&self, dir: &Path) -> Result<()> {
        replace(&Self::path(dir), &serde_json::to_vec(self)?)
    }

    /// Vérifie que la boîte s'ouvre et que l'envoi est accepté, sans rien envoyer.
    pub fn check(&self) -> Done<()> {
        let mut session = self.open()?;
        session.select("INBOX")?;
        let _ = session.logout();
        ensure_sent(self.post()?.test_connection()).and_then(|up| match up {
            true => Ok(()),
            false => Err(anyhow!("le serveur d'envoi ne répond pas").into()),
        })
    }

    fn open(&self) -> Done<Session> {
        let (name, port) = host(&self.imap)?;
        let mut last = anyhow!("{name} n'a pas d'adresse");
        let mut found = None;
        for at in (name, port).to_socket_addrs().context("nom introuvable")? {
            match TcpStream::connect_timeout(&at, CONNECT) {
                Ok(stream) => {
                    found = Some(stream);
                    break;
                }
                Err(e) => last = e.into(),
            }
        }
        let stream = found.ok_or(last)?;
        stream.set_read_timeout(Some(TIMEOUT))?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        #[allow(deprecated)] // ring : compile partout sans CMake/NASM
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_root_certificates(roots()?)
            .with_no_client_auth();
        let server = rustls::pki_types::ServerName::try_from(name.to_string())?;
        let tls = rustls::ClientConnection::new(Arc::new(config), server)?;
        let mut client = imap::Client::new(rustls::StreamOwned::new(tls, stream));
        client.read_greeting()?;
        client
            .login(&self.address, &self.password)
            .map_err(|(e, _)| match e {
                imap::Error::No(_) => Trouble::Refused,
                e => e.into(),
            })
    }

    fn post(&self) -> Result<SmtpTransport> {
        let (name, port) = host(&self.smtp)?;
        let login = Credentials::new(self.address.clone(), self.password.clone());
        Ok(SmtpTransport::starttls_relay(name)?
            .port(port)
            .credentials(login)
            .timeout(Some(TIMEOUT))
            .build())
    }

    /// Une page de messages, du plus récent au plus ancien.
    pub fn list(&self, folder: Folder, skip: usize) -> Done<Value> {
        let mut session = self.open()?;
        let mut answer = json!({ "address": self.address, "list": [], "total": 0, "unread": 0 });
        let Some(name) = locate(&mut session, folder)? else {
            return Ok(answer);
        };
        session.examine(name)?;
        let search = folder.search();
        let mut all: Vec<u32> = session.uid_search(&search)?.into_iter().collect();
        all.sort_unstable_by(|a, b| b.cmp(a));
        answer["total"] = json!(all.len());
        answer["unread"] = json!(session.uid_search(format!("UNSEEN {search}"))?.len());
        let page: Vec<String> = all
            .iter()
            .skip(skip)
            .take(PAGE)
            .map(u32::to_string)
            .collect();
        if !page.is_empty() {
            let asked = "(UID FLAGS INTERNALDATE BODY.PEEK[HEADER])";
            let found = session.uid_fetch(page.join(","), asked)?;
            let mut list: Vec<Value> = found.iter().filter_map(|f| summary(f, folder)).collect();
            list.sort_by_key(|m| std::cmp::Reverse(m["uid"].as_u64()));
            answer["list"] = json!(list);
        }
        let _ = session.logout();
        Ok(answer)
    }

    /// Ouvre un message, et le marque lu.
    pub fn read(&self, folder: Folder, uid: u32) -> Done<Value> {
        let mut session = self.enter(folder)?;
        let raw = whole(&mut session, uid)?;
        if folder != Folder::Sent {
            session.uid_store(uid.to_string(), "+FLAGS.SILENT (\\Seen)")?;
        }
        let _ = session.logout();
        letter(&raw, &self.address).ok_or_else(|| anyhow!("message illisible").into())
    }

    /// La pièce jointe `n` d'un message : son nom et son contenu.
    pub fn file(&self, folder: Folder, uid: u32, n: usize) -> Done<Value> {
        let mut session = self.enter(folder)?;
        let raw = whole(&mut session, uid)?;
        let _ = session.logout();
        let m = MessageParser::default().parse(&raw);
        let part = m.as_ref().and_then(|m| m.attachments().nth(n));
        let part = part.ok_or(Trouble::Missing)?;
        Ok(json!({ "data": STANDARD.encode(part.decoded()) }))
    }

    pub fn sort(&self, folder: Folder, uid: u32, to: Move) -> Done<()> {
        let mut session = self.enter(folder)?;
        let uid = uid.to_string();
        let target = match to {
            Move::Unread => {
                session.uid_store(&uid, "-FLAGS.SILENT (\\Seen)")?;
                None
            }
            Move::Inbox => Some(Folder::Inbox),
            Move::Archive => Some(Folder::Archive),
            Move::Trash => Some(Folder::Trash),
        };
        if let Some(target) = target {
            let name = match locate(&mut session, target)? {
                Some(name) => name,
                None => create(&mut session, target)?,
            };
            session.uid_mv(&uid, name)?;
        }
        let _ = session.logout();
        Ok(())
    }

    /// Répond à un message. Rend l'adresse qui reçoit la réponse.
    pub fn reply(&self, folder: Folder, uid: u32, text: &str) -> Done<String> {
        let mut session = self.enter(folder)?;
        let raw = whole(&mut session, uid)?;
        let (to, message) = self.answer(&raw, text)?;
        let sent = message.formatted();
        ensure_sent(self.post()?.send(&message))?;
        // La réponse est partie : la suite ne fait que ranger, et ne doit pas
        // laisser croire le contraire.
        let mut tidy = || -> Done<()> {
            session.uid_store(uid.to_string(), "+FLAGS.SILENT (\\Answered \\Seen)")?;
            let name = match locate(&mut session, Folder::Sent)? {
                Some(name) => name,
                None => create(&mut session, Folder::Sent)?,
            };
            session.append(&name, &sent).flag(Flag::Seen).finish()?;
            let _ = session.logout();
            Ok(())
        };
        if let Err(e) = tidy() {
            tracing::warn!("réponse envoyée, mais non rangée : {e:?}");
        }
        Ok(to)
    }

    fn answer(&self, raw: &[u8], text: &str) -> Done<(String, Message)> {
        let m = MessageParser::default().parse(raw);
        let m = m.ok_or_else(|| anyhow!("message illisible"))?;
        let to = answer_to(&m, &self.address).ok_or(Trouble::Nobody)?;
        let subject = line(m.subject().unwrap_or(""));
        let subject = match subject.get(..3) {
            Some(start) if start.eq_ignore_ascii_case("re:") => subject,
            _ => format!("Re: {subject}"),
        };
        let before = m.body_text(0).unwrap_or_default();
        let quoted: String = cut(before.trim(), QUOTE)
            .lines()
            .map(|l| format!("> {l}\n"))
            .collect();
        let (name, address) = sender(&m);
        let who = if name.is_empty() { address } else { name };
        let when = m.date().and_then(|d| u64::try_from(d.to_timestamp()).ok());
        let when = when
            .map(|at| format!("Le {}, ", paris(at)))
            .unwrap_or_default();
        let body = format!("{}\n\n{when}{who} a écrit :\n{quoted}", text.trim());
        let mut message = self.message("Zogmate", to.clone(), &subject)?;
        if let Some(id) = m.message_id().map(line).filter(|id| !id.is_empty()) {
            let before = m.references().into_iter().flat_map(|r| r.iter());
            let mut chain: Vec<String> = before.map(|r| format!("<{}>", line(r))).collect();
            chain.drain(..chain.len().saturating_sub(20));
            chain.push(format!("<{id}>"));
            message = message
                .in_reply_to(format!("<{id}>"))
                .references(chain.join(" "));
        }
        let message = message.header(ContentType::TEXT_PLAIN).body(body)?;
        Ok((to.to_string(), message))
    }

    fn message(
        &self,
        name: &str,
        to: Address,
        subject: &str,
    ) -> Result<lettre::message::MessageBuilder> {
        let own: Address = self.address.parse()?;
        let id = format!("<{}@{}>", zogmate_registre::random_code(26), own.domain());
        Ok(Message::builder()
            .from(Person::new(Some(name.into()), own))
            .to(Person::new(None, to))
            .message_id(Some(id))
            .date_now()
            .subject(subject))
    }

    /// Envoie dans la boîte la copie d'un feedback, avec sa capture.
    pub fn forward(&self, copy: &Copy, jpeg: Option<Vec<u8>>, panel: &str) -> Done<()> {
        let message = self.copy(copy, jpeg, panel)?;
        ensure_sent(self.post()?.send(&message))?;
        Ok(())
    }

    fn copy(&self, f: &Copy, jpeg: Option<Vec<u8>>, panel: &str) -> Result<Message> {
        use zogmate_registre::rules::Topic;
        let topic = match f.topic {
            Topic::Idea => "Idée",
            Topic::Bug => "Problème",
            Topic::Other => "Autre",
        };
        let who = line(&format!("{}#{}", f.name, f.tag));
        let version = if f.version.is_empty() {
            "inconnue"
        } else {
            &f.version
        };
        let mut text = format!(
            "{}\n\n--\nDe : {who}\nReçu le : {} (heure de Paris)\nSujet : {topic}\nVersion : {}\n",
            f.text,
            paris(f.at),
            line(version),
        );
        if f.picture && jpeg.is_none() {
            text += "Capture : à voir dans le panel\n";
        }
        text += &format!("Feedback n° {}, à traiter ici : {panel}/#feedback\n", f.n);
        let subject = format!("[Feedback n° {}] {topic} de {who}", f.n);
        let own: Address = self.address.parse()?;
        let message = self
            .message("Feedback Zogmate", own, &subject)?
            .header(Mark(f.n.to_string()));
        let text = SinglePart::plain(text);
        Ok(match jpeg {
            None => message.singlepart(text)?,
            Some(jpeg) => {
                let name = format!("feedback-{}.jpg", f.n);
                let picture = Attachment::new(name).body(jpeg, ContentType::parse("image/jpeg")?);
                message.multipart(MultiPart::mixed().singlepart(text).singlepart(picture))?
            }
        })
    }

    /// Ouvre un dossier qui doit exister.
    fn enter(&self, folder: Folder) -> Done<Session> {
        let mut session = self.open()?;
        let name = locate(&mut session, folder)?.ok_or(Trouble::Missing)?;
        session.select(name)?;
        Ok(session)
    }
}

/// Le serveur d'envoi peut refuser le mot de passe, lui aussi.
fn ensure_sent<T>(done: Result<T, lettre::transport::smtp::Error>) -> Done<T> {
    done.map_err(|e| match e.status() {
        Some(code) if code.to_string() == "535" => Trouble::Refused,
        _ => e.into(),
    })
}

/// Le nom d'un dossier sur ce serveur. Rien s'il n'existe pas.
fn locate(session: &mut Session, folder: Folder) -> Done<Option<String>> {
    if folder.usage().is_empty() {
        return Ok(Some("INBOX".into()));
    }
    let all = session.list(None, Some("*"))?;
    let usage = |n: &&imap::types::Name| {
        let mut said = n.attributes().iter();
        said.any(|a| format!("{a:?}") == folder.usage())
    };
    let called = |n: &&imap::types::Name| {
        // Certains serveurs rangent tout sous « INBOX. ».
        let name = n.delimiter().and_then(|d| n.name().rsplit(d).next());
        let name = name.unwrap_or(n.name());
        folder.names().iter().any(|k| k.eq_ignore_ascii_case(name))
    };
    let found = all.iter().find(usage).or_else(|| all.iter().find(called));
    Ok(found.map(|n| n.name().to_string()))
}

fn create(session: &mut Session, folder: Folder) -> Done<String> {
    let name = folder.names()[0].to_string();
    if session.create(&name).is_ok() {
        let _ = session.subscribe(&name);
        return Ok(name);
    }
    let name = format!("INBOX.{name}");
    session.create(&name)?;
    let _ = session.subscribe(&name);
    Ok(name)
}

/// Un message en entier, s'il n'est pas trop lourd. Ne le marque pas lu.
fn whole(session: &mut Session, uid: u32) -> Done<Vec<u8>> {
    let uid = uid.to_string();
    let sized = session.uid_fetch(&uid, "(UID RFC822.SIZE)")?;
    let size = sized.iter().next().and_then(|f| f.size);
    if size.ok_or(Trouble::Missing)? > WEIGHT {
        return Err(Trouble::TooBig);
    }
    let found = session.uid_fetch(&uid, "(UID BODY.PEEK[])")?;
    let raw = found.iter().find_map(|f| f.body().map(<[u8]>::to_vec));
    raw.ok_or(Trouble::Missing)
}

/// Remplace un fichier privé d'un coup : jamais à moitié écrit.
pub fn replace(path: &Path, data: &[u8]) -> Result<()> {
    let new = path.with_extension("nouveau");
    let _ = std::fs::remove_file(&new);
    zogmate_registre::signed::write_private(&new, data)?;
    std::fs::rename(&new, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_registre::rules::Topic;

    fn account() -> Account {
        Account {
            address: "contact@exemple.org".into(),
            password: "secret".into(),
            imap: "mail.exemple.org:993".into(),
            smtp: "mail.exemple.org:587".into(),
        }
    }

    #[test]
    fn paris_changes_its_clocks() {
        // 28 mars 2027 à 0 h 59 puis 1 h, 31 octobre 2027 à 0 h 59 puis 1 h (UTC).
        assert_eq!(paris(1_806_195_540), "28/03/2027 à 01h59");
        assert_eq!(paris(1_806_195_600), "28/03/2027 à 03h00");
        assert_eq!(paris(1_824_944_340), "31/10/2027 à 02h59");
        assert_eq!(paris(1_824_944_400), "31/10/2027 à 02h00");
    }

    #[test]
    fn a_letter_is_only_text() {
        let raw = "From: =?utf-8?q?Zo=C3=A9?= <zoe@exemple.net>\r\nTo: contact@exemple.org\r\n\
            Subject: Bonjour\r\nReply-To: ailleurs@exemple.net\r\nContent-Type: text/html\r\n\r\n\
            <script>alert(1)</script><p>Coucou <b>toi</b></p>";
        let seen = letter(raw.as_bytes(), "contact@exemple.org").unwrap();
        assert_eq!(seen["name"], "Zoé");
        assert_eq!(seen["reply_to"], "ailleurs@exemple.net");
        let text = seen["text"].as_str().unwrap();
        assert!(text.contains("Coucou toi") && !text.contains('<'), "{text}");
        // Une copie de feedback vient de la boîte elle-même : rien à répondre.
        let own = letter(b"From: Contact@exemple.org\r\n\r\nx", "contact@exemple.org");
        assert!(own.unwrap()["reply_to"].is_null());
    }

    #[test]
    fn a_reply_keeps_the_thread_and_cannot_add_headers() {
        let raw = "From: Tim <tim@exemple.net>\r\nMessage-ID: <b@exemple.net>\r\n\
            References: <a@exemple.net>\r\nDate: Thu, 31 Dec 2026 12:00:00 +0000\r\n\
            Subject: =?utf-8?q?Son=0D=0ABcc:_intrus@exemple.net?=\r\n\r\nLe son coupe.";
        let (to, sent) = account().answer(raw.as_bytes(), "Merci !").unwrap();
        assert_eq!(to, "tim@exemple.net");
        assert_eq!(sent.envelope().to().len(), 1);
        let sent = String::from_utf8(sent.formatted()).unwrap();
        assert!(!sent.contains("\r\nBcc"), "{sent}");
        assert!(sent.contains("In-Reply-To: <b@exemple.net>"), "{sent}");
        assert!(sent.contains("<a@exemple.net> <b@exemple.net>"), "{sent}");
        let m = MessageParser::default().parse(sent.as_bytes()).unwrap();
        assert!(m.subject().unwrap().starts_with("Re: Son"));
        let text = m.body_text(0).unwrap();
        assert!(text.starts_with("Merci !"), "{text}");
        assert!(
            text.contains("Le 31/12/2026 à 13h00, Tim a écrit :"),
            "{text}"
        );
        assert!(text.contains("> Le son coupe."), "{text}");
    }

    #[test]
    fn a_feedback_copy_says_who_and_when() {
        let feedback = Copy {
            n: 12,
            tag: "8ZAWF".into(),
            name: "Zoé".into(),
            at: 1_798_718_400,
            topic: Topic::Bug,
            text: "Le son grésille".into(),
            version: "0.41.0".into(),
            picture: true,
        };
        let jpeg = b"\xFF\xD8\xFFcapture".to_vec();
        let panel = "https://admin.exemple.org";
        let sent = account()
            .copy(&feedback, Some(jpeg.clone()), panel)
            .unwrap();
        let sent = sent.formatted();
        let m = MessageParser::default().parse(&sent).unwrap();
        assert_eq!(m.subject(), Some("[Feedback n° 12] Problème de Zoé#8ZAWF"));
        assert!(m.headers().contains(MARK));
        let text = m.body_text(0).unwrap();
        for said in [
            "Le son grésille",
            "De : Zoé#8ZAWF",
            "31/12/2026 à 13h00",
            "0.41.0",
        ] {
            assert!(text.contains(said), "{said} : {text}");
        }
        assert_eq!(m.attachments().next().unwrap().decoded().as_ref(), jpeg);
    }
}

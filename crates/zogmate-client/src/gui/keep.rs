//! Messages privés gardés sur ce PC, le temps convenu à deux.
//!
//! Rien n'est gardé tant que les deux personnes ne l'ont pas choisi, et la
//! durée la plus courte l'emporte. Le serveur transmet ce choix et n'en retient
//! rien : chacun garde sa propre copie, un fichier par conversation, dans un
//! coffre chiffré (voir `vault.rs`). Leurs images y entrent aussi ; passé un
//! mois, il n'en reste qu'une version réduite, de quoi savoir de quoi on parlait.

use super::alerts::{Alert, Go};
use super::pictures::Source;
use super::theme::{self, pal};
use super::vault::Vault;
use super::*;
use i18n::tr;
use serde::{Deserialize, Serialize};
use std::path::Path;
use zogmate_proto::{MAX_FORGET, Marks, agreed_days};

/// Durées proposées, en jours (0 = rien n'est gardé).
const CHOICES: [u16; 5] = [0, 1, 7, 30, 365];
/// Messages gardés par conversation : au-delà, les plus anciens partent.
pub const MAX_SAVED: usize = 2000;
const DAY: u64 = 86_400;
/// Au-delà, une image est réduite. C'est aussi le temps que le serveur garde
/// d'ordinaire l'originale.
const WHOLE_DAYS: u16 = 30;
/// Entre deux passages sur les vieilles images.
const TEND_EVERY: Duration = Duration::from_secs(6 * 3600);
/// Identifiants des conversations gardées dont l'interlocuteur est absent :
/// loin de ceux que le serveur distribue, et de ceux de `resume`.
const ABSENT: ClientId = 0xE000_0000;

/// Mes choix de durée, par conversation (voir [`choice_key`]) : leur date, puis
/// les jours. Ils suivent mon compte d'un appareil à l'autre.
pub type Choices = BTreeMap<String, (u64, u16)>;
/// Au-delà, les plus anciens choix ne voyagent plus : la place est comptée.
const MAX_CHOICES: usize = 200;

/// Ne nomme ni le serveur ni la personne.
fn choice_key(tag: &str, identity: &str) -> String {
    let mut key = zogmate_proto::identity_of(format!("{tag}\n{identity}").as_bytes());
    key.truncate(20);
    key
}

/// Réunit les choix de deux appareils : le plus récent l'emporte. À égalité, le
/// plus long, qui n'efface rien.
pub fn merge(mine: &mut Choices, others: &Choices) {
    for (key, choice) in others {
        let known = mine.entry(key.clone()).or_default();
        *known = (*known).max(*choice);
    }
    while mine.len() > MAX_CHOICES {
        let oldest = mine.iter().min_by_key(|(_, choice)| **choice);
        let Some(key) = oldest.map(|(key, _)| key.clone()) else {
            return;
        };
        mine.remove(&key);
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    id: u64,
    time: u64,
    mine: bool,
    name: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<FileInfo>,
    sensitive: bool,
    edited: bool,
}

/// Une conversation, telle qu'elle est écrite sur le disque.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    /// Marque du serveur : les numéros de messages n'ont de sens que chez lui.
    tag: String,
    identity: String,
    name: String,
    /// Durée que j'ai choisie, et la dernière qu'on m'a annoncée, en jours.
    mine: u16,
    theirs: u16,
    /// Quand j'ai choisi ma durée (0 : jamais, ou avant la 0.48).
    chosen: u64,
    /// J'ai fermé son onglet : il ne revient pas tout seul.
    closed: bool,
    /// Mes messages supprimés, avec leur date : l'autre les retire aussi, même
    /// si elle était absente à ce moment-là.
    forget: Vec<(u64, u64)>,
    lines: Vec<Saved>,
}

impl Record {
    fn days(&self) -> u16 {
        agreed_days(self.mine, self.theirs)
    }

    /// Mon choix et sa date, si j'en ai fait un ici. Sans date, il passe pour
    /// plus ancien que tous les autres.
    fn choice(&self) -> Option<(u64, u16)> {
        let made = self.chosen > 0 || self.mine > 0;
        made.then_some((self.chosen.max(1), self.mine))
    }

    /// Ce message a-t-il dépassé une durée de `days` jours ?
    fn late(time: u64, days: u16, now: u64) -> bool {
        time + u64::from(days) * DAY <= now
    }

    /// Retire des messages, avec leurs images ; rend ceux qui sont partis.
    fn cut(&mut self, vault: &Vault, leaves: impl Fn(&Saved) -> bool) -> Vec<u64> {
        let mut gone = Vec::new();
        self.lines.retain(|l| {
            let leaves = leaves(l);
            if leaves {
                gone.push(l.id);
                if let Some(f) = &l.file {
                    vault.drop_image(&f.id);
                }
            }
            !leaves
        });
        gone
    }

    /// Retire ce qui a fait son temps ; rend les messages retirés.
    fn expire(&mut self, vault: &Vault, now: u64) -> Vec<u64> {
        let days = self.days();
        let gone = self.cut(vault, |l| Self::late(l.time, days, now));
        // Chez l'autre aussi, ces messages ont disparu d'eux-mêmes.
        self.forget
            .retain(|(_, time)| !Self::late(*time, zogmate_proto::MAX_KEEP_DAYS, now));
        gone
    }

    /// Combien de messages partiraient si je choisissais cette durée.
    fn would_erase(&self, mine: u16, now: u64) -> usize {
        let days = agreed_days(mine, self.theirs);
        let late = self.lines.iter().filter(|l| Self::late(l.time, days, now));
        late.count()
    }

    fn path(&self, dir: &Path) -> PathBuf {
        let key = format!("{}\n{}", self.tag, self.identity);
        dir.join(format!(
            "{}.zog",
            zogmate_proto::identity_of(key.as_bytes())
        ))
    }

    /// Écrit la conversation dans le coffre. Faux si elle n'a pas pu l'être.
    fn write(&self, vault: &Vault) -> bool {
        let done = serde_json::to_vec(self)
            .map_err(Into::into)
            .and_then(|bytes| vault.write(&self.path(vault.dir()), &bytes));
        if let Err(e) = &done {
            tracing::error!("messages privés non enregistrés : {e}");
        }
        done.is_ok()
    }

    /// Images de cette conversation, avec la date de leur message.
    fn images(&self) -> impl Iterator<Item = (&FileInfo, u64)> {
        let files = self
            .lines
            .iter()
            .filter_map(|l| Some((l.file.as_ref()?, l.time)));
        files.filter(|(f, _)| f.is_image())
    }
}

/// Les fichiers de conversation de ce dossier qui portent cette extension.
fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    entries
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect()
}

/// Les conversations gardées. `None` à la place d'une fiche illisible.
fn read_all(vault: &Vault) -> Vec<Option<Record>> {
    files(vault.dir(), "zog")
        .into_iter()
        .map(|p| serde_json::from_slice(&vault.read(&p).ok()?).ok())
        .collect()
}

/// Jusqu'à la 0.28, les conversations étaient écrites en clair : elles entrent
/// dans le coffre.
fn take_in(vault: &Vault) {
    for path in files(vault.dir(), "json") {
        let bytes = std::fs::read(&path).unwrap_or_default();
        let Ok(r) = serde_json::from_slice::<Record>(&bytes) else {
            continue;
        };
        if r.path(vault.dir()).exists() || r.write(vault) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Réduit les images dont le message a plus d'un mois.
fn shrink_old(vault: &Vault, now: u64) {
    for r in read_all(vault).into_iter().flatten() {
        for (f, time) in r.images() {
            if Record::late(time, WHOLE_DAYS, now) {
                vault.reduce(&f.id);
            }
        }
    }
}

/// Extension d'une image réduite : ce n'est plus celle de son nom.
pub fn reduced_ext(source: &Source) -> Option<&'static str> {
    let Source::Sealed(vault, id) = source else {
        return None;
    };
    vault.head(id).filter(|h| h.reduced)?;
    let png = vault.image(id).ok()?.starts_with(b"\x89PNG");
    Some(if png { "png" } else { "jpg" })
}

fn folder() -> PathBuf {
    net::config_dir().join("prives")
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// Au lancement : ce qui a expiré s'efface, même pour un serveur où l'on ne
/// retourne pas.
pub fn purge() {
    let dir = folder();
    // Rien n'a jamais été gardé ici.
    if !dir.exists() {
        return;
    }
    match Vault::open(&dir) {
        Ok(vault) => {
            purge_in(&vault, now(), App::cache_path);
            std::thread::spawn(move || shrink_old(&vault, now()));
        }
        Err(e) => tracing::error!("messages privés gardés inaccessibles : {e}"),
    }
}

/// `cached` : où une image reçue a pu être rangée en clair.
fn purge_in(vault: &Vault, now: u64, cached: impl Fn(&FileInfo) -> PathBuf) {
    take_in(vault);
    let mut all = read_all(vault);
    for r in all.iter_mut().flatten() {
        let before = r.lines.clone();
        let gone = r.expire(vault, now);
        if !gone.is_empty() {
            for f in before.iter().filter(|l| gone.contains(&l.id)) {
                let _ = f.file.as_ref().map(|f| std::fs::remove_file(cached(f)));
            }
            r.write(vault);
        }
        for (f, _) in r.images() {
            shelve_in(vault, f, &cached(f));
        }
    }
    // Une fiche illisible parle peut-être de ces images : on n'y touche pas.
    if all.iter().all(Option::is_some) {
        let known = all.iter().flatten().flat_map(Record::images);
        vault.sweep(&known.map(|(f, _)| f.id.as_str()).collect());
    }
}

/// Range dans le coffre une image reçue, et efface sa copie en clair.
fn shelve_in(vault: &Vault, f: &FileInfo, cached: &Path) {
    if !zogmate_proto::valid_file_id(&f.id) || vault.has_image(&f.id) {
        return;
    }
    let Ok(bytes) = std::fs::read(cached) else {
        return;
    };
    match vault.put_image(&f.id, &bytes) {
        Ok(()) => {
            let _ = std::fs::remove_file(cached);
        }
        Err(e) => {
            tracing::error!("image privée non gardée : {e}");
            // La copie en clair ne survivra pas à la fermeture.
            marks::note_file(f);
        }
    }
}

/// Les conversations gardées du serveur où l'on est.
#[derive(Default)]
pub struct Book {
    /// Marque du serveur (vide : il ne connaît pas ce réglage).
    tag: String,
    vault: Option<Arc<Vault>>,
    /// Par identité de l'interlocuteur.
    records: HashMap<String, Record>,
    /// Durée annoncée par chaque personne présente, depuis cette connexion :
    /// sans annonce, rien de nouveau n'est gardé.
    live: HashMap<ClientId, u16>,
    /// Choix qui effacerait des messages, en attente de confirmation.
    confirm: Option<(ClientId, u16)>,
    checked: Option<Instant>,
    /// Dernier passage sur les vieilles images.
    tended: Option<Instant>,
}

impl Book {
    pub fn on(&self) -> bool {
        !self.tag.is_empty()
    }

    fn open(tag: String, dir: PathBuf) -> Self {
        if tag.is_empty() {
            return Self::default();
        }
        // Sans coffre, rien n'est gardé : jamais en clair.
        let vault = match Vault::open(&dir) {
            Ok(vault) => vault,
            Err(e) => {
                tracing::error!("messages privés gardés inaccessibles : {e}");
                return Self::default();
            }
        };
        take_in(&vault);
        let all = read_all(&vault).into_iter().flatten();
        let here = all.filter(|r| r.tag == tag);
        Self {
            records: here.map(|r| (r.identity.clone(), r)).collect(),
            tag,
            vault: Some(vault),
            tended: Some(Instant::now()),
            ..Default::default()
        }
    }

    /// Ce fichier est-il celui d'un message gardé ?
    pub fn holds(&self, file: &str) -> bool {
        let mut lines = self.records.values().flat_map(|r| &r.lines);
        lines.any(|l| {
            l.file
                .as_ref()
                .is_some_and(|f| f.is_image() && f.id == file)
        })
    }

    /// Images de messages gardés qui ne sont pas encore ici, et que le serveur
    /// doit encore avoir.
    fn missing(&self, now: u64) -> Vec<FileInfo> {
        let Some(vault) = &self.vault else {
            return Vec::new();
        };
        let all = self.records.values().flat_map(Record::images);
        all.filter(|(f, time)| !Record::late(*time, WHOLE_DAYS, now) && !vault.has_image(&f.id))
            .map(|(f, _)| f.clone())
            .collect()
    }

    /// Son image, telle que le coffre la garde.
    fn image(&self, file: &str) -> Option<Source> {
        let vault = self.vault.as_ref().filter(|v| v.has_image(file))?;
        Some(Source::Sealed(vault.clone(), file.to_string()))
    }

    /// La fiche de cette personne, créée au besoin.
    fn record(&mut self, identity: &str, name: &str) -> &mut Record {
        let r = self
            .records
            .entry(identity.to_string())
            .or_insert_with(|| Record {
                tag: self.tag.clone(),
                identity: identity.to_string(),
                ..Default::default()
            });
        if !name.is_empty() {
            r.name = name.to_string();
        }
        r
    }

    fn write(&self, identity: &str) {
        if let (Some(r), Some(vault)) = (self.records.get(identity), &self.vault) {
            r.write(vault);
        }
    }

    /// Durée convenue avec une personne présente.
    fn agreed(&self, id: ClientId, identity: &str) -> u16 {
        let mine = self.records.get(identity).map_or(0, |r| r.mine);
        agreed_days(mine, self.live.get(&id).copied().unwrap_or(0))
    }

    /// Garde un message qui vient d'arriver, si on en est convenus.
    pub fn save(&mut self, other: ClientId, identity: &str, mine: bool, m: &ChatMessage, k: Marks) {
        // Un message éphémère ne va jamais sur le disque.
        if !self.on() || identity.is_empty() || k.lifetime > 0 || self.agreed(other, identity) == 0
        {
            return;
        }
        let Some(r) = self.records.get_mut(identity) else {
            return;
        };
        if r.lines.iter().any(|l| l.id == m.id) {
            return;
        }
        r.lines.push(Saved {
            id: m.id,
            time: m.time,
            mine,
            name: m.from_name.clone(),
            text: m.text.clone(),
            file: m.file.clone(),
            sensitive: k.sensitive,
            edited: false,
        });
        if r.lines.len() > MAX_SAVED
            && let Some(vault) = &self.vault
        {
            let oldest = r.lines[r.lines.len() - MAX_SAVED].id;
            let cut = r.lines.iter().position(|l| l.id == oldest).unwrap_or(0);
            let old: HashSet<u64> = r.lines[..cut].iter().map(|l| l.id).collect();
            r.cut(vault, |l| old.contains(&l.id));
        }
        self.write(identity);
    }

    /// Retire un message supprimé.
    pub fn remove(&mut self, id: u64) {
        let Some(vault) = &self.vault else { return };
        for r in self.records.values_mut() {
            if !r.cut(vault, |l| l.id == id).is_empty() {
                r.write(vault);
            }
        }
    }

    pub fn edit(&mut self, id: u64, text: &str) {
        let Some(vault) = &self.vault else { return };
        for r in self.records.values_mut() {
            if let Some(l) = r.lines.iter_mut().find(|l| l.id == id) {
                l.text = text.to_string();
                l.edited = true;
                r.write(vault);
            }
        }
    }

    /// À la fermeture de son onglet : il ne revient pas à la prochaine visite.
    pub fn set_closed(&mut self, identity: &str, closed: bool) {
        if let Some(r) = self.records.get_mut(identity)
            && r.closed != closed
            && let Some(vault) = &self.vault
        {
            r.closed = closed;
            r.write(vault);
        }
    }

    /// Cette personne m'écrit sans que je la voie : elle n'annoncera rien, ce
    /// qu'on avait convenu tient toujours.
    pub fn recall(&mut self, id: ClientId, identity: &str) {
        if let Some(r) = self.records.get(identity) {
            self.live.insert(id, r.theirs);
        }
    }

    pub fn left(&mut self, id: ClientId) {
        self.live.remove(&id);
    }

    /// Ce que je dois dire à cette personne, si j'ai choisi une durée. Sans
    /// choix, je me tais : annoncer « 0 jour » effacerait chez elle ce qu'elle
    /// garde d'accord avec un autre de mes appareils.
    fn announce(&self, c: &ClientInfo) -> Option<ClientMsg> {
        let r = self.records.get(&c.identity)?;
        r.choice()?;
        let skip = r.forget.len().saturating_sub(MAX_FORGET);
        Some(ClientMsg::KeepPrivate {
            client: c.id,
            days: r.mine,
            forget: r.forget[skip..].iter().map(|(id, _)| *id).collect(),
        })
    }

    /// Une annonce est arrivée. Rend la durée annoncée avant, et les messages
    /// à retirer.
    fn heard(&mut self, c: &ClientInfo, days: u16, forget: &[u64], now: u64) -> (u16, Vec<u64>) {
        self.live.insert(c.id, days);
        let Some(vault) = self.vault.clone() else {
            return (0, Vec::new());
        };
        let r = self.record(&c.identity, &c.nickname);
        let before = std::mem::replace(&mut r.theirs, days);
        // On ne retire que les siens : personne n'efface mes messages.
        let mut gone = r.cut(&vault, |l| !l.mine && forget.contains(&l.id));
        gone.extend(r.expire(&vault, now));
        self.write(&c.identity);
        (before, gone)
    }

    /// Je choisis une durée. Rend les messages à retirer.
    fn choose(&mut self, identity: &str, name: &str, days: u16, now: u64) -> Vec<u64> {
        let Some(vault) = self.vault.clone() else {
            return Vec::new();
        };
        let r = self.record(identity, name);
        (r.mine, r.chosen) = (days, now);
        let gone = r.expire(&vault, now);
        self.write(identity);
        gone
    }

    /// Reprend ici un choix plus récent, fait sur un autre de mes appareils. Rend
    /// les messages à retirer, ou rien si ce choix ne change rien.
    fn follow(
        &mut self,
        identity: &str,
        name: &str,
        choices: &Choices,
        now: u64,
    ) -> Option<Vec<u64>> {
        if !self.on() || identity.is_empty() {
            return None;
        }
        let choice = *choices.get(&choice_key(&self.tag, identity))?;
        let known = self.records.get(identity).and_then(Record::choice);
        if known.is_some_and(|known| known >= choice) {
            return None;
        }
        let gone = self.choose(identity, name, choice.1, now);
        self.record(identity, name).chosen = choice.0;
        self.write(identity);
        Some(gone)
    }

    /// Les choix faits ici, pour mes autres appareils.
    fn choices(&self) -> Choices {
        let made = self.records.values();
        made.filter_map(|r| Some((choice_key(&r.tag, &r.identity), r.choice()?)))
            .collect()
    }

    /// Supprime un de mes messages gardés. Rend l'identité de l'autre personne,
    /// ou rien si ce message n'est pas gardé.
    fn delete(&mut self, id: u64) -> Option<String> {
        let vault = self.vault.as_ref()?;
        let r = self
            .records
            .values_mut()
            .find(|r| r.lines.iter().any(|l| l.id == id && l.mine))?;
        let time = r.lines.iter().find(|l| l.id == id).map_or(0, |l| l.time);
        r.cut(vault, |l| l.id == id);
        r.forget.push((id, time));
        r.write(vault);
        Some(r.identity.clone())
    }

    /// Ouvre une conversation avec ce qui en est gardé. Ce qui est déjà affiché
    /// reste à sa place.
    pub fn restore(&self, v: &mut ServerView, id: ClientId, identity: &str) {
        let Some(r) = self.records.get(identity).filter(|r| !r.lines.is_empty()) else {
            return;
        };
        let my_identity = v.clients.get(&v.me).map(|c| c.identity.clone());
        let my_identity = my_identity.unwrap_or_default();
        let dm = v.dms.entry(id).or_default();
        if dm.identity.is_empty() {
            dm.identity = identity.to_string();
            dm.name = r.name.clone();
        }
        let shown: HashSet<u64> = dm
            .lines
            .iter()
            .filter_map(|l| match l {
                Line::Msg(m) => Some(m.id),
                Line::Info(_) => None,
            })
            .collect();
        let (me, mut marks) = (v.me, Vec::new());
        let missing: Vec<Line> = r
            .lines
            .iter()
            .filter(|l| !shown.contains(&l.id))
            .map(|l| {
                if l.sensitive {
                    let sensitive = true;
                    marks.push((
                        l.id,
                        Marks {
                            lifetime: 0,
                            sensitive,
                        },
                    ));
                }
                if l.edited {
                    v.edited.insert(l.id);
                }
                Line::Msg(ChatMessage {
                    id: l.id,
                    time: l.time,
                    from: if l.mine { me } else { id },
                    from_name: l.name.clone(),
                    from_identity: if l.mine { &my_identity } else { identity }.to_string(),
                    target: ChatTarget::Client(if l.mine { id } else { me }),
                    text: l.text.clone(),
                    file: l.file.clone(),
                })
            })
            .collect();
        dm.lines.splice(0..0, missing);
        v.learn_marks(marks);
    }

    /// Conversations à rouvrir en arrivant.
    fn opened(&self) -> Vec<String> {
        let mut list: Vec<&Record> = self
            .records
            .values()
            .filter(|r| !r.closed && !r.lines.is_empty())
            .collect();
        list.sort_by(|a, b| (&a.name, &a.identity).cmp(&(&b.name, &b.identity)));
        list.into_iter().map(|r| r.identity.clone()).collect()
    }
}

/// « 7 jours », « 1 an ».
fn span(days: u16) -> String {
    match days {
        1 => tr("1 jour").to_string(),
        365 => tr("1 an").to_string(),
        n => tf!("{} jours", n),
    }
}

/// Où on en est, en une ligne.
fn state(mine: u16, theirs: u16, name: &str) -> String {
    match (mine, theirs) {
        (0, 0) => tr("Messages non sauvegardés").to_string(),
        (0, t) => tf!("{} propose {}", name, span(t)),
        (_, 0) => tf!("En attente de l'accord de {}", name),
        (m, t) if t > m => tf!("Sauvegardés {}. {} propose {}", span(m), name, span(t)),
        (m, t) => tf!("Sauvegardés {}", span(agreed_days(m, t))),
    }
}

/// Ce qu'on me dit quand `name` change sa durée pour `days`.
fn notice(name: &str, days: u16, mine: u16) -> Option<String> {
    Some(match (days, mine) {
        (0, 0) => return None,
        (0, _) => tf!(
            "{} ne veut plus garder vos messages : ils sont effacés des deux côtés",
            name
        ),
        (_, 0) => tf!(
            "{} propose de sauvegarder vos messages privés {}. Rien n'est gardé sans ton accord.",
            name,
            span(days)
        ),
        _ if days > mine => tf!(
            "{} propose de sauvegarder vos messages privés {}. Sans ton accord, ça reste {}.",
            name,
            span(days),
            span(mine)
        ),
        _ => tf!(
            "Vos messages privés avec {} sont sauvegardés {}",
            name,
            span(days)
        ),
    })
}

impl ServerView {
    /// Numéro de la conversation avec cette personne : le sien si elle est là,
    /// celui d'une conversation déjà ouverte, ou un numéro libre.
    fn dm_with(&self, identity: &str) -> Option<ClientId> {
        let here = self.clients.values().find(|c| c.identity == identity);
        let open = || self.dms.iter().find(|(_, dm)| dm.identity == identity);
        here.map(|c| c.id)
            .or_else(|| open().map(|(id, _)| *id))
            .or_else(|| (ABSENT..).find(|id| !self.dms.contains_key(id)))
    }
}

impl App {
    /// Le serveur a fini de se décrire : je retrouve mes conversations, et je
    /// dis aux personnes présentes ce que je veux garder.
    pub(super) fn open_kept(&mut self, protocol: u32) {
        let call = self.in_call();
        let Some(v) = &mut self.view else { return };
        // Un appel direct ouvre un salon jetable : rien n'y est gardé.
        let on = protocol >= 24 && !call && v.address != trial::ADDRESS;
        let tag = if on { v.tag.clone() } else { String::new() };
        self.keep = Book::open(tag, folder());
        for id in self.follow_choices().0 {
            self.drop_message(id);
        }
        let Some(v) = &mut self.view else { return };
        for (n, identity) in self.keep.opened().into_iter().enumerate() {
            let there = v.dms.iter().find(|(_, dm)| dm.identity == identity);
            let id = there.map(|(id, _)| *id).or_else(|| {
                let mut here = v.clients.values();
                here.find(|c| c.identity == identity && c.id != v.me)
                    .map(|c| c.id)
            });
            let id = id.unwrap_or(ABSENT + n as ClientId);
            self.keep.restore(v, id, &identity);
        }
        let mut files = match self.settings.shows_images() {
            true => v.dm_images(),
            false => Vec::new(),
        };
        files.extend(self.keep.missing(now()));
        let people: Vec<ClientInfo> = v.clients.values().cloned().collect();
        for f in files {
            self.ensure_image(&f);
        }
        for c in people {
            self.announce_kept(&c);
        }
    }

    /// Une image d'un message gardé vient d'arriver : elle passe du cache au
    /// coffre. Rend sa copie chiffrée, si elle en a une.
    pub(super) fn shelve(&self, file: &FileInfo) -> Option<Source> {
        let vault = self.keep.vault.as_ref()?;
        if self.keep.holds(&file.id) {
            shelve_in(vault, file, &Self::cache_path(file));
        }
        self.keep.image(&file.id)
    }

    /// La copie de ce fichier qui est déjà sur ce PC.
    pub(super) fn copy_of(&self, file: &FileInfo) -> Option<Source> {
        if !zogmate_proto::valid_file_id(&file.id) {
            return None;
        }
        self.keep.image(&file.id).or_else(|| {
            let path = Self::cache_path(file);
            path.exists().then_some(Source::File(path))
        })
    }

    /// La même, lisible par un autre programme. Celle d'une image du coffre
    /// s'efface au prochain lancement.
    pub(super) fn readable_copy(&self, file: &FileInfo) -> Option<PathBuf> {
        let source = self.copy_of(file)?;
        let mut path = Self::cache_path(file);
        if let Source::File(path) = source {
            return Some(path);
        }
        if let Some(ext) = reduced_ext(&source) {
            path.set_extension(ext);
        }
        marks::note_file(file);
        source.copy_to(&path).ok()?;
        mark_from_internet(&path);
        Some(path)
    }

    /// Reprend les choix faits sur mes autres appareils, pour tous ceux que je
    /// connais ici. Rend les messages à retirer, et les personnes concernées.
    fn follow_choices(&mut self) -> (Vec<u64>, HashSet<String>) {
        let mut people: BTreeMap<String, String> = BTreeMap::new();
        let known = self.keep.records.values();
        people.extend(known.map(|r| (r.identity.clone(), r.name.clone())));
        if let Some(v) = &self.view {
            people.extend(
                v.dms
                    .values()
                    .map(|dm| (dm.identity.clone(), dm.name.clone())),
            );
            let here = v.clients.values();
            people.extend(here.map(|c| (c.identity.clone(), c.nickname.clone())));
        }
        people.remove(&self.my_identity);
        let (mut gone, mut changed) = (Vec::new(), HashSet::new());
        for (identity, name) in people {
            let choices = &self.settings.kept;
            if let Some(ids) = self.keep.follow(&identity, &name, choices, now()) {
                gone.extend(ids);
                changed.insert(identity);
            }
        }
        (gone, changed)
    }

    /// Mes réglages arrivent d'un autre appareil : mes choix ont pu y changer.
    pub(super) fn kept_elsewhere(&mut self) {
        let (gone, changed) = self.follow_choices();
        for id in gone {
            self.drop_message(id);
        }
        let Some(v) = &self.view else { return };
        let here = v.clients.values();
        let people: Vec<ClientInfo> = here
            .filter(|c| changed.contains(&c.identity))
            .cloned()
            .collect();
        for c in people {
            self.announce_kept(&c);
        }
    }

    pub(super) fn announce_kept(&mut self, c: &ClientInfo) {
        if c.identity != self.my_identity {
            let choices = &self.settings.kept;
            let gone = self.keep.follow(&c.identity, &c.nickname, choices, now());
            for id in gone.unwrap_or_default() {
                self.drop_message(id);
            }
        }
        let me = self.view.as_ref().map(|v| v.me);
        if self.keep.on()
            && me != Some(c.id)
            && let Some(msg) = self.keep.announce(c)
        {
            self.send(msg);
        }
    }

    /// Quelqu'un annonce combien de temps il veut garder nos messages.
    pub(super) fn heard_kept(&mut self, from: ClientId, days: u16, forget: &[u64]) {
        let Some(v) = &mut self.view else { return };
        let Some(c) = v.clients.get(&from).cloned() else {
            return;
        };
        if !self.keep.on() || c.identity.is_empty() || c.identity == self.my_identity {
            return;
        }
        let (before, gone) = self.keep.heard(&c, days, forget, now());
        let mine = self.keep.records.get(&c.identity).map_or(0, |r| r.mine);
        let text = notice(&c.nickname, days, mine).filter(|_| before != days);
        if let Some(text) = text {
            let tab = ChatTab::Dm(from);
            let open = v.tab == tab;
            let known = v.dms.get_mut(&from).map(|dm| {
                dm.lines.push(Line::Info(text.clone()));
                if !(open && self.chat.looking) {
                    dm.unread += 1;
                }
            });
            if !(open && self.chat.looking) {
                self.controls.play(Sound::Private);
            }
            // Comme pour un message privé : on l'annonce s'il n'est pas à l'écran.
            if !(open && self.chat.on_screen) {
                let go = Go::Talk(tab, 0);
                if known.is_some() || self.settings.alert(Sound::Private) {
                    self.alert(Alert::new(Sound::Private, from, text).to(go));
                } else {
                    // Sans alerte ni conversation ouverte, rien d'autre ne le dirait.
                    self.toast_to(text, false, go);
                }
            }
        }
        for id in gone {
            self.drop_message(id);
        }
    }

    fn choose_kept(&mut self, id: ClientId, days: u16) {
        self.keep.confirm = None;
        let Some((identity, name)) = self.dm_person(id) else {
            return;
        };
        for id in self.keep.choose(&identity, &name, days, now()) {
            self.drop_message(id);
        }
        merge(&mut self.settings.kept, &self.keep.choices());
        self.settings.save();
        let known = self.view.as_ref().and_then(|v| v.clients.get(&id)).cloned();
        if let Some(c) = known {
            self.announce_kept(&c);
        }
    }

    /// Identité et nom de la personne de cette conversation, présente ou non.
    fn dm_person(&self, id: ClientId) -> Option<(String, String)> {
        let v = self.view.as_ref()?;
        let (identity, name) = match (v.clients.get(&id), v.dms.get(&id)) {
            (Some(c), _) => (c.identity.clone(), c.nickname.clone()),
            (None, Some(dm)) => (dm.identity.clone(), dm.name.clone()),
            _ => return None,
        };
        (id != v.me && !identity.is_empty() && identity != self.my_identity)
            .then_some((identity, name))
    }

    /// Écrire à un ami depuis la liste d'amis. Absent, sa conversation s'ouvre
    /// quand même : elle reprendra d'elle-même à son retour.
    pub(super) fn write_to(&mut self, identity: &str) {
        let friend = self
            .settings
            .friends
            .iter()
            .find(|f| f.identity == identity);
        let Some(name) = friend.map(|f| f.name.clone()) else {
            return;
        };
        // Les messages privés passent par un serveur : sans lui, rien à ouvrir.
        let served = !self.in_call();
        let found = self
            .view
            .as_ref()
            .filter(|v| served && v.address != trial::ADDRESS)
            .and_then(|v| v.dm_with(identity));
        match found {
            Some(id) => self.open_dm(id, identity.to_string(), name),
            None => self.toast(
                tf!(
                    "Pour écrire à {}, retrouvez-vous sur un même serveur. Le téléphone, au bout de sa ligne, l'appelle directement.",
                    name
                ),
                false,
            ),
        }
    }

    /// Supprime un de mes messages, chez moi et chez l'autre.
    pub(super) fn delete_message(&mut self, id: u64) {
        let Some(identity) = self.keep.delete(id) else {
            self.send(ClientMsg::DeleteMessage { id });
            return;
        };
        self.drop_message(id);
        let Some(v) = &self.view else { return };
        let there: Vec<ClientInfo> = v
            .clients
            .values()
            .filter(|c| c.identity == identity)
            .cloned()
            .collect();
        for c in &there {
            self.announce_kept(c);
        }
        // Absente, elle l'apprendra en revenant. Le serveur, lui, efface tout
        // de suite ce qu'il en a encore.
        if there.is_empty() {
            self.send(ClientMsg::KeepPrivate {
                client: 0,
                days: 0,
                forget: vec![id],
            });
        }
    }

    /// Une fois par minute : ce qui a fait son temps s'efface.
    pub(super) fn keep_tick(&mut self) {
        let due = self
            .keep
            .checked
            .is_none_or(|t| t.elapsed() > Duration::from_secs(60));
        if !due || !self.keep.on() {
            return;
        }
        self.keep.checked = Some(Instant::now());
        let Some(vault) = self.keep.vault.clone() else {
            return;
        };
        let (mut gone, now) = (Vec::new(), now());
        for r in self.keep.records.values_mut() {
            let late = r.expire(&vault, now);
            if !late.is_empty() {
                r.write(&vault);
                gone.extend(late);
            }
        }
        for id in gone {
            self.drop_message(id);
        }
        // Les choix d'avant la 0.48 n'étaient que sur ce PC.
        if self.in_step() {
            let before = self.settings.kept.clone();
            merge(&mut self.settings.kept, &self.keep.choices());
            if self.settings.kept != before {
                self.settings.save();
            }
        }
        // L'application peut rester ouverte des semaines.
        if self.keep.tended.is_none_or(|t| t.elapsed() > TEND_EVERY) {
            self.keep.tended = Some(Instant::now());
            std::thread::spawn(move || shrink_old(&vault, now));
        }
    }

    /// Bandeau d'une conversation privée : gardée ou non, combien de temps, et
    /// de quoi le changer.
    pub(super) fn ui_keep(&mut self, ui: &mut egui::Ui) {
        let tab = self.view.as_ref().map(|v| v.tab);
        let Some(ChatTab::Dm(id)) = tab.filter(|_| self.keep.on()) else {
            return;
        };
        let Some((identity, name)) = self.dm_person(id) else {
            return;
        };
        let p = pal();
        let r = self.keep.records.get(&identity);
        let mine = r.map_or(0, |r| r.mine);
        let there = self
            .view
            .as_ref()
            .is_some_and(|v| v.clients.contains_key(&id));
        // Absente, seul son dernier choix est connu.
        let theirs = if there {
            self.keep.live.get(&id).copied().unwrap_or(0)
        } else {
            r.map_or(0, |r| r.theirs)
        };
        let kept = agreed_days(mine, theirs) > 0;
        ui.add_space(6.0);
        let size = egui::vec2(ui.available_width(), 32.0);
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        let base = if kept || theirs > 0 { 0.14 } else { 0.0 };
        let lift = if r.hovered() { 0.1 } else { 0.0 };
        let fill = theme::mix(theme::mix(p.chat, p.raised, 0.7), p.accent, base + lift);
        ui.painter().rect_filled(rect, 8.0, fill);
        let y = rect.center().y;
        let color = if kept { p.accent } else { p.dim };
        let at = egui::pos2(rect.left() + 18.0, y);
        icons::paint(ui.painter(), icons::RECENT, at, 17.0, color);
        let link = ui.painter().text(
            egui::pos2(rect.right() - 12.0, y),
            egui::Align2::RIGHT_CENTER,
            if mine == 0 && theirs > 0 {
                tr("Répondre")
            } else {
                tr("Modifier")
            },
            egui::FontId::proportional(13.0),
            p.accent,
        );
        let label = state(mine, theirs, &name);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
        let room = (link.left() - rect.left() - 46.0).max(20.0);
        let mut job = egui::text::LayoutJob::simple_singleline(
            label,
            egui::FontId::proportional(13.0),
            p.text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(room);
        let galley = ui.painter().layout_job(job);
        let at = egui::pos2(rect.left() + 34.0, y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, p.text);
        let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);

        let mut chosen = None;
        let shown = egui::Popup::menu(&r)
            .id(egui::Id::new("menu-garde"))
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(290.0);
                chosen = self.keep_menu(ui, id, &identity, &name, mine);
                if chosen.is_some() {
                    ui.close();
                }
            });
        if shown.is_none() {
            self.keep.confirm = None;
        }
        if let Some(days) = chosen {
            self.choose_kept(id, days);
        }
    }

    /// Les durées au choix ; rend celle qui est choisie pour de bon.
    fn keep_menu(
        &mut self,
        ui: &mut egui::Ui,
        id: ClientId,
        identity: &str,
        name: &str,
        mine: u16,
    ) -> Option<u16> {
        let p = pal();
        let erased = |keep: &Book, days| {
            let r = keep.records.get(identity);
            r.map_or(0, |r| r.would_erase(days, now()))
        };
        if let Some((_, days)) = self.keep.confirm.filter(|c| c.0 == id) {
            let n = erased(&self.keep, days);
            ui.label(tf!(
                "Messages effacés tout de suite, chez toi et chez {} : {}",
                name,
                n
            ));
            ui.add_space(4.0);
            let yes = icons::danger(ui, icons::DELETE, tr("Effacer ces messages")).clicked();
            if icons::item(ui, icons::CLOSE, tr("Annuler")).clicked() {
                self.keep.confirm = None;
            }
            return yes.then_some(days);
        }
        ui.label(
            RichText::new(tr("Sauvegarder nos messages"))
                .color(p.dim)
                .small(),
        );
        let mut chosen = None;
        for days in CHOICES {
            let label = if days == 0 {
                tr("Non").to_string()
            } else {
                span(days)
            };
            let icon = if days == 0 {
                icons::CLOSE
            } else {
                icons::RECENT
            };
            if icons::check(ui, icon, &label, mine == days).clicked() && mine != days {
                if erased(&self.keep, days) > 0 {
                    self.keep.confirm = Some((id, days));
                } else {
                    chosen = Some(days);
                }
            }
        }
        ui.separator();
        ui.label(
            RichText::new(tr(
                "Il faut votre accord à tous les deux, et la durée la plus courte s'applique. Les messages restent sur vos appareils, jamais sur le serveur. Ils y sont chiffrés, images comprises ; après 30 jours, les images sont réduites.",
            ))
            .color(p.dim)
            .small(),
        );
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zogmate-garde-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn bob() -> ClientInfo {
        ClientInfo {
            id: 7,
            nickname: "Bob".into(),
            identity: "bob".into(),
            channel: 1,
            role: Default::default(),
            muted: false,
            deafened: false,
            sharing: false,
        }
    }

    fn message(id: u64, time: u64) -> ChatMessage {
        ChatMessage {
            id,
            time,
            from: 7,
            from_name: "Bob".into(),
            from_identity: "bob".into(),
            target: ChatTarget::Client(1),
            text: format!("message {id}"),
            file: None,
        }
    }

    fn ids(b: &Book) -> Vec<u64> {
        b.records["bob"].lines.iter().map(|l| l.id).collect()
    }

    #[test]
    fn nothing_is_kept_without_both() {
        let dir = folder("accord");
        let mut b = Book::open("srv".into(), dir.clone());
        let keep = |b: &mut Book, id| b.save(7, "bob", false, &message(id, NOW), Marks::default());
        keep(&mut b, 1);
        b.choose("bob", "Bob", 30, NOW);
        keep(&mut b, 2);
        assert!(ids(&b).is_empty(), "moi seul");
        b.heard(&bob(), 7, &[], NOW);
        keep(&mut b, 3);
        assert_eq!(ids(&b), [3]);
        assert_eq!(b.records["bob"].days(), 7, "la plus courte");
        // Éphémère : jamais sur le disque.
        let brief = Marks {
            lifetime: 60,
            sensitive: false,
        };
        b.save(7, "bob", false, &message(4, NOW), brief);
        assert_eq!(ids(&b), [3]);

        // Relancée, l'application retrouve la conversation, mais ne garde rien
        // de nouveau avant que l'autre se soit annoncée.
        let mut b = Book::open("srv".into(), dir.clone());
        assert_eq!((ids(&b), b.opened()), (vec![3], vec!["bob".to_string()]));
        keep(&mut b, 5);
        assert_eq!(ids(&b), [3]);
        assert!(Book::open("autre".into(), dir.clone()).records.is_empty());

        // L'autre renonce : tout part, sur le disque aussi.
        let (before, gone) = b.heard(&bob(), 0, &[], NOW);
        assert_eq!((before, gone), (7, vec![3]));
        assert!(ids(&Book::open("srv".into(), dir.clone())).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_new_length_is_announced() {
        let said = |days, mine| notice("Bob", days, mine).unwrap_or_default();
        assert_eq!(said(0, 0), "");
        assert!(said(0, 7).contains("ne veut plus"));
        assert!(said(7, 0).contains("propose") && said(7, 0).contains("7 jours"));
        // Plus long que mon choix : c'est une proposition, pas un accord.
        assert!(said(30, 7).contains("propose") && said(30, 7).contains("30 jours"));
        assert!(said(7, 30).ends_with("sauvegardés 7 jours"));
        assert!(said(30, 30).ends_with("sauvegardés 30 jours"));
        assert_eq!(
            state(7, 30, "Bob"),
            "Sauvegardés 7 jours. Bob propose 30 jours"
        );
        assert_eq!(state(30, 7, "Bob"), "Sauvegardés 7 jours");
    }

    #[test]
    fn messages_leave_on_time() {
        let dir = folder("duree");
        let mut b = Book::open("srv".into(), dir.clone());
        b.choose("bob", "Bob", 7, NOW);
        b.heard(&bob(), 30, &[], NOW);
        for (id, age) in [(1, 6 * DAY), (2, 2 * DAY), (3, 0)] {
            b.save(7, "bob", false, &message(id, NOW - age), Marks::default());
        }
        let r = &b.records["bob"];
        assert_eq!((r.would_erase(1, NOW), r.would_erase(0, NOW)), (2, 3));
        purge_in(b.vault.as_ref().unwrap(), NOW + DAY, |_| dir.join("rien"));
        assert_eq!(ids(&Book::open("srv".into(), dir.clone())), [2, 3]);
        assert_eq!(b.choose("bob", "Bob", 1, NOW), [1, 2]);
        assert_eq!(ids(&b), [3]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_deleted_message_is_recalled_later() {
        let dir = folder("rappel");
        let mut b = Book::open("srv".into(), dir.clone());
        b.choose("bob", "Bob", 7, NOW);
        b.heard(&bob(), 7, &[], NOW);
        b.save(7, "bob", true, &message(1, NOW), Marks::default());
        b.save(7, "bob", false, &message(2, NOW), Marks::default());
        // Je n'efface que les miens, et l'autre n'efface que les siens.
        assert_eq!(b.delete(2), None);
        assert_eq!(b.delete(1).as_deref(), Some("bob"));
        let Some(ClientMsg::KeepPrivate { forget, days, .. }) = b.announce(&bob()) else {
            panic!("rien d'annoncé");
        };
        assert_eq!((forget, days), (vec![1], 7));
        b.save(7, "bob", true, &message(3, NOW), Marks::default());
        assert_eq!(b.heard(&bob(), 7, &[2, 3], NOW).1, [2]);
        assert_eq!(ids(&b), [3]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Deux PC, un seul compte : celui où je n'ai rien choisi se tait, puis suit
    /// le choix de l'autre, sans jamais effacer ce que Bob garde.
    #[test]
    fn a_second_device_never_undoes_the_choice() {
        let (one, two) = (folder("pc-un"), folder("pc-deux"));
        let mut first = Book::open("srv".into(), one.clone());
        first.choose("bob", "Bob", 30, NOW);
        first.heard(&bob(), 30, &[], NOW);
        first.save(7, "bob", false, &message(1, NOW), Marks::default());

        let mut second = Book::open("srv".into(), two.clone());
        second.heard(&bob(), 30, &[], NOW);
        assert!(second.announce(&bob()).is_none(), "rien choisi ici");
        let days = |b: &Book| match b.announce(&bob()) {
            Some(ClientMsg::KeepPrivate { days, .. }) => Some(days),
            _ => None,
        };

        // Le choix arrive par les réglages du compte.
        let mut shared = first.choices();
        let follow = |b: &mut Book, c: &Choices| b.follow("bob", "Bob", c, NOW + 9);
        assert_eq!(follow(&mut second, &shared), Some(vec![]));
        assert_eq!(days(&second), Some(30));
        assert_eq!(follow(&mut second, &shared), None, "déjà suivi");
        second.save(7, "bob", false, &message(2, NOW), Marks::default());
        assert_eq!(ids(&second), [2]);

        // « Non », choisi exprès sur l'un, vaut pour l'autre.
        second.choose("bob", "Bob", 0, NOW + 5);
        merge(&mut shared, &second.choices());
        merge(&mut shared, &first.choices());
        assert_eq!(follow(&mut first, &shared), Some(vec![1]));
        assert_eq!(days(&first), Some(0));

        // Choix d'avant, sans date : le plus long, et un vrai choix passe devant.
        let key = || "k".to_string();
        let mut old = Choices::from([(key(), (1, 7))]);
        merge(&mut old, &Choices::from([(key(), (1, 30))]));
        assert_eq!(old[&key()], (1, 30));
        merge(&mut old, &Choices::from([(key(), (NOW, 1))]));
        assert_eq!(old[&key()], (NOW, 1));
        for dir in [one, two] {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Conversations et images d'une ancienne version, en clair : tout entre
    /// dans le coffre, et les images y vivent autant que leur message.
    #[test]
    fn plain_copies_move_into_the_vault_and_age() {
        let dir = folder("coffre");
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_fn(900, 600, |x, y| {
            let n = (x * 7919) ^ (y * 104_729).rotate_left(x % 29);
            image::Rgb([n as u8, (n >> 7) as u8, (n >> 13) as u8])
        })
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
        let line = |id: u64, age: u64| Saved {
            id,
            time: NOW - age * DAY,
            text: "secret".into(),
            file: Some(FileInfo {
                id: format!("{id:032x}"),
                name: "photo.png".into(),
                size: 1,
                mime: "image/png".into(),
            }),
            ..Default::default()
        };
        let old = Record {
            tag: "srv".into(),
            identity: "bob".into(),
            mine: 365,
            theirs: 365,
            lines: vec![line(1, 400), line(2, 40), line(3, 5)],
            ..Default::default()
        };
        std::fs::write(dir.join("a.json"), serde_json::to_vec(&old).unwrap()).unwrap();
        let cached = |f: &FileInfo| cache.join(&f.id);
        for l in &old.lines {
            std::fs::write(cached(l.file.as_ref().unwrap()), png.get_ref()).unwrap();
        }

        let vault = Vault::open(&dir).unwrap();
        purge_in(&vault, NOW, cached);
        shrink_old(&vault, NOW);
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0, "en clair");
        assert!(files(&dir, "json").is_empty());
        for path in files(&dir, "zog") {
            let raw = std::fs::read(path).unwrap();
            assert!(!raw.windows(6).any(|w| w == b"secret"));
        }
        let mut b = Book::open("srv".into(), dir.clone());
        assert_eq!(ids(&b), [2, 3]);
        let id = |n: u64| format!("{n:032x}");
        assert!(b.holds(&id(3)) && !b.holds(&id(1)));
        let reduced = |b: &Book, n| Some(pictures::Picture::open(b.image(&id(n))?)?.reduced);
        let seen = [1, 2, 3].map(|n| reduced(&b, n));
        assert_eq!(seen, [None, Some(true), Some(false)]);
        assert_eq!(reduced_ext(&b.image(&id(2)).unwrap()), Some("jpg"));
        assert_eq!(b.image(&id(3)).unwrap().bytes().unwrap(), *png.get_ref());

        // L'image part avec son message.
        b.remove(3);
        assert!(!vault.has_image(&id(3)));
        assert_eq!(b.heard(&bob(), 0, &[], NOW).1, [2]);
        assert!(!vault.has_image(&id(2)));
        let _ = std::fs::remove_dir_all(dir);
    }
}

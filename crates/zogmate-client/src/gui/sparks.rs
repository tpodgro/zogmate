//! Les Sparks : ce que je gagne, ce que je débloque, et ce que les autres ont
//! vraiment débloqué. Le registre est contacté dès que l'accueil est passé, sauf
//! si je refuse les Sparks dans les réglages.

use super::alerts::{Alert, Go};
use super::form::{self, Btn};
use super::i18n::tr;
use super::theme::{self, pal};
use super::{App, ServerView, icons, motion, pace, profile};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};
use zogmate_client::follow::Follow;
use zogmate_client::net;
use zogmate_client::sounds::Sound;
use zogmate_proto::games::Kind;
use zogmate_proto::sparks::{Proof, earned};
use zogmate_proto::{ClientId, ClientMsg, pokes, skin as slots, voices};
use zogmate_registre::creators::Origin;
use zogmate_registre::http::Answer;
use zogmate_registre::ledger::{Daily, Gain, Present, Received, State};
use zogmate_registre::medals::Game;
use zogmate_registre::rescue;
use zogmate_registre::rules::{self, First, Item, Quest, Tier};
use zogmate_registre::signed::{Action, Receipt, Request, Unlocked};

const URL: &str = "https://api.zogmate.com/sparks/v1";
/// La page du site qui montre un code créateur, et compte ses visites.
const CREATOR_LINK: &str = "https://zogmate.com/?code=";
/// Une nouvelle par minute passée en vocal à plusieurs.
const BEAT: Duration = Duration::from_secs(60);
/// Au-delà, en octets, une demande a plus de temps pour partir.
const HEAVY: usize = 16 * 1024;

/// Clé du registre. Rien : les Sparks sont éteints dans cette version.
fn registry() -> Option<&'static [u8]> {
    static KEY: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    KEY.get_or_init(zogmate_proto::sparks::key).as_deref()
}

pub fn live() -> bool {
    registry().is_some()
}

fn has(owned: Option<&Unlocked>, slot: u8, item: u8) -> bool {
    owned.is_some_and(|o| o.all || o.items.contains(&(slot, item)))
}

/// Adresse du registre. En développement, `ZOGMATE_SPARKS_URL` la remplace.
fn url() -> String {
    #[cfg(debug_assertions)]
    if let Ok(url) = std::env::var("ZOGMATE_SPARKS_URL") {
        return url;
    }
    URL.to_string()
}

/// La réponse à une demande, ou le code du refus.
type Reply = (Action, Result<Answer, String>);

fn post(agent: &ureq::Agent, at: &str, request: &Request) -> Option<serde_json::Value> {
    let body = serde_json::to_string(request).ok()?;
    let mut post = agent.post(at).header("Content-Type", "application/json");
    if body.len() > HEAVY {
        // Une capture met du temps à partir sur une petite connexion.
        let config = post.config().timeout_global(Some(Duration::from_secs(60)));
        post = config.build();
    }
    let sent = post.send(body);
    let text = sent.ok()?.body_mut().read_to_string().ok()?;
    serde_json::from_str(&text).ok()
}

/// Signe une demande et l'envoie. L'erreur est le code du refus.
pub(super) fn ask<T: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    ahead: &mut i64,
    action: &Action,
) -> Result<T, String> {
    let lost = || "network".to_string();
    let (cert, key) = net::load_or_create_identity(&net::config_dir()).map_err(|_| lost())?;
    let mut at = url();
    if let Action::Feedback {
        picture: Some(_), ..
    } = action
    {
        // Seule cette adresse accepte une demande aussi lourde.
        at = at.replace("/sparks/v1", "/sparks/feedback");
    }
    if matches!(action, Action::KeepRescue { .. }) {
        at = at.replace("/sparks/v1", "/sparks/secours");
    }
    let mut again = true;
    loop {
        let now = zogmate_registre::now();
        let time = now.saturating_add_signed(*ahead);
        let request = Request::sign(cert.as_ref(), key.secret_der(), time, action.clone());
        let reply = post(agent, &at, &request.map_err(|_| lost())?).ok_or_else(lost)?;
        let Some(error) = reply["error"].as_str() else {
            return serde_json::from_value(reply).map_err(|_| lost());
        };
        // Mon horloge n'est pas à l'heure : je prends celle du registre.
        if let (true, "clock", Some(theirs)) = (again, error, reply["time"].as_u64()) {
            *ahead = theirs as i64 - now as i64;
            again = false;
            continue;
        }
        return Err(error.to_string());
    }
}

/// La copie de secours rangée à cette place. L'erreur est le code du refus. Rien
/// n'est signé : qui a tout perdu n'a plus que son code.
pub(super) fn seek_rescue(place: String) -> Result<Vec<u8>, String> {
    let lost = || "network".to_string();
    let at = url().replace("/sparks/v1", "/sparks/secours/ouvrir");
    let body = serde_json::to_string(&rescue::Seek { place }).map_err(|_| lost())?;
    let sent = (agent().post(&at))
        .header("Content-Type", "application/json")
        .send(body);
    let text = sent.map_err(|_| lost())?.body_mut().read_to_string();
    let reply: serde_json::Value =
        serde_json::from_str(&text.map_err(|_| lost())?).map_err(|_| lost())?;
    if let Some(error) = reply["error"].as_str() {
        return Err(error.to_string());
    }
    let found = serde_json::from_value::<rescue::Found>(reply).ok();
    found
        .and_then(|f| rescue::unpack(&f.sealed))
        .ok_or_else(lost)
}

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false)
        .user_agent(concat!("Zogmate/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

/// Le fil qui parle au registre, une demande à la fois.
fn worker(ctx: egui::Context) -> (mpsc::Sender<Action>, mpsc::Receiver<Reply>) {
    let (tx, todo) = mpsc::channel::<Action>();
    let (done, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let agent = agent();
        let mut ahead = 0;
        for action in todo {
            let answer = ask(&agent, &mut ahead, &action);
            if done.send((action, answer)).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    });
    (tx, rx)
}

#[derive(Default)]
pub struct Sparks {
    line: Option<(mpsc::Sender<Action>, mpsc::Receiver<Reply>)>,
    pub(super) state: Option<State>,
    /// Le registre me prévient dès que mon compte change.
    follow: Option<Follow>,
    /// Ce que je possède, d'après le dernier reçu.
    pub(super) owned: Option<Unlocked>,
    read: bool,
    /// Le reçu vient du registre, demandé depuis le lancement.
    fresh: bool,
    beat: Option<Instant>,
    opened: Option<Instant>,
    asked: HashSet<First>,
    /// Le dernier état reçu. Il reste quand le registre ne répond plus : ce qui a
    /// été payé entre-temps s'annonce quand même.
    last: Option<State>,
    /// Défis annoncés au registre, et pour quel jour.
    quests: HashSet<(Quest, u64)>,
    /// Mes victoires, et si le registre les a déjà.
    wins: Vec<(Game, String, bool)>,
    /// Les badges que je viens de choisir, tant que le registre n'a pas répondu.
    pub(super) showing: Option<Vec<u8>>,
    /// J'ai cliqué pour effacer mon compte, il reste à confirmer.
    erasing: bool,
    /// Une demande faite d'un clic attend sa réponse.
    busy: bool,
    pub message: Option<(String, bool)>,
    sponsor: String,
    gift: String,
    send: Draft,
    /// La fenêtre qui offre un objet, quand elle est ouverte.
    pub(super) giving: Option<super::giving::Giving>,
    pub(super) feedback: super::feedback::Draft,
    pub(super) history: super::moves::History,
    pub(super) returns: super::returns::Desk,
    /// Voix achetée à l'instant, à choisir tout de suite.
    bought_voice: Option<&'static str>,
    small: Option<egui::TextureHandle>,
    big: Option<egui::TextureHandle>,
}

/// Un don que je prépare.
#[derive(Default)]
struct Draft {
    /// Identité de la personne.
    to: String,
    amount: String,
    /// La limite que je tape, tant qu'elle n'est pas enregistrée.
    limit: Option<String>,
    /// La limite de jeu, pareil. Vide : aucune.
    play: Option<String>,
    /// J'ai cliqué sur « Envoyer », il reste à confirmer.
    sure: bool,
    /// Le message affiché parle de ce don.
    spoke: bool,
}

/// Ce que j'essaie dans l'atelier et qui reste à débloquer : un objet et sa famille, ou un pack.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trying {
    Item(usize, u8),
    Pack(u8),
}

/// Comment avoir un objet qui n'est pas à moi.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cost {
    Sparks(u32),
    /// Il ne se vend pas : il se gagne pendant sa saison.
    Season,
}

impl Trying {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Item(slot, item) => super::skin::item_name(slot, item),
            Self::Pack(n) => {
                let pack = usize::from(n)
                    .checked_sub(1)
                    .and_then(|n| slots::packs().get(n));
                pack.map_or("", |(name, _)| name)
            }
        }
    }
}

/// Ce que raconte un refus du registre.
fn refusal(code: &str) -> &'static str {
    match code {
        "not_enough" => tr("Il te manque des Sparks."),
        "already_owned" => tr("Tu l'as déjà."),
        "unknown_item" => tr("Cet objet n'est pas encore en vente."),
        "unknown_code" => tr("Ce code n'existe pas."),
        "code_expired" => tr("Ce code n'est plus valable."),
        "code_spent" => tr("Ce code a déjà été utilisé."),
        "tier_reached" => tr("Tu as déjà cet avantage, ou un plus grand. Le code n'est pas perdu."),
        "already_invited" => tr("Tu as déjà donné un code créateur."),
        "already_sponsored" => tr("Tu as déjà un parrain."),
        "too_late_for_sponsor" => {
            tr("Le code d'un parrain se donne dans la semaine qui suit ton arrivée.")
        }
        "price_changed" => tr("La vitrine vient de changer : regarde le nouveau prix."),
        "not_returnable" => tr("Cet achat ne se rembourse plus."),
        "returned_enough" => tr("Tu as fait tes remboursements du mois."),
        "wishes_full" => tr("Ta liste d'envies est pleine : enlève d'abord un objet."),
        "they_own_it" => tr("Cette personne l'a déjà."),
        "no_account" => tr("Cette personne n'a pas activé ses Sparks."),
        "too_soon" => tr("Tu pourras envoyer des Sparks une semaine après ton arrivée."),
        "sent_enough" => tr("Tu as atteint ta limite d'envoi pour aujourd'hui."),
        "received_enough" => {
            tr("Cette personne a déjà beaucoup reçu aujourd'hui. Réessaie demain.")
        }
        "played_enough" => tr(PLAYED),
        "pot_closed" => tr("Cette partie ne prend plus de mise."),
        "feedback_enough" => {
            tr("Tu as déjà envoyé beaucoup de feedbacks aujourd'hui. Réessaie demain.")
        }
        "too_many" => tr("Trop de demandes. Réessaie dans une minute."),
        _ => tr("Les Sparks sont injoignables. Réessaie plus tard."),
    }
}

pub(super) fn reason(gain: Gain) -> &'static str {
    match gain {
        Gain::Voice => tr("premier vocal du jour"),
        Gain::Block => tr("une demi-heure de vocal"),
        Gain::Share => tr("ton écran a été regardé"),
        Gain::Week => tr("quatre jours de vocal cette semaine"),
        Gain::First(first) => first_name(first),
        Gain::Sponsor => tr("ton filleul est resté"),
        Gain::Sponsored => tr("tu as été parrainé"),
        Gain::Creator => tr("un nouveau venu avec ton code est resté"),
        Gain::Welcome => tr("bienvenue de la part d'un créateur"),
        Gain::Code(_) => tr("code cadeau"),
        Gain::Game => tr("tu as joué avec quelqu'un"),
        Gain::Crowd => tr("du vocal à cinq ou plus"),
        Gain::Days(_) => tr("un palier de jours de vocal"),
        Gain::Quest(quest) => quest_name(quest),
    }
}

fn quest_name(quest: Quest) -> &'static str {
    match quest {
        Quest::Poke => tr("Poker quelqu'un"),
        Quest::Watch => tr("Regarder l'écran de quelqu'un"),
        Quest::Win => tr("Gagner une partie"),
        Quest::React => tr("Réagir à un message"),
        Quest::Trio => tr("Être trois en vocal"),
        Quest::Clip => tr("Enregistrer un clip"),
        Quest::Dress => tr("Changer l'apparence de ta flamme"),
        Quest::Call => tr("Passer un appel"),
        Quest::Unknown => tr("Un nouveau défi : mets Zogmate à jour"),
    }
}

/// Quelque chose qui rapporte, et qui ne se voit qu'au moment où je le fais.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deed {
    First(First),
    Quest(Quest),
}

/// Le registre n'a pas pu compter cette demande : elle est à refaire.
fn again(code: &str) -> bool {
    matches!(code, "network" | "too_many" | "unavailable")
}

/// Un gain, tel qu'il s'annonce : une quête réussie se dit comme telle.
fn told(gain: Gain) -> String {
    match gain {
        Gain::First(_) | Gain::Quest(_) | Gain::Week | Gain::Days(_) => {
            tf!("Quête réussie : {}", reason(gain))
        }
        _ => reason(gain).to_string(),
    }
}

/// Les quêtes payées depuis `before` sans que `now` en parle : la réponse s'est
/// perdue, ou un autre de mes appareils les a réussies.
fn unannounced(before: &State, now: &State) -> Vec<(Gain, u32)> {
    let firsts = FIRSTS
        .into_iter()
        .filter(|f| now.did(*f) && !before.did(*f));
    let firsts = firsts.map(|f| (Gain::First(f), f.amount()));
    let days = before.daily.as_ref().zip(now.daily.as_ref());
    let days = days.filter(|(old, new)| old.day == new.day);
    let quests = days.into_iter().flat_map(|(old, new)| {
        let new = new.quests.iter().filter(|(_, done)| *done);
        new.filter(|(q, _)| old.quests.contains(&(*q, false)))
            .map(|(q, _)| (Gain::Quest(*q), rules::QUEST))
    });
    let known = |gain: &Gain| now.gains.iter().any(|(g, _)| g == gain);
    firsts.chain(quests).filter(|(g, _)| !known(g)).collect()
}

/// Les objets offerts après `seen`, encore à moi. Sur un nouvel appareil, les plus
/// vieux sont passés sous silence.
fn unseen(presents: &[Present], seen: u32, now: u64, owned: &Unlocked) -> Vec<Present> {
    // Moins de cadeaux qu'avant : le compte a été effacé, puis rouvert.
    let last = presents.last().map_or(0, |p| p.n);
    let seen = if last < seen { 0 } else { seen };
    let recent = now.saturating_sub(7 * rules::DAY);
    let new = presents.iter().filter(|p| p.n > seen && p.at >= recent);
    new.filter(|p| has(Some(owned), p.item.0, p.item.1))
        .cloned()
        .collect()
}

/// Nom d'un objet offert, précédé de sa famille.
pub(super) fn present_name((family, n): Item) -> String {
    match family {
        voices::FAMILY => tf!("voix « {} »", voices::sold(n).map_or("", |v| v.1)),
        pokes::FAMILY => tf!("animation de poke « {} »", tr(pokes::style(n).0)),
        _ => {
            let slot = usize::from(family);
            let name = tr(super::skin::item_name(slot, n));
            format!("{} « {name} »", tr(super::look::family_name(slot)))
        }
    }
}

/// Jour en cours, compté depuis 1970 (UTC), comme le registre.
fn today() -> u64 {
    zogmate_registre::now() / rules::DAY
}

const FIRSTS: [First; 10] = [
    First::Flame,
    First::Server,
    First::Friend,
    First::Call,
    First::Backup,
    First::Host,
    First::Share,
    First::Game,
    First::Win,
    First::Clip,
];

fn first_name(first: First) -> &'static str {
    match first {
        First::Flame => tr("Personnaliser ta flamme"),
        First::Server => tr("Rejoindre un serveur"),
        First::Friend => tr("Ajouter un ami"),
        First::Call => tr("Passer un appel"),
        First::Backup => tr("Sauvegarder mon compte"),
        First::Host => tr("Réunir trois personnes sur ton serveur"),
        First::Share => tr("Montrer ton écran à quelqu'un"),
        First::Game => tr("Jouer à un jeu de Zogmate"),
        First::Win => tr("Gagner une partie"),
        First::Clip => tr("Enregistrer un clip"),
    }
}

/// L'annonce d'un gain, en bas de la fenêtre, avec la place d'une croix pour la fermer.
/// Une ligne à zéro est un objet, ou des étoiles.
/// `age` : depuis combien de secondes ils sont là. La pièce tourne une fois sur
/// elle-même pendant que le compte monte. Rend la place qu'elle prend, et celle de la croix.
pub fn ui_gains(
    ui: &mut egui::Ui,
    coin: &egui::TextureHandle,
    gains: &[(u32, String)],
    age: f32,
) -> (egui::Rect, egui::Rect) {
    let p = pal();
    let frame = egui::Frame::new()
        .fill(theme::floating())
        .corner_radius(18)
        .shadow(theme::shadow())
        .inner_margin(egui::Margin::symmetric(16, 12));
    let shown = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let (at, _) = ui.allocate_exact_size(egui::Vec2::splat(38.0), egui::Sense::hover());
            let k = if motion::calm() { 1.0 } else { age / 0.9 }.min(1.0);
            let turn = (motion::glide(k) * std::f32::consts::TAU).cos();
            if k < 1.0 {
                motion::sparks(ui.painter(), at.center(), k, 34.0, 11);
                ui.ctx().request_repaint();
            }
            paint_coin_turned(ui, coin, at.center(), 38.0, turn);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let total: u32 = gains.iter().map(|(n, _)| n).sum();
                let shown = (total as f32 * motion::glide(k)).round() as u32;
                let title = match total {
                    0 => tr("Ta saison avance").to_string(),
                    _ => tf!("+{} Sparks", shown),
                };
                ui.label(theme::bold(title, 17.0));
                for (n, why) in gains {
                    let line = if gains.len() > 1 && *n > 0 {
                        format!("{} (+{n})", super::capitalize(why))
                    } else {
                        super::capitalize(why)
                    };
                    ui.label(RichText::new(line).color(p.text).size(14.0));
                }
            });
            ui.add_space(6.0);
            let size = egui::Vec2::splat(12.0);
            ui.allocate_exact_size(size, egui::Sense::hover()).0
        })
        .inner
    });
    (shown.response.rect, shown.inner)
}

/// Une pièce et un nombre, posés à cet endroit.
pub fn paint_price(ui: &egui::Ui, coin: &egui::TextureHandle, right: egui::Pos2, price: u32) {
    let p = pal();
    let font = theme::bold_font(12.0);
    let text = ui
        .painter()
        .layout_no_wrap(price.to_string(), font, p.strong);
    let size = egui::vec2(text.size().x + 27.0, 21.0);
    let rect = egui::Rect::from_min_size(right - egui::vec2(size.x, 0.0), size);
    ui.painter().rect_filled(rect, 10.5, p.panel);
    let at = rect.left_center() + egui::vec2(10.5, 0.0);
    paint_coin(ui, coin, at, 16.0);
    let at = rect.left_center() + egui::vec2(21.0, -text.size().y / 2.0);
    ui.painter().galley(at, text, p.strong);
}

pub fn paint_coin(ui: &egui::Ui, coin: &egui::TextureHandle, center: egui::Pos2, size: f32) {
    paint_coin_turned(ui, coin, center, size, 1.0);
}

/// Une ligne qui rapporte `amount`, cochée quand c'est reçu. `hide` : la croix
/// d'un gain reçu a sa place. Rend `true` si on clique dessus.
fn paid(ui: &mut egui::Ui, label: &str, hint: &str, amount: u32, done: bool, hide: bool) -> bool {
    let p = pal();
    let mut gone = false;
    form::slim(ui, label, hint, 130.0, |ui| {
        if hide && done {
            gone = icons::button(ui, icons::CLOSE, tr("Masquer")).clicked();
        } else if hide {
            ui.allocate_exact_size(egui::Vec2::splat(28.0), egui::Sense::hover());
        }
        let size = egui::Vec2::splat(20.0);
        let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        if done {
            icons::paint(ui.painter(), icons::CHECK, at.center(), 19.0, p.green);
        }
        let ink = if done { p.dim } else { p.strong };
        ui.label(theme::bold(format!("+{amount}"), 14.5).color(ink));
    });
    gone
}

/// Ce qui se dit quand ma limite de jeu arrête une mise.
pub const PLAYED: &str = "Ta limite de jeu ne te laisse pas miser autant aujourd'hui.";

/// Ce qui se lit à la place de mon solde quand je le cache.
pub const VEILED: &str = "Ton solde est caché pendant ton partage.";

/// Le compteur de mon solde, en mouvement : il monte vers sa nouvelle valeur quand
/// je gagne des Sparks.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Count {
    /// Le solde avant les gains en train de s'afficher.
    base: u32,
    /// D'où part le nombre affiché, et où il va.
    from: u32,
    to: u32,
    at: f64,
}

impl Count {
    /// Le nombre monte pendant ce temps, comme dans la bulle qui annonce le gain.
    const CLIMB: f32 = 0.9;
    /// « +25 » s'envole et s'efface.
    const WHOLE: f32 = 1.8;

    fn still(balance: u32) -> Self {
        Self {
            base: balance,
            from: balance,
            to: balance,
            at: f64::NEG_INFINITY,
        }
    }

    fn age(&self, now: f64) -> f32 {
        (now - self.at) as f32
    }

    /// Le solde vaut maintenant `balance`. Une dépense s'affiche aussitôt. Un gain
    /// qui arrive pendant le précédent s'y ajoute, sans que le nombre recule.
    fn see(self, balance: u32, now: f64) -> Self {
        if balance < self.to {
            return Self::still(balance);
        }
        let moving = self.age(now) < Self::WHOLE;
        if balance == self.to {
            return if moving { self } else { Self::still(balance) };
        }
        Self {
            base: if moving { self.base } else { self.to },
            from: self.shown(now),
            to: balance,
            at: now,
        }
    }

    fn shown(&self, now: f64) -> u32 {
        let k = motion::glide(self.age(now) / Self::CLIMB);
        self.from + (f64::from(self.to - self.from) * f64::from(k)).round() as u32
    }

    /// Ce que je viens de gagner, et depuis combien de secondes.
    fn gain(&self, now: f64) -> Option<(u32, f32)> {
        let age = self.age(now);
        (self.to > self.base && age < Self::WHOLE).then(|| (self.to - self.base, age))
    }
}

/// Mon solde, à côté de ma flamme : la pièce et le nombre. Un clic ouvre la page
/// Sparks.
pub struct Purse {
    coin: egui::TextureHandle,
    balance: u32,
    /// Le nombre affiché : il rattrape le solde.
    shown: u32,
    /// Ce que je viens de gagner, et depuis combien de secondes.
    gain: Option<(u32, f32)>,
    /// Je partage mon écran, et je cache mon solde : des points à la place.
    veiled: bool,
}

impl Purse {
    const HEIGHT: f32 = 20.0;

    fn text(&self, ui: &egui::Ui, count: u32) -> std::sync::Arc<egui::Galley> {
        let text = match count {
            _ if self.veiled => "•••".to_string(),
            // Au-delà, le nom n'aurait plus de place. L'infobulle dit tout.
            100_000.. => format!("{}k", count / 1_000),
            n => n.to_string(),
        };
        let font = theme::bold_font(13.5);
        ui.painter().layout_no_wrap(text, font, pal().strong)
    }

    pub fn width(&self, ui: &egui::Ui) -> f32 {
        // La place du nombre d'arrivée : rien ne bouge autour pendant qu'il monte.
        let wide = |count| self.text(ui, count).size().x;
        wide(self.balance).max(wide(self.shown)) + 30.0
    }

    /// Ce que je viens de gagner s'envole au-dessus de la pièce. Dessiné par-dessus
    /// le reste : la barre où est mon solde est trop basse.
    fn paint_gain(&self, ui: &egui::Ui, at: egui::Rect, coin: egui::Pos2) {
        let Some((gain, age)) = self.gain else { return };
        let layer = egui::LayerId::new(egui::Order::Middle, ui.id().with("gain"));
        let painter = ui.ctx().layer_painter(layer);
        let burst = age / Count::CLIMB;
        if burst < 1.0 {
            motion::sparks(&painter, coin, burst, 24.0, 11);
        }
        let k = age / Count::WHOLE;
        let fade = (age / 0.15).min((1.0 - k) / 0.35).clamp(0.0, 1.0);
        let text = format!("+{gain}");
        let text = painter.layout_no_wrap(text, theme::bold_font(13.5), pal().strong);
        let size = text.size() + egui::vec2(14.0, 4.0);
        let center = at.center_top() - egui::vec2(0.0, 4.0 + 16.0 * motion::glide(k));
        let place = egui::Rect::from_center_size(center, size);
        let fill = theme::floating().gamma_multiply(fade);
        painter.rect_filled(place, size.y / 2.0, fill);
        let ink = pal().strong.gamma_multiply(fade);
        painter.galley_with_override_text_color(place.center() - text.size() / 2.0, text, ink);
    }

    /// Rend `true` quand on clique dessus.
    pub fn ui(&self, ui: &mut egui::Ui) -> bool {
        let p = pal();
        let text = self.text(ui, self.shown);
        let size = egui::vec2(self.width(ui), Self::HEIGHT);
        let (at, r) = ui.allocate_exact_size(size, egui::Sense::click());
        let tip = if self.veiled {
            tr(VEILED).to_string()
        } else {
            tf!(
                "{} Sparks. Clique pour voir comment en gagner",
                self.balance
            )
        };
        let r = r
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tip);
        let fill = p
            .raised
            .gamma_multiply(if r.hovered() { 1.0 } else { 0.55 });
        ui.painter().rect_filled(at, Self::HEIGHT / 2.0, fill);
        let coin = at.left_center() + egui::vec2(11.0, 0.0);
        // La pièce gonfle et fait un tour sur elle-même pendant que le nombre monte.
        let climb = self.gain.map(|(_, age)| age / Count::CLIMB);
        let climb = climb.filter(|k| *k < 1.0);
        let turn = climb.map_or(1.0, |k| (motion::glide(k) * std::f32::consts::TAU).cos());
        let wide = 16.0 * motion::pop(climb, 0.3);
        paint_coin_turned(ui, &self.coin, coin, wide, turn);
        let left = egui::pos2(at.left() + 22.0, at.center().y - text.size().y / 2.0);
        ui.painter().galley(left, text, p.strong);
        self.paint_gain(ui, at, coin);
        r.clicked()
    }
}

/// `turn` : 1 de face, 0 par la tranche.
fn paint_coin_turned(
    ui: &egui::Ui,
    coin: &egui::TextureHandle,
    center: egui::Pos2,
    size: f32,
    turn: f32,
) {
    let size = egui::vec2(size * turn.abs().max(0.08), size);
    let rect = egui::Rect::from_center_size(center, size);
    let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    (ui.painter()).image(coin.id(), rect, whole, egui::Color32::WHITE);
}

pub(super) fn picture(ctx: &egui::Context, name: &str, bytes: &[u8]) -> egui::TextureHandle {
    let img = image::load_from_memory(bytes)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| image::RgbaImage::new(1, 1));
    let size = [img.width() as usize, img.height() as usize];
    let img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    ctx.load_texture(name, img, options)
}

impl ServerView {
    /// Retient une tenue telle qu'elle a été envoyée.
    pub fn wear(&mut self, identity: String, skin: Vec<u8>) {
        if skin.is_empty() {
            self.sent_skins.remove(&identity);
        } else {
            self.sent_skins.insert(identity.clone(), skin);
        }
        self.redress(&identity);
    }

    /// Retient une preuve, si elle vient bien du registre.
    pub fn prove(&mut self, proof: Proof) {
        let Proof {
            identity,
            body,
            signature,
        } = proof;
        let receipt = Receipt { body, signature };
        match registry().and_then(|key| receipt.check(key, &identity)) {
            Some(owned) => {
                let known = (receipt.body, owned);
                self.proofs.insert(identity.clone(), known);
            }
            None => {
                self.proofs.remove(&identity);
            }
        }
        self.redress(&identity);
    }

    /// L'animation d'un poke de `from` : celle qu'il a choisie, s'il l'a débloquée.
    pub fn poke_style(&self, from: ClientId, style: u8) -> u8 {
        let owned = (self.clients.get(&from))
            .and_then(|c| self.proofs.get(&c.identity))
            .map(|(_, o)| o);
        let free = pokes::style(style).1 == 0 || !live();
        if free || has(owned, pokes::FAMILY, style) {
            style
        } else {
            0
        }
    }

    /// Ce qu'on montre d'une tenue : les objets gratuits et ceux qui sont prouvés.
    fn redress(&mut self, identity: &str) {
        let Some(sent) = self.sent_skins.get(identity) else {
            self.skins.remove(identity);
            return;
        };
        // Un serveur d'avant les Sparks ne transmet pas les preuves.
        let shown = if live() && self.protocol >= 27 {
            let owned = self.proofs.get(identity).map(|(_, o)| o);
            earned(sent, |slot, item| has(owned, slot, item))
        } else {
            sent.clone()
        };
        self.skins.insert(identity.to_string(), shown);
    }
}

impl App {
    /// Puis-je porter cet objet ? Tant que les Sparks sont éteints, seulement les
    /// objets communs : personne n'en perdra quand ils s'allumeront.
    pub(super) fn owns(&self, slot: usize, item: u8) -> bool {
        slots::level(slot, item).is_none_or(|l| l == 0)
            || has(self.sparks.owned.as_ref(), slot as u8, item)
    }

    /// Prix d'un pack : celui des objets qui me manquent, avec la remise. Rien s'ils
    /// sont tous à moi.
    pub(super) fn pack_price(&self, pack: u8) -> Option<u32> {
        let (_, skin) = slots::packs().get(usize::from(pack).checked_sub(1)?)?;
        let missing = slots::pack_items(skin).filter(|(slot, n)| !self.owns(*slot, *n));
        let missing: u32 = missing
            .filter_map(|(slot, n)| slots::level(slot, n).and_then(rules::price))
            .sum();
        (missing > 0).then(|| rules::pack_price(missing))
    }

    /// Ce que coûte ce que j'essaie, s'il n'est pas déjà à moi.
    pub(super) fn trying_price(&self, trying: Trying) -> Option<Cost> {
        match trying {
            Trying::Pack(n) => self.pack_price(n).map(Cost::Sparks),
            Trying::Item(slot, n) if self.owns(slot, n) => None,
            Trying::Item(slot, n) if slots::seasonal(slot, n) => Some(Cost::Season),
            Trying::Item(slot, n) => {
                let price = || slots::level(slot, n).and_then(rules::price);
                let price = self.deal((slot as u8, n)).or_else(price);
                price.map(Cost::Sparks)
            }
        }
    }

    /// Les objets de la vitrine du jour et leur prix. Rien : le registre ne la connaît
    /// pas, ou je refuse les Sparks.
    pub(super) fn sparks_shop(&self) -> Option<&[(Item, u32)]> {
        let state = self.sparks.state.as_ref();
        let state = state.filter(|_| !self.settings.sparks_off)?;
        Some(&state.shop.as_ref()?.items)
    }

    fn sparks_shop_day(&self) -> Option<u64> {
        Some(self.sparks.state.as_ref()?.shop.as_ref()?.day)
    }

    /// Le prix d'un objet dans la vitrine du jour, s'il y est.
    pub(super) fn deal(&self, item: Item) -> Option<u32> {
        let shop = self.sparks_shop()?;
        shop.iter().find(|(i, _)| *i == item).map(|(_, p)| *p)
    }

    /// La liste d'envies de quelqu'un : ce que cette version sait montrer.
    pub(super) fn wishes(&self, identity: &str) -> Vec<(usize, u8)> {
        let owned = if identity == self.my_identity {
            self.sparks.owned.as_ref()
        } else {
            let view = self.view.as_ref();
            view.and_then(|v| v.proofs.get(identity)).map(|(_, o)| o)
        };
        let wishes = owned.into_iter().flat_map(|o| &o.wishes);
        wishes
            .map(|(family, n)| (usize::from(*family), *n))
            .filter(|(slot, n)| slots::level(*slot, *n).is_some())
            .collect()
    }

    /// Une envie est dans la vitrine d'aujourd'hui : le dire une fois.
    fn new_deals(&mut self) {
        let Some(shop) = self.sparks.state.as_ref().and_then(|s| s.shop.as_ref()) else {
            return;
        };
        if shop.day <= self.settings.sparks_shop_seen {
            return;
        }
        let day = shop.day;
        let mine = self.wishes(&self.my_identity);
        let found = mine.into_iter().find_map(|(slot, n)| {
            let price = self.deal((slot as u8, n))?;
            Some((slot, n, price))
        });
        let Some((slot, n, price)) = found else {
            return;
        };
        self.settings.sparks_shop_seen = day;
        self.settings.save();
        let name = tr(super::skin::item_name(slot, n));
        let text = tf!(
            "« {} », de ta liste d'envies, est dans la vitrine aujourd'hui : {} Sparks.",
            name,
            price
        );
        self.alert(Alert::new(Sound::Gift, 1u64, text).to(Go::Item(slot as u8)));
    }

    /// Sous l'atelier : mettre le dernier objet cliqué dans ma liste d'envies, ou l'en
    /// sortir. Toujours là, comme « Offrir ».
    pub(super) fn ui_wish(&mut self, ui: &mut egui::Ui) {
        if self.sparks_shop().is_none() {
            return;
        }
        let what = match self.profile.pointed {
            Some(Trying::Item(slot, n)) => Some((slot, n)),
            _ => None,
        };
        let on = what.is_some_and(|w| self.wishes(&self.my_identity).contains(&w));
        let sold = |(slot, n): &(usize, u8)| {
            matches!(
                self.trying_price(Trying::Item(*slot, *n)),
                Some(Cost::Sparks(_))
            )
        };
        let what = what.filter(|w| on || sold(w));
        let label = if on {
            tr("Retirer de ma liste d'envies")
        } else {
            tr("Ajouter à ma liste d'envies")
        };
        ui.add_space(6.0);
        let button = Btn::plain(label).icon(icons::STAR).small().wide();
        let r = button.enabled(what.is_some() && !self.sparks.busy).ui(ui);
        let Some((slot, n)) = what else {
            r.on_hover_text(tr(
                "Clique d'abord sur un objet que tu n'as pas et qui coûte des Sparks.",
            ));
            return;
        };
        let hint = tr(
            "Les personnes de ton serveur la voient sur ton profil et peuvent t'offrir un objet.",
        );
        if r.on_hover_text(hint).clicked() {
            self.click_sparks(Action::Wish {
                item: (slot as u8, n),
                on: !on,
            });
        }
    }

    /// Mon solde. Rien si je refuse les Sparks, ou s'il n'est pas encore connu.
    pub(super) fn sparks_balance(&self) -> Option<u32> {
        let state = self.sparks.state.as_ref();
        let on = !self.settings.sparks_off;
        state.filter(|_| on).map(|s| s.balance)
    }

    /// Ma limite de jeu m'empêche de miser autant aujourd'hui.
    pub(super) fn played_enough(&self, amount: u32) -> bool {
        self.play_left().is_some_and(|left| left < amount)
    }

    /// Ce que ma limite de jeu laisse encore miser. Rien : pas de limite.
    pub(super) fn play_left(&self) -> Option<u32> {
        self.sparks.state.as_ref()?.play.as_ref()?.left
    }

    /// Mon solde, à montrer. Rien tant qu'il n'est pas connu. S'il a monté depuis la
    /// dernière image où il se voyait, le gain s'anime.
    pub(super) fn purse(&mut self) -> Option<Purse> {
        let balance = self.sparks_balance()?;
        let coin = self.coin();
        let veiled = self.sparks_veiled();
        // Un autre compte a son propre compteur : passer de l'un à l'autre n'est pas
        // un gain.
        let id = egui::Id::new(("solde", &self.my_identity));
        let now = self.ctx.input(|i| i.time);
        let before = self.ctx.data(|d| d.get_temp::<Count>(id));
        // Caché, il ne dit pas non plus ce que je gagne.
        let count = before
            .filter(|_| !veiled && !motion::calm())
            .map_or(Count::still(balance), |c| c.see(balance, now));
        self.ctx.data_mut(|d| d.insert_temp(id, count));
        let gain = count.gain(now);
        if gain.is_some() {
            pace::animate(&self.ctx, pace::LIVELY);
        }
        Some(Purse {
            coin,
            balance,
            shown: count.shown(now),
            gain,
            veiled,
        })
    }

    /// Je partage mon écran, et j'ai choisi de ne pas y montrer mon solde. Une webcam
    /// seule ne montre pas Zogmate.
    pub(super) fn sparks_veiled(&self) -> bool {
        let shared = [&self.stage.sharing, &self.stage.next_sharing];
        let mut shared = shared.into_iter().flatten();
        self.settings.share_hides_sparks
            && shared.any(|s| !matches!(s.source, zogmate_client::screen::Source::Camera(_)))
    }

    /// Le registre n'a pas encore dit ce qu'il sait de mon compte. Injoignable, on
    /// ne l'attend pas longtemps.
    pub(super) fn sparks_awaited(&self) -> bool {
        let patience = Duration::from_secs(30);
        let asked = self.sparks.opened;
        live()
            && !self.settings.sparks_off
            && self.sparks.state.is_none()
            && asked.is_none_or(|at| at.elapsed() < patience)
    }

    /// Une demande faite d'un clic attend sa réponse.
    pub(super) fn sparks_busy(&self) -> bool {
        self.sparks.busy
    }

    /// Mon compte a-t-il le palier Admin ?
    pub(super) fn sparks_admin(&self) -> bool {
        let state = self.sparks.state.as_ref();
        state.is_some_and(|s| s.tier == Some(Tier::Admin))
    }

    /// Demande quelque chose au registre.
    pub(super) fn ask_sparks(&mut self, action: Action) {
        let ctx = &self.ctx;
        let line = self.sparks.line.get_or_insert_with(|| worker(ctx.clone()));
        let _ = line.0.send(action);
    }

    /// Une demande faite d'un clic.
    pub(super) fn click_sparks(&mut self, action: Action) {
        self.sparks.busy = true;
        self.sparks.message = None;
        self.sparks.feedback.said = None;
        self.sparks.send.spoke = matches!(action, Action::Send { .. });
        self.ask_sparks(action);
    }

    pub(super) fn sparks_tick(&mut self, ctx: &egui::Context) {
        let Some(key) = registry() else { return };
        if !std::mem::replace(&mut self.sparks.read, true) {
            let receipt = self.settings.sparks_receipt.as_ref();
            self.sparks.owned = receipt.and_then(|r| r.check(key, &self.my_identity));
        }
        while let Some((action, reply)) =
            (self.sparks.line.as_ref()).and_then(|(_, rx)| rx.try_recv().ok())
        {
            self.sparks_answer(key, action, reply);
        }
        // Une tenue choisie avant les Sparks perd ce qui n'est pas à moi, une
        // fois qu'on en est sûr.
        if self.sparks.fresh || self.settings.sparks_off {
            let mine = earned(&self.settings.skin, |s, i| self.owns(s.into(), i));
            if mine != self.settings.skin {
                self.settings.skin = mine;
                self.settings.save();
                self.send_look();
            }
        }
        // Pendant l'accueil, on peut encore récupérer un compte existant.
        if self.welcome.is_some() || self.settings.sparks_off {
            return;
        }
        let due = |t: Option<Instant>, every| t.is_none_or(|t: Instant| t.elapsed() >= every);
        // Le registre était injoignable au lancement : on réessaie de temps en temps.
        if self.sparks.state.is_none() && due(self.sparks.opened, Duration::from_secs(300)) {
            self.sparks.opened = Some(Instant::now());
            self.ask_sparks(Action::Open);
        }
        self.follow_sparks();
        self.sponsor_tick();
        if let Some(state) = &self.sparks.state {
            let missing = FIRSTS.into_iter().filter(|f| !state.did(*f));
            let new: Vec<First> = missing
                .filter(|f| !self.sparks.asked.contains(f) && self.has_done(*f))
                .collect();
            for first in new {
                self.sparks_did(Deed::First(first));
                self.sparks.asked.insert(first);
                self.ask_sparks(Action::First(first));
            }
        }
        self.quests_tick();
        self.wins_tick();
        self.returns_tick();
        self.wager_tick();
        if due(self.sparks.beat, BEAT)
            && let Some(beat) = self.voice_beat()
        {
            self.sparks.beat = Some(Instant::now());
            self.ask_sparks(beat);
            ctx.request_repaint_after(BEAT);
        }
    }

    /// Donne le code de parrainage tapé au premier lancement.
    fn sponsor_tick(&mut self) {
        let Some(state) = &self.sparks.state else {
            return;
        };
        if self.settings.sponsor_code.is_empty() || self.sparks.busy {
            return;
        }
        let code = self.settings.sponsor_code.trim().to_string();
        let done = state.sponsored && (state.invited.is_some() || !state.invites);
        if done || code.is_empty() {
            self.settings.sponsor_code.clear();
            self.settings.save();
            return;
        }
        self.click_sparks(self.invite(code));
    }

    /// Le code d'un ami ou d'un créateur : le registre sait lequel c'est.
    fn invite(&self, code: String) -> Action {
        // Un registre d'avant les codes créateur ne lirait pas `Invite`.
        if !self.sparks.state.as_ref().is_some_and(|s| s.invites) {
            return Action::Sponsor(code);
        }
        let from = match crate::update::kind() {
            crate::update::Kind::Store => Origin::Store,
            crate::update::Kind::Installed => Origin::Direct,
            crate::update::Kind::Manual => Origin::Other,
        };
        Action::Invite { code, from }
    }

    /// La réponse au code du premier lancement. Je ne suis pas sur la page Sparks :
    /// elle se dit dans une bulle.
    /// `creator` : le code était celui de ce créateur.
    fn sponsor_answer(&mut self, refused: Option<&str>, creator: Option<&str>) {
        if self.settings.sponsor_code.is_empty() {
            return;
        }
        match refused {
            None if creator.is_some() => {
                let text = tf!(
                    "Code {} enregistré ! Un objet est à toi, et {} Sparks arrivent après {} jours de vocal.",
                    creator.unwrap_or_default(),
                    rules::WELCOMED,
                    rules::CREATOR_DAYS
                );
                self.toast_to(text, false, Go::Sparks);
            }
            None => {
                let text = tf!(
                    "Parrainage enregistré ! Après {} jours de vocal avec ton parrain, tu gagnes {} Sparks.",
                    rules::SPONSOR_DAYS,
                    rules::SPONSORED
                );
                self.toast_to(text, false, Go::Sparks);
            }
            Some(
                code @ ("unknown_code"
                | "already_sponsored"
                | "already_invited"
                | "code_expired"
                | "too_late_for_sponsor"),
            ) => {
                if code == "unknown_code" {
                    // À corriger sur la page Sparks, sans tout retaper.
                    self.sparks.sponsor = self.settings.sponsor_code.clone();
                    let text =
                        tr("Ton code d'invitation n'existe pas. Clique ici pour le corriger.");
                    self.toast_to(text, true, Go::Sparks);
                } else {
                    self.toast_to(refusal(code), true, Go::Sparks);
                }
            }
            // Le registre n'a pas pu répondre : à refaire à sa prochaine ouverture.
            Some(_) => {
                self.sparks.state = None;
                return;
            }
        }
        self.settings.sponsor_code.clear();
        self.settings.save();
    }

    /// Reste à l'écoute du registre, et redemande mon état dès qu'il a changé :
    /// des Sparks reçus, un objet offert, un pot gagné...
    fn follow_sparks(&mut self) {
        if self.sparks.state.is_none() {
            return;
        }
        let ctx = &self.ctx;
        let follow = self.sparks.follow.get_or_insert_with(|| {
            let ctx = ctx.clone();
            Follow::start(&url(), net::config_dir(), move || ctx.request_repaint())
        });
        if follow.changed() {
            self.sparks.opened = Some(Instant::now());
            self.ask_sparks(Action::Open);
            self.wager_news();
        }
    }

    /// Annonce les défis du jour que je viens de réussir.
    fn quests_tick(&mut self) {
        let Some(daily) = self.sparks.state.as_ref().and_then(|s| s.daily.as_ref()) else {
            return;
        };
        let day = today();
        if daily.day != day {
            // Minuit est passé : les défis ont changé.
            self.refresh_sparks();
            return;
        }
        let left = daily.quests.iter().filter(|(_, done)| !done);
        let new: Vec<Quest> = left
            .map(|(q, _)| *q)
            .filter(|q| !self.sparks.quests.contains(&(*q, day)) && self.quest_done(*q, day))
            .collect();
        for quest in new {
            // Une victoire ne dure pas : sans réponse, il faudra s'en souvenir.
            self.sparks_did(Deed::Quest(quest));
            self.sparks.quests.insert((quest, day));
            self.ask_sparks(Action::Quest(quest));
        }
    }

    /// Annonce une partie gagnée, pour les badges. Sans réponse, elle se redit.
    fn wins_tick(&mut self) {
        if let Some((game, table)) = self.won_game()
            && !self.sparks.wins.iter().any(|w| w.1 == table)
        {
            self.sparks.wins.push((game, table, false));
        }
        if !self.sparks.state.as_ref().is_some_and(|s| s.badges) {
            return;
        }
        let mut new = vec![];
        for (game, table, told) in &mut self.sparks.wins {
            if !std::mem::replace(told, true) {
                new.push((*game, table.clone()));
            }
        }
        for (game, table) in new {
            self.ask_sparks(Action::Won { game, table });
        }
    }

    /// La partie que je viens de gagner.
    fn won_game(&self) -> Option<(Game, String)> {
        if self.trial.is_some() || !self.game_won() {
            return None;
        }
        let table = self.play.table.as_deref()?;
        let game = match table.setup.kind() {
            Kind::Draw => Game::Draw,
            Kind::Poker => Game::Poker,
            Kind::Refuge => Game::Refuge,
            Kind::Wolves => Game::Wolves,
        };
        Some((game, table.id.clone()))
    }

    fn quest_done(&self, quest: Quest, day: u64) -> bool {
        if self
            .settings
            .sparks_deeds
            .contains(&(Deed::Quest(quest), day))
        {
            return true;
        }
        let Some(v) = self.view.as_ref().filter(|_| self.trial.is_none()) else {
            return false;
        };
        match quest {
            Quest::Watch => !v.watching.is_empty(),
            Quest::Win => self.game_won(),
            Quest::Trio => self.company() >= 3 && !self.in_call(),
            Quest::Call => self.in_call() && v.clients.len() >= 2,
            _ => false,
        }
    }

    /// Combien nous sommes dans mon salon, moi compris. Zéro : je suis seul, ou en
    /// AFK.
    fn company(&self) -> usize {
        let Some(v) = self.view.as_ref().filter(|_| self.trial.is_none()) else {
            return 0;
        };
        let Some(mine) = v.my().map(|c| c.channel) else {
            return 0;
        };
        // Une personne dont la connexion vient de tomber peut y être deux fois.
        let here = v.humans_in(mine);
        let here = here.map(|c| &c.identity).collect::<HashSet<_>>().len();
        if v.afk.1 == Some(mine) || here < 2 {
            0
        } else {
            here
        }
    }

    fn sparks_answer(&mut self, key: &[u8], action: Action, reply: Result<Answer, String>) {
        let clicked = matches!(
            action,
            Action::Buy(_)
                | Action::Deal { .. }
                | Action::Wish { .. }
                | Action::Pack(_)
                | Action::Return(_)
                | Action::Redeem(_)
                | Action::Sponsor(_)
                | Action::Invite { .. }
                | Action::Send { .. }
                | Action::Gift { .. }
                | Action::GiftPack { .. }
                | Action::SendLimit(_)
                | Action::PlayLimit(_)
                | Action::Stake { .. }
                | Action::StakeShared { .. }
                | Action::Wager { .. }
                | Action::Bring { .. }
                | Action::Feedback { .. }
                | Action::Erase
        );
        // Une simple mise à jour du solde ne touche ni au message affiché, ni à
        // une demande en cours.
        let opening = action == Action::Open && self.sparks.state.is_none();
        if clicked || opening {
            self.sparks.busy = false;
        }
        if matches!(&action, Action::Show(list) if self.sparks.showing.as_ref() == Some(list)) {
            self.sparks.showing = None;
        }
        let mut answer = match reply {
            Ok(answer) => answer,
            Err(code) if action == Action::Erase && code == "not_opened" => {
                self.sparks_erased();
                return;
            }
            Err(code) => {
                if code == "not_opened" && !clicked {
                    self.sparks.state = None;
                }
                if matches!(action, Action::Sponsor(_) | Action::Invite { .. }) {
                    self.sponsor_answer(Some(&code), None);
                }
                if action == Action::History {
                    self.sparks.history.fail();
                } else if let Action::First(first) = action {
                    // À refaire quand le registre répondra.
                    if again(&code) {
                        self.sparks.state = None;
                        self.sparks.asked.remove(&first);
                    }
                } else if matches!(action, Action::Feedback { .. }) {
                    self.sparks.feedback.said = Some((refusal(&code).into(), true));
                } else if let (Action::Quest(quest), true) = (&action, again(&code)) {
                    self.sparks.state = None;
                    self.sparks.quests.retain(|(q, _)| q != quest);
                } else if let (Action::Won { table, .. }, true) = (&action, again(&code)) {
                    self.sparks.state = None;
                    let lost = self.sparks.wins.iter_mut().filter(|w| w.1 == *table);
                    lost.for_each(|w| w.2 = false);
                } else if matches!(action, Action::Show(_)) {
                    self.toast_to(refusal(&code), true, Go::Sparks);
                } else if let Action::Worn(items) = &action {
                    // À redire quand le registre répondra.
                    self.sparks.returns.told(items, false);
                    self.sparks.state = None;
                } else if code == "network"
                    && matches!(
                        action,
                        Action::Send { .. }
                            | Action::Return(_)
                            | Action::Gift { .. }
                            | Action::GiftPack { .. }
                            | Action::Deal { to: Some(_), .. }
                    )
                {
                    // Le don, ou l'achat rendu, est peut-être parti : le solde le dira.
                    let text = tr("Pas de réponse. Vérifie ton solde avant de recommencer.");
                    self.sparks.message = Some((text.into(), true));
                    self.ask_sparks(Action::Open);
                } else if clicked || opening {
                    self.sparks.message = Some((refusal(&code).into(), true));
                    if let Action::Stake { table, .. }
                    | Action::StakeShared { table, .. }
                    | Action::Wager { table, .. } = &action
                        && self.enters_with(table)
                    {
                        // Assis à la table, je ne vois pas ce message.
                        self.toast_to(refusal(&code), true, Go::Sparks);
                    }
                    if code == "price_changed" {
                        self.ask_sparks(Action::Open);
                    }
                } else if matches!(action, Action::Rebuy { .. }) {
                    self.toast_to(refusal(&code), true, Go::Sparks);
                }
                return;
            }
        };
        let Some(owned) = answer.receipt.check(key, &self.my_identity) else {
            self.sparks.message = Some((refusal("network").into(), true));
            if action == Action::History {
                self.sparks.history.fail();
            }
            return;
        };
        let gains = answer.state.gains.iter();
        let last = self.sparks.last.take();
        let lost = last.as_ref().map(|s| unannounced(s, &answer.state));
        let gains = gains.copied().chain(lost.into_iter().flatten());
        let mut gains: Vec<_> = gains.map(|(g, n)| (n, told(g))).collect();
        gains.extend(self.new_gifts(&answer.state.received));
        gains.extend(self.new_rewards(answer.state.feedbacks.as_deref().unwrap_or_default()));
        if let Some(season) = &answer.state.season {
            let before = last.as_ref().and_then(|s| s.season.as_ref());
            gains.extend(super::season::new_weeklies(before, season));
            let fresh = self.settings.sparks_receipt.is_none();
            gains.extend(self.new_tiers(season, fresh));
        }
        self.toast_sparks(gains);
        self.wager_answer(&action, answer.state.stake.as_ref(), answer.ticket.as_ref());
        // Première fois : dire ce qui commence, et où le lire en détail.
        if action == Action::Open && self.settings.sparks_receipt.is_none() {
            let hello = tr(
                "Tu gagnes des Sparks en parlant avec tes amis. Ce que Zogmate envoie pour les compter est écrit dans Réglages, Sparks.",
            );
            self.toast_to(hello, false, Go::Sparks);
        }
        if clicked || opening {
            self.sparks.message = None;
        }
        if action == Action::Erase {
            // Ce reçu vide remplace l'ancien sur les serveurs.
            self.sparks.owned = Some(owned);
            self.settings.sparks_receipt = Some(answer.receipt);
            self.sparks_erased();
            self.send_proof();
            return;
        }
        self.settings.sparks_erased = false;
        match &action {
            Action::Redeem(_) => {
                self.sparks.gift.clear();
                if owned.all {
                    let all = tr("Tous les objets sont à toi, ceux à venir aussi.");
                    self.sparks.message = Some((all.into(), false));
                }
            }
            Action::Sponsor(_) | Action::Invite { .. } => {
                self.sparks.sponsor.clear();
                let before = self.sparks.state.as_ref();
                let known = before.is_some_and(|s| s.invited.is_some());
                let creator = answer.state.invited.as_ref().filter(|_| !known);
                self.sponsor_answer(None, creator.map(|c| c.name.as_str()));
            }
            Action::Feedback { .. } => self.sparks.feedback.sent(),
            Action::Send { to, amount } => {
                let text = tf!("{} Sparks envoyés à {}.", amount, self.name_of(to));
                self.sparks.message = Some((text, false));
                self.sparks.send.amount.clear();
            }
            Action::Gift { to, .. }
            | Action::GiftPack { to, .. }
            | Action::Deal { to: Some(to), .. } => {
                let text = tf!("Ton cadeau est chez {}.", self.name_of(to));
                self.sparks.message = Some((text, false));
                self.sparks.giving = None;
            }
            Action::Worn(items) => self.sparks.returns.told(items, true),
            Action::Return(item) => self.returned(*item),
            Action::SendLimit(_) => self.sparks.send.limit = None,
            Action::PlayLimit(_) => self.sparks.send.play = None,
            Action::Buy((voices::FAMILY, n)) => {
                self.sparks.bought_voice = voices::sold(*n).map(|v| v.0);
            }
            _ => {}
        }
        let presents = self.new_presents(&answer.state.presents, &owned);
        self.new_medal(owned.since);
        self.new_alpha(owned.alpha);
        self.new_badges(&owned.badges);
        self.sparks.owned = Some(owned);
        let moves = std::mem::take(&mut answer.state.moves);
        let before = self.sparks.state.as_ref().map(|s| s.balance);
        let moved = before != Some(answer.state.balance);
        self.sparks.last = Some(answer.state.clone());
        self.sparks.state = Some(answer.state);
        self.settle_deeds();
        if action == Action::History {
            self.sparks.history.fill(moves);
        } else if moved {
            self.history_moved();
        }
        self.sparks.fresh = true;
        if let (Action::Wish { .. }, Some(shop)) = (&action, self.sparks_shop_day()) {
            // Je viens de le choisir : je sais ce qu'il y a dans la vitrine.
            self.settings.sparks_shop_seen = shop;
            self.settings.save();
        }
        self.new_deals();
        if self.settings.sparks_receipt.as_ref() != Some(&answer.receipt) {
            self.settings.sparks_receipt = Some(answer.receipt);
            self.settings.save();
            self.send_proof();
        }
        self.announce_presents(&presents);
        // Acheté ou offert, un objet ne se porte pas tout seul : « Valider » le fait.
        let bought = match action {
            Action::Buy((family, _)) => usize::from(family) < slots::SLOTS.len(),
            Action::Deal { to: None, .. } => true,
            Action::Pack(_) => true,
            _ => false,
        };
        if bought && self.profile.fitting.is_some() && self.to_unlock().is_none() {
            self.sparks.message = Some((self.bought_text(), false));
        }
    }

    /// Le registre fait foi : ce qu'il a payé n'est plus à demander, et un compte
    /// qu'il sait sauvegardé l'est, même si mes réglages l'ont oublié.
    fn settle_deeds(&mut self) {
        let Some(state) = &self.sparks.state else {
            return;
        };
        let s = &mut self.settings;
        let (before, day) = (s.sparks_deeds.len(), today());
        s.sparks_deeds.retain(|(deed, at)| match deed {
            Deed::First(first) => !state.did(*first),
            Deed::Quest(_) => *at == day,
        });
        let found = !s.backed_up && state.did(First::Backup);
        s.backed_up |= found;
        if found || s.sparks_deeds.len() != before {
            s.save();
        }
    }

    /// Mon compte n'existe plus : ne pas en rouvrir un sans moi.
    fn sparks_erased(&mut self) {
        self.refuse_sparks(true);
        self.settings.sparks_erased = true;
        self.settings.sparks_gift_seen = 0;
        self.settings.sparks_present_seen = 0;
        self.settings.sparks_feedback_seen = 0;
        self.settings.sparks_season_seen = (0, 0);
        self.settings.sparks_medal_seen = 0;
        self.settings.sparks_alpha_seen = false;
        self.settings.sparks_badges_seen.clear();
        self.settings.sparks_shop_seen = 0;
        self.settings.sparks_deeds.clear();
        self.settings.save();
        self.toast(tr("Ton compte Sparks est effacé."), false);
    }

    pub(super) fn refuse_sparks(&mut self, off: bool) {
        self.settings.sparks_off = off;
        self.settings.save();
        self.sparks.message = None;
        self.sparks.opened = None;
        self.sparks.state = None;
        self.sparks.last = None;
        self.sparks.follow = None;
        self.sparks.asked.clear();
        self.sparks.erasing = false;
        self.sparks.history = Default::default();
        self.sparks.returns = Default::default();
        self.sparks.send = Draft::default();
        self.sparks.giving = None;
    }

    /// Le nom de quelqu'un, d'après mes amis puis le serveur où je suis.
    pub(super) fn name_of(&self, identity: &str) -> String {
        if identity.is_empty() {
            return tr("un compte effacé").to_string();
        }
        if let Some(f) = (self.settings.friends.iter()).find(|f| f.identity == identity) {
            return f.name.clone();
        }
        let mut here = self.view.iter().flat_map(|v| v.clients.values());
        here.find(|c| c.identity == identity).map_or_else(
            || format!("#{}", zogmate_proto::tag_of(identity)),
            |c| c.nickname.clone(),
        )
    }

    /// Les dons que je n'ai pas encore vus, à annoncer. Sur un nouvel appareil,
    /// les plus vieux sont passés sous silence.
    fn new_gifts(&mut self, received: &[Received]) -> Vec<(u32, String)> {
        let last = received.last().map_or(0, |r| r.n);
        let seen = self.settings.sparks_gift_seen;
        if last == seen {
            return vec![];
        }
        // Moins de dons qu'avant : le compte a été effacé, puis rouvert.
        let seen = if last < seen { 0 } else { seen };
        self.settings.sparks_gift_seen = last;
        self.settings.save();
        let recent = zogmate_registre::now().saturating_sub(7 * rules::DAY);
        let new = received.iter().filter(|r| r.n > seen && r.at >= recent);
        new.map(|r| (r.amount, tf!("cadeau de {}", self.name_of(&r.from))))
            .collect()
    }

    /// Les objets offerts que je n'ai pas encore vus.
    fn new_presents(&mut self, presents: &[Present], owned: &Unlocked) -> Vec<Present> {
        let last = presents.last().map_or(0, |p| p.n);
        let seen = self.settings.sparks_present_seen;
        if last == seen {
            return vec![];
        }
        self.settings.sparks_present_seen = last;
        self.settings.save();
        unseen(presents, seen, zogmate_registre::now(), owned)
    }

    /// Annonce des objets offerts, dans une seule bulle. Elle mène là où ils se
    /// choisissent : je ne les porte pas d'office.
    fn announce_presents(&mut self, presents: &[Present]) {
        let Some(last) = presents.last() else {
            return;
        };
        let family = &last.item.0;
        // Un nom seulement s'ils viennent tous de la même personne.
        let same = !last.from.is_empty() && presents.iter().all(|p| p.from == last.from);
        let from = same.then(|| self.name_of(&last.from));
        let text = if presents.len() > 3 {
            let n = presents.len();
            match from {
                Some(who) => tf!("{} t'a offert {} objets. À toi de les essayer !", who, n),
                None => tf!("On t'a offert {} objets. À toi de les essayer !", n),
            }
        } else {
            let names: Vec<_> = presents.iter().map(|p| present_name(p.item)).collect();
            let names = names.join(", ");
            match from {
                Some(who) => tf!("{} t'a offert : {}.", who, names),
                None => tf!("On t'a offert : {}.", names),
            }
        };
        let mut alert = Alert::new(Sound::Gift, 0u64, text);
        // Une animation se choisit au moment de poker quelqu'un.
        if *family != pokes::FAMILY {
            alert = alert.to(Go::Item(*family));
        }
        self.controls.play(Sound::Gift);
        self.alert(alert);
    }

    /// Ouvre la page où se choisit un objet de cette famille.
    pub(super) fn open_item(&mut self, family: u8) {
        if family == voices::FAMILY {
            self.settings_open = true;
            self.settings_tab = super::prefs::NOTICES;
        } else {
            self.open_wardrobe(family.into());
        }
    }

    /// Le pot d'une partie est à moi, ou une part.
    pub(super) fn toast_won(&mut self, won: u32, shared: bool) {
        let why = if shared {
            tr("ta part du pot")
        } else {
            tr("tu remportes la partie")
        };
        self.toast_sparks(vec![(won, why.into())]);
    }

    /// Annonce des gains. Ceux qui arrivent ensemble tiennent dans une seule bulle.
    fn toast_sparks(&mut self, new: Vec<(u32, String)>) {
        if new.is_empty() {
            return;
        }
        self.note_gains(&new);
        let shown = self.toasts.iter().position(|t| !t.gains.is_empty());
        let mut toast = match shown {
            Some(at) => self.toasts.remove(at),
            None => super::Toast {
                text: String::new(),
                go: Some(Go::Sparks),
                alert: None,
                swipe: Default::default(),
                out: None,
                missed: false,
                volume: false,
                error: false,
                gains: Vec::new(),
                at: Instant::now(),
            },
        };
        for (n, why) in new {
            // Une demi-heure après l'autre : une seule ligne.
            match toast.gains.iter_mut().find(|(_, w)| *w == why) {
                Some((total, _)) => *total += n,
                None => toast.gains.push((n, why)),
            }
        }
        (toast.at, toast.out, toast.missed) = (Instant::now(), None, false);
        self.toasts.push(toast);
    }

    /// Achète un pack entier, moins cher que ses objets un par un.
    pub(super) fn buy_pack(&mut self, n: u8) {
        self.click_sparks(Action::Pack(n));
    }

    /// Donne ma preuve au serveur courant, s'il ne l'a pas déjà.
    pub(super) fn send_proof(&self) {
        let (Some(v), Some(receipt)) = (&self.view, &self.settings.sparks_receipt) else {
            return;
        };
        let known = v.proofs.get(&self.my_identity).map(|(body, _)| body);
        if live()
            && v.protocol >= 27
            && v.described
            && self.sparks.owned.is_some()
            && known != Some(&receipt.body)
        {
            self.send(ClientMsg::SetReceipt {
                body: receipt.body.clone(),
                signature: receipt.signature.clone(),
            });
        }
    }

    /// Ce que je dis au registre quand je suis en vocal avec quelqu'un.
    fn voice_beat(&self) -> Option<Action> {
        let v = self.view.as_ref().filter(|_| self.trial.is_none())?;
        let mine = v.my()?.channel;
        let people = self.company();
        if people == 0 {
            return None;
        }
        // Le registre voit que deux personnes sont ensemble, pas où.
        let day = today();
        let place = format!("{}|{mine}|{day}", v.fingerprint);
        let room = zogmate_registre::hex(&Sha256::digest(place));
        Some(Action::Beat {
            room,
            shared: self.watched(),
            game: self.gaming(),
            people: people.min(rules::CROWD_PEOPLE.into()) as u8,
        })
    }

    /// Je partage mon écran, et quelqu'un le regarde.
    fn watched(&self) -> bool {
        let v = self.view.as_ref();
        v.is_some_and(|v| v.sharing && v.viewers.get(&v.me).is_some_and(|w| !w.is_empty()))
    }

    /// Je viens de faire ceci : c'est peut-être une première fois, ou un défi.
    pub(super) fn sparks_did(&mut self, deed: Deed) {
        let day = today();
        let paid = |s: &State| matches!(deed, Deed::First(first) if s.did(first));
        let known = self
            .settings
            .sparks_deeds
            .iter()
            .any(|(d, at)| *d == deed && (*at == day || matches!(deed, Deed::First(_))));
        if known || self.settings.sparks_off || self.sparks.state.as_ref().is_some_and(paid) {
            return;
        }
        let deeds = &mut self.settings.sparks_deeds;
        // Les défis d'hier ne se demandent plus.
        deeds.retain(|(d, at)| *at == day || matches!(d, Deed::First(_)));
        deeds.push((deed, day));
        self.settings.save();
    }

    fn has_done(&self, first: First) -> bool {
        let s = &self.settings;
        let v = self.view.as_ref().filter(|_| self.trial.is_none());
        match first {
            _ if s.sparks_deeds.iter().any(|(d, _)| *d == Deed::First(first)) => true,
            First::Flame => s.look_set || s.skin_set || s.shape != 0,
            First::Server => v.is_some() && !self.in_call(),
            First::Friend => !s.friends.is_empty(),
            First::Call => self.in_call() && v.is_some_and(|v| v.clients.len() >= 2),
            First::Backup => s.backed_up,
            First::Host => v.is_some_and(|v| {
                v.clients.len() >= 3 && !self.in_call() && self.hosted_running(&v.address).is_some()
            }),
            First::Share => v.is_some() && self.watched(),
            First::Game => v.is_some() && self.gaming(),
            First::Win => v.is_some() && self.game_won(),
            First::Clip => false,
        }
    }

    /// La petite pièce, à côté d'un prix.
    pub(super) fn coin(&mut self) -> egui::TextureHandle {
        let ctx = &self.ctx;
        let bytes = include_bytes!("../../../../assets/sparks-48.png");
        let small = &mut self.sparks.small;
        small
            .get_or_insert_with(|| picture(ctx, "sparks", bytes))
            .clone()
    }

    /// Sous ma flamme, dans l'atelier : mon solde, ou l'objet essayé et comment
    /// l'avoir. Toujours là : les objets ne bougent pas quand on en essaie un.
    pub(super) fn ui_buy(&mut self, ui: &mut egui::Ui) {
        let live = live();
        let trying = self.to_unlock();
        let trying = trying.and_then(|t| Some((t, self.trying_price(t)?)));
        // Moins cher aujourd'hui : son prix de tous les jours.
        let full = match trying {
            Some((Trying::Item(slot, n), _)) if self.deal((slot as u8, n)).is_some() => {
                slots::level(slot, n).and_then(rules::price)
            }
            _ => None,
        };
        let coin = self.coin();
        let p = pal();
        let on = !self.settings.sparks_off;
        let balance = self.sparks_balance();
        let veiled = self.sparks_veiled();
        let (mut buy, mut leave, mut undo) = (false, false, None);
        let frame = egui::Frame::new()
            .fill(p.panel)
            .corner_radius(16)
            .inner_margin(egui::Margin::symmetric(14, 8));
        let mut buttons = |ui: &mut egui::Ui| {
            let enough = |(_, cost): (Trying, Cost)| match cost {
                Cost::Sparks(price) => balance.is_some_and(|b| b >= price),
                Cost::Season => false,
            };
            if trying.is_some_and(enough) {
                let label = match trying {
                    Some((Trying::Pack(_), _)) => tr("Débloquer le pack"),
                    _ => tr("Débloquer l'objet"),
                };
                let button = Btn::main(label).enabled(!self.sparks.busy);
                buy = button.small().show(ui);
            }
            if trying.is_some() {
                leave = Btn::quiet(tr("Enlever")).small().show(ui);
            }
        };
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            // À l'étroit, les boutons passent sous le texte.
            let narrow = ui.available_width() < 420.0;
            ui.horizontal(|ui| {
                let size = egui::Vec2::splat(30.0);
                let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint_coin(ui, &coin, at.center(), 28.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let title = match (trying, balance) {
                        (Some((t, Cost::Season)), _) => tr(t.name()).to_string(),
                        (Some((t, Cost::Sparks(price))), _) => match full {
                            Some(full) => {
                                tf!("{} : {} Sparks au lieu de {}", tr(t.name()), price, full)
                            }
                            None => tf!("{} : {} Sparks", tr(t.name()), price),
                        },
                        (None, Some(b)) if !veiled => tf!("{} Sparks", b),
                        (None, _) => "Sparks".to_string(),
                    };
                    ui.label(theme::bold(&title, 15.0));
                    let hint = match (trying, balance) {
                        _ if !live => {
                            tr("Les Sparks arrivent bientôt. En attendant, essaie les objets.")
                                .to_string()
                        }
                        _ if !on => {
                            tr("Pour en gagner, réactive-les dans Réglages, Sparks.").to_string()
                        }
                        (Some((_, Cost::Season)), _) => {
                            tr("Il se gagne pendant sa saison, dans Réglages, Sparks.").to_string()
                        }
                        (_, None) => tr("Je demande ton solde…").to_string(),
                        (None, _) => tr("Clique sur un objet pour l'essayer.").to_string(),
                        _ if veiled => tr(VEILED).to_string(),
                        (Some((_, Cost::Sparks(price))), Some(b)) if b < price => {
                            tf!("Il t'en manque {}.", price - b)
                        }
                        (_, Some(b)) => tf!("Tu en as {}.", b),
                    };
                    form::note(ui, &hint);
                });
                if !narrow {
                    let right = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(right, &mut buttons);
                }
            });
            if narrow && trying.is_some() {
                ui.horizontal_wrapped(&mut buttons);
            }
            // La fenêtre du cadeau montre le sien.
            if self.sparks.giving.is_none() {
                self.ui_sparks_message(ui);
            }
            if trying.is_none() {
                undo = self.ui_undo_fitted(ui);
            }
        });
        if let Some((purchase, undo)) = undo {
            self.undo(&purchase, undo);
        }
        if let (true, Some((trying, cost))) = (buy, trying) {
            match (trying, cost) {
                // Jamais plus que le prix affiché, même si la vitrine vient de changer.
                (Trying::Item(slot, n), Cost::Sparks(price)) if full.is_some() => {
                    self.click_sparks(Action::Deal {
                        item: (slot as u8, n),
                        price,
                        to: None,
                    });
                }
                (Trying::Item(slot, item), _) => {
                    self.click_sparks(Action::Buy((slot as u8, item)));
                }
                (Trying::Pack(n), _) => self.buy_pack(n),
            }
        }
        if let (true, Some((trying, _))) = (leave, trying) {
            self.take_off(trying);
        }
    }

    pub(super) fn ui_sparks_message(&self, ui: &mut egui::Ui) {
        if let Some((text, bad)) = &self.sparks.message {
            let p = pal();
            let ink = if *bad { p.red } else { p.green };
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(text).color(ink).size(14.0)).wrap());
        }
    }

    /// Ce qui rapporte chaque jour, et chaque semaine : ce qui est fait, où j'en
    /// suis, et quand ça recommence.
    fn ui_daily(&self, ui: &mut egui::Ui, state: Option<&State>) {
        let now = zogmate_registre::now();
        let day = now / rules::DAY;
        let daily = state.and_then(|s| s.daily.as_ref());
        let daily = daily.filter(|d| d.day == day);
        let left = profile::duration(rules::DAY - now % rules::DAY);
        let title = tf!("Chaque jour · nouveaux défis dans {}", left);
        form::group(ui, &title, |ui| {
            // Dix minutes : où j'en suis, tant que ce n'est pas payé.
            let timed = |ui: &mut egui::Ui,
                         label: &str,
                         hint: &str,
                         secs: u64,
                         amount: u32,
                         of: fn(&Daily) -> (bool, u32)| {
                let (done, spent) = daily.map_or((false, 0), of);
                let spent = u64::from(spent).min(secs) / 60;
                let hint = if done || spent == 0 {
                    hint.to_string()
                } else {
                    format!("{hint} · {}", tf!("{} min sur {}", spent, secs / 60))
                };
                paid(ui, label, &hint, amount, done, false);
            };
            let hint = tr("Dix minutes avec quelqu'un");
            let (secs, n) = (rules::FIRST_VOICE_SECS, rules::FIRST_VOICE);
            timed(ui, tr("Premier vocal"), hint, secs, n, |d| d.voice);
            let blocks = daily.map_or(0, |d| d.blocks);
            let hint = match daily {
                Some(_) => tf!(
                    "Chaque demi-heure avec quelqu'un : {} sur {}",
                    blocks,
                    rules::BLOCKS
                ),
                None => tr("Chaque demi-heure avec quelqu'un, quatre fois par jour").to_string(),
            };
            let done = blocks >= rules::BLOCKS;
            paid(ui, tr("Rester en vocal"), &hint, rules::BLOCK, done, false);
            let hint = tr("Dix minutes regardées par quelqu'un");
            let (secs, n) = (rules::SHARE_SECS, rules::SHARE);
            timed(ui, tr("Partager ton écran"), hint, secs, n, |d| d.share);
            let hint = tr("Dix minutes à un jeu de Zogmate");
            let (secs, n) = (rules::GAME_SECS, rules::GAME);
            timed(ui, tr("Jouer ensemble"), hint, secs, n, |d| d.game);
            let hint = tf!("Dix minutes de vocal à {} ou plus", rules::CROWD_PEOPLE);
            let (secs, n) = (rules::CROWD_SECS, rules::CROWD);
            timed(ui, tr("Venir en bande"), &hint, secs, n, |d| d.crowd);
            for (quest, done) in daily.iter().flat_map(|d| &d.quests) {
                let hint = match state.and_then(|s| s.season.as_ref()) {
                    Some(_) => tr("Défi du jour, avec une étoile pour ta saison"),
                    None => tr("Défi du jour"),
                };
                paid(ui, quest_name(*quest), hint, rules::QUEST, *done, false);
            }
        });
        // La semaine commence le lundi.
        let monday = (rules::week_of(day) + 1) * 7 - 3;
        let left = profile::duration(monday * rules::DAY - now);
        let title = tf!("Chaque semaine · recommence dans {}", left);
        form::group(ui, &title, |ui| {
            let week = state.map_or(0, |s| s.week.min(rules::WEEK_DAYS));
            let hint = tf!(
                "Du vocal {} jours différents : {} pour l'instant",
                rules::WEEK_DAYS,
                week
            );
            let done = daily.is_some_and(|d| d.week);
            let label = tr("Revenir dans la semaine");
            paid(ui, label, &hint, rules::WEEK, done, false);
        });
    }

    /// Ce qui ne rapporte qu'une fois. Un gain reçu se masque, comme une
    /// notification.
    fn ui_once(&mut self, ui: &mut egui::Ui, state: Option<&State>) {
        let days = state.and_then(|s| s.days);
        let mut lines: Vec<(String, String, String, u32, bool)> = FIRSTS
            .into_iter()
            .map(|first| {
                let done = state.is_some_and(|s| s.did(first));
                let name = first_name(first).to_string();
                let hint = match first {
                    First::Backup if !done => {
                        tr("Avec un code de secours, pour ne rien perdre si ton PC a un problème")
                    }
                    _ => "",
                };
                (
                    format!("{first:?}"),
                    name,
                    hint.to_string(),
                    first.amount(),
                    done,
                )
            })
            .collect();
        for (n, amount) in rules::MILESTONES {
            let done = days.is_some_and(|d| d >= n);
            let hint = match days {
                Some(d) if !done => tf!("Tu en es à {}", d),
                _ => String::new(),
            };
            let name = tf!("{} jours de vocal", n);
            lines.push((format!("Days{n}"), name, hint, amount, done));
            if !done {
                // Le palier suivant attend son tour.
                break;
            }
        }
        // D'abord ce que je viens de réussir, puis ce qui reste à faire.
        lines.sort_by_key(|l| !l.4);
        let hidden = &self.settings.sparks_hidden;
        let (gone, shown): (Vec<_>, Vec<_>) = lines
            .into_iter()
            .partition(|l| l.4 && hidden.contains(&l.0));
        let mut hide: Vec<String> = Vec::new();
        let mut again = false;
        let mut backup = false;
        let first = format!("{:?}", First::Backup);
        form::group(ui, tr("Une seule fois"), |ui| {
            for (key, name, hint, amount, done) in &shown {
                if paid(ui, name, hint, *amount, *done, true) {
                    hide.push(key.clone());
                }
                if *key == first && !done {
                    backup = Btn::plain(tr("Sauvegarder")).small().show(ui);
                    ui.add_space(8.0);
                }
            }
            let done = shown.iter().filter(|l| l.4);
            let many = done.clone().count() > 1;
            if !many && gone.is_empty() {
                return;
            }
            ui.horizontal(|ui| {
                ui.set_min_height(44.0);
                if many && Btn::plain(tr("Masquer les gains reçus")).small().show(ui) {
                    hide.extend(done.map(|l| l.0.clone()));
                }
                if !gone.is_empty() {
                    let label = tf!("Revoir les gains masqués ({})", gone.len());
                    again = Btn::quiet(&label).small().show(ui);
                }
            });
        });
        if backup {
            self.follow_alert(Go::Backup);
        }
        if again {
            self.settings.sparks_hidden.clear();
        }
        if again || !hide.is_empty() {
            self.settings.sparks_hidden.extend(hide);
            self.settings.save();
        }
    }

    /// La page « Sparks » des réglages.
    pub(super) fn ui_sparks(&mut self, ui: &mut egui::Ui) {
        let ctx = &self.ctx;
        let bytes = include_bytes!("../../../../assets/sparks-96.png");
        let big = &mut self.sparks.big;
        let coin = big
            .get_or_insert_with(|| picture(ctx, "sparks-grand", bytes))
            .clone();
        let on = !self.settings.sparks_off;
        let state = self.sparks.state.clone().filter(|_| on);
        let veiled = self.sparks_veiled();
        let all = self.sparks.owned.as_ref().is_some_and(|o| o.all);
        ui.horizontal(|ui| {
            let size = egui::Vec2::splat(72.0);
            let (at, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            paint_coin(ui, &coin, at.center(), 64.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add_space(12.0);
                let (title, hint) = match &state {
                    Some(_) if veiled => ("Sparks".to_string(), tr(VEILED).to_string()),
                    Some(s) => (
                        tf!("{} Sparks", s.balance),
                        tf!("{} sur {} aujourd'hui", s.today, rules::DAILY),
                    ),
                    None => {
                        let hint = if on {
                            tr("Je demande ton solde…")
                        } else {
                            tr("Ils débloquent les objets de ta flamme.")
                        };
                        ("Sparks".to_string(), hint.to_string())
                    }
                };
                ui.label(theme::bold(&title, 22.0));
                form::note(ui, &hint);
            });
        });
        if state.is_none() {
            self.ui_sparks_message(ui);
        }
        let mut now = on;
        form::group(ui, "", |ui| {
            let hint = tr(
                "Pour les compter, Zogmate envoie à son registre l'identité de ton compte, tes minutes de vocal à plusieurs, si tu y joues ou partages ton écran, et tes parrainages. Jamais tes messages, ta voix, ni le nom des serveurs.",
            );
            form::toggle(ui, &mut now, tr("Gagner des Sparks"), hint);
        });
        if now != on {
            self.refuse_sparks(!now);
        }
        if let Some(state) = &state {
            self.refresh_sparks();
            // Un registre plus ancien ne saurait pas répondre.
            if state.history {
                self.ui_history_row(ui);
            }
            if state.returns.is_some() {
                self.ui_returns_row(ui);
            }
            if let Some(season) = &state.season {
                self.ui_season(ui, season);
            }
            self.ui_send(ui, state);
            self.ui_play_limit(ui, state);
        }
        if all {
            form::note(ui, tr("Tous les objets sont à toi, ceux à venir aussi."));
        }
        self.ui_daily(ui, state.as_ref());
        self.ui_once(ui, state.as_ref());
        if let Some(state) = state {
            self.ui_creator(ui, &state);
            self.ui_sponsor(ui, &state);
            self.ui_gift(ui, &state);
            if !self.sparks.send.spoke {
                self.ui_sparks_message(ui);
            }
        }
        self.ui_erase(ui);
    }

    /// La page est ouverte : mon solde se redemande chaque minute, au cas où le
    /// registre n'aurait pas pu me prévenir.
    pub(super) fn refresh_sparks(&mut self) {
        let old = |t: Instant| t.elapsed() >= BEAT;
        if !self.sparks.busy && self.sparks.opened.is_none_or(old) {
            self.sparks.opened = Some(Instant::now());
            self.ask_sparks(Action::Open);
        }
        self.ctx.request_repaint_after(BEAT);
    }

    /// À qui je peux donner : mes amis, puis les autres personnes du serveur.
    pub(super) fn sparks_friends(&self) -> Vec<(String, String)> {
        let friends = self.settings.friends.iter();
        let friends = friends.map(|f| (f.identity.clone(), f.name.clone()));
        let view = self.view.iter().filter(|_| self.trial.is_none());
        let here = view.flat_map(|v| v.clients.values());
        let here = here.map(|c| (c.identity.clone(), c.nickname.clone()));
        let (mut friends, mut here): (Vec<_>, Vec<_>) = (friends.collect(), here.collect());
        friends.sort_by_key(|(_, name)| name.to_lowercase());
        here.sort_by_key(|(_, name)| name.to_lowercase());
        let mut seen = HashSet::from([self.my_identity.clone(), String::new()]);
        friends.extend(here);
        friends.retain(|(identity, _)| seen.insert(identity.clone()));
        friends
    }

    /// Donner mes Sparks, en deux clics : un don ne se reprend pas.
    fn ui_send(&mut self, ui: &mut egui::Ui, state: &State) {
        // Un registre d'avant les dons ne saurait pas quoi en faire.
        let Some(sending) = &state.sending else {
            return;
        };
        let people = self.sparks_friends();
        let wait = sending.from.saturating_sub(zogmate_registre::now());
        let ready = !self.sparks.busy;
        let name = |to: &str| {
            let found = people.iter().find(|(identity, _)| identity == to);
            found.map(|(_, name)| name.as_str())
        };
        let (mut confirmed, mut chosen) = (None, None);
        let veiled = self.sparks_veiled();
        let send = &mut self.sparks.send;
        form::group(ui, tr("Envoyer des Sparks"), |ui| {
            if wait > 0 {
                let hint = tf!(
                    "Possible une semaine après ton arrivée : encore {} j",
                    wait.div_ceil(rules::DAY)
                );
                form::row(ui, tr("Bientôt"), &hint, 0.0, |_| {});
                return;
            }
            if people.is_empty() {
                let hint = tr("Ajoute un ami, ou rejoins un serveur.");
                form::row(ui, tr("Personne à qui en envoyer"), hint, 0.0, |_| {});
                return;
            }
            let amount = send.amount.parse::<u32>().unwrap_or(0);
            if let (true, Some(who)) = (send.sure, name(&send.to)) {
                let title = tf!("Envoyer {} Sparks à {} ?", amount, who);
                let hint = tr("Tu ne pourras pas les reprendre.");
                form::row(ui, &title, hint, 260.0, |ui| {
                    if Btn::quiet(tr("Annuler")).small().show(ui) {
                        send.sure = false;
                    }
                    if Btn::main(tr("Confirmer")).small().show(ui) {
                        send.sure = false;
                        confirmed = Some((send.to.clone(), amount));
                    }
                });
                return;
            }
            let hint = tr("Tes amis et les personnes de ton serveur");
            form::row(ui, tr("À qui"), hint, 260.0, |ui| {
                let label = |identity: &str, name: &str| {
                    format!("{name} #{}", zogmate_proto::tag_of(identity))
                };
                let chosen = name(&send.to).map(|name| label(&send.to, name));
                egui::ComboBox::from_id_salt("don-sparks")
                    .width(240.0)
                    .selected_text(chosen.unwrap_or_else(|| tr("Choisir").to_string()))
                    .show_ui(ui, |ui| {
                        for (identity, name) in &people {
                            let label = label(identity, name);
                            ui.selectable_value(&mut send.to, identity.clone(), label);
                        }
                    });
            });
            let hint = if veiled {
                tr(VEILED).to_string()
            } else if amount > state.balance {
                tf!("Il t'en manque {}.", amount - state.balance)
            } else {
                tf!("Encore {} aujourd'hui au plus", sending.left)
            };
            form::row(ui, tr("Combien"), &hint, 260.0, |ui| {
                let most = state.balance.min(sending.left);
                let good = (1..=most).contains(&amount) && name(&send.to).is_some();
                let button = Btn::main(tr("Envoyer")).enabled(good && ready);
                send.sure = button.small().show(ui);
                if ui
                    .add(form::text(&mut send.amount, "50", 90.0).char_limit(6))
                    .changed()
                {
                    send.amount.retain(|c| c.is_ascii_digit());
                }
            });
            let Some((limit, most)) = sending.limit else {
                return;
            };
            let hint = tf!("Tu la choisis, jusqu'à {}. Elle vaut tout de suite.", most);
            form::row(ui, tr("Ta limite par jour"), &hint, 260.0, |ui| {
                let mut typed = send.limit.clone().unwrap_or_else(|| limit.to_string());
                let wanted = typed.parse::<u32>().ok();
                let wanted = wanted.filter(|n| *n <= most && *n != limit);
                let button = Btn::plain(tr("Modifier")).enabled(wanted.is_some() && ready);
                if button.small().show(ui) {
                    chosen = wanted;
                }
                if ui
                    .add(form::text(&mut typed, "500", 90.0).char_limit(6))
                    .changed()
                {
                    typed.retain(|c| c.is_ascii_digit());
                    send.limit = Some(typed);
                }
            });
        });
        if self.sparks.send.spoke {
            self.ui_sparks_message(ui);
        }
        if let Some((to, amount)) = confirmed {
            self.click_sparks(Action::Send { to, amount });
        }
        if let Some(limit) = chosen {
            self.click_sparks(Action::SendLimit(limit));
        }
    }

    /// Ce que je peux perdre au jeu en un jour, si je veux une limite.
    fn ui_play_limit(&mut self, ui: &mut egui::Ui, state: &State) {
        let Some(play) = &state.play else {
            return;
        };
        let ready = !self.sparks.busy;
        let draft = &mut self.sparks.send.play;
        let mut chosen = None;
        form::group(ui, tr("Limite de jeu"), |ui| {
            let hint = match (play.next, play.left) {
                (Some((Some(n), _)), _) => tf!("Elle passe à {} demain.", n),
                (Some((None, _)), _) => tr("Elle s'arrête demain.").to_string(),
                (None, Some(left)) => tf!("Encore {} à miser aujourd'hui au plus", left),
                (None, None) => tr("Aucune. Tape un nombre pour en choisir une.").to_string(),
            };
            form::row(ui, tr("Perdre au plus par jour"), &hint, 260.0, |ui| {
                let show = |n: Option<u32>| n.map_or(String::new(), |n| n.to_string());
                // Ce que j'ai demandé en dernier, même si ça attend demain.
                let asked = play.next.map_or(play.limit, |(n, _)| n);
                let mut typed = draft.clone().unwrap_or_else(|| show(asked));
                let wanted = match typed.as_str() {
                    "" => Some(None),
                    n => n.parse().ok().filter(|n| *n <= rules::DAILY_MOST).map(Some),
                };
                let wanted = wanted.filter(|n| *n != asked);
                let button = Btn::plain(tr("Modifier")).enabled(wanted.is_some() && ready);
                if button.small().show(ui) {
                    chosen = wanted;
                }
                if ui
                    .add(form::text(&mut typed, tr("Aucune"), 90.0).char_limit(6))
                    .changed()
                {
                    typed.retain(|c| c.is_ascii_digit());
                    *draft = Some(typed);
                }
            });
            form::note(
                ui,
                tr(
                    "Tes mises comptent jusqu'à ce qu'elles te reviennent. Baisser la limite vaut tout de suite, l'augmenter ou l'enlever attend demain.",
                ),
            );
            ui.add_space(8.0);
        });
        if let Some(limit) = chosen {
            self.click_sparks(Action::PlayLimit(limit));
        }
    }

    /// Effacer mon compte, en deux clics. Possible aussi quand je les refuse.
    fn ui_erase(&mut self, ui: &mut egui::Ui) {
        if self.settings.sparks_erased || self.settings.sparks_receipt.is_none() {
            return;
        }
        let ready = !self.sparks.busy;
        let mut send = false;
        let erasing = &mut self.sparks.erasing;
        form::group(ui, tr("Tes données"), |ui| {
            let hint = if *erasing {
                tr("Ton solde et tes objets seront perdus pour de bon.")
            } else {
                tr("Le registre oublie ton solde, tes objets et tes parrainages.")
            };
            form::row(ui, tr("Effacer ton compte Sparks"), hint, 260.0, |ui| {
                if !*erasing {
                    *erasing = Btn::plain(tr("Effacer")).small().show(ui);
                    return;
                }
                // Annuler prend la place du premier bouton : un double clic n'efface rien.
                if Btn::quiet(tr("Annuler")).small().show(ui) {
                    *erasing = false;
                }
                let button = Btn::danger(tr("Tout effacer")).enabled(ready);
                send = button.small().show(ui);
            });
        });
        if send {
            self.click_sparks(Action::Erase);
        }
    }

    /// Mes codes créateur, et ce qu'ils ont rapporté. Jamais qui les a donnés.
    fn ui_creator(&self, ui: &mut egui::Ui, state: &State) {
        for code in &state.creator {
            form::group(ui, tr("Code créateur"), |ui| {
                let hint = if code.open {
                    tr("Il se tape au premier lancement. Le lien l'affiche à qui le suit.")
                } else {
                    tr("Fermé aux nouveaux")
                };
                form::row(ui, &code.name, hint, 230.0, |ui| {
                    let link = Btn::plain(tr("Copier le lien")).enabled(code.open);
                    if link.small().copies().show(ui) {
                        ui.ctx().copy_text(format!("{CREATOR_LINK}{}", code.name));
                    }
                });
                let count = |n: u32| {
                    move |ui: &mut egui::Ui| {
                        ui.label(RichText::new(n.to_string()).size(16.0).color(pal().strong));
                    }
                };
                form::row(
                    ui,
                    tr("Inscrits avec ton code"),
                    "",
                    100.0,
                    count(code.total.joined),
                );
                let hint = tf!("{} jours de vocal chacun", rules::CREATOR_DAYS);
                form::row(ui, tr("Restés"), &hint, 100.0, count(code.total.stayed));
                let hint = tf!(
                    "{} nouveaux récompensés sur {} au plus",
                    code.month.rewarded,
                    code.monthly
                );
                form::row(
                    ui,
                    tr("Sparks gagnés ce mois-ci"),
                    &hint,
                    100.0,
                    count(code.month.creator),
                );
            });
        }
    }

    fn ui_sponsor(&mut self, ui: &mut egui::Ui, state: &State) {
        let since = self.sparks.owned.as_ref().and_then(|o| o.since);
        let week = rules::SPONSOR_DELAY / rules::DAY;
        let new = since.is_some_and(|d| today().saturating_sub(d) <= week);
        let mut send = false;
        let ready = !self.sparks.busy;
        form::group(ui, tr("Parrainage"), |ui| {
            let hint = tf!(
                "Un ami le donne en arrivant. Après {} jours de vocal ensemble, tu gagnes {} Sparks et lui {}.",
                rules::SPONSOR_DAYS,
                rules::SPONSOR,
                rules::SPONSORED
            );
            form::row(ui, tr("Ton code de parrain"), &hint, 230.0, |ui| {
                if Btn::plain(tr("Copier")).small().copies().show(ui) {
                    ui.ctx().copy_text(state.sponsor_code.clone());
                }
                let code = RichText::new(&state.sponsor_code).monospace().size(16.0);
                ui.label(code.color(pal().strong));
            });
            if state.sponsored {
                let hint = if state.together < rules::SPONSOR_DAYS {
                    tf!(
                        "{} jours de vocal ensemble sur {}",
                        state.together,
                        rules::SPONSOR_DAYS
                    )
                } else {
                    tr("Vous avez tous les deux reçu vos Sparks.").to_string()
                };
                form::row(ui, tr("Tu as un parrain"), &hint, 0.0, |_| {});
            }
            if let Some(creator) = &state.invited {
                let hint = if creator.paid {
                    tf!("Tu as reçu tes {} Sparks.", rules::WELCOMED)
                } else {
                    tf!(
                        "{} jours de vocal sur {}, puis {} Sparks",
                        creator.days,
                        rules::CREATOR_DAYS,
                        rules::WELCOMED
                    )
                };
                let title = tf!("Venu avec le code {}", creator.name);
                form::row(ui, &title, &hint, 0.0, |_| {});
            }
            // Un code de chaque sorte. Le second ne se propose qu'à l'arrivée.
            let both = state.invites && state.invited.is_none() && new;
            if !state.sponsored || both {
                let hint = tr("À donner dans la semaine, une seule fois");
                form::row(ui, tr("On t'a invité ?"), hint, 300.0, |ui| {
                    let filled = !self.sparks.sponsor.trim().is_empty();
                    let button = Btn::plain(tr("Valider")).enabled(filled && ready);
                    send = button.small().show(ui);
                    ui.add(form::text(
                        &mut self.sparks.sponsor,
                        tr("Code d'invitation"),
                        150.0,
                    ));
                });
            }
        });
        if send {
            let code = self.sparks.sponsor.clone();
            self.click_sparks(self.invite(code));
        }
    }

    fn ui_gift(&mut self, ui: &mut egui::Ui, state: &State) {
        let mut send = false;
        let ready = !self.sparks.busy;
        form::group(ui, tr("Code cadeau"), |ui| {
            let hint = match state.tier {
                None => String::new(),
                Some(tier) => tf!("Ton avantage : {}", tier_name(tier)),
            };
            form::row(ui, tr("J'ai un code cadeau"), &hint, 330.0, |ui| {
                let filled = !self.sparks.gift.trim().is_empty();
                let button = Btn::plain(tr("Valider")).enabled(filled && ready);
                send = button.small().show(ui);
                ui.add(form::text(&mut self.sparks.gift, tr("Code cadeau"), 180.0));
            });
        });
        if send {
            let code = self.sparks.gift.clone();
            self.click_sparks(Action::Redeem(code));
        }
    }
}

/// Les voix d'annonce, pour la page « Sons ».
impl App {
    /// Puis-je choisir cette voix d'annonce ? Les gratuites sont à tout le monde.
    pub(super) fn voice_owned(&self, id: &str) -> bool {
        let owned = self.sparks.owned.as_ref();
        voices::number(id).is_none_or(|n| has(owned, voices::FAMILY, n))
    }

    /// Ce que coûte une voix. Rien si elle est à moi.
    pub(super) fn voice_price(&self, id: &str) -> Option<u32> {
        let sold = voices::number(id).and_then(voices::sold)?;
        (!self.voice_owned(id)).then(|| rules::price(sold.2))?
    }

    pub(super) fn buy_voice(&mut self, id: &str) {
        if let Some(n) = voices::number(id) {
            self.click_sparks(Action::Buy((voices::FAMILY, n)));
        }
    }

    /// La voix que je viens d'acheter, une seule fois.
    pub(super) fn take_bought_voice(&mut self) -> Option<&'static str> {
        self.sparks.bought_voice.take()
    }
}

/// Les animations de poke, pour la boîte qui en envoie un.
impl App {
    /// Ce que coûte une animation. Rien si elle est à moi, ou gratuite.
    pub(super) fn poke_price(&self, style: u8) -> Option<u32> {
        let rarity = pokes::style(style).1;
        let owned = rarity == 0 || has(self.sparks.owned.as_ref(), pokes::FAMILY, style);
        (!owned).then(|| rules::price(rarity))?
    }

    pub(super) fn buy_poke(&mut self, style: u8) {
        self.click_sparks(Action::Buy((pokes::FAMILY, style)));
    }
}

fn tier_name(tier: Tier) -> &'static str {
    match tier {
        Tier::Alpha => "Alpha",
        Tier::Vip => "VIP",
        Tier::Ambassadeur => tr("Ambassadeur"),
        Tier::Moderateur => tr("Modérateur"),
        Tier::Admin => "Admin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le compteur monte jusqu'au nouveau solde, sans reculer ni dépasser.
    #[test]
    fn a_gain_makes_the_count_climb() {
        let rest = Count::still(100);
        assert_eq!((rest.shown(5.0), rest.gain(5.0)), (100, None));
        let first = rest.see(150, 10.0);
        assert_eq!(
            (first.shown(10.0), first.gain(10.0)),
            (100, Some((50, 0.0)))
        );
        let halfway = first.shown(10.3);
        assert!((101..150).contains(&halfway), "{halfway}");
        // Le même solde, à l'image d'après, ne relance rien.
        assert_eq!(first.see(150, 10.3), first);
        // Un autre gain arrive pendant ce temps : les deux s'ajoutent.
        let second = first.see(175, 10.3);
        assert_eq!(second.shown(10.3), halfway);
        assert_eq!(second.gain(10.3), Some((75, 0.0)));
        assert_eq!((second.shown(11.3), second.gain(12.2)), (175, None));
        // Une fois posé, le gain suivant repart de zéro.
        let third = second.see(180, 20.0);
        assert_eq!(third.gain(20.0), Some((5, 0.0)));
    }

    #[test]
    fn an_expense_shows_at_once() {
        let spent = Count::still(100).see(150, 10.0).see(40, 10.2);
        assert_eq!((spent.shown(10.2), spent.gain(10.2)), (40, None));
    }

    /// La réponse s'est perdue, ou un autre appareil l'a fait : ça se dit une fois.
    #[test]
    fn a_quest_is_always_announced_and_only_once() {
        let state = |firsts: &[First], done: bool, day: u64| State {
            firsts: firsts.to_vec(),
            daily: Some(Daily {
                day,
                quests: vec![(Quest::Poke, done), (Quest::Win, false)],
                voice: (false, 0),
                blocks: 0,
                share: (false, 0),
                game: (false, 0),
                crowd: (false, 0),
                week: false,
            }),
            ..Default::default()
        };
        let before = state(&[First::Flame], false, 5);
        let mut now = state(&[First::Flame, First::Backup], true, 5);
        let backup = (Gain::First(First::Backup), 30);
        let poke = (Gain::Quest(Quest::Poke), rules::QUEST);
        assert_eq!(unannounced(&before, &now), [backup, poke]);
        // Le registre le dit déjà dans sa réponse.
        now.gains = vec![poke];
        assert_eq!(unannounced(&before, &now), [backup]);
        assert_eq!(unannounced(&now, &now), []);
        // Le lendemain, les défis ont changé.
        assert_eq!(unannounced(&before, &state(&[], true, 6)), []);
        assert!(told(backup.0).ends_with(first_name(First::Backup)));
        assert_ne!(told(backup.0), reason(backup.0));
    }

    #[test]
    fn a_present_is_told_once_and_only_if_kept() {
        let now = 30 * rules::DAY;
        let from = String::new();
        let present = |n, at, item| Present {
            n,
            at,
            item,
            from: from.clone(),
        };
        let unseen = |all: &[Present], seen, now, owned: &Unlocked| -> Vec<Item> {
            let new = unseen(all, seen, now, owned);
            new.iter().map(|p| p.item).collect()
        };
        let all = [
            present(1, now - 8 * rules::DAY, (1, 2)),
            present(2, now, (3, 1)),
            present(3, now, (1, 3)),
        ];
        let mut owned = Unlocked {
            identity: String::new(),
            all: false,
            items: vec![(1, 2), (1, 3), (3, 1)],
            since: None,
            alpha: false,
            badges: vec![],
            shown: vec![],
            wishes: vec![],
        };
        assert_eq!(unseen(&all, 0, now, &owned), [(3, 1), (1, 3)]);
        assert_eq!(unseen(&all, 2, now, &owned), [(1, 3)]);
        assert!(unseen(&all, 3, now, &owned).is_empty());
        // Compte effacé puis rouvert : les numéros repartent de 1.
        assert_eq!(unseen(&all, 9, now, &owned), [(3, 1), (1, 3)]);
        // Repris avant que je l'apprenne.
        owned.items.pop();
        assert_eq!(unseen(&all, 0, now, &owned), [(1, 3)]);
    }

    #[test]
    fn a_present_has_a_name() {
        assert!(present_name((slots::EYES as u8, 1)).starts_with("Yeux « "));
        assert_eq!(present_name((voices::FAMILY, 1)), "voix « Estelle »");
        assert_eq!(
            present_name((pokes::FAMILY, 3)),
            "animation de poke « Salto »"
        );
    }
}

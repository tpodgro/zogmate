//! Overlay : qui est dans mon canal, qui parle et qui a coupé son micro ou son
//! son, par-dessus les jeux et les autres fenêtres.
//!
//! Il vit dans son propre fil et sa propre fenêtre, que les clics traversent.
//! Il suit la session sans passer par l'interface : il marche donc aussi quand
//! Zogmate est réduit, et ne coûte rien quand il est éteint.

use super::flame::Mood;
use super::form::{self, Btn};
use super::i18n::tr;
use super::raster::{Image, Raster};
use super::theme::{self, pal};
use super::{App, emoji, finder, icons, keys, look};
use eframe::egui::{self, Color32};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zogmate_client::audio::Controls;
use zogmate_client::session::Event;
use zogmate_proto::{ChannelId, ClientId, ClientInfo, Look, ServerMsg};

#[path = "obs.rs"]
mod obs;
pub use obs::Obs;

/// Personnes affichées au plus ; les autres sont comptées.
const MOST: usize = 14;
/// Rythme des vérifications (fenêtre au premier plan, écran) sans évènement.
const REST: Duration = Duration::from_millis(250);
/// Distance aux bords de l'écran.
const MARGIN: f32 = 14.0;

const WHITE: Color32 = Color32::WHITE;
const SILENT: Color32 = Color32::from_rgb(0xc9, 0xce, 0xd6);
/// Qui parle : la couleur de la marque, partout pareille.
const TALK: Color32 = theme::ORANGE;
/// Pseudos d'un chuchotement : le même orange, plus clair, lisible en petit.
const ASIDE: Color32 = Color32::from_rgb(0xff, 0x8a, 0x5c);
const RED: Color32 = Color32::from_rgb(0xff, 0x82, 0x99);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Never,
    /// Par-dessus une autre application en plein écran (sous Linux, dès que
    /// Zogmate n'est plus au premier plan).
    Away,
    Always,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    /// Un rond, puis le pseudo.
    Dots,
    /// L'image de profil, puis le pseudo.
    Faces,
    /// Une bulle par personne.
    #[default]
    Pills,
    /// Tout le monde dans un même cadre, sous le nom du canal.
    Panel,
    /// Les images de profil seules, en ligne.
    Row,
}

impl Style {
    const ALL: [Style; 5] = [
        Style::Dots,
        Style::Faces,
        Style::Pills,
        Style::Panel,
        Style::Row,
    ];

    fn label(self) -> &'static str {
        match self {
            Style::Dots => tr("Ronds"),
            Style::Faces => tr("Portraits"),
            Style::Pills => tr("Bulles"),
            Style::Panel => tr("Cadre"),
            Style::Row => tr("Portraits seuls"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub when: When,
    pub style: Style,
    /// Place à l'écran, de 0 (gauche, haut) à 1 (droite, bas).
    pub place: [f32; 2],
    pub size: f32,
    /// Opacité du fond des bulles et du cadre.
    pub back: f32,
    /// Ne montrer que ceux qui parlent.
    pub talking_only: bool,
    pub me: bool,
    /// Rang de l'écran, le principal d'abord.
    pub screen: usize,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            when: When::Never,
            style: Style::Pills,
            place: [0.0, 0.0],
            size: 1.0,
            back: 0.85,
            talking_only: false,
            me: true,
            screen: 0,
        }
    }
}

impl Options {
    /// Ce style a-t-il un fond, dont l'opacité se règle ?
    pub fn has_back(&self) -> bool {
        matches!(self.style, Style::Pills | Style::Panel)
    }

    /// Valeurs venues du fichier de réglages, ramenées dans leurs bornes.
    fn sane(mut self) -> Self {
        let within = |v: f32, lo: f32, hi: f32, usual: f32| {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                usual
            }
        };
        self.place = self.place.map(|v| within(v, 0.0, 1.0, 0.0));
        self.size = within(self.size, 0.7, 2.0, 1.0);
        self.back = within(self.back, 0.0, 1.0, 0.85);
        self
    }
}

/// Un chuchotement que j'ai le droit de connaître : j'en suis.
#[derive(Debug, Clone, PartialEq)]
enum Whisper {
    ToMe,
    /// Le mien, et le pseudo de qui l'entend.
    Mine(String),
}

impl Whisper {
    /// Ce qui s'écrit à côté du pseudo de qui chuchote.
    fn note(&self) -> String {
        match self {
            Whisper::ToMe => tr("te chuchote").into(),
            Whisper::Mine(to) => tf!("à {}", to),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Person {
    identity: String,
    name: String,
    talking: bool,
    muted: bool,
    deafened: bool,
    asleep: bool,
    whisper: Option<Whisper>,
}

/// Ce que l'overlay montre à un instant donné.
#[derive(Debug, Clone, Default, PartialEq)]
struct Scene {
    channel: String,
    people: Vec<Person>,
    /// Personnes de plus, qui ne tiennent pas.
    more: usize,
}

/// Le serveur, vu depuis la session.
#[derive(Default)]
struct Roster {
    me: ClientId,
    clients: HashMap<ClientId, ClientInfo>,
    channels: HashMap<ChannelId, String>,
    asleep: HashSet<ClientId>,
    /// Identités des bots : ils ne sont montrés dans aucun canal.
    bots: HashSet<String>,
}

impl Roster {
    fn apply(&mut self, event: &Event) {
        let msg = match event {
            Event::Server(msg) => msg,
            Event::Disconnected { .. } => {
                *self = Self::default();
                return;
            }
            _ => return,
        };
        match msg {
            ServerMsg::BotIdentities(list) => self.bots = list.iter().cloned().collect(),
            ServerMsg::Welcome {
                your_id,
                channels,
                clients,
                ..
            } => {
                self.me = *your_id;
                self.clients = clients.iter().map(|c| (c.id, c.clone())).collect();
                self.channels = channels.iter().map(|c| (c.id, c.name.clone())).collect();
            }
            ServerMsg::ChannelCreated(c) | ServerMsg::ChannelUpdated(c) => {
                self.channels.insert(c.id, c.name.clone());
            }
            ServerMsg::ChannelDeleted { id } => {
                self.channels.remove(id);
            }
            ServerMsg::ClientJoined(c) | ServerMsg::ClientUpdated(c) => {
                self.clients.insert(c.id, c.clone());
            }
            ServerMsg::ClientLeft { id, .. } => {
                self.clients.remove(id);
            }
            ServerMsg::ClientMoved { id, channel } => {
                if let Some(c) = self.clients.get_mut(id) {
                    c.channel = *channel;
                }
            }
            ServerMsg::ClientState {
                id,
                muted,
                deafened,
            } => {
                if let Some(c) = self.clients.get_mut(id) {
                    c.muted = *muted;
                    c.deafened = *deafened;
                }
            }
            ServerMsg::Asleep(list) => self.asleep = list.iter().copied().collect(),
            _ => {}
        }
    }

    /// Ce que je vois, moi.
    fn scene(&self, controls: &Controls, options: &Options) -> Scene {
        self.scene_for(controls, options, true)
    }

    /// Ce que d'autres peuvent voir : qui chuchote y a l'air de se taire.
    fn public_scene(&self, controls: &Controls, options: &Options) -> Scene {
        self.scene_for(controls, options, false)
    }

    /// Mon chuchotement en cours, et à qui il va.
    fn my_whisper(&self, controls: &Controls) -> Option<Whisper> {
        if !controls.whispering.load(Ordering::Relaxed) {
            return None;
        }
        let to = controls.whisper.target()?;
        Some(Whisper::Mine(self.clients.get(&to)?.nickname.clone()))
    }

    fn scene_for(&self, controls: &Controls, options: &Options, private: bool) -> Scene {
        let Some(me) = self.clients.get(&self.me) else {
            return Scene::default();
        };
        let speaking = controls.speaking.lock();
        let speaking = speaking.map_or_else(|_| Default::default(), |s| s.clone());
        let whisperers = controls.whisperers();
        let mut people: Vec<Person> = self
            .clients
            .values()
            .filter(|c| !self.bots.contains(&c.identity))
            // On peut me chuchoter depuis un autre canal.
            .filter(|c| c.channel == me.channel || private && whisperers.contains(&c.id))
            .filter(|c| options.me || c.id != self.me)
            .map(|c| {
                let (talking, whispering, whisper) = if c.id == self.me {
                    (
                        controls.transmitting.load(Ordering::Relaxed),
                        controls.whispering.load(Ordering::Relaxed),
                        self.my_whisper(controls),
                    )
                } else {
                    let to_me = whisperers.contains(&c.id);
                    let whisper = to_me.then_some(Whisper::ToMe);
                    (speaking.contains(&c.id), to_me, whisper)
                };
                Person {
                    identity: c.identity.clone(),
                    name: c.nickname.clone(),
                    talking: if private {
                        talking || whispering
                    } else {
                        talking && !whispering
                    },
                    muted: c.muted,
                    deafened: c.deafened,
                    asleep: self.asleep.contains(&c.id),
                    whisper: whisper.filter(|_| private),
                }
            })
            .filter(|p| p.talking || !options.talking_only)
            .collect();
        // Trop de monde : ceux qui parlent passent avant les autres.
        let more = people.len().saturating_sub(MOST);
        if more > 0 {
            people.sort_by_cached_key(|p| (p.whisper.is_none(), !p.talking, p.name.to_lowercase()));
            people.truncate(MOST);
        }
        people.sort_by_cached_key(|p| (p.name.to_lowercase(), p.identity.clone()));
        Scene {
            channel: self.channels.get(&me.channel).cloned().unwrap_or_default(),
            people,
            more,
        }
    }
}

struct Shared {
    controls: Arc<Controls>,
    roster: Mutex<Roster>,
    /// Le serveur mis de côté pendant un appel, qu'on suit sans le montrer.
    aside: Mutex<Roster>,
    options: Mutex<Options>,
    /// Images de profil déjà sur le disque, par identité.
    faces: Mutex<Known>,
    /// Le raccourci a inversé ce que disent les réglages.
    flipped: AtomicBool,
    /// La fenêtre de Zogmate est au premier plan (là où le système ne le dit
    /// pas directement).
    focused: AtomicBool,
    /// Dernier jeu vu en plein écran exclusif, qui peut cacher l'overlay.
    hidden_by: Mutex<Option<String>>,
    /// Un partage occupe tout l'écran devant : ses commandes passent avant.
    covered: AtomicBool,
    /// Agrandissement de l'interface, là où le système ne le dit pas par écran.
    scale: AtomicU32,
    thread: Mutex<Option<std::thread::Thread>>,
    /// Ce qu'OBS affiche, à part de l'écran.
    obs: obs::Feed,
}

impl Shared {
    fn when(&self) -> When {
        let when = self.options.lock().map_or(When::Never, |o| o.when);
        match (when, self.flipped.load(Ordering::Relaxed)) {
            (when, false) => when,
            (When::Never, true) => When::Always,
            (_, true) => When::Never,
        }
    }
}

/// Lien avec le fil de l'overlay. Se copie : les raccourcis en ont un.
#[derive(Clone)]
pub struct Overlay(Arc<Shared>);

impl Overlay {
    /// L'overlay existe-t-il sur ce système ?
    pub const AVAILABLE: bool = cfg!(any(windows, target_os = "linux"));

    pub fn new(controls: Arc<Controls>, options: &Options, obs: &Obs) -> Self {
        let overlay = Self(Arc::new(Shared {
            controls,
            roster: Mutex::default(),
            aside: Mutex::default(),
            options: Mutex::new(options.clone().sane()),
            faces: Mutex::default(),
            flipped: AtomicBool::new(false),
            focused: AtomicBool::new(true),
            covered: AtomicBool::new(false),
            hidden_by: Mutex::default(),
            scale: AtomicU32::new(1f32.to_bits()),
            thread: Mutex::new(None),
            obs: obs::Feed::new(obs),
        }));
        obs::serve(&overlay.0);
        overlay.wake();
        overlay
    }

    /// Suit la session, sans attendre l'interface. `aside` : elle est de côté.
    pub fn follow(&self, event: &Event, aside: &AtomicBool) {
        // Lu sous le verrou : `swap` change les deux ensemble.
        let Ok(mut roster) = self.0.roster.lock() else {
            return;
        };
        if !aside.load(Ordering::Relaxed) {
            roster.apply(event);
        } else if let Ok(mut other) = self.0.aside.lock() {
            other.apply(event);
        }
    }

    /// Met de côté le serveur affiché, ou y revient.
    pub fn swap(&self, aside: &AtomicBool, on: bool) {
        if let (Ok(mut shown), Ok(mut other)) = (self.0.roster.lock(), self.0.aside.lock()) {
            std::mem::swap(&mut *shown, &mut *other);
            aside.store(on, Ordering::Relaxed);
            // Le nouvel affichage part de rien ; l'ancien ne sert plus.
            let old = if on { &mut shown } else { &mut other };
            **old = Roster::default();
        }
        self.wake();
    }

    pub fn forget(&self) {
        if let Ok(mut roster) = self.0.roster.lock() {
            *roster = Roster::default();
        }
        self.wake();
    }

    /// Quelque chose a changé : redessine, ou lance le fil s'il en faut un.
    pub fn wake(&self) {
        self.0.obs.wake();
        let Ok(mut thread) = self.0.thread.lock() else {
            return;
        };
        if let Some(thread) = &*thread {
            thread.unpark();
        } else if Self::AVAILABLE && self.0.when() != When::Never {
            let shared = self.0.clone();
            let spawned = std::thread::Builder::new()
                .name("overlay".into())
                .spawn(move || run(&shared));
            *thread = spawned.ok().map(|t| t.thread().clone());
        }
    }

    fn set(&self, options: &Options) {
        if let Ok(mut o) = self.0.options.lock() {
            if o.when != options.when {
                self.0.flipped.store(false, Ordering::Relaxed);
            }
            *o = options.clone().sane();
        }
        self.wake();
    }

    fn set_obs(&self, options: &Obs) {
        self.0.obs.set(options);
        obs::serve(&self.0);
    }

    /// Le raccourci : montre l'overlay s'il est caché, le cache sinon.
    pub fn flip(&self) {
        self.0.flipped.fetch_xor(true, Ordering::Relaxed);
        self.wake();
    }
}

// ---------------------------------------------------------------------------
// Dessin
// ---------------------------------------------------------------------------

/// Apparence de chacun, dites par l'interface.
#[derive(Clone, Default, PartialEq)]
struct Known {
    looks: HashMap<String, Look>,
    shapes: HashMap<String, u8>,
    skins: HashMap<String, Vec<u8>>,
}

/// Peint la flamme de cette identité.
type PaintFace<'a> = &'a dyn Fn(&egui::Ui, &Person, egui::Rect);

/// Texte lisible sur n'importe quel fond.
fn shadowed(ui: &egui::Ui, pos: egui::Pos2, laid: &emoji::Laid, color: Color32, k: f32) {
    let dark = Color32::from_black_alpha(150);
    for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.5)] {
        let at = pos + egui::vec2(x, y) * k.max(0.8);
        ui.painter()
            .galley_with_override_text_color(at, laid.galley.clone(), dark);
    }
    ui.painter()
        .galley_with_override_text_color(pos, laid.galley.clone(), color);
    laid.paint(ui, pos);
}

/// Icônes d'état d'une personne : micro coupé, son coupé.
fn states(p: &Person) -> impl Iterator<Item = &'static str> {
    let mic = p.muted.then_some(icons::MIC_OFF);
    mic.into_iter()
        .chain(p.deafened.then_some(icons::HEADSET_OFF))
}

/// Portraits des aperçus : de vraies flammes.
fn preview(ui: &egui::Ui, p: &Person, rect: egui::Rect) {
    let face = look::Face {
        key: &p.name,
        ..Default::default()
    };
    let radius = rect.width() / 2.0;
    look::paint_flame(ui, rect.center(), radius, &p.name, face, mood(p), 0.4);
}

fn mood(p: &Person) -> Mood {
    if p.asleep && !p.talking {
        Mood::Away
    } else if p.deafened {
        Mood::Deaf
    } else if p.muted {
        Mood::Mute
    } else if p.talking {
        Mood::Talking
    } else {
        Mood::Calm
    }
}

/// Peint `scene` à partir de `pos`, agrandie `k` fois. Renvoie la place prise.
fn paint(
    ui: &egui::Ui,
    pos: egui::Pos2,
    scene: &Scene,
    options: &Options,
    k: f32,
    face: PaintFace,
) -> egui::Rect {
    let painter = ui.painter();
    let style = options.style;
    let back = Color32::from_rgba_unmultiplied(0x14, 0x15, 0x18, (options.back * 255.0) as u8);
    let portrait = |center: egui::Pos2, radius: f32, p: &Person| {
        let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(radius * 2.0));
        face(ui, p, rect);
        if p.talking {
            let stroke = egui::Stroke::new(2.2 * k, TALK);
            painter.circle_stroke(center, radius + 1.8 * k, stroke);
        }
    };

    if style == Style::Row {
        let (radius, gap) = (17.0 * k, 9.0 * k);
        let mut x = pos.x + 4.0 * k;
        let y = pos.y + 4.0 * k + radius;
        for p in &scene.people {
            let center = egui::pos2(x + radius, y);
            portrait(center, radius, p);
            for (i, icon) in states(p).enumerate() {
                let side = if i == 0 { 1.0 } else { -1.0 };
                let at = center + egui::vec2(side * 12.0, 12.0) * k;
                painter.circle_filled(at, 8.0 * k, Color32::from_rgb(0x1a, 0x1d, 0x22));
                icons::paint(painter, icon, at, 11.5 * k, RED);
            }
            if p.whisper.is_some() {
                let at = center + egui::vec2(12.0, -12.0) * k;
                painter.circle_filled(at, 8.0 * k, TALK);
                icons::paint(painter, icons::WHISPER, at, 11.5 * k, WHITE);
            }
            x += radius * 2.0 + gap;
        }
        if scene.more > 0 {
            let font = egui::FontId::proportional(14.0 * k);
            let laid = emoji::layout(ui, &format!("+{}", scene.more), font, WHITE, f32::INFINITY);
            let size = laid.galley.size();
            shadowed(ui, egui::pos2(x, y - size.y / 2.0), &laid, WHITE, k);
            x += size.x + gap;
        }
        let end = egui::pos2(x - gap + 4.0 * k, y + radius + 5.0 * k);
        return egui::Rect::from_min_max(pos, end);
    }

    // Les autres styles : une ligne par personne.
    let font = egui::FontId::new(14.5 * k, egui::FontFamily::Name("bold".into()));
    let (row, gap, pad) = match style {
        Style::Dots => (21.0 * k, 3.0 * k, egui::vec2(3.0, 0.0) * k),
        Style::Faces => (28.0 * k, 5.0 * k, egui::vec2(3.0, 0.0) * k),
        Style::Pills => (30.0 * k, 5.0 * k, egui::vec2(5.0, 0.0) * k),
        _ => (27.0 * k, 2.0 * k, egui::vec2(10.0, 8.0) * k),
    };
    let lead = if style == Style::Dots { 19.0 } else { 31.0 } * k;
    let icon = 18.0 * k;
    let small = egui::FontId::proportional(12.5 * k);
    let lines: Vec<(emoji::Laid, Option<emoji::Laid>, f32)> = scene
        .people
        .iter()
        .map(|p| {
            let laid = emoji::fit(ui, &p.name, &font, WHITE, 190.0 * k);
            let note = p.whisper.as_ref().map(Whisper::note);
            let note = note.map(|n| emoji::fit(ui, &n, &small, WHITE, 150.0 * k));
            let aside = note
                .as_ref()
                .map_or(0.0, |n| icon + 5.0 * k + n.galley.size().x);
            let width = lead + laid.galley.size().x + aside + states(p).count() as f32 * icon;
            (laid, note, width)
        })
        .collect();
    let title = (style == Style::Panel && !scene.channel.is_empty())
        .then(|| emoji::fit(ui, &scene.channel, &small, SILENT, 210.0 * k));
    let more = (scene.more > 0).then(|| {
        let text = format!("+{}", scene.more);
        emoji::layout(ui, &text, small.clone(), SILENT, f32::INFINITY)
    });
    let widest = lines
        .iter()
        .map(|(_, _, w)| *w)
        .chain(title.iter().map(|t| t.galley.size().x))
        .fold(0.0, f32::max);
    // Une bulle a une marge de plus à droite : son bord est arrondi.
    let tail = if style == Style::Pills { 7.0 * k } else { 0.0 };
    let width = widest + pad.x * 2.0 + tail;
    let title_height = if title.is_some() { 21.0 * k } else { 0.0 };
    let count = lines.len() as f32;
    let height = pad.y * 2.0
        + title_height
        + count * row
        + (count - 1.0).max(0.0) * gap
        + more.as_ref().map_or(0.0, |_| 20.0 * k);
    let whole = egui::Rect::from_min_size(pos, egui::vec2(width, height));
    if style == Style::Panel {
        painter.rect_filled(whole, 9.0 * k, back);
    }
    let mut y = pos.y + pad.y;
    if let Some(title) = title {
        let at = egui::pos2(pos.x + pad.x, y);
        painter.galley(at, title.galley.clone(), SILENT);
        title.paint(ui, at);
        y += title_height;
    }
    for (p, (laid, note, line)) in scene.people.iter().zip(&lines) {
        let mut x = pos.x + pad.x;
        let middle = y + row / 2.0;
        if style == Style::Pills {
            // Contre le bord droit de l'écran, les bulles s'alignent à droite.
            let size = egui::vec2(line + pad.x * 2.0 + tail, row);
            let shift = (width - size.x) * options.place[0].round();
            let pill = egui::Rect::from_min_size(egui::pos2(pos.x + shift, y), size);
            painter.rect_filled(pill, row / 2.0, back);
            if p.talking {
                let stroke = egui::Stroke::new(1.6 * k, TALK);
                painter.rect_stroke(pill, row / 2.0, stroke, egui::StrokeKind::Inside);
            }
            x += shift;
        }
        if style == Style::Dots {
            let center = egui::pos2(x + 6.5 * k, middle);
            painter.circle_filled(center, 6.8 * k, Color32::from_black_alpha(130));
            if p.talking {
                painter.circle_filled(center, 9.0 * k, TALK.gamma_multiply(0.35));
                painter.circle_filled(center, 5.6 * k, TALK);
            } else {
                let tint = if p.muted || p.deafened { RED } else { SILENT };
                painter.circle_stroke(center, 4.6 * k, egui::Stroke::new(1.8 * k, tint));
            }
        } else {
            let radius = if style == Style::Panel { 10.5 } else { 12.0 } * k;
            portrait(egui::pos2(x + 12.0 * k, middle), radius, p);
        }
        x += lead;
        let ink = match (&p.whisper, p.talking) {
            (Some(_), _) => ASIDE,
            (_, true) => WHITE,
            _ => SILENT,
        };
        let size = laid.galley.size();
        shadowed(ui, egui::pos2(x, middle - size.y / 2.0), laid, ink, k);
        x += size.x;
        let mark = |x: f32, i: &str, tint: Color32| {
            let at = egui::pos2(x + icon / 2.0 + 2.0 * k, middle);
            let shade = Color32::from_black_alpha(170);
            icons::paint(painter, i, at + egui::vec2(0.7, 1.0) * k, 15.0 * k, shade);
            icons::paint(painter, i, at, 15.0 * k, tint);
        };
        if let Some(note) = note {
            mark(x, icons::WHISPER, TALK);
            x += icon + 5.0 * k;
            let size = note.galley.size();
            shadowed(ui, egui::pos2(x, middle - size.y / 2.0), note, ASIDE, k);
            x += size.x;
        }
        for i in states(p) {
            mark(x, i, RED);
            x += icon;
        }
        y += row + gap;
    }
    if let Some(more) = more {
        shadowed(ui, egui::pos2(pos.x + pad.x, y), &more, SILENT, k);
    }
    whole
}

/// Dessine l'overlay hors de l'écran, dans une image.
struct Studio {
    ctx: egui::Context,
    raster: Raster,
    /// Images de profil réduites, et d'où elles viennent.
    looks: HashMap<String, Look>,
    shapes: HashMap<String, u8>,
    skins: HashMap<String, Vec<u8>>,
}

impl Studio {
    fn new() -> Self {
        let ctx = egui::Context::default();
        theme::install_fonts(&ctx);
        Self {
            ctx,
            raster: Raster::default(),
            looks: HashMap::new(),
            shapes: HashMap::new(),
            skins: HashMap::new(),
        }
    }

    fn load_faces(&mut self, known: &Known) {
        self.looks.clone_from(&known.looks);
        self.shapes.clone_from(&known.shapes);
        self.skins.clone_from(&known.skins);
    }

    fn draw(&mut self, scene: &Scene, options: &Options, scale: f32) -> Image {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(2400.0, 2400.0));
        self.ctx.set_pixels_per_point(scale);
        let mut area = egui::Rect::NOTHING;
        let mut shapes = Vec::new();
        // Deux passages : l'agrandissement et les polices ne sont en place
        // qu'au second.
        for _ in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let (looks, forms, skins) = (&self.looks, &self.shapes, &self.skins);
            let face = |ui: &egui::Ui, p: &Person, rect: egui::Rect| {
                let face = look::Face {
                    look: looks.get(&p.identity),
                    key: &p.identity,
                    shape: forms.get(&p.identity).copied().unwrap_or(0),
                    skin: skins.get(&p.identity).map_or(&[], Vec::as_slice),
                };
                let radius = rect.width() / 2.0;
                look::paint_flame(ui, rect.center(), radius, &p.name, face, mood(p), 0.4);
            };
            let out = self.ctx.run(input, |ctx| {
                super::tools::tidy(ctx);
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let k = options.size;
                        area = paint(ui, egui::pos2(4.0, 4.0), scene, options, k, &face);
                    });
            });
            self.raster.update(&out.textures_delta);
            shapes = out.shapes;
        }
        let shapes = self.ctx.tessellate(shapes, scale);
        // Place pour l'ombre et les anneaux.
        self.raster.paint(&shapes, area.expand(3.0), scale)
    }
}

/// Écran sur lequel poser l'overlay : gauche, haut, droite, bas, en pixels, et
/// agrandissement réglé dans le système.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Screen {
    rect: [i32; 4],
    scale: f32,
}

impl Screen {
    /// Coin de l'image pour cette place.
    fn spot(&self, size: [i32; 2], place: [f32; 2]) -> [i32; 2] {
        let margin = (MARGIN * self.scale) as i32;
        std::array::from_fn(|i| {
            let from = self.rect[i] + margin;
            let room = (self.rect[i + 2] - margin - size[i] - from).max(0);
            from + (room as f32 * place[i]).round() as i32
        })
    }
}

fn run(shared: &Shared) {
    let mut studio: Option<Studio> = None;
    let mut window: Option<imp::Window> = None;
    // Ce qui est à l'écran en ce moment.
    let mut shown: Option<(Scene, Options, f32, Known)> = None;
    let mut size = [0; 2];
    let mut screens: (Option<Instant>, Vec<Screen>) = (None, Vec::new());
    loop {
        let when = shared.when();
        if when == When::Never {
            // Sous le verrou : un réveil simultané relancera un fil.
            if let Ok(mut thread) = shared.thread.lock()
                && shared.when() == When::Never
            {
                *thread = None;
                return;
            }
            continue;
        }
        let options = shared
            .options
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |o| o.clone());
        let mut scene = shared.roster.lock().map_or_else(
            |_| Scene::default(),
            |r| r.scene(&shared.controls, &options),
        );
        let covered = shared.covered.load(Ordering::Relaxed);
        if covered || when == When::Away && !imp::in_game(shared.focused.load(Ordering::Relaxed)) {
            scene.people.clear();
        }
        if scene.people.is_empty() {
            if shown.take().is_some()
                && let Some(w) = &mut window
            {
                w.hide();
            }
        } else {
            if zogmate_client::front::exclusive() {
                // Lu avant de prendre le verrou, que les réglages attendent :
                // demander un titre peut attendre une fenêtre.
                let title = zogmate_client::front::title();
                if let Ok(mut game) = shared.hidden_by.lock() {
                    *game = Some(title).filter(|t| !t.is_empty());
                }
            }
            if window.is_none() {
                window = imp::Window::open();
            }
            let ui_scale = f32::from_bits(shared.scale.load(Ordering::Relaxed));
            if screens
                .0
                .is_none_or(|at| at.elapsed() > Duration::from_secs(2))
            {
                screens = (Some(Instant::now()), imp::screens(ui_scale));
            }
            let list = &screens.1;
            let screen = list.get(options.screen).or(list.first());
            if let (Some(w), Some(screen)) = (&mut window, screen) {
                let faces = shared
                    .faces
                    .lock()
                    .map_or_else(|_| Known::default(), |f| f.clone());
                let now = (scene, options, screen.scale, faces);
                if shown.as_ref() != Some(&now) {
                    let studio = studio.get_or_insert_with(Studio::new);
                    studio.load_faces(&now.3);
                    let image = studio.draw(&now.0, &now.1, screen.scale);
                    size = [image.width as i32, image.height as i32];
                    w.show(&image, screen.spot(size, now.1.place));
                    shown = Some(now);
                } else {
                    w.keep(screen.spot(size, now.1.place));
                }
            }
        }
        if let Some(w) = &mut window {
            w.pump();
        }
        // Au plus une trentaine d'images par seconde, même si tout s'agite.
        std::thread::sleep(Duration::from_millis(30));
        std::thread::park_timeout(REST);
    }
}

// ---------------------------------------------------------------------------
// Fenêtre
// ---------------------------------------------------------------------------

/// Les écrans branchés, en pixels : gauche, haut, droite, bas.
pub(super) fn screen_rects(scale: f32) -> Vec<[i32; 4]> {
    imp::screens(scale).into_iter().map(|s| s.rect).collect()
}

#[cfg(windows)]
mod imp {
    use super::{Image, Screen};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, POINT, RECT, SIZE};
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Fenêtre par-dessus les autres, translucide, que la souris traverse.
    pub struct Window {
        pub hwnd: HWND,
        visible: bool,
    }

    unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    impl Window {
        pub fn open() -> Option<Self> {
            let class = wide("ZogmateOverlay");
            let title = wide("Zogmate overlay");
            // Une classe déjà enregistrée convient : c'est la même.
            let hwnd = unsafe {
                let mut info: WNDCLASSW = std::mem::zeroed();
                info.lpfnWndProc = Some(on_message);
                info.lpszClassName = class.as_ptr();
                RegisterClassW(&info);
                CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE,
                    class.as_ptr(),
                    title.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            (!hwnd.is_null()).then_some(Self {
                hwnd,
                visible: false,
            })
        }

        pub fn show(&mut self, image: &Image, at: [i32; 2]) {
            let (w, h) = (image.width as i32, image.height as i32);
            unsafe {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w;
                // Négatif : la première ligne est en haut.
                info.bmiHeader.biHeight = -h;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let screen = GetDC(null_mut());
                let dc = CreateCompatibleDC(screen);
                let mut bits = null_mut();
                let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if !bitmap.is_null() && !bits.is_null() {
                    let out =
                        std::slice::from_raw_parts_mut(bits as *mut [u8; 4], image.pixels.len());
                    for (to, [r, g, b, a]) in out.iter_mut().zip(&image.pixels) {
                        *to = [*b, *g, *r, *a];
                    }
                    let old = SelectObject(dc, bitmap);
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    UpdateLayeredWindow(
                        self.hwnd,
                        screen,
                        &POINT { x: at[0], y: at[1] },
                        &SIZE { cx: w, cy: h },
                        dc,
                        &POINT { x: 0, y: 0 },
                        0,
                        &blend,
                        ULW_ALPHA,
                    );
                    SelectObject(dc, old);
                }
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(dc);
                ReleaseDC(null_mut(), screen);
            }
            if !self.visible {
                self.visible = true;
                unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
            }
            self.keep(at);
        }

        /// Repasse devant : un jeu qui s'ouvre se met lui aussi au-dessus.
        pub fn keep(&mut self, at: [i32; 2]) {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    at[0],
                    at[1],
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING,
                );
            }
        }

        pub fn hide(&mut self) {
            self.visible = false;
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }

        pub fn pump(&mut self) {
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            unsafe { DestroyWindow(self.hwnd) };
        }
    }

    /// Une autre application est-elle en plein écran devant ?
    pub fn in_game(_focused: bool) -> bool {
        zogmate_client::front::other_app_fullscreen()
    }

    pub fn screens(_scale: f32) -> Vec<Screen> {
        unsafe extern "system" fn add(
            monitor: HMONITOR,
            _: HDC,
            _: *mut RECT,
            list: LPARAM,
        ) -> BOOL {
            let list = unsafe { &mut *(list as *mut Vec<(bool, Screen)>) };
            let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let (mut dpi, mut dpi_y) = (96, 96);
            unsafe {
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return 1;
                }
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            }
            let r = info.rcWork;
            let screen = Screen {
                rect: [r.left, r.top, r.right, r.bottom],
                scale: dpi.max(96) as f32 / 96.0,
            };
            // Le bit 1 marque l'écran principal.
            list.push((info.dwFlags & 1 == 0, screen));
            1
        }
        let mut list: Vec<(bool, Screen)> = Vec::new();
        unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(add),
                &mut list as *mut Vec<(bool, Screen)> as LPARAM,
            );
        }
        list.sort_by_key(|(other, s)| (*other, s.rect[0], s.rect[1]));
        list.into_iter().map(|(_, s)| s).collect()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::{Image, Screen};
    use x11rb::connection::Connection;
    use x11rb::protocol::randr::ConnectionExt as _;
    use x11rb::protocol::shape::{self, ConnectionExt as _};
    use x11rb::protocol::xproto::*;
    use x11rb::rust_connection::RustConnection;

    /// Fenêtre par-dessus les autres, translucide, que la souris traverse. Sous
    /// Wayland, elle passe par XWayland.
    pub struct Window {
        conn: RustConnection,
        window: u32,
        gc: u32,
    }

    impl Window {
        pub fn open() -> Option<Self> {
            let (conn, index) = x11rb::connect(None).ok()?;
            let screen = conn.setup().roots.get(index)?.clone();
            let depth = screen.allowed_depths.iter().find(|d| d.depth == 32)?;
            let visual = depth
                .visuals
                .iter()
                .find(|v| v.class == VisualClass::TRUE_COLOR)?
                .visual_id;
            let colormap = conn.generate_id().ok()?;
            conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)
                .ok()?;
            let window = conn.generate_id().ok()?;
            conn.create_window(
                32,
                window,
                screen.root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &CreateWindowAux::new()
                    .colormap(colormap)
                    .border_pixel(0)
                    .background_pixel(0)
                    .override_redirect(1),
            )
            .ok()?
            .check()
            .ok()?;
            conn.shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[],
            )
            .ok()?;
            let gc = conn.generate_id().ok()?;
            conn.create_gc(gc, window, &CreateGCAux::new()).ok()?;
            Some(Self { conn, window, gc })
        }

        fn draw(&self, image: &Image, at: [i32; 2]) -> Option<()> {
            let (w, h) = (image.width as u16, image.height as u16);
            // Le fond de la fenêtre est l'image : le serveur graphique la
            // repeint seul quand il le faut.
            let pixmap = self.conn.generate_id().ok()?;
            self.conn
                .create_pixmap(32, pixmap, self.window, w, h)
                .ok()?;
            for (i, rows) in image.pixels.chunks(image.width * 32).enumerate() {
                let data: Vec<u8> = rows
                    .iter()
                    .flat_map(|[r, g, b, a]| [*b, *g, *r, *a])
                    .collect();
                let height = (rows.len() / image.width) as u16;
                let y = i as i16 * 32;
                self.conn
                    .put_image(
                        ImageFormat::Z_PIXMAP,
                        pixmap,
                        self.gc,
                        w,
                        height,
                        0,
                        y,
                        0,
                        32,
                        &data,
                    )
                    .ok()?;
            }
            self.conn
                .change_window_attributes(
                    self.window,
                    &ChangeWindowAttributesAux::new().background_pixmap(pixmap),
                )
                .ok()?;
            self.conn.free_pixmap(pixmap).ok()?;
            let shape = ConfigureWindowAux::new().width(w as u32).height(h as u32);
            self.conn.configure_window(self.window, &shape).ok()?;
            self.keep(at);
            self.conn.map_window(self.window).ok()?;
            self.conn.clear_area(false, self.window, 0, 0, 0, 0).ok()?;
            self.conn.flush().ok()
        }

        pub fn show(&mut self, image: &Image, at: [i32; 2]) {
            if image.width > 0 && image.height > 0 {
                let _ = self.draw(image, at);
            }
        }

        pub fn keep(&self, at: [i32; 2]) {
            let aux = ConfigureWindowAux::new()
                .x(at[0])
                .y(at[1])
                .stack_mode(StackMode::ABOVE);
            let _ = self.conn.configure_window(self.window, &aux);
            let _ = self.conn.flush();
        }

        pub fn hide(&mut self) {
            let _ = self.conn.unmap_window(self.window);
            let _ = self.conn.flush();
        }

        pub fn pump(&mut self) {
            while let Ok(Some(_)) = self.conn.poll_for_event() {}
        }
    }

    pub fn in_game(focused: bool) -> bool {
        !focused
    }

    pub fn screens(scale: f32) -> Vec<Screen> {
        let list = || -> Option<Vec<Screen>> {
            let (conn, index) = x11rb::connect(None).ok()?;
            let root = conn.setup().roots.get(index)?;
            let whole = Screen {
                rect: [
                    0,
                    0,
                    root.width_in_pixels as i32,
                    root.height_in_pixels as i32,
                ],
                scale,
            };
            let monitors = conn.randr_get_monitors(root.root, true).ok();
            let mut monitors = monitors
                .and_then(|m| m.reply().ok())
                .map_or(Vec::new(), |m| m.monitors);
            monitors.sort_by_key(|m| (!m.primary, m.x, m.y));
            let mut all: Vec<Screen> = monitors
                .iter()
                .map(|m| {
                    let (x, y) = (m.x as i32, m.y as i32);
                    Screen {
                        rect: [x, y, x + m.width as i32, y + m.height as i32],
                        scale,
                    }
                })
                .collect();
            if all.is_empty() {
                all.push(whole);
            }
            Some(all)
        };
        list().unwrap_or_default()
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use super::{Image, Screen};

    pub struct Window;

    impl Window {
        pub fn open() -> Option<Self> {
            None
        }
        pub fn show(&mut self, _: &Image, _: [i32; 2]) {}
        pub fn keep(&mut self, _: [i32; 2]) {}
        pub fn hide(&mut self) {}
        pub fn pump(&mut self) {}
    }

    pub fn in_game(focused: bool) -> bool {
        !focused
    }

    pub fn screens(_: f32) -> Vec<Screen> {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// Réglages
// ---------------------------------------------------------------------------

/// État de l'onglet des réglages.
#[derive(Default)]
pub struct OverlayUi {
    /// Nombre d'écrans, compté de temps en temps.
    screens: Option<(usize, Instant)>,
    /// Images de profil déjà données à l'overlay, revues de temps en temps.
    faces: Option<Instant>,
    /// On règle ce qu'OBS montre, plutôt que l'écran.
    pub obs: bool,
    /// Dernier essai d'ouvrir la page d'OBS.
    served: Option<Instant>,
}

/// Quelques personnes pour l'aperçu. Elles prennent la parole à tour de rôle.
fn sample(turn: usize, all: bool) -> Scene {
    let person = |i: usize, name: &str, muted: bool, deafened: bool| Person {
        identity: name.into(),
        name: name.into(),
        talking: !muted && turn % 2 == i,
        muted,
        deafened,
        asleep: false,
        whisper: None,
    };
    let mut people = vec![
        person(0, "Chloé", false, false),
        person(9, "Samir", true, false),
    ];
    if all {
        people.insert(1, person(1, "Lucas", false, false));
        people.push(person(9, "Clara", true, true));
    }
    Scene {
        channel: tr("Jeux").into(),
        people,
        more: 0,
    }
}

/// À qui le tour de parler dans les aperçus.
fn turn(ui: &egui::Ui) -> usize {
    (ui.input(|i| i.time) / 1.6) as usize
}

/// Fond qui rappelle un jeu : clair en haut, sombre en bas.
fn scenery(ui: &egui::Ui, rect: egui::Rect) {
    let (sky, ground) = (
        Color32::from_rgb(0x5b, 0x7f, 0xa6),
        Color32::from_rgb(0x2c, 0x3a, 0x35),
    );
    let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    paint.rect_filled(rect, 14.0, sky);
    // Des collines, plus sombres vers le bas.
    for (i, (x, size)) in [(0.2, 0.9), (0.75, 1.1), (0.45, 0.8)]
        .into_iter()
        .enumerate()
    {
        let radius = rect.width() * size * 0.6;
        let top = rect.top() + rect.height() * (0.42 + 0.17 * i as f32);
        let center = egui::pos2(rect.left() + rect.width() * x, top + radius);
        let color = theme::mix(sky, ground, 0.4 + 0.3 * i as f32);
        // Le bas de la colline s'arrête aux coins arrondis du décor.
        let points = (0..=48).map(|n| {
            let part = n as f32 / 48.0;
            let px = rect.left() + rect.width() * part;
            let off = ((px - center.x) / radius).clamp(-1.0, 1.0);
            egui::pos2(
                px,
                (center.y - radius * (1.0 - off * off).sqrt()).max(rect.top()),
            )
        });
        let mut mesh = egui::Mesh::default();
        for at in points {
            let edge = (at.x - rect.left()).min(rect.right() - at.x).min(14.0);
            let low = rect.bottom() - (14.0 - (196.0 - (14.0 - edge).powi(2)).max(0.0).sqrt());
            let n = mesh.vertices.len() as u32;
            mesh.colored_vertex(at.min(egui::pos2(at.x, low)), color);
            mesh.colored_vertex(egui::pos2(at.x, low), color);
            if n > 0 {
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        paint.add(mesh);
    }
}

impl App {
    /// À chaque image : dit à l'overlay ce que l'interface est seule à savoir.
    pub fn overlay_tick(&mut self, ctx: &egui::Context) {
        let shared = &self.overlay.0;
        if shared.focused.swap(self.focused, Ordering::Relaxed) != self.focused {
            self.overlay.wake();
        }
        let covered = self.focused && self.stage.is_full();
        if shared.covered.swap(covered, Ordering::Relaxed) != covered {
            self.overlay.wake();
        }
        let scale = ctx.native_pixels_per_point().unwrap_or(1.0);
        shared.scale.store(scale.to_bits(), Ordering::Relaxed);
        let due = |t: Instant| t.elapsed() > Duration::from_secs(1);
        shared.obs.rest();
        let obs = shared.obs.on();
        if obs && !shared.obs.serving() {
            // Le port est pris : peut-être pour peu de temps.
            let late = |t: Instant| t.elapsed() > Duration::from_secs(5);
            if self.overlay_ui.served.is_none_or(late) {
                self.overlay_ui.served = Some(Instant::now());
                obs::serve(shared);
            }
            ctx.request_repaint_after(Duration::from_secs(5));
        }
        if shared.when() == When::Never && !obs || !self.overlay_ui.faces.is_none_or(due) {
            return;
        }
        self.overlay_ui.faces = Some(Instant::now());
        let Some(v) = &self.view else { return };
        let mut faces = Known {
            shapes: v.shapes.clone(),
            skins: v.skins.clone(),
            ..Default::default()
        };
        // Tout le monde : on peut me chuchoter depuis un autre canal.
        for c in v.clients.values() {
            if let Some(look) = v.look(&c.identity) {
                faces.looks.insert(c.identity.clone(), look.clone());
            }
        }
        if let Ok(mut known) = shared.faces.lock()
            && *known != faces
        {
            *known = faces;
            drop(known);
            self.overlay.wake();
        }
    }

    pub fn ui_overlay_settings(&mut self, ui: &mut egui::Ui) {
        let places = [
            (false, tr("Sur mon écran")),
            (true, tr("Intégration dans OBS")),
        ];
        form::segments(ui, &mut self.overlay_ui.obs, &places);
        ui.add_space(4.0);
        // Les aperçus sont vivants : chacun y parle à son tour.
        ui.ctx().request_repaint_after(Duration::from_millis(400));
        if self.overlay_ui.obs {
            finder::within(ui, finder::OBS, |ui| self.ui_obs_settings(ui));
            return;
        }
        if !Overlay::AVAILABLE {
            ui.label(tr("L'overlay n'existe pas encore sur ce système."));
            return;
        }
        let mut o = self.settings.overlay.clone();
        form::group(ui, "", |ui| {
            let kinds = [
                (When::Never, tr("Jamais")),
                (When::Away, tr("En jeu")),
                (When::Always, tr("Toujours")),
            ];
            let hint = if cfg!(windows) && o.when == When::Away {
                tr("Par-dessus les applications en plein écran")
            } else {
                tr("Les clics passent au travers")
            };
            form::pick(ui, tr("Afficher l'overlay"), hint, &mut o.when, &kinds);
            let label = tr("Afficher ou masquer");
            form::row(ui, label, "", 330.0, |ui| {
                let act = keys::Act::Overlay;
                self.key_row(ui, keys::Purpose::Act(act), self.settings.shortcut(act));
            });
        });
        let game = self.overlay.0.hidden_by.lock().map_or(None, |g| g.clone());
        let advice = match game {
            Some(game) => tf!(
                "{} tourne en plein écran exclusif, et Windows peut y cacher l'overlay. S'il ne s'affiche pas, choisis « plein écran fenêtré » dans les réglages vidéo du jeu.",
                game
            ),
            None => tr("Si rien ne s'affiche, mets ton jeu en « plein écran fenêtré ».").into(),
        };
        form::note(ui, &advice);
        style_tiles(ui, &mut o);

        ui.add_space(8.0);
        finder::title(ui, tr("Place à l'écran"));
        ui.label(theme::title(tr("Place à l'écran")));
        form::note(ui, tr("Fais glisser l'aperçu où tu le veux."));
        self.ui_overlay_place(ui, &mut o);
        form::group(ui, "", |ui| details(ui, &mut o));

        if self
            .overlay_ui
            .screens
            .is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(5))
        {
            self.overlay_ui.screens = Some((imp::screens(1.0).len(), Instant::now()));
        }
        let count = self.overlay_ui.screens.map_or(1, |(n, _)| n);
        if count > 1 {
            let name = |i: usize| match i {
                0 => tr("Écran principal").to_string(),
                _ => tf!("Écran {}", i + 1),
            };
            form::group(ui, "", |ui| {
                form::row(ui, tr("Écran"), "", 220.0, |ui| {
                    egui::ComboBox::from_id_salt("ecran-overlay")
                        .width(200.0)
                        .selected_text(name(o.screen.min(count - 1)))
                        .show_ui(ui, |ui| {
                            for i in 0..count {
                                ui.selectable_value(&mut o.screen, i, name(i));
                            }
                        });
                });
            });
        }
        if o != self.settings.overlay {
            self.overlay.set(&o);
            self.settings.overlay = o;
            self.overlay_ui.faces = None;
            self.unsaved = Some(Instant::now());
        }
    }

    /// La page à ajouter dans OBS, et ce qu'elle montre.
    fn ui_obs_settings(&mut self, ui: &mut egui::Ui) {
        let mut o = self.settings.obs.clone();
        let feed = &self.overlay.0.obs;
        let (serving, watched) = (feed.serving(), feed.watched());
        let example = feed.example_on();
        let mut copied = false;
        form::group(ui, "", |ui| {
            let hint = tr("Tes viewers voient qui parle, même si l'overlay est éteint chez toi");
            form::toggle(ui, &mut o.on, tr("Afficher qui parle dans OBS"), hint);
        });
        if o.on && o.key.is_empty() {
            o.renew();
        }
        if o.on && self.settings.obs.on {
            if serving {
                form::group(ui, "", |ui| {
                    let label = tr("Lien à coller dans OBS");
                    copied = form::row(ui, label, &o.link(), 110.0, |ui| {
                        Btn::main(tr("Copier")).small().copies().show(ui)
                    });
                    let (state, hint, ink) = if watched {
                        (tr("Connecté"), "", pal().green)
                    } else {
                        let hint = tr("Si OBS était ouvert avant Zogmate, actualise la source");
                        (tr("En attente d'OBS"), hint, pal().dim)
                    };
                    form::row(ui, tr("État"), hint, 180.0, |ui| {
                        ui.label(theme::bold(state, 14.0).color(ink))
                    });
                    let hint = tr(
                        "Quatre personnes inventées pendant 30 secondes, visibles aussi par tes viewers si tu es en direct",
                    );
                    form::row(ui, tr("Exemple pour le placer"), hint, 130.0, |ui| {
                        let show = Btn::plain(tr("Afficher")).small().enabled(!example);
                        if show.show(ui) {
                            feed.show_example();
                        }
                    });
                });
                form::note(
                    ui,
                    tr(
                        "Dans OBS : Sources, « + », Navigateur. Colle le lien dans « URL » et valide, puis place la source où tu veux dans ta scène. Le lien ne marche que sur ce PC.",
                    ),
                );
            } else {
                form::group(ui, "", |ui| {
                    let hint =
                        tr("Zogmate réessaie tout seul. Un nouveau lien sera à recoller dans OBS.");
                    form::row(
                        ui,
                        tr("Une autre application utilise ce lien"),
                        hint,
                        150.0,
                        |ui| {
                            if Btn::plain(tr("Nouveau lien")).small().show(ui) {
                                o.renew();
                            }
                        },
                    );
                });
            }
        }
        if o.on {
            style_tiles(ui, &mut o.look);
            form::group(ui, "", |ui| {
                details(ui, &mut o.look);
                let corners = [
                    ([0.0, 0.0], tr("En haut à gauche")),
                    ([1.0, 0.0], tr("En haut à droite")),
                    ([0.0, 1.0], tr("En bas à gauche")),
                    ([1.0, 1.0], tr("En bas à droite")),
                ];
                let hint = tr("Le coin de la source qui ne bouge pas quand quelqu'un arrive");
                form::row(ui, tr("Point d'ancrage"), hint, 200.0, |ui| {
                    let now = corners.iter().find(|(c, _)| *c == o.look.place);
                    egui::ComboBox::from_id_salt("coin-obs")
                        .width(180.0)
                        .selected_text(now.map_or("", |(_, name)| name))
                        .show_ui(ui, |ui| {
                            for (corner, name) in corners {
                                ui.selectable_value(&mut o.look.place, corner, name);
                            }
                        });
                });
            });
        }
        if copied {
            ui.ctx().copy_text(o.link());
            self.toast(tr("Copié."), false);
        }
        if o != self.settings.obs {
            self.overlay.set_obs(&o);
            self.settings.obs = o;
            self.overlay_ui.faces = None;
            self.unsaved = Some(Instant::now());
        }
    }

    /// Écran en réduction où l'on fait glisser l'overlay.
    fn ui_overlay_place(&self, ui: &mut egui::Ui, o: &mut Options) {
        let width = ui.available_width();
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(width, width * 0.42), egui::Sense::hover());
        scenery(ui, rect);
        let inner = rect.shrink(8.0);
        let mut scene = sample(turn(ui), true);
        scene.people.retain(|p| p.talking || !o.talking_only);
        let id = ui.id().with("place-overlay");
        let k = o.size.min(1.35) * 0.8;
        // Sa taille, connue depuis l'image précédente.
        let size: egui::Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let room = (inner.size() - size).max(egui::Vec2::splat(1.0));
        let at = inner.min + room * egui::Vec2::from(o.place);
        let handle = egui::Rect::from_min_size(at, size.max(egui::Vec2::splat(24.0)));
        let r = ui.interact(handle, id, egui::Sense::drag());
        let r = r.on_hover_cursor(egui::CursorIcon::Grab);
        if r.hovered() || r.dragged() {
            let stroke = egui::Stroke::new(1.0_f32, Color32::from_white_alpha(120));
            ui.painter()
                .rect_stroke(handle.expand(3.0), 8.0, stroke, egui::StrokeKind::Outside);
        }
        let used = paint(ui, at, &scene, o, k, &preview);
        ui.ctx().data_mut(|d| d.insert_temp(id, used.size()));
        if r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let to = (at + r.drag_delta() - inner.min) / room;
            o.place = [to.x.clamp(0.0, 1.0), to.y.clamp(0.0, 1.0)];
        } else if r.drag_stopped() {
            // Tout près d'un bord ou du milieu, il s'y colle.
            for v in &mut o.place {
                for stop in [0.0, 0.5, 1.0] {
                    if (*v - stop).abs() < 0.04 {
                        *v = stop;
                    }
                }
            }
        }
    }
}

/// Les styles, au choix.
fn style_tiles(ui: &mut egui::Ui, o: &mut Options) {
    ui.add_space(12.0);
    finder::title(ui, tr("Style"));
    ui.label(theme::title(tr("Style")));
    let gap = 14.0;
    ui.spacing_mut().item_spacing = egui::Vec2::splat(gap);
    let side = ((ui.available_width() - gap * 2.0) / 3.0).floor();
    for row in Style::ALL.chunks(3) {
        ui.horizontal(|ui| {
            for style in row {
                if style_tile(ui, *style, o, side).clicked() {
                    o.style = *style;
                }
            }
        });
    }
}

/// Taille, fond et personnes à montrer.
fn details(ui: &mut egui::Ui, o: &mut Options) {
    let slider = egui::Slider::new(&mut o.size, 0.7..=2.0)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0));
    form::slide(ui, tr("Taille"), "", slider);
    if o.has_back() {
        let slider = super::profile::percent(&mut o.back, 1.0);
        form::slide(ui, tr("Opacité du fond"), "", slider);
    }
    let label = tr("Seulement les personnes qui parlent");
    form::toggle(ui, &mut o.talking_only, label, "");
    form::toggle(ui, &mut o.me, tr("M'afficher aussi"), "");
}

/// Un style, montré tel qu'il sera.
fn style_tile(ui: &mut egui::Ui, style: Style, o: &Options, side: f32) -> egui::Response {
    let p = pal();
    let (rect, r) = ui.allocate_exact_size(egui::vec2(side, 142.0), egui::Sense::click());
    let selected = o.style == style;
    let shape = rect.with_max_y(rect.bottom() - 30.0);
    scenery(ui, shape);
    let mut look = o.clone();
    look.style = style;
    look.place = [0.0; 2];
    let scene = sample(turn(ui), false);
    // Un premier passage hors de vue donne la taille, pour centrer.
    let id = ui.id().with(("style-overlay", style as u8));
    let size: egui::Vec2 = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
    let center = egui::pos2(rect.center().x, shape.center().y);
    let used = paint(ui, center - size / 2.0, &scene, &look, 0.88, &preview);
    ui.ctx().data_mut(|d| d.insert_temp(id, used.size()));
    ui.painter().text(
        egui::pos2(rect.center().x, rect.bottom() - 11.0),
        egui::Align2::CENTER_CENTER,
        style.label(),
        theme::bold_font(14.0),
        if selected { p.strong } else { p.text },
    );
    if selected || r.hovered() {
        let line = egui::Stroke::new(2.0_f32, if selected { p.strong } else { p.hover });
        ui.painter()
            .rect_stroke(shape, 14.0, line, egui::StrokeKind::Outside);
    }
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, style.label())
    });
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use zogmate_client::audio::TransmitMode;
    use zogmate_proto::Role;

    fn client(id: ClientId, name: &str, channel: ChannelId) -> ClientInfo {
        ClientInfo {
            id,
            nickname: name.into(),
            channel,
            muted: false,
            deafened: false,
            role: Role::Member,
            sharing: false,
            identity: format!("id{id}"),
        }
    }

    pub(super) fn roster() -> Roster {
        let clients = [
            client(1, "moi", 1),
            client(2, "Zoé", 1),
            client(3, "Ali", 1),
        ];
        Roster {
            me: 1,
            clients: clients.into_iter().map(|c| (c.id, c)).collect(),
            channels: [(1, "Jeux".to_string())].into(),
            ..Default::default()
        }
    }

    #[test]
    fn follows_my_channel() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut o = Options::default();
        let mut r = roster();
        let names = |r: &Roster, o: &Options| -> Vec<String> {
            let scene = r.scene(&controls, o);
            scene.people.into_iter().map(|p| p.name).collect()
        };
        assert_eq!(names(&r, &o), ["Ali", "moi", "Zoé"]);
        r.apply(&Event::Server(ServerMsg::ClientMoved { id: 3, channel: 2 }));
        r.apply(&Event::Server(ServerMsg::ClientState {
            id: 2,
            muted: true,
            deafened: false,
        }));
        let scene = r.scene(&controls, &o);
        assert_eq!(scene.channel, "Jeux");
        assert!(scene.people[1].muted && !scene.people[0].muted);
        o.me = false;
        assert_eq!(names(&r, &o), ["Zoé"]);
        o.talking_only = true;
        assert!(names(&r, &o).is_empty());
        controls.speaking.lock().unwrap().insert(2);
        assert_eq!(names(&r, &o), ["Zoé"]);
        // Déconnecté : plus personne.
        r.apply(&Event::Disconnected {
            reason: String::new(),
            lost: false,
        });
        assert_eq!(r.scene(&controls, &Options::default()), Scene::default());
    }

    #[test]
    fn a_call_hides_the_server_which_goes_on() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let overlay = Overlay::new(
            controls.clone(),
            &Options {
                when: When::Never,
                ..Default::default()
            },
            &Obs::default(),
        );
        let people = || {
            let roster = overlay.0.roster.lock().unwrap();
            roster.scene(&controls, &Options::default()).people.len()
        };
        *overlay.0.roster.lock().unwrap() = roster();
        let server = AtomicBool::new(false);
        overlay.swap(&server, true);
        assert_eq!(people(), 0);
        let left = Event::Server(ServerMsg::ClientLeft {
            id: 3,
            reason: String::new(),
        });
        overlay.follow(&left, &server);
        assert_eq!(people(), 0);
        overlay.swap(&server, false);
        assert_eq!(people(), 2);
    }

    #[test]
    fn whispers_show_only_to_those_concerned() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut o = Options::default();
        let mut r = roster();
        // Léa me chuchote depuis un autre canal.
        r.clients.insert(4, client(4, "Léa", 2));
        r.clients.insert(5, client(5, "Max", 2));
        controls.speaking.lock().unwrap().insert(4);
        let mut whispers = controls.whispers_in.lock().unwrap();
        whispers.insert(4, Instant::now() + Duration::from_secs(60));
        drop(whispers);
        let seen = |scene: Scene| -> Vec<(String, bool, Option<Whisper>)> {
            let people = scene.people.into_iter();
            people.map(|p| (p.name, p.talking, p.whisper)).collect()
        };
        let calm = |name: &str| (name.to_string(), false, None);
        let lea = ("Léa".to_string(), true, Some(Whisper::ToMe));
        assert_eq!(
            seen(r.scene(&controls, &o)),
            [calm("Ali"), lea.clone(), calm("moi"), calm("Zoé")]
        );
        // Je chuchote à Max, sans qu'il apparaisse dans mon canal.
        controls.whisper.want(5);
        controls.whispering.store(true, Ordering::Relaxed);
        controls.transmitting.store(true, Ordering::Relaxed);
        o.talking_only = true;
        let me = ("moi".to_string(), true, Some(Whisper::Mine("Max".into())));
        assert_eq!(seen(r.scene(&controls, &o)), [lea, me]);
        // Les viewers n'en savent rien.
        o.talking_only = false;
        assert_eq!(
            seen(r.public_scene(&controls, &o)),
            [calm("Ali"), calm("moi"), calm("Zoé")]
        );
    }

    #[test]
    fn those_who_talk_stay_visible_in_a_crowd() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut r = roster();
        for id in 10..40 {
            r.clients.insert(id, client(id, &format!("a{id}"), 1));
        }
        controls.speaking.lock().unwrap().insert(2);
        let scene = r.scene(&controls, &Options::default());
        assert_eq!((scene.people.len(), scene.more), (MOST, 33 - MOST));
        assert!(
            scene
                .people
                .last()
                .is_some_and(|p| p.name == "Zoé" && p.talking)
        );
    }

    #[test]
    fn stays_on_its_screen() {
        let screen = Screen {
            rect: [1920, 0, 3840, 1040],
            scale: 1.0,
        };
        assert_eq!(screen.spot([200, 100], [0.0, 0.0]), [1934, 14]);
        assert_eq!(screen.spot([200, 100], [1.0, 1.0]), [3626, 926]);
        // Plus grand que l'écran : on en voit le début.
        assert_eq!(screen.spot([5000, 5000], [1.0, 1.0]), [1934, 14]);
    }

    #[test]
    fn every_style_draws_everyone() {
        let mut studio = Studio::new();
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let mut scene = roster().scene(&controls, &Options::default());
        for (p, whisper) in scene
            .people
            .iter_mut()
            .zip([Whisper::ToMe, Whisper::Mine("Zoé".into())])
        {
            (p.talking, p.whisper) = (true, Some(whisper));
        }
        for style in Style::ALL {
            let o = Options {
                style,
                ..Default::default()
            };
            let image = studio.draw(&scene, &o, 1.5);
            assert!(image.width > 60 && image.height > 40, "{style:?}");
            assert!(image.pixels.iter().any(|p| p[3] == 255), "{style:?}");
            // Rien ne touche le bord : tout tient dans la fenêtre.
            let edge = image.pixels.iter().enumerate().filter(|(i, _)| {
                let (x, y) = (i % image.width, i / image.width);
                x == 0 || y == 0 || x + 1 == image.width || y + 1 == image.height
            });
            assert!(edge.into_iter().all(|(_, p)| p[3] == 0), "{style:?}");
        }
    }

    #[test]
    fn the_shortcut_shows_then_hides() {
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        let shared = |when| Shared {
            controls: controls.clone(),
            roster: Mutex::default(),
            aside: Mutex::default(),
            options: Mutex::new(Options {
                when,
                ..Default::default()
            }),
            faces: Mutex::default(),
            flipped: AtomicBool::new(true),
            focused: AtomicBool::new(true),
            covered: AtomicBool::new(false),
            hidden_by: Mutex::default(),
            scale: AtomicU32::new(0),
            thread: Mutex::new(None),
            obs: obs::Feed::new(&Obs::default()),
        };
        assert_eq!(shared(When::Never).when(), When::Always);
        assert_eq!(shared(When::Away).when(), When::Never);
        assert_eq!(shared(When::Always).when(), When::Never);
    }

    /// Dans une vraie fenêtre : à sa place, translucide, et les clics la
    /// traversent.
    #[cfg(windows)]
    #[test]
    fn the_window_lets_clicks_through() {
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, IsWindowVisible, WindowFromPoint,
        };
        let mut studio = Studio::new();
        let controls = Controls::new(TransmitMode::Vad, -45, 1.0);
        controls.speaking.lock().unwrap().insert(2);
        let o = Options {
            style: Style::Pills,
            ..Default::default()
        };
        let image = studio.draw(&roster().scene(&controls, &o), &o, 1.0);
        let mut window = imp::Window::open().expect("fenêtre");
        window.show(&image, [40, 30]);
        for _ in 0..10 {
            window.pump();
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut r: RECT = unsafe { std::mem::zeroed() };
        let (visible, under) = unsafe {
            GetWindowRect(window.hwnd, &mut r);
            let p = POINT { x: 60, y: 50 };
            (IsWindowVisible(window.hwnd) != 0, WindowFromPoint(p))
        };
        assert!(visible);
        let size = [image.width as i32, image.height as i32];
        assert_eq!(
            [r.left, r.top, r.right - r.left, r.bottom - r.top],
            [40, 30, size[0], size[1]]
        );
        assert_ne!(under, window.hwnd);
        window.hide();
        assert!(unsafe { IsWindowVisible(window.hwnd) } == 0);
        assert!(!imp::screens(1.0).is_empty());
    }
}
